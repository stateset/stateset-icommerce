/**
 * Storefront Payment Checkout Rails & Verifiable Order Receipts.
 *
 * - Zero-dependency Stripe Checkout Session creator (`POST /v1/checkout/sessions`)
 *   using exact BigInt minor-unit conversion across global ISO-4217 currencies
 *   (0-decimal JPY/KRW, 2-decimal USD/EUR/GBP, 3-decimal KWD/BHD).
 * - Embeds `metadata[order_id]` & `payment_intent_data[metadata][order_id]` so
 *   Wave 18's inbound Stripe webhook reconciler automatically marks orders paid.
 * - Offline-verifiable canonical SHA-256 order receipt digest + printable HTML receipt.
 */

import crypto from 'node:crypto';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';
import { renderQrSvg } from './qr.js';

/**
 * Convert an exact non-negative decimal string (e.g. "82.66" EUR, "4950" JPY, "12.345" KWD)
 * into an exact integer minor-unit amount for payment processors (Stripe, Checkout.com).
 *
 * @param {string} decimalStr
 * @param {string} [currency='USD']
 * @returns {number}
 */
export function decimalToMinorUnits(decimalStr, currency = 'USD') {
  const decimals = currencyMinorDecimals(currency);
  const scaled = parseDecimalToScaled(decimalStr, 'paymentAmount');
  if (scaled < 0n) {
    throw new Error(`Payment amount cannot be negative: "${decimalStr}"`);
  }
  const formatted = formatScaledDecimal(scaled, decimals);
  const minor = BigInt(formatted.replace('.', ''));
  const maxSafe = BigInt(Number.MAX_SAFE_INTEGER);
  if (minor > maxSafe) {
    throw new Error(`Payment amount exceeds safe integer minor units: "${decimalStr}"`);
  }
  return Number(minor);
}

/**
 * Build an `application/x-www-form-urlencoded` body for Stripe `POST /v1/checkout/sessions`.
 *
 * @param {{
 *   order: { id: string, orderNumber?: string | null },
 *   quote: {
 *     currency: string,
 *     total: string,
 *     amountDue?: string,
 *     items: Array<{ sku: string, name: string, quantity: number, unitPrice: string }>,
 *   },
 *   customerEmail: string,
 *   successUrl: string,
 *   cancelUrl: string,
 *   storeName?: string,
 * }} params
 * @returns {{ body: URLSearchParams, amountMinor: number, currency: string }}
 */
export function buildStripeCheckoutFormBody(params) {
  const currency = String(params.quote.currency || 'USD').toLowerCase();
  const dueStr = params.quote.amountDue ?? params.quote.total;
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) {
    throw new Error('Stripe Checkout requires a positive amount due.');
  }

  const orderRef = params.order.orderNumber || params.order.id;
  const storeLabel = String(params.storeName || 'StateSet Store').slice(0, 80);
  const itemSummary = (params.quote.items || [])
    .map((it) => `${it.quantity}x ${it.name} (${it.sku})`)
    .join(', ')
    .slice(0, 450);

  const form = new URLSearchParams();
  form.set('mode', 'payment');
  form.set('success_url', params.successUrl);
  form.set('cancel_url', params.cancelUrl);
  form.set('client_reference_id', orderRef);
  if (params.customerEmail) {
    form.set('customer_email', params.customerEmail);
  }
  form.set('line_items[0][quantity]', '1');
  form.set('line_items[0][price_data][currency]', currency);
  form.set('line_items[0][price_data][unit_amount]', String(amountMinor));
  form.set(
    'line_items[0][price_data][product_data][name]',
    `${storeLabel} — Order ${orderRef}`.slice(0, 200),
  );
  if (itemSummary) {
    form.set('line_items[0][price_data][product_data][description]', itemSummary);
  }

  form.set('metadata[source]', 'stateset_storefront');
  form.set('metadata[order_id]', params.order.id);
  form.set('metadata[order_number]', orderRef);
  form.set('payment_intent_data[metadata][source]', 'stateset_storefront');
  form.set('payment_intent_data[metadata][order_id]', params.order.id);
  form.set('payment_intent_data[metadata][order_number]', orderRef);

  return { body: form, amountMinor, currency: currency.toUpperCase() };
}

/**
 * Create a hosted Stripe Checkout Session using Node's native `fetch`.
 *
 * @param {{
 *   secretKey: string,
 *   order: { id: string, orderNumber?: string | null },
 *   quote: {
 *     currency: string,
 *     total: string,
 *     amountDue?: string,
 *     items: Array<{ sku: string, name: string, quantity: number, unitPrice: string }>,
 *   },
 *   customerEmail: string,
 *   successUrl: string,
 *   cancelUrl: string,
 *   storeName?: string,
 *   idempotencyKey?: string | null,
 *   apiBaseUrl?: string,
 *   fetchImpl?: typeof fetch,
 * }} params
 */
export async function createStripeCheckoutSession(params) {
  const secretKey = String(params.secretKey || '').trim();
  if (!secretKey) {
    throw new Error('Stripe secret key is not configured (set STATESET_STRIPE_SECRET_KEY).');
  }
  const { body, amountMinor, currency } = buildStripeCheckoutFormBody(params);
  const apiBase = String(params.apiBaseUrl || 'https://api.stripe.com').replace(/\/+$/, '');
  const fetchFn = params.fetchImpl || fetch;

  /** @type {Record<string, string>} */
  const headers = {
    Authorization: `Bearer ${secretKey}`,
    'Content-Type': 'application/x-www-form-urlencoded',
  };
  if (params.idempotencyKey) {
    headers['Idempotency-Key'] = `ss_checkout_${String(params.idempotencyKey).slice(0, 120)}`;
  }

  const res = await fetchFn(`${apiBase}/v1/checkout/sessions`, {
    method: 'POST',
    headers,
    body: body.toString(),
    signal: AbortSignal.timeout(10_000),
  });
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  if (!res.ok || !json?.id || !json?.url) {
    const msg = json?.error?.message || `Stripe Checkout API returned HTTP ${res.status}`;
    throw new Error(msg);
  }
  return {
    provider: 'stripe_checkout',
    sessionId: String(json.id),
    checkoutUrl: String(json.url),
    amountMinor,
    currency,
  };
}

/**
 * Create a Stripe Terminal connection token (`POST /v1/terminal/connection_tokens`)
 * for card-present POS hardware (Stripe Reader S700, WisePOS E, Tap to Pay on iPhone).
 *
 * @param {{ secretKey: string, location?: string | null, apiBaseUrl?: string, fetchImpl?: typeof fetch }} params
 */
export async function createStripeTerminalConnectionToken(params) {
  const secretKey = String(params.secretKey || '').trim();
  if (!secretKey) {
    throw new Error('Stripe secret key is not configured (set STATESET_STRIPE_SECRET_KEY).');
  }
  const apiBase = String(params.apiBaseUrl || 'https://api.stripe.com').replace(/\/+$/, '');
  const fetchFn = params.fetchImpl || fetch;
  const form = new URLSearchParams();
  if (params.location) {
    form.set('location', String(params.location).trim());
  }

  const res = await fetchFn(`${apiBase}/v1/terminal/connection_tokens`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${secretKey}`,
      'Content-Type': 'application/x-www-form-urlencoded',
    },
    body: form.toString(),
    signal: AbortSignal.timeout(10_000),
  });
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  if (!res.ok || !json?.secret) {
    const msg =
      json?.error?.message || `Stripe Terminal connection_tokens API returned HTTP ${res.status}`;
    throw new Error(msg);
  }
  return {
    provider: 'stripe_terminal',
    secret: String(json.secret),
    location: params.location ? String(params.location).trim() : null,
  };
}

/**
 * Create a card-present Stripe Terminal PaymentIntent (`POST /v1/payment_intents`)
 * using exact BigInt minor-unit conversion.
 *
 * @param {{
 *   secretKey: string,
 *   amount: string,
 *   currency?: string,
 *   description?: string,
 *   metadata?: Record<string, string>,
 *   captureMethod?: 'automatic' | 'manual',
 *   idempotencyKey?: string | null,
 *   apiBaseUrl?: string,
 *   fetchImpl?: typeof fetch,
 * }} params
 */
export async function createStripeTerminalPaymentIntent(params) {
  const secretKey = String(params.secretKey || '').trim();
  if (!secretKey) {
    throw new Error('Stripe secret key is not configured (set STATESET_STRIPE_SECRET_KEY).');
  }
  const currency = String(params.currency || 'USD').toLowerCase();
  const amountMinor = decimalToMinorUnits(params.amount, currency);
  if (amountMinor <= 0) {
    throw new Error('Terminal PaymentIntent requires a positive amount.');
  }

  const form = new URLSearchParams();
  form.set('amount', String(amountMinor));
  form.set('currency', currency);
  form.set('payment_method_types[0]', 'card_present');
  form.set('capture_method', params.captureMethod === 'manual' ? 'manual' : 'automatic');
  if (params.description) {
    form.set('description', String(params.description).slice(0, 200));
  }
  form.set('metadata[source]', 'stateset_pos');
  if (params.metadata && typeof params.metadata === 'object') {
    for (const [k, v] of Object.entries(params.metadata)) {
      if (v !== undefined && v !== null) {
        form.set(`metadata[${String(k).slice(0, 40)}]`, String(v).slice(0, 200));
      }
    }
  }

  /** @type {Record<string, string>} */
  const headers = {
    Authorization: `Bearer ${secretKey}`,
    'Content-Type': 'application/x-www-form-urlencoded',
  };
  if (params.idempotencyKey) {
    headers['Idempotency-Key'] = `ss_pos_${String(params.idempotencyKey).slice(0, 120)}`;
  }

  const apiBase = String(params.apiBaseUrl || 'https://api.stripe.com').replace(/\/+$/, '');
  const fetchFn = params.fetchImpl || fetch;
  const res = await fetchFn(`${apiBase}/v1/payment_intents`, {
    method: 'POST',
    headers,
    body: form.toString(),
    signal: AbortSignal.timeout(10_000),
  });
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  if (!res.ok || !json?.id || !json?.client_secret) {
    const msg =
      json?.error?.message || `Stripe Terminal payment_intents API returned HTTP ${res.status}`;
    throw new Error(msg);
  }
  return {
    provider: 'stripe_terminal',
    paymentIntentId: String(json.id),
    clientSecret: String(json.client_secret),
    status: String(json.status || 'requires_payment_method'),
    amountMinor,
    currency: currency.toUpperCase(),
  };
}

/**
 * Compute an offline-verifiable canonical SHA-256 digest for a storefront order receipt.
 *
 * @param {{
 *   orderId: string,
 *   orderNumber: string,
 *   currency: string,
 *   totalAmount: string,
 *   amountDue?: string,
 *   giftCardApplied?: string,
 *   items: Array<{ sku: string, name: string, quantity: number, unitPrice: string }>,
 *   createdAt?: string | null,
 * }} receipt
 * @returns {string}
 */
export function computeOrderReceiptDigest(receipt) {
  const canonical = JSON.stringify({
    v: 1,
    orderId: String(receipt.orderId || ''),
    orderNumber: String(receipt.orderNumber || ''),
    currency: String(receipt.currency || 'USD').toUpperCase(),
    totalAmount: String(receipt.totalAmount || '0.00'),
    amountDue: String(receipt.amountDue ?? receipt.totalAmount ?? '0.00'),
    giftCardApplied: String(receipt.giftCardApplied || '0.00'),
    items: (receipt.items || []).map((it) => ({
      sku: String(it.sku || ''),
      quantity: Number(it.quantity || 0),
      unitPrice: String(it.unitPrice || '0.00'),
    })),
    createdAt: receipt.createdAt ? String(receipt.createdAt) : null,
  });
  return `sha256:${crypto.createHash('sha256').update(canonical, 'utf8').digest('hex')}`;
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
 * Render a CSP-nonce-hardened, XSS-safe, print-ready HTML receipt for an order.
 *
 * @param {{
 *   storeName: string,
 *   accentColor?: string,
 *   supportEmail?: string | null,
 *   receipt: {
 *     orderId: string,
 *     orderNumber: string,
 *     status: string,
 *     currency: string,
 *     totalAmount: string,
 *     items: Array<{ sku: string, name: string, quantity: number, unitPrice: string }>,
 *     createdAt?: string | null,
 *   },
 *   digest: string,
 * }} params
 */
export function renderPrintableOrderReceiptHtml(params) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const accent = /^#[0-9a-fA-F]{6}$/.test(params.accentColor || '')
    ? params.accentColor
    : '#10b981';
  const layout = params.layout === 'thermal' ? 'thermal' : 'a4';
  const r = params.receipt;
  const rowsHtml = (r.items || [])
    .map(
      (it) =>
        `<tr><td>${escapeHtml(it.name)}<div class="sku">${escapeHtml(it.sku)}</div></td><td class="num">${escapeHtml(it.quantity)}</td><td class="num">${escapeHtml(r.currency)} ${escapeHtml(it.unitPrice)}</td></tr>`,
    )
    .join('');
  const zatcaQrSvg = params.compliance?.zatcaQrBase64
    ? renderQrSvg(params.compliance.zatcaQrBase64, {
        size: layout === 'thermal' ? 148 : 168,
        label: 'ZATCA Phase 1 Tax QR',
      })
    : null;
  const paymentQrSvg = params.paymentInstruction?.qrPayload
    ? renderQrSvg(params.paymentInstruction.qrPayload, {
        size: layout === 'thermal' ? 148 : 168,
        label: `${params.paymentInstruction.provider || 'Payment'} QR`,
      })
    : null;
  const pickupQrSvg = params.pickup?.pickupQrPayload
    ? renderQrSvg(params.pickup.pickupQrPayload, {
        size: layout === 'thermal' ? 148 : 168,
        label: 'In-Store Pickup QR',
      })
    : null;

  const thermalCss =
    layout === 'thermal'
      ? `
    @page{size:80mm auto;margin:2mm}
    body{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;background:#f8fafc;padding:8px}
    .sheet{max-width:76mm;padding:10px;border-radius:4px;box-shadow:none}
    .head{flex-direction:column;gap:4px;padding-bottom:8px;margin-bottom:8px;border-bottom:1px dashed #0f172a}
    h1{font-size:15px}
    .muted{font-size:11px}
    th,td{padding:4px 2px;font-size:11px;border-bottom:1px dashed #cbd5e1}
    .total{font-size:14px;border-top:1px dashed #0f172a;padding-top:6px}
    .qr-wrap{margin:10px auto;text-align:center}
    .digest{font-size:9px;padding:6px;margin-top:8px}
  `
      : `.qr-wrap{margin-top:16px;padding:12px;border:1px solid #e2e8f0;border-radius:10px;display:inline-flex;flex-direction:column;align-items:center;gap:6px;background:#fff}`;

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Receipt ${escapeHtml(r.orderNumber)} — ${escapeHtml(params.storeName)}</title>
  <style nonce="${nonce}">
    body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#f8fafc;color:#0f172a;margin:0;padding:24px}
    .sheet{max-width:680px;margin:0 auto;background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:28px;box-shadow:0 4px 18px rgba(15,23,42,.06)}
    .head{display:flex;justify-content:space-between;align-items:flex-start;border-bottom:2px solid ${accent};padding-bottom:14px;margin-bottom:18px;gap:12px}
    h1{margin:0;font-size:20px}
    .muted{color:#64748b;font-size:13px}
    .badge{display:inline-block;padding:3px 10px;border-radius:999px;background:${accent}22;color:#0f172a;font-size:12px;font-weight:600;text-transform:uppercase}
    table{width:100%;border-collapse:collapse;margin:16px 0}
    th,td{padding:10px 8px;border-bottom:1px solid #e2e8f0;text-align:left;font-size:14px}
    th{color:#64748b;font-size:12px;text-transform:uppercase}
    .num{text-align:right;font-variant-numeric:tabular-nums}
    .sku{font-family:ui-monospace,monospace;font-size:11px;color:#64748b}
    .total{display:flex;justify-content:space-between;font-size:18px;font-weight:700;padding-top:12px}
    .subrow{display:flex;justify-content:space-between;font-size:13px;color:#334155;padding-top:4px}
    .digest{margin-top:20px;padding:10px 12px;background:#f1f5f9;border-radius:8px;font-family:ui-monospace,monospace;font-size:11px;word-break:break-all;color:#334155}
    .actions{margin-top:16px;display:flex;gap:10px;flex-wrap:wrap}
    button{background:${accent};color:#fff;border:0;border-radius:8px;padding:8px 14px;font-weight:600;cursor:pointer}
    ${thermalCss}
    @media print{body{background:#fff;padding:0}.sheet{border:0;box-shadow:none}.actions{display:none}}
  </style>
</head>
<body data-layout="${layout}">
  <main class="sheet">
    <div class="head">
      <div>
        <h1>${escapeHtml(params.storeName)}</h1>
        <div class="muted">Order ${escapeHtml(r.orderNumber)}${r.createdAt ? ` · ${escapeHtml(r.createdAt)}` : ''}</div>
        ${params.compliance?.taxIdNumber ? `<div class="muted">${escapeHtml(params.compliance.taxIdLabel || 'Tax ID')}: ${escapeHtml(params.compliance.taxIdNumber)}</div>` : ''}
        ${params.compliance?.buyerTaxId ? `<div class="muted">Buyer Tax ID: ${escapeHtml(params.compliance.buyerTaxId)}</div>` : ''}
      </div>
      <span class="badge">${escapeHtml(r.status)}</span>
    </div>
    <table>
      <thead><tr><th>Item</th><th class="num">Qty</th><th class="num">Unit Price</th></tr></thead>
      <tbody>${rowsHtml}</tbody>
    </table>
    ${params.taxSummary ? `<div class="subrow"><span>${escapeHtml(params.taxSummary.label)}</span><span>${escapeHtml(r.currency)} ${escapeHtml(params.taxSummary.amount)}</span></div>` : ''}
    <div class="total"><span>Total</span><span>${escapeHtml(r.currency)} ${escapeHtml(r.totalAmount)}</span></div>
    ${params.paymentSummary ? `<div class="subrow"><span>Payment (${escapeHtml(params.paymentSummary.method)})</span><span>${escapeHtml(params.paymentSummary.detail || '')}</span></div>` : ''}
    ${params.compliance?.indiaGstBreakdown ? `<p class="muted">GST Breakdown (${escapeHtml(params.compliance.indiaGstBreakdown.mode)}): ${params.compliance.indiaGstBreakdown.mode === 'intra_state' ? `CGST ${escapeHtml(r.currency)} ${escapeHtml(params.compliance.indiaGstBreakdown.cgstAmount)} + SGST ${escapeHtml(r.currency)} ${escapeHtml(params.compliance.indiaGstBreakdown.sgstAmount)}` : `IGST ${escapeHtml(r.currency)} ${escapeHtml(params.compliance.indiaGstBreakdown.igstAmount)}`}</p>` : ''}
    ${params.compliance?.zatcaQrBase64 ? `<div class="qr-wrap">${zatcaQrSvg || ''}<div class="muted">ZATCA Phase 1 Tax QR</div></div><div class="digest">ZATCA Phase 1 TLV QR (Base64): ${escapeHtml(params.compliance.zatcaQrBase64)}</div>` : ''}
    ${paymentQrSvg ? `<div class="qr-wrap">${paymentQrSvg}<div class="muted">${escapeHtml(params.paymentInstruction.provider || 'Payment')} QR</div></div>` : ''}
    ${pickupQrSvg ? `<div class="qr-wrap">${pickupQrSvg}<div class="muted"><strong>In-Store Pickup Code: ${escapeHtml(params.pickup.pickupCode)}</strong> (${escapeHtml(String(params.pickup.status || 'ready').toUpperCase())})</div></div>` : ''}
    ${params.supportEmail ? `<p class="muted">Support: ${escapeHtml(params.supportEmail)}</p>` : ''}
    <div class="digest">Receipt SHA-256 Digest: ${escapeHtml(params.digest)}</div>
    <div class="actions"><button id="print-btn" type="button">${layout === 'thermal' ? 'Print 80mm Thermal Receipt' : 'Print / Save PDF'}</button></div>
  </main>
  <script nonce="${nonce}">document.getElementById('print-btn').addEventListener('click',function(){window.print();});</script>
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
