/**
 * Inbound Webhook Verification, Replay Protection & Governed Payment Reconciliation.
 *
 * Hardens `/api/webhooks/:source` with:
 * - Constant-time HMAC verification (StateSet/GitHub hex, Shopify base64,
 *   Checkout.com `Cko-Signature`, and Stripe `t=...,v1=...` with timestamp skew check)
 * - Deterministic external event ID extraction for idempotent deduplication
 * - Opt-in, `--apply`- and spend-cap-governed payment/refund reconciliation
 *   using exact BigInt minor-unit to decimal string conversion (never floats).
 */

import crypto from 'node:crypto';
import { compareDecimalStrings } from './store.js';

export const DEFAULT_STRIPE_MAX_SKEW_SEC = 300;

const ZERO_DECIMAL_CURRENCIES = new Set([
  'BIF',
  'CLP',
  'DJF',
  'GNF',
  'JPY',
  'KMF',
  'KRW',
  'MGA',
  'PYG',
  'RWF',
  'UGX',
  'VND',
  'VUV',
  'XAF',
  'XOF',
  'XPF',
]);

const THREE_DECIMAL_CURRENCIES = new Set(['BHD', 'JOD', 'KWD', 'OMR', 'TND']);

function constantTimeEquals(a, b) {
  const bufA = Buffer.from(String(a || ''), 'utf8');
  const bufB = Buffer.from(String(b || ''), 'utf8');
  if (bufA.length !== bufB.length || bufA.length === 0) return false;
  return crypto.timingSafeEqual(bufA, bufB);
}

/**
 * Convert an integer minor-unit amount (e.g., 4999 cents) into an exact decimal
 * string (e.g., "49.99") using BigInt arithmetic (never floating-point division).
 */
export function minorUnitsToDecimal(amountMinor, currency = 'USD') {
  const raw =
    typeof amountMinor === 'bigint'
      ? amountMinor
      : typeof amountMinor === 'number' && Number.isSafeInteger(amountMinor)
        ? BigInt(amountMinor)
        : typeof amountMinor === 'string' && /^\d+$/.test(amountMinor.trim())
          ? BigInt(amountMinor.trim())
          : null;
  if (raw === null || raw <= 0n) return null;

  const code = String(currency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = ZERO_DECIMAL_CURRENCIES.has(code)
    ? 0
    : THREE_DECIMAL_CURRENCIES.has(code)
      ? 3
      : 2;
  if (decimals === 0) return raw.toString();

  const scale = 10n ** BigInt(decimals);
  const whole = raw / scale;
  const frac = (raw % scale).toString().padStart(decimals, '0');
  return `${whole.toString()}.${frac}`;
}

function normalizePositiveDecimalString(value) {
  if (typeof value !== 'string' && typeof value !== 'number') return null;
  const s = String(value).trim();
  if (!/^\d+(?:\.\d{1,4})?$/.test(s) || !/[1-9]/.test(s)) return null;
  return s;
}

function normalizeCommercePaymentMethod(raw) {
  const m = String(raw || '')
    .trim()
    .toLowerCase();
  if (!m || m === 'card' || m === 'credit_card' || m === 'mada') return 'credit_card';
  if (m === 'debit_card' || m === 'debit') return 'debit_card';
  if (
    m === 'bank' ||
    m === 'bank_transfer' ||
    m === 'ach' ||
    m === 'sepa' ||
    m === 'sepa_debit' ||
    m === 'pix' ||
    m === 'upi' ||
    m === 'netbanking' ||
    m === 'ideal' ||
    m === 'paynow' ||
    m === 'promptpay' ||
    m === 'qris' ||
    m === 'vietqr' ||
    m === 'fpx'
  ) {
    return 'bank_transfer';
  }
  if (m === 'apple_pay') return 'apple_pay';
  if (m === 'google_pay') return 'google_pay';
  if (m === 'paypal') return 'paypal';
  if (m === 'alipay' || m === 'wechat' || m === 'wechat_pay' || m === 'klarna') return 'other';
  if (
    m === 'cash' ||
    m === 'cod' ||
    m === 'cash_on_delivery' ||
    m === 'konbini' ||
    m === 'oxxo' ||
    m === 'boleto' ||
    m === 'fawry'
  ) {
    return 'cash_on_delivery';
  }
  if (m === 'crypto' || m === 'cryptocurrency') return 'crypto';
  if (m === 'stablecoin' || m === 'usdc' || m === 'usdt' || m === 'ssusd') return 'stablecoin';
  if (m === 'store_credit') return 'store_credit';
  if (m === 'gift_card') return 'gift_card';
  return 'other';
}

/**
 * Verify an inbound webhook signature across supported provider header formats.
 * Returns `{ ok: true, scheme }` or `{ ok: false, reason }`.
 */
export function verifyInboundWebhookSignature(
  rawBodyBuf,
  headers = {},
  secret = '',
  { maxSkewSec = DEFAULT_STRIPE_MAX_SKEW_SEC, nowMs = Date.now() } = {},
) {
  if (!secret) return { ok: false, reason: 'missing_secret' };

  const sig256 =
    headers['x-stateset-signature-256'] ||
    headers['x-hub-signature-256'] ||
    headers['x-signature-256'];
  if (typeof sig256 === 'string' && sig256.trim()) {
    const provided = sig256
      .trim()
      .replace(/^sha256=/i, '')
      .toLowerCase();
    const expected = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    return constantTimeEquals(provided, expected)
      ? { ok: true, scheme: 'hmac-sha256-hex' }
      : { ok: false, reason: 'invalid_signature' };
  }

  const ckoSig = headers['cko-signature'];
  if (typeof ckoSig === 'string' && ckoSig.trim()) {
    const expected = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    return constantTimeEquals(ckoSig.trim().toLowerCase(), expected)
      ? { ok: true, scheme: 'checkout-com' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Razorpay India: `X-Razorpay-Signature` HMAC-SHA256 hex of raw payload
  const razorpaySig = headers['x-razorpay-signature'];
  if (typeof razorpaySig === 'string' && razorpaySig.trim()) {
    const expected = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    return constantTimeEquals(razorpaySig.trim().toLowerCase(), expected)
      ? { ok: true, scheme: 'razorpay' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Paystack Africa: `x-paystack-signature` HMAC-SHA512 hex of raw payload
  const paystackSig = headers['x-paystack-signature'];
  if (typeof paystackSig === 'string' && paystackSig.trim()) {
    const expected = crypto.createHmac('sha512', secret).update(rawBodyBuf).digest('hex');
    return constantTimeEquals(paystackSig.trim().toLowerCase(), expected)
      ? { ok: true, scheme: 'paystack' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Tap Payments MENA: `x-tap-signature` HMAC-SHA256 hex of raw payload
  const tapSig = headers['x-tap-signature'];
  if (typeof tapSig === 'string' && tapSig.trim()) {
    const expected = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    return constantTimeEquals(tapSig.trim().toLowerCase(), expected)
      ? { ok: true, scheme: 'tap-payments' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Toss Payments Korea: `tosspayments-webhook-signature` HMAC-SHA256 hex or base64
  const tossSig = headers['tosspayments-webhook-signature'];
  if (typeof tossSig === 'string' && tossSig.trim()) {
    const provided = tossSig.trim();
    const expectedHex = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    const expectedB64 = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('base64');
    return constantTimeEquals(provided.toLowerCase(), expectedHex) ||
      constantTimeEquals(provided, expectedB64)
      ? { ok: true, scheme: 'toss-payments' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Adyen Checkout: `x-adyen-hmac-signature` header OR `additionalData.hmacSignature` over canonical string
  const adyenHeaderSig = headers['x-adyen-hmac-signature'];
  if (typeof adyenHeaderSig === 'string' && adyenHeaderSig.trim()) {
    const provided = adyenHeaderSig.trim();
    const keyBuf =
      /^[0-9a-fA-F]{32,}$/.test(secret) && secret.length % 2 === 0
        ? Buffer.from(secret, 'hex')
        : Buffer.from(secret, 'utf8');
    const expectedB64 = crypto.createHmac('sha256', keyBuf).update(rawBodyBuf).digest('base64');
    return constantTimeEquals(provided, expectedB64)
      ? { ok: true, scheme: 'adyen-header' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Alipay Global: `x-alipay-signature` HMAC-SHA256 hex or base64
  const alipaySig = headers['x-alipay-signature'];
  if (typeof alipaySig === 'string' && alipaySig.trim()) {
    const provided = alipaySig.trim();
    const reqTime =
      typeof headers['request-time'] === 'string' ? headers['request-time'].trim() : '';
    const payloadToSign = reqTime ? `${reqTime}.${rawBodyBuf.toString('utf8')}` : rawBodyBuf;
    const expectedHex = crypto.createHmac('sha256', secret).update(payloadToSign).digest('hex');
    const expectedB64 = crypto.createHmac('sha256', secret).update(payloadToSign).digest('base64');
    return constantTimeEquals(provided.toLowerCase(), expectedHex) ||
      constantTimeEquals(provided, expectedB64)
      ? { ok: true, scheme: 'alipay' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // WeChat Pay v3: `wechatpay-signature` over `${timestamp}\n${nonce}\n${body}\n`
  const wechatSig = headers['wechatpay-signature'];
  if (typeof wechatSig === 'string' && wechatSig.trim()) {
    const ts =
      typeof headers['wechatpay-timestamp'] === 'string'
        ? headers['wechatpay-timestamp'].trim()
        : '';
    const wxNonce =
      typeof headers['wechatpay-nonce'] === 'string' ? headers['wechatpay-nonce'].trim() : '';
    const message =
      ts && wxNonce ? `${ts}\n${wxNonce}\n${rawBodyBuf.toString('utf8')}\n` : rawBodyBuf;
    const provided = wechatSig.trim();
    const expectedB64 = crypto.createHmac('sha256', secret).update(message).digest('base64');
    const expectedHex = crypto.createHmac('sha256', secret).update(message).digest('hex');
    return constantTimeEquals(provided, expectedB64) ||
      constantTimeEquals(provided.toLowerCase(), expectedHex)
      ? { ok: true, scheme: 'wechat-pay' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Klarna Payments: `klarna-signature` / `x-klarna-signature` HMAC-SHA256 hex or base64
  const klarnaSig = headers['klarna-signature'] || headers['x-klarna-signature'];
  if (typeof klarnaSig === 'string' && klarnaSig.trim()) {
    const provided = klarnaSig.trim();
    const expectedHex = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('hex');
    const expectedB64 = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('base64');
    return constantTimeEquals(provided.toLowerCase(), expectedHex) ||
      constantTimeEquals(provided, expectedB64)
      ? { ok: true, scheme: 'klarna' }
      : { ok: false, reason: 'invalid_signature' };
  }

  // Mercado Pago LATAM: `x-signature` formatted as `ts=<unix>,v1=<hmac_sha256_hex>`
  const mpSig = headers['x-signature'];
  if (typeof mpSig === 'string' && mpSig.includes('v1=')) {
    let mpTs = null;
    let mpV1 = null;
    for (const part of mpSig.split(',')) {
      const idx = part.indexOf('=');
      if (idx <= 0) continue;
      const k = part.slice(0, idx).trim();
      const v = part.slice(idx + 1).trim();
      if (k === 'ts') mpTs = v;
      else if (k === 'v1') mpV1 = v.toLowerCase();
    }
    if (!mpTs || !mpV1) return { ok: false, reason: 'malformed_mercadopago_signature' };
    const signedRaw = `${mpTs}.${rawBodyBuf.toString('utf8')}`;
    const expected = crypto.createHmac('sha256', secret).update(signedRaw).digest('hex');
    return constantTimeEquals(mpV1, expected)
      ? { ok: true, scheme: 'mercadopago' }
      : { ok: false, reason: 'invalid_signature' };
  }

  const shopifyHmac = headers['x-shopify-hmac-sha256'];
  if (typeof shopifyHmac === 'string' && shopifyHmac.trim()) {
    const expectedB64 = crypto.createHmac('sha256', secret).update(rawBodyBuf).digest('base64');
    return constantTimeEquals(shopifyHmac.trim(), expectedB64)
      ? { ok: true, scheme: 'shopify' }
      : { ok: false, reason: 'invalid_signature' };
  }

  const stripeSig = headers['stripe-signature'];
  if (typeof stripeSig === 'string' && stripeSig.trim()) {
    let timestamp = null;
    const v1Signatures = [];
    for (const entry of stripeSig.split(',')) {
      const idx = entry.indexOf('=');
      if (idx <= 0) continue;
      const key = entry.slice(0, idx).trim();
      const val = entry.slice(idx + 1).trim();
      if (key === 't' && !timestamp) timestamp = val;
      else if (key === 'v1' && val) v1Signatures.push(val.toLowerCase());
    }

    if (!timestamp || v1Signatures.length === 0 || !/^\d+$/.test(timestamp)) {
      return { ok: false, reason: 'malformed_stripe_signature' };
    }

    const tsSec = Number.parseInt(timestamp, 10);
    const nowSec = Math.floor(nowMs / 1000);
    if (maxSkewSec > 0 && Math.abs(nowSec - tsSec) > maxSkewSec) {
      return { ok: false, reason: 'timestamp_expired' };
    }

    const signedPayload = `${timestamp}.${rawBodyBuf.toString('utf8')}`;
    const expected = crypto.createHmac('sha256', secret).update(signedPayload).digest('hex');
    const matched = v1Signatures.some((sig) => constantTimeEquals(sig, expected));
    return matched ? { ok: true, scheme: 'stripe' } : { ok: false, reason: 'invalid_signature' };
  }

  return { ok: false, reason: 'missing_signature' };
}

/**
 * Extract a deterministic external event/delivery identifier for idempotent deduplication.
 */
export function extractInboundWebhookEventId(headers = {}, payload = {}) {
  const candidates = [
    headers['x-stateset-delivery-id'],
    headers['x-shopify-webhook-id'],
    headers['x-github-delivery'],
    headers['cko-request-id'],
    headers['idempotency-key'],
    payload?.id,
    payload?.event_id,
    payload?.eventId,
  ];
  for (const candidate of candidates) {
    if (typeof candidate === 'string' || typeof candidate === 'number') {
      const clean = String(candidate).trim();
      if (clean && clean.length <= 200) return clean;
    }
  }
  return null;
}

/**
 * Normalize verified Stripe, Checkout.com, or generic/StateSet payment webhook
 * payloads into a reconcilable commerce action using exact decimal strings.
 */
export function parseReconcilablePaymentEvent({ eventType = '', payload = {} } = {}) {
  const normalizedType = String(eventType || payload?.type || payload?.event || '')
    .trim()
    .toLowerCase();
  const dataObj =
    payload?.data?.object && typeof payload.data.object === 'object'
      ? payload.data.object
      : payload?.data && typeof payload.data === 'object'
        ? payload.data
        : payload;
  const metadata =
    dataObj?.metadata && typeof dataObj.metadata === 'object'
      ? dataObj.metadata
      : payload?.metadata && typeof payload.metadata === 'object'
        ? payload.metadata
        : {};

  const currency = String(dataObj?.currency || payload?.currency || 'USD')
    .trim()
    .toUpperCase();
  const orderId = String(
    metadata?.order_id ||
      metadata?.orderId ||
      dataObj?.order_id ||
      dataObj?.orderId ||
      dataObj?.reference ||
      payload?.order_id ||
      payload?.orderId ||
      '',
  ).trim();
  const paymentId = String(
    metadata?.payment_id ||
      metadata?.paymentId ||
      dataObj?.payment_id ||
      dataObj?.paymentId ||
      payload?.payment_id ||
      payload?.paymentId ||
      '',
  ).trim();

  const adyenItem = Array.isArray(payload?.notificationItems)
    ? payload.notificationItems[0]?.NotificationRequestItem
    : null;
  if (adyenItem && typeof adyenItem === 'object') {
    const adyenCode = String(adyenItem.eventCode || '').toUpperCase();
    const adyenSuccess = String(adyenItem.success || '').toLowerCase() === 'true';
    const adyenCur = String(adyenItem.amount?.currency || currency || 'EUR').toUpperCase();
    const adyenOrderId = String(adyenItem.merchantReference || orderId || '').trim();
    const adyenAmount = minorUnitsToDecimal(adyenItem.amount?.value, adyenCur);
    if (adyenCode === 'AUTHORISATION' && adyenSuccess && adyenOrderId && adyenAmount) {
      return {
        kind: 'payment_completed',
        orderId: adyenOrderId,
        amount: adyenAmount,
        currency: adyenCur,
        paymentMethod: String(adyenItem.paymentMethod || 'credit_card'),
        externalPaymentId: adyenItem.pspReference ? String(adyenItem.pspReference) : null,
      };
    }
    if (adyenCode === 'REFUND' && adyenSuccess && adyenOrderId && adyenAmount) {
      return {
        kind: 'payment_refunded',
        paymentId: null,
        orderId: adyenOrderId,
        amount: adyenAmount,
        currency: adyenCur,
        reason: String(adyenItem.reason || 'Adyen refund'),
        externalRefundId: adyenItem.pspReference ? String(adyenItem.pspReference) : null,
      };
    }
    if (!adyenSuccess && adyenOrderId) {
      return {
        kind: 'payment_failed',
        orderId: adyenOrderId,
        amount: adyenAmount || null,
        currency: adyenCur,
        reason: String(adyenItem.reason || 'Adyen authorisation declined'),
        externalPaymentId: adyenItem.pspReference ? String(adyenItem.pspReference) : null,
      };
    }
  }

  // WeChat Pay v3: `TRANSACTION.SUCCESS` / `REFUND.SUCCESS`
  if (normalizedType === 'transaction.success') {
    const resource = payload?.resource || dataObj;
    const wxCur = String(resource?.amount?.currency || currency || 'CNY').toUpperCase();
    let wxOrderId = String(orderId || resource?.out_trade_no || '').trim();
    if (typeof resource?.attach === 'string' && resource.attach.startsWith('{')) {
      try {
        const parsedAttach = JSON.parse(resource.attach);
        if (parsedAttach?.order_id) wxOrderId = String(parsedAttach.order_id);
      } catch {
        // fallback to out_trade_no
      }
    }
    const wxAmount = minorUnitsToDecimal(
      resource?.amount?.total ?? resource?.amount?.payer_total,
      wxCur,
    );
    if (wxOrderId && wxAmount) {
      return {
        kind: 'payment_completed',
        orderId: wxOrderId,
        amount: wxAmount,
        currency: wxCur,
        paymentMethod: 'wechat_pay',
        externalPaymentId: resource?.transaction_id ? String(resource.transaction_id) : null,
      };
    }
  }

  // Alipay Global: `payment.result` / `alipay.trade.success`
  if (
    normalizedType === 'alipay.trade.success' ||
    (normalizedType === 'payment.result' &&
      String(payload?.result?.resultStatus || '').toUpperCase() === 'S')
  ) {
    const aliCur = String(payload?.paymentAmount?.currency || currency || 'CNY').toUpperCase();
    const aliOrderId = String(payload?.order?.referenceOrderId || orderId || '').trim();
    const aliAmount =
      minorUnitsToDecimal(payload?.paymentAmount?.value, aliCur) ||
      normalizePositiveDecimalString(payload?.total_amount ?? payload?.amount);
    if (aliOrderId && aliAmount) {
      return {
        kind: 'payment_completed',
        orderId: aliOrderId,
        amount: aliAmount,
        currency: aliCur,
        paymentMethod: 'alipay',
        externalPaymentId: payload?.paymentId ? String(payload.paymentId) : null,
      };
    }
  }

  // Klarna: `klarna.order.captured` / `klarna.payment.authorized`
  if (
    normalizedType === 'klarna.order.captured' ||
    normalizedType === 'klarna.payment.authorized'
  ) {
    const klCur = String(dataObj?.purchase_currency || currency || 'EUR').toUpperCase();
    const klOrderId = String(dataObj?.merchant_reference1 || orderId || '').trim();
    const klAmount = minorUnitsToDecimal(dataObj?.captured_amount ?? dataObj?.order_amount, klCur);
    if (klOrderId && klAmount) {
      return {
        kind: 'payment_completed',
        orderId: klOrderId,
        amount: klAmount,
        currency: klCur,
        paymentMethod: 'klarna',
        externalPaymentId: dataObj?.order_id ? String(dataObj.order_id) : null,
      };
    }
  }

  // Stripe payment_intent.succeeded / charge.succeeded / Paystack charge.success / Checkout.com payment_captured
  if (
    normalizedType === 'payment_intent.succeeded' ||
    normalizedType === 'charge.succeeded' ||
    normalizedType === 'charge.success' ||
    normalizedType === 'payment_captured'
  ) {
    const amountMinor = dataObj?.amount_received ?? dataObj?.amount;
    const amount =
      minorUnitsToDecimal(amountMinor, currency) ||
      normalizePositiveDecimalString(dataObj?.amount_decimal ?? payload?.amount);
    if (!orderId || !amount) return null;
    return {
      kind: 'payment_completed',
      orderId,
      amount,
      currency,
      paymentMethod: String(
        dataObj?.channel || dataObj?.payment_method_types?.[0] || 'credit_card',
      ),
      externalPaymentId: dataObj?.id ? String(dataObj.id) : null,
    };
  }

  // Razorpay India: `payment.captured` / `payment_link.paid`
  if (normalizedType === 'payment.captured' || normalizedType === 'payment_link.paid') {
    const entity = payload?.payload?.payment?.entity || dataObj;
    const rzpCur = String(entity?.currency || currency || 'INR')
      .trim()
      .toUpperCase();
    const rzpOrderId = String(
      entity?.notes?.order_id || entity?.notes?.orderId || orderId || '',
    ).trim();
    const amount = minorUnitsToDecimal(entity?.amount, rzpCur);
    if (!rzpOrderId || !amount) return null;
    return {
      kind: 'payment_completed',
      orderId: rzpOrderId,
      amount,
      currency: rzpCur,
      paymentMethod: String(entity?.method || 'upi'),
      externalPaymentId: entity?.id ? String(entity.id) : null,
    };
  }

  // Tap Payments MENA (`charge.captured` or `status: 'CAPTURED'`) / Mercado Pago (`payment.approved`)
  if (
    normalizedType === 'charge.captured' ||
    normalizedType === 'payment.approved' ||
    (String(dataObj?.status || '').toUpperCase() === 'CAPTURED' && orderId)
  ) {
    const tapOrderId = String(orderId || dataObj?.reference?.order || '').trim();
    const amount =
      normalizePositiveDecimalString(dataObj?.amount ?? payload?.amount) ||
      minorUnitsToDecimal(dataObj?.amount_minor, currency);
    if (!tapOrderId || !amount) return null;
    return {
      kind: 'payment_completed',
      orderId: tapOrderId,
      amount,
      currency,
      paymentMethod: String(
        dataObj?.source?.payment_method || dataObj?.payment_method_id || 'local_psp',
      ),
      externalPaymentId: dataObj?.id ? String(dataObj.id) : null,
    };
  }

  // Generic / StateSet payment.completed / payment.succeeded
  if (normalizedType === 'payment.completed' || normalizedType === 'payment.succeeded') {
    const amount =
      normalizePositiveDecimalString(dataObj?.amount ?? payload?.amount) ||
      minorUnitsToDecimal(dataObj?.amount_minor ?? dataObj?.amountMinor, currency);
    if (!orderId || !amount) return null;
    return {
      kind: 'payment_completed',
      orderId,
      amount,
      currency,
      paymentMethod: String(
        dataObj?.method || dataObj?.paymentMethod || payload?.method || 'credit_card',
      ),
      externalPaymentId:
        dataObj?.external_id || dataObj?.id ? String(dataObj.external_id || dataObj.id) : null,
    };
  }

  // Stripe charge.refunded / refund.created / Checkout.com payment_refunded
  if (
    normalizedType === 'charge.refunded' ||
    normalizedType === 'refund.created' ||
    normalizedType === 'refund.succeeded' ||
    normalizedType === 'payment_refunded'
  ) {
    const amountMinor = dataObj?.amount_refunded ?? dataObj?.amount;
    const amount =
      minorUnitsToDecimal(amountMinor, currency) ||
      normalizePositiveDecimalString(dataObj?.amount_decimal ?? payload?.amount);
    if ((!paymentId && !orderId) || !amount) return null;
    return {
      kind: 'payment_refunded',
      paymentId: paymentId || null,
      orderId: orderId || null,
      amount,
      currency,
      reason: String(dataObj?.reason || payload?.reason || `Webhook ${normalizedType}`),
      externalRefundId: dataObj?.id ? String(dataObj.id) : null,
    };
  }

  // Generic / StateSet payment.refunded / refund.completed
  if (normalizedType === 'payment.refunded' || normalizedType === 'refund.completed') {
    const amount =
      normalizePositiveDecimalString(dataObj?.amount ?? payload?.amount) ||
      minorUnitsToDecimal(dataObj?.amount_minor ?? dataObj?.amountMinor, currency);
    if ((!paymentId && !orderId) || !amount) return null;
    return {
      kind: 'payment_refunded',
      paymentId: paymentId || null,
      orderId: orderId || null,
      amount,
      currency,
      reason: String(dataObj?.reason || payload?.reason || `Webhook ${normalizedType}`),
      externalRefundId: dataObj?.id ? String(dataObj.id) : null,
    };
  }

  // Payment failure alerts (escalate rather than mutate)
  if (
    normalizedType === 'payment_intent.payment_failed' ||
    normalizedType === 'charge.failed' ||
    normalizedType === 'payment_declined' ||
    normalizedType === 'payment.failed'
  ) {
    const amount =
      normalizePositiveDecimalString(dataObj?.amount_decimal ?? payload?.amount) ||
      minorUnitsToDecimal(dataObj?.amount, currency);
    return {
      kind: 'payment_failed',
      orderId: orderId || null,
      amount: amount || null,
      currency,
      reason: String(
        dataObj?.last_payment_error?.message ||
          dataObj?.failure_message ||
          dataObj?.reason ||
          payload?.reason ||
          'Payment failed at provider',
      ),
      externalPaymentId: dataObj?.id ? String(dataObj.id) : null,
    };
  }

  return null;
}

/**
 * Reconcile a verified inbound webhook against the embedded commerce store,
 * honoring `--apply`, maintenance mode, and exact-decimal spend-cap guardrails.
 */
export async function reconcileInboundWebhookEvent({
  source,
  eventType,
  webhookEventId,
  payload,
  commerce,
  store,
  eventBus,
  allowApply = false,
}) {
  const parsed = parseReconcilablePaymentEvent({ eventType, payload });
  if (!parsed) {
    return { status: 'ignored', reason: 'unsupported_event' };
  }

  if (parsed.kind === 'payment_failed') {
    const esc = store.createEscalation({
      loopId: `webhook:${source}`,
      type: 'webhook_payment_failed',
      severity: 'high',
      title: `Payment failed (${source})`,
      description: `${parsed.reason}${parsed.orderId ? ` for order ${parsed.orderId}` : ''}${parsed.amount ? ` (${parsed.amount} ${parsed.currency})` : ''}`,
      suggestedActions: ['acknowledge', 'retry_customer'],
    });
    eventBus.publish('commerce.payment.failed', {
      source,
      webhook_event_id: webhookEventId,
      order_id: parsed.orderId,
      amount: parsed.amount,
      currency: parsed.currency,
      reason: parsed.reason,
      escalation_id: esc.id,
    });
    eventBus.publish('escalation.created', {
      escalation_id: esc.id,
      type: esc.type,
      severity: esc.severity,
      title: esc.title,
      description: esc.description,
    });
    return {
      status: 'escalated',
      kind: 'payment_failed',
      orderId: parsed.orderId,
      escalationId: esc.id,
    };
  }

  if (!allowApply) {
    return { status: 'skipped', kind: parsed.kind, reason: 'preview_only' };
  }
  const policy = store.getOperatorPolicy();
  if (policy.maintenanceMode) {
    return { status: 'skipped', kind: parsed.kind, reason: 'maintenance_mode' };
  }
  if (!commerce?.payments) {
    return { status: 'skipped', kind: parsed.kind, reason: 'commerce_unavailable' };
  }

  if (parsed.kind === 'payment_completed') {
    try {
      const order = commerce.orders?.get ? await commerce.orders.get(parsed.orderId) : null;
      if (!order) {
        return {
          status: 'failed',
          kind: 'payment_completed',
          reason: `Order not found: ${parsed.orderId}`,
        };
      }
      const canonicalMethod = normalizeCommercePaymentMethod(parsed.paymentMethod);
      let payment =
        typeof commerce.payments.createExact === 'function'
          ? await commerce.payments.createExact({
              orderId: parsed.orderId,
              amount: parsed.amount,
              currency: parsed.currency,
              paymentMethod: canonicalMethod,
            })
          : await commerce.payments.create({
              orderId: parsed.orderId,
              amount: Number(parsed.amount),
              currency: parsed.currency,
              method: canonicalMethod,
            });
      if (payment?.id && typeof commerce.payments.markCompleted === 'function') {
        payment = await commerce.payments.markCompleted(payment.id);
      }
      eventBus.publish('commerce.payment.recorded', {
        payment_id: payment?.id || null,
        order_id: parsed.orderId,
        amount: parsed.amount,
        currency: parsed.currency,
        webhook_event_id: webhookEventId,
        external_payment_id: parsed.externalPaymentId,
        source: `webhook:${source}`,
        actor: `webhook:${source}`,
      });
      return {
        status: 'reconciled',
        kind: 'payment_completed',
        paymentId: payment?.id || null,
        orderId: parsed.orderId,
        amount: parsed.amount,
        currency: parsed.currency,
      };
    } catch (err) {
      return {
        status: 'failed',
        kind: 'payment_completed',
        reason: err instanceof Error ? err.message : String(err),
      };
    }
  }

  if (parsed.kind === 'payment_refunded') {
    if (
      policy.maxSingleRefundAmount &&
      compareDecimalStrings(parsed.amount, policy.maxSingleRefundAmount) > 0
    ) {
      const esc = store.createEscalation({
        loopId: `webhook:${source}`,
        type: 'webhook_policy_block',
        severity: 'high',
        title: `Webhook refund blocked by spend cap (${parsed.amount})`,
        description: `Inbound ${source} refund of ${parsed.amount} ${parsed.currency} exceeded maxSingleRefundAmount (${policy.maxSingleRefundAmount}).`,
        suggestedActions: ['approve', 'deny'],
      });
      eventBus.publish('escalation.created', {
        escalation_id: esc.id,
        type: esc.type,
        severity: esc.severity,
        title: esc.title,
        description: esc.description,
        webhook_event_id: webhookEventId,
        reason: 'max_single_refund_exceeded',
        amount: parsed.amount,
        cap: policy.maxSingleRefundAmount,
      });
      return {
        status: 'policy_blocked',
        kind: 'payment_refunded',
        reason: 'max_single_refund_exceeded',
        amount: parsed.amount,
        cap: policy.maxSingleRefundAmount,
        escalationId: esc.id,
      };
    }

    try {
      let targetPaymentId = parsed.paymentId;
      if (!targetPaymentId && parsed.orderId && typeof commerce.payments.list === 'function') {
        const payments = await commerce.payments.list();
        const match = (Array.isArray(payments) ? payments : []).find(
          (p) => p?.orderId === parsed.orderId,
        );
        targetPaymentId = match?.id || null;
      }
      if (!targetPaymentId) {
        return {
          status: 'failed',
          kind: 'payment_refunded',
          reason: 'Could not resolve payment for inbound refund.',
        };
      }

      let refund =
        typeof commerce.payments.createRefundExact === 'function'
          ? await commerce.payments.createRefundExact({
              paymentId: targetPaymentId,
              amount: parsed.amount,
              reason: parsed.reason,
            })
          : await commerce.payments.createRefund({
              paymentId: targetPaymentId,
              amount: Number(parsed.amount),
              reason: parsed.reason,
            });
      if (refund?.id && typeof commerce.payments.completeRefund === 'function') {
        refund = await commerce.payments.completeRefund(refund.id).catch(() => refund);
      }

      eventBus.publish('commerce.payment.refunded', {
        payment_id: targetPaymentId,
        refund_id: refund?.id || null,
        amount: parsed.amount,
        reason: parsed.reason,
        webhook_event_id: webhookEventId,
        external_refund_id: parsed.externalRefundId,
        source: `webhook:${source}`,
        actor: `webhook:${source}`,
      });
      return {
        status: 'reconciled',
        kind: 'payment_refunded',
        paymentId: targetPaymentId,
        refundId: refund?.id || null,
        amount: parsed.amount,
      };
    } catch (err) {
      return {
        status: 'failed',
        kind: 'payment_refunded',
        reason: err instanceof Error ? err.message : String(err),
      };
    }
  }

  return { status: 'ignored', reason: 'unsupported_event' };
}
