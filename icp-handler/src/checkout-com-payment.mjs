// Read-only Checkout.com direct-charge reconciliation for NativeMerchantPayment.
// No payment creation, capture, void, refund, or caller-provided URLs are accepted.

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
    throw new Error('Checkout.com lookup requires a 3-letter ISO 4217 currency');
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
    throw new Error(`Checkout.com profile requires positive ${currency} within currency precision`);
  }
  const [whole, fraction = ''] = value.split('.');
  const factor = 10n ** BigInt(scale);
  const minor = BigInt(whole) * factor + BigInt(fraction.padEnd(scale, '0') || '0');
  if (minor <= 0n || minor > 99999999999n) {
    throw new Error('Checkout.com amount outside profile bounds');
  }
  return minor;
}

export function createCheckoutComPaymentLookup({
  secretKey,
  processingChannelId,
  livemode = false,
  fetchImpl = globalThis.fetch,
}) {
  if (
    typeof secretKey !== 'string' ||
    !secretKey.trim() ||
    !/^[A-Za-z0-9_-]{3,128}$/.test(processingChannelId || '') ||
    typeof livemode !== 'boolean' ||
    typeof fetchImpl !== 'function'
  ) {
    throw new Error('explicit Checkout.com credentials and processingChannelId required');
  }

  const origin = livemode ? 'https://api.checkout.com' : 'https://api.sandbox.checkout.com';
  const identity = `checkout_com:${processingChannelId}:${livemode ? 'live' : 'sandbox'}:card-v1`;

  async function get(path) {
    const response = await fetchImpl(`${origin}/${path}`, {
      method: 'GET',
      redirect: 'error',
      signal: AbortSignal.timeout(15_000),
      headers: {
        Authorization: `Bearer ${secretKey}`,
        Accept: 'application/json',
      },
    });
    // Never forward upstream bodies/errors: they can contain customer PII or secrets.
    if (!response.ok) throw new Error('Checkout.com lookup unavailable');
    return response.json();
  }

  const sameAmount = (value, expected) => Number.isSafeInteger(value) && BigInt(value) === expected;

  return Object.freeze({
    identity,
    async lookup(reference, terms) {
      if (
        typeof reference !== 'string' ||
        !/^pay_[A-Za-z0-9_-]{4,120}$/.test(reference) ||
        typeof terms?.currency !== 'string' ||
        !/^[A-Z]{3}$/.test(terms.currency) ||
        typeof terms.cartId !== 'string' ||
        !terms.cartId ||
        typeof terms.buyer !== 'string' ||
        !terms.buyer ||
        typeof terms.cartFingerprint !== 'string' ||
        !/^sha256:[0-9a-f]{64}$/.test(terms.cartFingerprint)
      ) {
        throw new Error('unsupported Checkout.com payment reference or terms');
      }

      const expected = toMinorBigInt(terms.amount, terms.currency);
      const payment = await get(`payments/${reference}`);
      if (
        !payment ||
        payment.id !== reference ||
        payment.processing_channel_id !== processingChannelId ||
        String(payment.currency || '').toUpperCase() !== terms.currency ||
        !sameAmount(payment.amount, expected) ||
        payment.metadata?.stateset_cart_id !== terms.cartId ||
        payment.metadata?.stateset_cart_fingerprint !== terms.cartFingerprint ||
        payment.metadata?.stateset_buyer !== terms.buyer
      ) {
        throw new Error('Checkout.com payment does not match merchant and quoted terms');
      }

      if (payment.status !== 'Captured' && payment.status !== 'Paid') {
        if (['Pending', 'Authorized', 'Card Verified'].includes(payment.status)) {
          return { status: 'pending' };
        }
        return { status: 'needs_attention' };
      }

      const balances = payment.balances || {};
      if (
        payment.approved !== true ||
        !sameAmount(balances.total_captured, expected) ||
        balances.total_refunded !== 0 ||
        balances.total_voided !== 0 ||
        payment.source?.type !== 'card'
      ) {
        throw new Error('Checkout.com capture is incomplete, reversed, or outside this profile');
      }

      const actions = await get(`payments/${reference}/actions`);
      if (!Array.isArray(actions)) {
        throw new Error('Checkout.com payment actions unavailable');
      }
      const captureAction = actions.find(
        (a) =>
          a &&
          a.type === 'Capture' &&
          a.approved === true &&
          sameAmount(a.amount, expected) &&
          typeof a.id === 'string' &&
          /^act_[A-Za-z0-9_-]+$/.test(a.id),
      );
      if (!captureAction) {
        throw new Error('Checkout.com capture action missing or unapproved');
      }
      const reversed = actions.some(
        (a) => a && (a.type === 'Refund' || a.type === 'Void') && a.approved === true,
      );
      if (reversed) {
        throw new Error('Checkout.com payment has been refunded or voided');
      }

      return {
        status: 'succeeded',
        evidence: {
          provider: identity,
          reference,
          transactionId: captureAction.id,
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
