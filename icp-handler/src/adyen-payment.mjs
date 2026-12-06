// Read-only Adyen webhook-backed reconciliation for NativeMerchantPayment.
// Adyen Checkout v71 does not expose a synchronous GET /payments/{pspReference}
// endpoint; operators feed signed Adyen NotificationRequestItems into this
// read-only verifier and reconcile against verified CAPTURE settlement evidence.

import { createHmac, timingSafeEqual } from 'node:crypto';

const ZERO_DECIMAL = new Set([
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
  'UYI',
  'VND',
  'VUV',
  'XAF',
  'XOF',
  'XPF',
]);
const THREE_DECIMAL = new Set(['BHD', 'IQD', 'JOD', 'KWD', 'LYD', 'OMR', 'TND']);

function currencyScale(currency) {
  if (typeof currency !== 'string' || !/^[A-Z]{3}$/.test(currency)) {
    throw new Error('Adyen lookup requires a 3-letter ISO 4217 currency');
  }
  if (ZERO_DECIMAL.has(currency)) return 0;
  if (THREE_DECIMAL.has(currency)) return 3;
  return 2;
}

function toMinorBigInt(value, currency) {
  const scale = currencyScale(currency);
  const pattern =
    scale === 0 ? /^(0|[1-9]\d{0,8})$/ : new RegExp(`^(0|[1-9]\\d{0,7})(\\.\\d{1,${scale}})?$`);
  if (typeof value !== 'string' || !pattern.test(value)) {
    throw new Error(`Adyen profile requires positive ${currency} within currency precision`);
  }
  const [whole, fraction = ''] = value.split('.');
  const factor = 10n ** BigInt(scale);
  const minor = BigInt(whole) * factor + BigInt(fraction.padEnd(scale, '0') || '0');
  if (minor <= 0n || minor > 99999999999n) {
    throw new Error('Adyen amount outside profile bounds');
  }
  return minor;
}

function escapeHmacPart(value) {
  if (value === null || value === undefined) return '';
  return String(value).replace(/\\/g, '\\\\').replace(/:/g, '\\:');
}

export function verifyAdyenNotificationHmac(item, hmacKeyHex) {
  const n = item?.NotificationRequestItem || item;
  if (!n || typeof n !== 'object') return false;
  const received = n.additionalData?.hmacSignature;
  if (typeof received !== 'string' || !received.trim()) return false;
  const cleanKey = String(hmacKeyHex || '').trim();
  if (!cleanKey || cleanKey.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(cleanKey)) return false;

  const signingString = [
    n.pspReference || '',
    n.originalReference || '',
    n.merchantAccountCode || '',
    n.merchantReference || '',
    n.amount?.value ?? '',
    n.amount?.currency || '',
    n.eventCode || '',
    n.success ?? '',
  ]
    .map(escapeHmacPart)
    .join(':');

  const expected = createHmac('sha256', Buffer.from(cleanKey, 'hex'))
    .update(signingString, 'utf-8')
    .digest('base64');

  const expectedBuf = Buffer.from(expected, 'utf-8');
  const receivedBuf = Buffer.from(received.trim(), 'utf-8');
  return expectedBuf.length === receivedBuf.length && timingSafeEqual(expectedBuf, receivedBuf);
}

const CARD_PAYMENT_METHODS = new Set([
  'visa',
  'mc',
  'amex',
  'discover',
  'diners',
  'jcb',
  'cup',
  'maestro',
  'cartebancaire',
  'scheme',
]);

function isTruthySuccess(value) {
  return value === true || String(value).toLowerCase() === 'true';
}

export function createAdyenPaymentLookup({
  merchantAccount,
  hmacKey,
  livemode = false,
  listNotifications,
}) {
  const cleanKey = String(hmacKey || '').trim();
  if (
    typeof merchantAccount !== 'string' ||
    !/^[A-Za-z0-9_-]{2,128}$/.test(merchantAccount) ||
    !cleanKey ||
    cleanKey.length % 2 !== 0 ||
    !/^[0-9a-fA-F]+$/.test(cleanKey) ||
    typeof livemode !== 'boolean' ||
    typeof listNotifications !== 'function'
  ) {
    throw new Error('explicit Adyen merchantAccount, hex hmacKey, and listNotifications required');
  }

  const identity = `adyen:${merchantAccount}:${livemode ? 'live' : 'test'}:card-v1`;
  const sameAmount = (value, expected) => Number.isSafeInteger(value) && BigInt(value) === expected;

  return Object.freeze({
    identity,
    async lookup(reference, terms) {
      if (
        typeof reference !== 'string' ||
        !/^[A-Za-z0-9_-]{8,128}$/.test(reference) ||
        typeof terms?.currency !== 'string' ||
        !/^[A-Z]{3}$/.test(terms.currency) ||
        typeof terms.cartId !== 'string' ||
        !terms.cartId ||
        typeof terms.buyer !== 'string' ||
        !terms.buyer ||
        typeof terms.cartFingerprint !== 'string' ||
        !/^sha256:[0-9a-f]{64}$/.test(terms.cartFingerprint)
      ) {
        throw new Error('unsupported Adyen payment reference or terms');
      }

      const expected = toMinorBigInt(terms.amount, terms.currency);
      const rawItems = await listNotifications(reference);
      if (!Array.isArray(rawItems) || rawItems.length === 0) {
        return { status: 'pending' };
      }

      const verified = [];
      for (const entry of rawItems) {
        const envelopeLive =
          entry?.live !== undefined ? String(entry.live).toLowerCase() === 'true' : null;
        if (envelopeLive !== null && envelopeLive !== livemode) {
          throw new Error('Adyen notification environment mismatch');
        }
        const item = entry?.NotificationRequestItem || entry;
        if (!verifyAdyenNotificationHmac(item, cleanKey)) {
          throw new Error('Adyen notification failed HMAC verification');
        }
        if (item.merchantAccountCode !== merchantAccount) {
          throw new Error('Adyen merchantAccountCode mismatch');
        }
        const linked = item.pspReference === reference || item.originalReference === reference;
        if (!linked) {
          throw new Error('Adyen notification does not reference this payment');
        }
        verified.push(item);
      }

      // Check for terminal reversals / disputes / cancellations first.
      for (const item of verified) {
        const code = String(item.eventCode || '').toUpperCase();
        if (
          [
            'REFUND',
            'CHARGEBACK',
            'SECOND_CHARGEBACK',
            'CANCELLATION',
            'CANCEL_OR_REFUND',
          ].includes(code) &&
          isTruthySuccess(item.success)
        ) {
          throw new Error('Adyen payment has been reversed, cancelled, or charged back');
        }
        if (code === 'CAPTURE_FAILED' || (code === 'CAPTURE' && !isTruthySuccess(item.success))) {
          return { status: 'needs_attention' };
        }
        if (code === 'AUTHORISATION' && !isTruthySuccess(item.success)) {
          return { status: 'needs_attention' };
        }
      }

      const auth = verified.find(
        (item) =>
          String(item.eventCode || '').toUpperCase() === 'AUTHORISATION' &&
          item.pspReference === reference &&
          isTruthySuccess(item.success),
      );
      const capture = verified.find(
        (item) =>
          String(item.eventCode || '').toUpperCase() === 'CAPTURE' &&
          item.originalReference === reference &&
          isTruthySuccess(item.success),
      );

      if (!capture) {
        return { status: 'pending' };
      }
      if (!auth) {
        throw new Error('Adyen CAPTURE is missing its verified AUTHORISATION notification');
      }

      for (const item of [auth, capture]) {
        if (
          String(item.amount?.currency || '').toUpperCase() !== terms.currency ||
          !sameAmount(item.amount?.value, expected)
        ) {
          throw new Error('Adyen amount or currency does not match quoted terms');
        }
      }

      const method = String(auth.paymentMethod || capture.paymentMethod || '').toLowerCase();
      if (!CARD_PAYMENT_METHODS.has(method)) {
        throw new Error('Adyen payment method is outside card profile');
      }

      const meta = auth.additionalData || {};
      if (
        meta['metadata.stateset_cart_id'] !== terms.cartId ||
        meta['metadata.stateset_cart_fingerprint'] !== terms.cartFingerprint ||
        meta['metadata.stateset_buyer'] !== terms.buyer
      ) {
        throw new Error('Adyen payment metadata does not match quoted cart and buyer');
      }

      if (
        typeof capture.pspReference !== 'string' ||
        !/^[A-Za-z0-9_-]{8,128}$/.test(capture.pspReference)
      ) {
        throw new Error('Adyen capture missing valid pspReference');
      }

      return {
        status: 'succeeded',
        evidence: {
          provider: identity,
          reference,
          transactionId: capture.pspReference,
          amount: terms.amount,
          currency: terms.currency,
          cartId: terms.cartId,
          cartFingerprint: terms.cartFingerprint,
          buyer: terms.buyer,
        },
      };
    },
  });
}
