/**
 * Zero-Dependency Transactional Email Engine & Abandoned Cart Recovery Executor
 * for StateSet iCommerce Server.
 *
 * Supports:
 * - `disabled` : email delivery off (default until configured)
 * - `capture`  : renders and persists emails in SQLite without external network calls
 * - `resend`   : Resend REST API (`POST /emails`)
 * - `postmark` : Postmark REST API (`POST /email`)
 * - `webhook`  : SSRF-checked custom HTTPS/loopback HTTP JSON relay with optional HMAC-SHA256
 */

import crypto from 'node:crypto';
import {
  assertOutboundUrlSafeAtDispatch,
  validateOutboundWebhookUrl,
} from './outbound-webhooks.js';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';

export const EMAIL_PROVIDERS = Object.freeze([
  'disabled',
  'capture',
  'resend',
  'postmark',
  'webhook',
]);

export const DEFAULT_EMAIL_CONFIG = Object.freeze({
  provider: 'disabled',
  fromEmail: 'orders@store.local',
  fromName: 'StateSet Store',
  replyTo: null,
  webhookUrl: null,
  apiBaseUrl: null,
  apiKey: null,
  autoOrderConfirm: true,
  autoShippingNotice: true,
  autoReturnNotice: true,
  autoCartRecovery: true,
  updatedAt: null,
  updatedBy: null,
});

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export function escapeEmailHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function normalizeEmailAddress(raw, fieldName = 'email', { allowNull = false } = {}) {
  if (raw === null || raw === undefined || String(raw).trim() === '') {
    if (allowNull) return null;
    throw new Error(`${fieldName} is required.`);
  }
  const clean = String(raw).trim().slice(0, 200);
  if (!EMAIL_RE.test(clean)) {
    throw new Error(`${fieldName} must be a valid email address.`);
  }
  return clean;
}

export function normalizeEmailConfigPatch(patch = {}) {
  const out = {};
  if (patch.provider !== undefined) {
    const p = String(patch.provider || '')
      .trim()
      .toLowerCase();
    if (!EMAIL_PROVIDERS.includes(p)) {
      throw new Error(`provider must be one of: ${EMAIL_PROVIDERS.join(', ')}.`);
    }
    out.provider = p;
  }
  if (patch.fromEmail !== undefined) {
    out.fromEmail = normalizeEmailAddress(patch.fromEmail, 'fromEmail');
  }
  if (patch.fromName !== undefined) {
    const clean = String(patch.fromName || '')
      .trim()
      .slice(0, 120);
    if (!clean) throw new Error('fromName cannot be empty.');
    out.fromName = clean;
  }
  if (patch.replyTo !== undefined) {
    const raw = String(patch.replyTo ?? '').trim();
    out.replyTo =
      !raw || raw.toLowerCase() === 'none'
        ? null
        : normalizeEmailAddress(raw, 'replyTo', { allowNull: true });
  }
  if (patch.webhookUrl !== undefined) {
    const raw = String(patch.webhookUrl ?? '').trim();
    if (!raw || raw.toLowerCase() === 'none') {
      out.webhookUrl = null;
    } else {
      const check = validateOutboundWebhookUrl(raw, { allowHttpLoopback: true });
      if (!check.ok) throw new Error(check.error);
      out.webhookUrl = check.url;
    }
  }
  if (patch.apiBaseUrl !== undefined) {
    const raw = String(patch.apiBaseUrl ?? '').trim();
    if (!raw || raw.toLowerCase() === 'none') {
      out.apiBaseUrl = null;
    } else {
      const check = validateOutboundWebhookUrl(raw, { allowHttpLoopback: true });
      if (!check.ok) throw new Error(check.error);
      out.apiBaseUrl = check.url.replace(/\/$/, '');
    }
  }
  if (patch.apiKey !== undefined) {
    const raw = String(patch.apiKey ?? '').trim();
    out.apiKey = !raw || raw.toLowerCase() === 'none' ? null : raw.slice(0, 512);
  }
  for (const boolKey of [
    'autoOrderConfirm',
    'autoShippingNotice',
    'autoReturnNotice',
    'autoCartRecovery',
  ]) {
    if (patch[boolKey] !== undefined) {
      out[boolKey] = Boolean(patch[boolKey]);
    }
  }
  return out;
}

export function sanitizeEmailConfigForApi(config) {
  const key = config?.apiKey ? String(config.apiKey) : null;
  const masked = key ? (key.length <= 8 ? '****' : `${key.slice(0, 4)}…${key.slice(-4)}`) : null;
  const provider = config?.provider || 'disabled';
  const configured =
    provider === 'capture' ||
    (provider === 'webhook' && Boolean(config?.webhookUrl)) ||
    ((provider === 'resend' || provider === 'postmark') && Boolean(key));
  return {
    provider,
    configured,
    fromEmail: config?.fromEmail || DEFAULT_EMAIL_CONFIG.fromEmail,
    fromName: config?.fromName || DEFAULT_EMAIL_CONFIG.fromName,
    replyTo: config?.replyTo || null,
    webhookUrl: config?.webhookUrl || null,
    apiBaseUrl: config?.apiBaseUrl || null,
    hasApiKey: Boolean(key),
    apiKeyMasked: masked,
    autoOrderConfirm: config?.autoOrderConfirm !== false,
    autoShippingNotice: config?.autoShippingNotice !== false,
    autoReturnNotice: config?.autoReturnNotice !== false,
    autoCartRecovery: config?.autoCartRecovery !== false,
    updatedAt: config?.updatedAt || null,
    updatedBy: config?.updatedBy || null,
  };
}

function wrapEmailLayout({ storeName, accentColor = '#0f766e', title, bodyHtml, footerNote = '' }) {
  const safeStore = escapeEmailHtml(storeName || 'StateSet Store');
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || '')) ? accentColor : '#0f766e';
  const safeTitle = escapeEmailHtml(title);
  const safeFooter = footerNote
    ? `<p style="margin:8px 0 0;color:#64748b;font-size:12px;">${escapeEmailHtml(footerNote)}</p>`
    : '';
  return `<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${safeTitle}</title></head>
<body style="margin:0;padding:24px;background:#f8fafc;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;color:#0f172a;">
  <div style="max-width:600px;margin:0 auto;background:#ffffff;border:1px solid #e2e8f0;border-radius:12px;overflow:hidden;">
    <div style="background:${safeAccent};color:#ffffff;padding:20px 24px;">
      <div style="font-size:18px;font-weight:700;letter-spacing:-0.01em;">${safeStore}</div>
    </div>
    <div style="padding:24px;">
      <h1 style="margin:0 0 12px;font-size:20px;line-height:1.3;">${safeTitle}</h1>
      ${bodyHtml}
    </div>
    <div style="padding:16px 24px;background:#f8fafc;border-top:1px solid #e2e8f0;font-size:12px;color:#64748b;">
      Sent by ${safeStore} · Powered by StateSet iCommerce${safeFooter}
    </div>
  </div>
</body>
</html>`;
}

export function renderOrderConfirmationEmail({
  storeName,
  accentColor,
  orderNumber,
  customerName,
  currency = 'USD',
  items = [],
  subtotal = '0.00',
  discountAmount = '0.00',
  shippingAmount = '0.00',
  taxAmount = '0.00',
  total = '0.00',
  receiptUrl = null,
  receiptDigest = null,
}) {
  const safeOrder = escapeEmailHtml(orderNumber);
  const safeCustomer = escapeEmailHtml(customerName || 'Valued Customer');
  const safeCur = escapeEmailHtml(currency);
  const rowsHtml = (Array.isArray(items) ? items : [])
    .map(
      (it) =>
        `<tr><td style="padding:8px 0;border-bottom:1px solid #f1f5f9;">${escapeEmailHtml(it.name || it.sku)} × ${Number(it.quantity || 1)}</td><td style="padding:8px 0;border-bottom:1px solid #f1f5f9;text-align:right;font-variant-numeric:tabular-nums;">${escapeEmailHtml(it.lineTotal || it.unitPrice || '0.00')} ${safeCur}</td></tr>`,
    )
    .join('');

  const ctaHtml = receiptUrl
    ? `<p style="margin:20px 0;"><a href="${escapeEmailHtml(receiptUrl)}" style="display:inline-block;background:${/^#[0-9a-fA-F]{6}$/.test(String(accentColor || '')) ? accentColor : '#0f766e'};color:#ffffff;text-decoration:none;padding:10px 18px;border-radius:8px;font-weight:600;">View Verifiable Receipt</a></p>`
    : '';
  const digestHtml = receiptDigest
    ? `<p style="margin:12px 0 0;font-size:11px;color:#64748b;font-family:monospace;word-break:break-all;">SHA-256 Receipt Digest: ${escapeEmailHtml(receiptDigest)}</p>`
    : '';

  const bodyHtml = `
    <p style="margin:0 0 16px;color:#334155;">Hi ${safeCustomer}, thank you for your order <strong>#${safeOrder}</strong>.</p>
    <table style="width:100%;border-collapse:collapse;font-size:14px;">${rowsHtml}</table>
    <div style="margin-top:16px;font-size:14px;line-height:1.7;">
      <div>Subtotal: <strong>${escapeEmailHtml(subtotal)} ${safeCur}</strong></div>
      ${discountAmount && discountAmount !== '0.00' && discountAmount !== '0' ? `<div>Discount: <strong>-${escapeEmailHtml(discountAmount)} ${safeCur}</strong></div>` : ''}
      <div>Shipping: <strong>${escapeEmailHtml(shippingAmount)} ${safeCur}</strong></div>
      <div>Tax: <strong>${escapeEmailHtml(taxAmount)} ${safeCur}</strong></div>
      <div style="margin-top:6px;font-size:16px;">Total: <strong>${escapeEmailHtml(total)} ${safeCur}</strong></div>
    </div>
    ${ctaHtml}
    ${digestHtml}
  `;

  const textLines = [
    `Order Confirmed — #${orderNumber}`,
    `Hi ${customerName || 'Valued Customer'}, thank you for shopping with ${storeName || 'StateSet Store'}.`,
    '',
    ...(Array.isArray(items) ? items : []).map(
      (it) =>
        `- ${it.name || it.sku} x${it.quantity || 1}: ${it.lineTotal || it.unitPrice || '0.00'} ${currency}`,
    ),
    '',
    `Subtotal: ${subtotal} ${currency}`,
    `Shipping: ${shippingAmount} ${currency}`,
    `Tax: ${taxAmount} ${currency}`,
    `Total: ${total} ${currency}`,
    ...(receiptUrl ? ['', `Receipt: ${receiptUrl}`] : []),
    ...(receiptDigest ? [`SHA-256 Digest: ${receiptDigest}`] : []),
  ];

  return {
    subject: `Order #${orderNumber} confirmed — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: `Order #${orderNumber} Confirmed`,
      bodyHtml,
    }),
    text: textLines.join('\n'),
  };
}

export function renderShipmentDispatchedEmail({
  storeName,
  accentColor,
  orderNumber,
  customerName,
  carrier = 'Carrier',
  trackingNumber = '',
  trackUrl = null,
}) {
  const bodyHtml = `
    <p style="margin:0 0 14px;color:#334155;">Hi ${escapeEmailHtml(customerName || 'Valued Customer')}, your order <strong>#${escapeEmailHtml(orderNumber)}</strong> is on its way!</p>
    <div style="background:#f8fafc;border:1px solid #e2e8f0;border-radius:8px;padding:14px;font-size:14px;">
      <div><strong>Carrier:</strong> ${escapeEmailHtml(carrier)}</div>
      <div><strong>Tracking Number:</strong> <code>${escapeEmailHtml(trackingNumber || 'Assigned at pickup')}</code></div>
    </div>
    ${trackUrl ? `<p style="margin:18px 0 0;"><a href="${escapeEmailHtml(trackUrl)}" style="display:inline-block;background:${/^#[0-9a-fA-F]{6}$/.test(String(accentColor || '')) ? accentColor : '#0f766e'};color:#ffffff;text-decoration:none;padding:10px 18px;border-radius:8px;font-weight:600;">Track Your Order</a></p>` : ''}
  `;
  return {
    subject: `Your order #${orderNumber} has shipped — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: `Order #${orderNumber} Shipped`,
      bodyHtml,
    }),
    text: [
      `Order #${orderNumber} has shipped!`,
      `Carrier: ${carrier}`,
      `Tracking Number: ${trackingNumber || 'Pending'}`,
      ...(trackUrl ? [`Track Order: ${trackUrl}`] : []),
    ].join('\n'),
  };
}

export function renderReturnUpdateEmail({
  storeName,
  accentColor,
  orderNumber,
  customerName,
  returnId,
  status,
  reason = null,
}) {
  const safeStatus = String(status || 'requested').toUpperCase();
  const bodyHtml = `
    <p style="margin:0 0 14px;color:#334155;">Hi ${escapeEmailHtml(customerName || 'Valued Customer')}, we have an update on your return request for order <strong>#${escapeEmailHtml(orderNumber)}</strong>.</p>
    <div style="background:#f8fafc;border:1px solid #e2e8f0;border-radius:8px;padding:14px;font-size:14px;">
      <div><strong>Return ID:</strong> <code>${escapeEmailHtml(returnId)}</code></div>
      <div><strong>Status:</strong> ${escapeEmailHtml(safeStatus)}</div>
      ${reason ? `<div><strong>Note:</strong> ${escapeEmailHtml(reason)}</div>` : ''}
    </div>
  `;
  return {
    subject: `Return update (${safeStatus}) for order #${orderNumber} — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: `Return Request ${safeStatus}`,
      bodyHtml,
    }),
    text: [
      `Return update for order #${orderNumber}`,
      `Return ID: ${returnId}`,
      `Status: ${safeStatus}`,
      ...(reason ? [`Note: ${reason}`] : []),
    ].join('\n'),
  };
}

export function renderAbandonedCartEmail({
  storeName,
  accentColor,
  customerName,
  currency = 'USD',
  items = [],
  subtotal = '0.00',
  recoveryUrl,
}) {
  const safeCur = escapeEmailHtml(currency);
  const rowsHtml = (Array.isArray(items) ? items : [])
    .map(
      (it) =>
        `<tr><td style="padding:8px 0;border-bottom:1px solid #f1f5f9;">${escapeEmailHtml(it.name || it.sku)} × ${Number(it.quantity || 1)}</td><td style="padding:8px 0;border-bottom:1px solid #f1f5f9;text-align:right;">${escapeEmailHtml(it.unitPrice || it.price || '0.00')} ${safeCur}</td></tr>`,
    )
    .join('');

  const bodyHtml = `
    <p style="margin:0 0 14px;color:#334155;">Hi ${escapeEmailHtml(customerName || 'there')}, you left items waiting in your bag at <strong>${escapeEmailHtml(storeName || 'StateSet Store')}</strong>.</p>
    <table style="width:100%;border-collapse:collapse;font-size:14px;">${rowsHtml}</table>
    <p style="margin:14px 0 18px;font-size:15px;">Bag subtotal: <strong>${escapeEmailHtml(subtotal)} ${safeCur}</strong></p>
    <p style="margin:0;"><a href="${escapeEmailHtml(recoveryUrl)}" style="display:inline-block;background:${/^#[0-9a-fA-F]{6}$/.test(String(accentColor || '')) ? accentColor : '#0f766e'};color:#ffffff;text-decoration:none;padding:12px 20px;border-radius:8px;font-weight:600;">Resume Your Checkout</a></p>
  `;

  return {
    subject: `You left something in your bag — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: 'Your items are still waiting',
      bodyHtml,
    }),
    text: [
      `Hi ${customerName || 'there'},`,
      `You left items in your bag at ${storeName || 'StateSet Store'}:`,
      ...(Array.isArray(items) ? items : []).map(
        (it) =>
          `- ${it.name || it.sku} x${it.quantity || 1} (${it.unitPrice || it.price || '0.00'} ${currency})`,
      ),
      `Subtotal: ${subtotal} ${currency}`,
      `Resume checkout: ${recoveryUrl}`,
    ].join('\n'),
  };
}

export function renderTestEmail({ storeName, accentColor, recipientEmail }) {
  const bodyHtml = `
    <p style="margin:0 0 12px;color:#334155;">Transactional email delivery is active for <strong>${escapeEmailHtml(storeName || 'StateSet Store')}</strong>.</p>
    <p style="margin:0;color:#64748b;font-size:13px;">Recipient verified: ${escapeEmailHtml(recipientEmail)}</p>
  `;
  return {
    subject: `Test email from ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: 'Transactional Email Verified',
      bodyHtml,
    }),
    text: `Transactional email delivery is active for ${storeName || 'StateSet Store'} (sent to ${recipientEmail}).`,
  };
}

export function renderCustomerOtpEmail({ storeName, accentColor, code, expiresMinutes = 10 }) {
  const safeCode = escapeEmailHtml(code);
  const bodyHtml = `
    <p style="margin:0 0 14px;color:#334155;">Use this one-time verification code to sign in to your <strong>${escapeEmailHtml(storeName || 'StateSet Store')}</strong> account:</p>
    <div style="margin:18px 0;padding:16px 20px;background:#f8fafc;border:1px solid #e2e8f0;border-radius:10px;text-align:center;font-size:30px;font-weight:800;letter-spacing:0.25em;font-family:monospace;">${safeCode}</div>
    <p style="margin:0;color:#64748b;font-size:13px;">This code expires in ${Number(expiresMinutes) || 10} minutes. If you did not request it, you can safely ignore this email.</p>
  `;
  return {
    subject: `${code} is your ${storeName || 'StateSet Store'} sign-in code`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: 'Your Sign-In Code',
      bodyHtml,
    }),
    text: `Your ${storeName || 'StateSet Store'} sign-in code is: ${code}\nIt expires in ${Number(expiresMinutes) || 10} minutes.`,
  };
}

export function renderSubscriptionWelcomeEmail({
  storeName,
  accentColor,
  customerName,
  planName,
  price,
  currency = 'USD',
  billingInterval = 'monthly',
  subscriptionId,
  accountUrl,
}) {
  const safePlan = escapeEmailHtml(planName || 'Membership');
  const safeCurrency = escapeEmailHtml(String(currency || 'USD').toUpperCase());
  const safePrice = escapeEmailHtml(String(price || '0.00'));
  const safeInterval = escapeEmailHtml(String(billingInterval || 'monthly'));
  const safeSubId = escapeEmailHtml(subscriptionId || '');
  const ctaHtml = accountUrl
    ? `<p style="margin:20px 0 0;"><a href="${escapeEmailHtml(accountUrl)}" style="display:inline-block;padding:11px 18px;border-radius:8px;background:${escapeEmailHtml(accentColor || '#10b981')};color:#ffffff;text-decoration:none;font-weight:700;">Manage Subscription</a></p>`
    : '';
  const bodyHtml = `
    <p style="margin:0 0 12px;">Hi ${escapeEmailHtml(customerName || 'there')},</p>
    <p style="margin:0 0 16px;color:#334155;">Welcome to <strong>${safePlan}</strong> at <strong>${escapeEmailHtml(storeName || 'StateSet Store')}</strong>! Your recurring subscription is now active.</p>
    <div style="padding:14px 16px;border-radius:10px;background:#f8fafc;border:1px solid #e2e8f0;">
      <div><strong>Plan:</strong> ${safePlan}</div>
      <div><strong>Rate:</strong> ${safeCurrency} ${safePrice} / ${safeInterval}</div>
      ${safeSubId ? `<div style="margin-top:4px;font-size:12px;color:#64748b;">Subscription ID: ${safeSubId}</div>` : ''}
    </div>
    ${ctaHtml}
  `;
  return {
    subject: `Welcome to ${planName || 'your subscription'} — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: 'Subscription Active',
      bodyHtml,
    }),
    text: `Welcome to ${planName || 'your subscription'} (${String(currency || 'USD').toUpperCase()} ${price || '0.00'} / ${billingInterval || 'monthly'}) at ${storeName || 'StateSet Store'}.${accountUrl ? `\nManage anytime: ${accountUrl}` : ''}`,
  };
}

export function renderBackInStockEmail({
  storeName,
  accentColor,
  productName,
  sku,
  price = null,
  currency = 'USD',
  productUrl,
}) {
  const safeProd = escapeEmailHtml(productName || sku || 'Your item');
  const safeSku = escapeEmailHtml(sku || '');
  const priceLine = price
    ? `<div style="margin-top:6px;font-size:18px;font-weight:700;">${escapeEmailHtml(String(currency || 'USD').toUpperCase())} ${escapeEmailHtml(price)}</div>`
    : '';
  const ctaHtml = productUrl
    ? `<p style="margin:20px 0 0;"><a href="${escapeEmailHtml(productUrl)}" style="display:inline-block;padding:12px 20px;border-radius:8px;background:${escapeEmailHtml(accentColor || '#10b981')};color:#ffffff;text-decoration:none;font-weight:700;">Shop Now</a></p>`
    : '';
  const bodyHtml = `
    <p style="margin:0 0 12px;color:#334155;">Good news — an item you asked to be notified about at <strong>${escapeEmailHtml(storeName || 'StateSet Store')}</strong> is back in stock!</p>
    <div style="padding:14px 16px;border-radius:10px;background:#f8fafc;border:1px solid #e2e8f0;">
      <div style="font-size:16px;font-weight:700;">${safeProd}</div>
      <div style="font-size:12px;color:#64748b;margin-top:2px;">SKU: ${safeSku}</div>
      ${priceLine}
    </div>
    ${ctaHtml}
  `;
  return {
    subject: `Back in stock: ${productName || sku || 'Item available'} — ${storeName || 'StateSet Store'}`,
    html: wrapEmailLayout({
      storeName,
      accentColor,
      title: 'Back in Stock',
      bodyHtml,
    }),
    text: `${productName || sku || 'Your item'} (SKU ${sku || ''}) is back in stock at ${storeName || 'StateSet Store'}!${productUrl ? `\nShop now: ${productUrl}` : ''}`,
  };
}

/**
 * Atomically claim and email all waiting Back-in-Stock subscribers for a restocked SKU.
 */
export async function dispatchBackInStockAlertsForSku({
  store,
  commerce,
  emailService,
  eventBus = null,
  meta = {},
  sku,
  origin = '',
}) {
  const cleanSku = String(sku || '').trim();
  if (!store || !cleanSku) return { sku: cleanSku, notifiedCount: 0, claimedCount: 0 };

  let available = 1;
  if (typeof commerce?.inventory?.getStock === 'function') {
    const stock = await commerce.inventory.getStock(cleanSku).catch(() => null);
    if (stock && stock.totalAvailable !== undefined && stock.totalAvailable !== null) {
      available = Number.parseInt(String(stock.totalAvailable), 10);
    }
  }
  if (!Number.isFinite(available) || available <= 0) {
    return { sku: cleanSku, notifiedCount: 0, claimedCount: 0 };
  }

  const claimed = store.claimWaitingStockAlertsForSku(cleanSku);
  if (claimed.length === 0) {
    return { sku: cleanSku, notifiedCount: 0, claimedCount: 0 };
  }

  const sf = store.getStorefrontConfig();
  const storeName = sf.storeName || meta.serverName || 'StateSet Store';
  const cleanOrigin = String(origin || '').replace(/\/+$/, '');
  const productUrl = cleanOrigin ? `${cleanOrigin}/shop/p/${encodeURIComponent(cleanSku)}` : null;

  let productName = claimed[0]?.productName || cleanSku;
  let price = null;
  if (typeof commerce?.products?.getVariantBySku === 'function') {
    const variant = await commerce.products.getVariantBySku(cleanSku).catch(() => null);
    if (variant) {
      if (variant.name) productName = String(variant.name);
      if (variant.priceExact !== undefined || variant.price !== undefined) {
        price = String(variant.priceExact ?? variant.price);
      }
    }
  }

  let notifiedCount = 0;
  for (const alert of claimed) {
    if (emailService) {
      const rendered = renderBackInStockEmail({
        storeName,
        accentColor: sf.accentColor,
        productName: alert.productName || productName,
        sku: cleanSku,
        price,
        currency: sf.currency,
        productUrl,
      });
      const res = await emailService
        .send({
          to: alert.email,
          subject: rendered.subject,
          html: rendered.html,
          text: rendered.text,
          template: 'back_in_stock',
          metadata: { alertId: alert.id, sku: cleanSku },
        })
        .catch(() => ({ sent: false }));
      if (res?.sent) notifiedCount += 1;
    }
  }

  if (eventBus) {
    eventBus.publish('storefront.stock_alert.notified', {
      sku: cleanSku,
      claimed_count: claimed.length,
      notified_count: notifiedCount,
    });
  }

  return { sku: cleanSku, claimedCount: claimed.length, notifiedCount };
}

export class TransactionalEmailService {
  /**
   * @param {{ store: any, eventBus?: any, envDefaults?: Record<string, any>, fetchImpl?: typeof fetch, timeoutMs?: number }} options
   */
  constructor({ store, eventBus = null, envDefaults = {}, fetchImpl = fetch, timeoutMs = 8000 }) {
    this.store = store;
    this.eventBus = eventBus;
    this.envDefaults = envDefaults || {};
    this.fetchImpl = fetchImpl;
    this.timeoutMs = timeoutMs;
  }

  getResolvedConfig() {
    const stored = this.store.getEmailConfig();
    const envProvider = String(
      this.envDefaults.provider || process.env.STATESET_EMAIL_PROVIDER || '',
    )
      .trim()
      .toLowerCase();
    const provider =
      stored.provider && stored.provider !== 'disabled'
        ? stored.provider
        : EMAIL_PROVIDERS.includes(envProvider)
          ? envProvider
          : 'disabled';
    return {
      ...DEFAULT_EMAIL_CONFIG,
      ...stored,
      provider,
      fromEmail: stored.updatedAt
        ? stored.fromEmail
        : this.envDefaults.fromEmail ||
          process.env.STATESET_EMAIL_FROM ||
          stored.fromEmail ||
          DEFAULT_EMAIL_CONFIG.fromEmail,
      fromName: stored.updatedAt
        ? stored.fromName
        : this.envDefaults.fromName ||
          process.env.STATESET_EMAIL_FROM_NAME ||
          stored.fromName ||
          DEFAULT_EMAIL_CONFIG.fromName,
      replyTo:
        stored.replyTo || this.envDefaults.replyTo || process.env.STATESET_EMAIL_REPLY_TO || null,
      webhookUrl:
        stored.webhookUrl ||
        this.envDefaults.webhookUrl ||
        process.env.STATESET_EMAIL_WEBHOOK_URL ||
        null,
      apiBaseUrl:
        stored.apiBaseUrl ||
        this.envDefaults.apiBaseUrl ||
        process.env.STATESET_EMAIL_API_BASE_URL ||
        null,
      apiKey:
        stored.apiKey ||
        this.envDefaults.apiKey ||
        process.env.STATESET_EMAIL_API_KEY ||
        process.env.RESEND_API_KEY ||
        process.env.POSTMARK_SERVER_TOKEN ||
        null,
    };
  }

  getPublicConfig() {
    return sanitizeEmailConfigForApi(this.getResolvedConfig());
  }

  /**
   * Deliver a rendered email through the active provider and persist an audit record in SQLite.
   */
  async send({ to, subject, html, text, template = 'custom', metadata = {} }) {
    const cleanTo = normalizeEmailAddress(to, 'to');
    const cfg = this.getResolvedConfig();
    const started = Date.now();
    const fromHeader = `${cfg.fromName} <${cfg.fromEmail}>`;

    if (cfg.provider === 'disabled') {
      return {
        sent: false,
        skipped: true,
        reason: 'email_provider_disabled',
        provider: 'disabled',
        to: cleanTo,
        template,
      };
    }

    if (cfg.provider === 'capture') {
      const record = this.store.recordEmailDelivery({
        provider: 'capture',
        template,
        toEmail: cleanTo,
        subject,
        status: 'captured',
        providerMessageId: `cap_${crypto.randomBytes(6).toString('hex')}`,
        durationMs: Date.now() - started,
        textPreview: String(text || '').slice(0, 800),
        htmlBody: String(html || '').slice(0, 16000),
        metadata,
      });
      this.eventBus?.publish('server.email.sent', {
        delivery_id: record.id,
        provider: 'capture',
        template,
        to: cleanTo,
        subject,
      });
      return { sent: true, delivery: record };
    }

    let ok = false;
    let statusCode = null;
    let providerMessageId = null;
    let errorMsg = null;

    try {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), this.timeoutMs);
      try {
        if (cfg.provider === 'resend') {
          if (!cfg.apiKey) throw new Error('Resend API key is not configured.');
          const base = (cfg.apiBaseUrl || 'https://api.resend.com').replace(/\/$/, '');
          const res = await this.fetchImpl(`${base}/emails`, {
            method: 'POST',
            signal: controller.signal,
            headers: {
              Authorization: `Bearer ${cfg.apiKey}`,
              'Content-Type': 'application/json',
            },
            body: JSON.stringify({
              from: fromHeader,
              to: [cleanTo],
              ...(cfg.replyTo ? { reply_to: cfg.replyTo } : {}),
              subject,
              html,
              text,
            }),
          });
          statusCode = res.status;
          const payload = await res.json().catch(() => ({}));
          if (!res.ok) {
            throw new Error(payload?.message || `Resend returned HTTP ${res.status}`);
          }
          ok = true;
          providerMessageId = payload?.id || null;
        } else if (cfg.provider === 'postmark') {
          if (!cfg.apiKey) throw new Error('Postmark server token is not configured.');
          const base = (cfg.apiBaseUrl || 'https://api.postmarkapp.com').replace(/\/$/, '');
          const res = await this.fetchImpl(`${base}/email`, {
            method: 'POST',
            signal: controller.signal,
            headers: {
              'X-Postmark-Server-Token': cfg.apiKey,
              Accept: 'application/json',
              'Content-Type': 'application/json',
            },
            body: JSON.stringify({
              From: fromHeader,
              To: cleanTo,
              ...(cfg.replyTo ? { ReplyTo: cfg.replyTo } : {}),
              Subject: subject,
              HtmlBody: html,
              TextBody: text,
              MessageStream: 'outbound',
            }),
          });
          statusCode = res.status;
          const payload = await res.json().catch(() => ({}));
          if (!res.ok) {
            throw new Error(payload?.Message || `Postmark returned HTTP ${res.status}`);
          }
          ok = true;
          providerMessageId = payload?.MessageID || null;
        } else if (cfg.provider === 'webhook') {
          if (!cfg.webhookUrl) throw new Error('Email webhookUrl is not configured.');
          const urlCheck = validateOutboundWebhookUrl(cfg.webhookUrl, { allowHttpLoopback: true });
          if (!urlCheck.ok) throw new Error(urlCheck.error);
          const bodyStr = JSON.stringify({
            from: fromHeader,
            fromEmail: cfg.fromEmail,
            fromName: cfg.fromName,
            replyTo: cfg.replyTo,
            to: cleanTo,
            subject,
            html,
            text,
            template,
            metadata,
          });
          const headers = { 'Content-Type': 'application/json' };
          if (cfg.apiKey) {
            const sig = crypto.createHmac('sha256', cfg.apiKey).update(bodyStr).digest('hex');
            headers['X-StateSet-Email-Signature'] = `sha256=${sig}`;
          }
          const safeUrl = await assertOutboundUrlSafeAtDispatch(urlCheck.url, {
            allowHttpLoopback: true,
            skipDns: this.fetchImpl !== fetch,
          });
          const res = await this.fetchImpl(safeUrl, {
            method: 'POST',
            redirect: 'error',
            signal: controller.signal,
            headers,
            body: bodyStr,
          });
          statusCode = res.status;
          const payload = await res.json().catch(() => ({}));
          if (!res.ok) {
            throw new Error(payload?.error || `Email webhook returned HTTP ${res.status}`);
          }
          ok = true;
          providerMessageId = payload?.id || payload?.messageId || null;
        }
      } finally {
        clearTimeout(timer);
      }
    } catch (err) {
      ok = false;
      errorMsg = err instanceof Error ? err.message : String(err);
    }

    const record = this.store.recordEmailDelivery({
      provider: cfg.provider,
      template,
      toEmail: cleanTo,
      subject,
      status: ok ? 'sent' : 'failed',
      statusCode,
      providerMessageId,
      error: errorMsg,
      durationMs: Date.now() - started,
      textPreview: String(text || '').slice(0, 800),
      htmlBody: String(html || '').slice(0, 16000),
      metadata,
    });

    this.eventBus?.publish(ok ? 'server.email.sent' : 'server.email.failed', {
      delivery_id: record.id,
      provider: cfg.provider,
      template,
      to: cleanTo,
      subject,
      ...(errorMsg ? { error: errorMsg } : {}),
    });

    return { sent: ok, delivery: record, ...(errorMsg ? { error: errorMsg } : {}) };
  }
}

/**
 * Compute exact decimal subtotal for cart items using BigInt minor-unit scaling.
 */
function computeCartSubtotal(items, currency) {
  const decimals = currencyMinorDecimals(currency);
  let totalScaled = 0n;
  for (const item of items) {
    const qty = Math.max(1, Number.parseInt(String(item.quantity || 1), 10) || 1);
    const rawPrice = item.unitPrice ?? item.price ?? '0';
    let scaled = 0n;
    try {
      scaled = parseDecimalToScaled(String(rawPrice), 'unitPrice');
    } catch {
      scaled = 0n;
    }
    totalScaled += scaled * BigInt(qty);
  }
  return formatScaledDecimal(totalScaled, decimals);
}

/**
 * Preview or execute automated abandoned cart recovery emails.
 *
 * Preview-first by default (`apply: false`). Tracks sent recoveries in SQLite
 * (`storefront_cart_recovery_log`) so shoppers are never double-emailed within `cooldownHours`.
 */
export async function recoverAbandonedCarts({
  commerce,
  store,
  mailer,
  storefrontConfig,
  baseUrl,
  minAgeMinutes = 30,
  cooldownHours = 24,
  apply = false,
  eventBus = null,
}) {
  const allCarts =
    typeof commerce.carts?.list === 'function' ? await commerce.carts.list().catch(() => []) : [];
  const nowMs = Date.now();
  const minAgeMs = Math.max(0, Number(minAgeMinutes) || 0) * 60_000;
  const cleanBase = String(baseUrl || '').replace(/\/$/, '');
  const currency = storefrontConfig?.currency || 'USD';

  const eligible = [];
  for (const cart of Array.isArray(allCarts) ? allCarts : []) {
    const status = String(cart?.status || 'active').toLowerCase();
    if (status === 'completed' || status === 'converted' || status === 'cancelled') continue;
    const email = String(cart?.customerEmail || '')
      .trim()
      .toLowerCase();
    if (!email || !EMAIL_RE.test(email)) continue;

    let items = Array.isArray(cart.items) ? cart.items : [];
    if (items.length === 0 && typeof commerce.carts?.getItems === 'function') {
      const fetchedItems = await commerce.carts.getItems(cart.id).catch(() => []);
      if (Array.isArray(fetchedItems)) items = fetchedItems;
    }
    const itemCount =
      items.length > 0
        ? items.reduce((sum, it) => sum + (Number(it.quantity) || 1), 0)
        : Number(cart.itemCount || 0);
    if (itemCount <= 0) continue;

    const updatedMs = Date.parse(cart.updatedAt || cart.createdAt || '') || 0;
    const ageMs = updatedMs > 0 ? Math.max(0, nowMs - updatedMs) : minAgeMs;
    if (ageMs < minAgeMs) continue;

    if (store.hasRecentCartRecovery(cart.id, cooldownHours)) continue;

    const cartCurrency = cart.currency || currency;
    const subtotal =
      items.length > 0
        ? computeCartSubtotal(
            items.map((it) => ({
              ...it,
              unitPrice: it.unitPriceExact ?? it.unitPrice ?? it.price ?? '0.00',
            })),
            cartCurrency,
          )
        : String(cart.subtotalExact ?? cart.subtotal ?? '0.00');
    eligible.push({
      cartId: cart.id,
      email,
      currency: cartCurrency,
      itemCount,
      subtotal,
      ageMinutes: Math.floor(ageMs / 60_000),
      items: items.map((it) => ({
        sku: it.sku,
        name: it.name || it.sku,
        quantity: Number(it.quantity) || 1,
        unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? it.price ?? '0.00'),
      })),
    });
  }

  if (!apply) {
    return {
      dryRun: true,
      applied: false,
      minAgeMinutes,
      cooldownHours,
      eligibleCount: eligible.length,
      eligibleCarts: eligible,
    };
  }

  let sentCount = 0;
  let failedCount = 0;
  let skippedCount = 0;
  const results = [];

  for (const entry of eligible) {
    const recoveryUrl = `${cleanBase}/shop?recoverCart=${encodeURIComponent(entry.cartId)}`;
    const rendered = renderAbandonedCartEmail({
      storeName: storefrontConfig?.storeName || 'StateSet Store',
      accentColor: storefrontConfig?.accentColor,
      customerName: entry.email.split('@')[0],
      currency: entry.currency,
      items: entry.items,
      subtotal: entry.subtotal,
      recoveryUrl,
    });
    const res = await mailer.send({
      to: entry.email,
      subject: rendered.subject,
      html: rendered.html,
      text: rendered.text,
      template: 'cart_recovery',
      metadata: { cartId: entry.cartId, subtotal: entry.subtotal, currency: entry.currency },
    });
    if (res.skipped) {
      skippedCount++;
    } else if (res.sent) {
      sentCount++;
      store.recordCartRecovery(entry.cartId, entry.email, res.delivery?.id || null);
      eventBus?.publish('commerce.cart.recovery_sent', {
        cart_id: entry.cartId,
        email: entry.email,
        subtotal: entry.subtotal,
        currency: entry.currency,
        delivery_id: res.delivery?.id || null,
      });
    } else {
      failedCount++;
    }
    results.push({
      cartId: entry.cartId,
      email: entry.email,
      sent: Boolean(res.sent),
      skipped: Boolean(res.skipped),
      deliveryId: res.delivery?.id || null,
      ...(res.error ? { error: res.error } : {}),
      ...(res.reason ? { reason: res.reason } : {}),
    });
  }

  return {
    dryRun: false,
    applied: true,
    minAgeMinutes,
    cooldownHours,
    eligibleCount: eligible.length,
    sentCount,
    failedCount,
    skippedCount,
    results,
  };
}
