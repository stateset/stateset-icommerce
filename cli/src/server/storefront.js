/**
 * Global Public Storefront Engine for StateSet iCommerce Server.
 *
 * Provides:
 * - Validated global storefront configuration (branding, ISO-4217 currency,
 *   BCP-47 locale, integer-bps tax rate, flat shipping & free-shipping threshold)
 * - Pure BigInt exact-decimal quote calculation (subtotal, promo discount,
 *   shipping, tax, total — zero floating-point math)
 * - Machine-readable AI shopping discovery manifest (`/.well-known/agent-commerce.json`)
 */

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

export const STOREFRONT_THEMES = Object.freeze(['modern', 'editorial', 'minimal', 'bold']);

export function validateSafeMediaUrl(raw, fieldName = 'imageUrl') {
  if (raw === null || raw === undefined || String(raw).trim() === '') return null;
  const str = String(raw).trim();
  if (str.length > 2048) {
    throw new Error(`${fieldName} must be 2048 characters or fewer.`);
  }
  if (str.startsWith('/') && !str.startsWith('//')) {
    return str;
  }
  let parsed;
  try {
    parsed = new URL(str);
  } catch {
    throw new Error(`${fieldName} must be a valid https:// URL or relative path.`);
  }
  const proto = parsed.protocol.toLowerCase();
  const host = parsed.hostname.toLowerCase();
  const isLoopback = host === 'localhost' || host === '127.0.0.1' || host === '::1';
  if (proto !== 'https:' && !(proto === 'http:' && isLoopback)) {
    throw new Error(`${fieldName} must use https:// (http:// is allowed only for localhost).`);
  }
  return parsed.toString();
}

export const DEFAULT_STOREFRONT_CONFIG = Object.freeze({
  enabled: true,
  checkoutEnabled: true,
  storeName: null,
  tagline: 'Direct-to-customer commerce powered by StateSet iCommerce',
  theme: 'modern',
  logoUrl: null,
  announcementText: null,
  currency: 'USD',
  locale: 'en-US',
  accentColor: '#2563eb',
  supportEmail: null,
  paymentMode: 'invoice',
  pricesIncludeTax: false,
  taxRateBps: 0,
  shippingFlatRate: '0.00',
  freeShippingThreshold: null,
  updatedAt: null,
  updatedBy: null,
});

export function currencyMinorDecimals(currency = 'USD') {
  const code = String(currency || 'USD')
    .trim()
    .toUpperCase();
  if (ZERO_DECIMAL_CURRENCIES.has(code)) return 0;
  if (THREE_DECIMAL_CURRENCIES.has(code)) return 3;
  return 2;
}

const INTERNAL_SCALE = 4;
const INTERNAL_FACTOR = 10_000n;

export function parseDecimalToScaled(raw, fieldName = 'amount') {
  const str = String(raw ?? '').trim();
  if (!/^\d+(?:\.\d{1,6})?$/.test(str)) {
    throw new Error(`${fieldName} must be a non-negative decimal string (e.g. "19.99").`);
  }
  const [wholePart, fracPart = ''] = str.split('.');
  const padded = (fracPart + '0000').slice(0, INTERNAL_SCALE);
  let scaled = BigInt(wholePart) * INTERNAL_FACTOR + BigInt(padded);
  // Half-up round if >4 fractional digits were provided
  if (fracPart.length > INTERNAL_SCALE && Number(fracPart[INTERNAL_SCALE]) >= 5) {
    scaled += 1n;
  }
  return scaled;
}

function divRoundHalfUp(numerator, denominator) {
  if (denominator <= 0n) throw new Error('Division denominator must be positive.');
  return (numerator + denominator / 2n) / denominator;
}

export function formatScaledDecimal(scaled, decimals = 2) {
  const safe = scaled < 0n ? 0n : scaled;
  const shift = INTERNAL_SCALE - decimals;
  let minorUnits;
  if (shift > 0) {
    minorUnits = divRoundHalfUp(safe, 10n ** BigInt(shift));
  } else if (shift < 0) {
    minorUnits = safe * 10n ** BigInt(-shift);
  } else {
    minorUnits = safe;
  }
  if (decimals === 0) return minorUnits.toString();
  const scale = 10n ** BigInt(decimals);
  const whole = minorUnits / scale;
  const frac = (minorUnits % scale).toString().padStart(decimals, '0');
  return `${whole.toString()}.${frac}`;
}

export function normalizeNonNegativeDecimal(
  value,
  fieldName,
  { allowNull = false, decimals = 2 } = {},
) {
  if (value === null || value === '') {
    if (allowNull) return null;
    throw new Error(`${fieldName} is required.`);
  }
  const scaled = parseDecimalToScaled(value, fieldName);
  return formatScaledDecimal(scaled, decimals);
}

export function normalizeStorefrontConfigPatch(patch = {}, current = DEFAULT_STOREFRONT_CONFIG) {
  const next = { ...DEFAULT_STOREFRONT_CONFIG, ...current };

  if (patch.enabled !== undefined) {
    if (typeof patch.enabled !== 'boolean') throw new Error('enabled must be a boolean.');
    next.enabled = patch.enabled;
  }
  if (patch.checkoutEnabled !== undefined) {
    if (typeof patch.checkoutEnabled !== 'boolean') {
      throw new Error('checkoutEnabled must be a boolean.');
    }
    next.checkoutEnabled = patch.checkoutEnabled;
  }
  if (patch.storeName !== undefined) {
    if (patch.storeName === null || String(patch.storeName).trim() === '') {
      next.storeName = null;
    } else {
      const clean = String(patch.storeName).trim();
      if (clean.length > 100) throw new Error('storeName must be 100 characters or fewer.');
      next.storeName = clean;
    }
  }
  if (patch.tagline !== undefined) {
    const clean = String(patch.tagline ?? '').trim();
    if (clean.length > 200) throw new Error('tagline must be 200 characters or fewer.');
    next.tagline = clean || DEFAULT_STOREFRONT_CONFIG.tagline;
  }
  if (patch.theme !== undefined) {
    const t = String(patch.theme || '')
      .trim()
      .toLowerCase();
    if (!STOREFRONT_THEMES.includes(t)) {
      throw new Error(`theme must be one of: ${STOREFRONT_THEMES.join(', ')}.`);
    }
    next.theme = t;
  }
  if (patch.logoUrl !== undefined) {
    next.logoUrl = validateSafeMediaUrl(patch.logoUrl, 'logoUrl');
  }
  if (patch.announcementText !== undefined) {
    if (patch.announcementText === null || String(patch.announcementText).trim() === '') {
      next.announcementText = null;
    } else {
      const clean = String(patch.announcementText).trim();
      if (clean.length > 200) throw new Error('announcementText must be 200 characters or fewer.');
      next.announcementText = clean;
    }
  }
  if (patch.currency !== undefined) {
    const code = String(patch.currency || '')
      .trim()
      .toUpperCase();
    if (!/^[A-Z]{3}$/.test(code)) {
      throw new Error('currency must be a 3-letter ISO-4217 code (e.g. USD, EUR, GBP, JPY).');
    }
    next.currency = code;
  }
  if (patch.locale !== undefined) {
    const clean = String(patch.locale || '').trim();
    if (!/^[A-Za-z]{2,3}(?:-[A-Za-z0-9]{2,8})*$/.test(clean)) {
      throw new Error('locale must be a valid BCP-47 tag (e.g. en-US, es-ES, fr-FR, ja-JP).');
    }
    next.locale = clean;
  }
  if (patch.accentColor !== undefined) {
    const color = String(patch.accentColor || '').trim();
    if (!/^#[0-9a-fA-F]{6}$/.test(color)) {
      throw new Error('accentColor must be a 6-digit hex color (e.g. #2563eb).');
    }
    next.accentColor = color.toLowerCase();
  }
  if (patch.supportEmail !== undefined) {
    if (patch.supportEmail === null || String(patch.supportEmail).trim() === '') {
      next.supportEmail = null;
    } else {
      const email = String(patch.supportEmail).trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || email.length > 160) {
        throw new Error('supportEmail must be a valid email address.');
      }
      next.supportEmail = email;
    }
  }
  if (patch.paymentMode !== undefined) {
    const mode = String(patch.paymentMode || '')
      .trim()
      .toLowerCase();
    if (mode !== 'invoice' && mode !== 'stripe_checkout') {
      throw new Error('paymentMode must be "invoice" or "stripe_checkout".');
    }
    next.paymentMode = mode;
  }
  if (patch.pricesIncludeTax !== undefined) {
    if (typeof patch.pricesIncludeTax !== 'boolean') {
      throw new Error('pricesIncludeTax must be a boolean.');
    }
    next.pricesIncludeTax = patch.pricesIncludeTax;
  }
  if (patch.taxRateBps !== undefined) {
    const bps = Number.parseInt(String(patch.taxRateBps), 10);
    if (!Number.isInteger(bps) || bps < 0 || bps > 5000) {
      throw new Error('taxRateBps must be an integer between 0 and 5000 (0% to 50%).');
    }
    next.taxRateBps = bps;
  }

  const decimals = currencyMinorDecimals(next.currency);
  if (patch.shippingFlatRate !== undefined) {
    next.shippingFlatRate = normalizeNonNegativeDecimal(
      patch.shippingFlatRate,
      'shippingFlatRate',
      { allowNull: false, decimals },
    );
  } else if (patch.currency !== undefined && next.shippingFlatRate !== null) {
    next.shippingFlatRate = normalizeNonNegativeDecimal(next.shippingFlatRate, 'shippingFlatRate', {
      allowNull: false,
      decimals,
    });
  }
  if (patch.freeShippingThreshold !== undefined) {
    next.freeShippingThreshold = normalizeNonNegativeDecimal(
      patch.freeShippingThreshold,
      'freeShippingThreshold',
      { allowNull: true, decimals },
    );
  } else if (patch.currency !== undefined && next.freeShippingThreshold !== null) {
    next.freeShippingThreshold = normalizeNonNegativeDecimal(
      next.freeShippingThreshold,
      'freeShippingThreshold',
      { allowNull: true, decimals },
    );
  }

  return next;
}

/**
 * Compute an exact-decimal cart quote using pure BigInt arithmetic.
 */
export function calculateStorefrontQuote({
  lineItems = [],
  currency = 'USD',
  pricesIncludeTax = false,
  taxRateBps = 0,
  taxLabel = null,
  taxShipping = false,
  taxJurisdiction = null,
  shippingFlatRate = '0.00',
  shippingPerItemRate = '0.00',
  freeShippingThreshold = null,
  shippingZone = null,
  shippingMethod = null,
  availableShippingMethods = null,
  promotion = null,
  couponCode = null,
  giftCard = null,
} = {}) {
  const code = String(currency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(code);
  const bps = Math.max(0, Math.min(5000, Number.parseInt(String(taxRateBps || 0), 10) || 0));

  let subtotalScaled = 0n;
  const computedItems = [];
  for (const item of lineItems) {
    const qty = Number.parseInt(String(item.quantity), 10);
    if (!Number.isInteger(qty) || qty <= 0) {
      throw new Error(`Invalid quantity for SKU ${item.sku}`);
    }
    const unitScaled = parseDecimalToScaled(item.unitPrice, `unitPrice(${item.sku})`);
    const lineScaled = unitScaled * BigInt(qty);
    subtotalScaled += lineScaled;
    computedItems.push({
      sku: String(item.sku),
      name: String(item.name || item.sku),
      quantity: qty,
      unitPrice: formatScaledDecimal(unitScaled, decimals),
      lineTotal: formatScaledDecimal(lineScaled, decimals),
    });
  }

  let discountScaled = 0n;
  let freeShippingFromPromo = false;
  let appliedPromotion = null;

  if (promotion && String(promotion.status || 'active').toLowerCase() === 'active') {
    const promoKind = String(promotion.promotionType || promotion.type || '')
      .toLowerCase()
      .replace(/[^a-z]/g, '');

    if (promoKind === 'percentageoff') {
      const rawPct = Number(promotion.percentageOff ?? promotion.value ?? 0);
      if (Number.isFinite(rawPct) && rawPct > 0) {
        const fraction = rawPct > 1 ? rawPct / 100 : rawPct;
        const pctBps = BigInt(Math.min(10_000, Math.max(0, Math.round(fraction * 10_000))));
        discountScaled = divRoundHalfUp(subtotalScaled * pctBps, 10_000n);
        appliedPromotion = {
          id: promotion.id || null,
          name: promotion.name || couponCode || 'Discount',
          code: couponCode || null,
          type: 'percentage_off',
        };
      }
    } else if (promoKind === 'fixedamountoff') {
      const rawFixed = promotion.fixedAmountOff ?? promotion.value ?? null;
      if (rawFixed !== null && rawFixed !== undefined) {
        discountScaled = parseDecimalToScaled(rawFixed, 'fixedAmountOff');
        appliedPromotion = {
          id: promotion.id || null,
          name: promotion.name || couponCode || 'Discount',
          code: couponCode || null,
          type: 'fixed_amount_off',
        };
      }
    } else if (promoKind === 'freeshipping') {
      freeShippingFromPromo = true;
      appliedPromotion = {
        id: promotion.id || null,
        name: promotion.name || couponCode || 'Free Shipping',
        code: couponCode || null,
        type: 'free_shipping',
      };
    }
  }

  if (discountScaled > subtotalScaled) {
    discountScaled = subtotalScaled;
  }

  const discountedSubtotalScaled = subtotalScaled - discountScaled;
  const totalQty = computedItems.reduce((sum, it) => sum + it.quantity, 0);
  const flatShipScaled = parseDecimalToScaled(shippingFlatRate ?? '0', 'shippingFlatRate');
  const perItemShipScaled = parseDecimalToScaled(shippingPerItemRate ?? '0', 'shippingPerItemRate');
  const computedShipScaled = flatShipScaled + perItemShipScaled * BigInt(totalQty);
  const thresholdScaled =
    freeShippingThreshold !== null && freeShippingThreshold !== undefined
      ? parseDecimalToScaled(freeShippingThreshold, 'freeShippingThreshold')
      : null;

  const freeShippingApplied =
    computedItems.length === 0 ||
    freeShippingFromPromo ||
    computedShipScaled === 0n ||
    (thresholdScaled !== null && discountedSubtotalScaled >= thresholdScaled);

  const shippingScaled = freeShippingApplied ? 0n : computedShipScaled;
  const taxableBaseScaled = taxShipping
    ? discountedSubtotalScaled + shippingScaled
    : discountedSubtotalScaled;
  const taxInclusive = Boolean(pricesIncludeTax);
  const taxScaled =
    bps > 0
      ? taxInclusive
        ? divRoundHalfUp(taxableBaseScaled * BigInt(bps), 10_000n + BigInt(bps))
        : divRoundHalfUp(taxableBaseScaled * BigInt(bps), 10_000n)
      : 0n;
  const totalScaled = taxInclusive
    ? discountedSubtotalScaled + shippingScaled
    : discountedSubtotalScaled + shippingScaled + taxScaled;

  let giftCardAppliedScaled = 0n;
  let appliedGiftCard = null;
  if (
    giftCard &&
    String(giftCard.status || 'active').toLowerCase() === 'active' &&
    (!giftCard.currency || String(giftCard.currency).trim().toUpperCase() === code)
  ) {
    const balanceScaled = parseDecimalToScaled(
      giftCard.currentBalance ?? giftCard.balance ?? '0',
      'giftCardBalance',
    );
    if (balanceScaled > 0n && totalScaled > 0n) {
      giftCardAppliedScaled = balanceScaled >= totalScaled ? totalScaled : balanceScaled;
      const remainingScaled = balanceScaled - giftCardAppliedScaled;
      appliedGiftCard = {
        id: giftCard.id || null,
        code: String(giftCard.code || ''),
        appliedAmount: formatScaledDecimal(giftCardAppliedScaled, decimals),
        remainingBalance: formatScaledDecimal(remainingScaled, decimals),
      };
    }
  }
  const amountDueScaled = totalScaled - giftCardAppliedScaled;

  return {
    currency: code,
    decimals,
    items: computedItems,
    subtotal: formatScaledDecimal(subtotalScaled, decimals),
    discountAmount: formatScaledDecimal(discountScaled, decimals),
    shippingAmount: formatScaledDecimal(shippingScaled, decimals),
    taxAmount: formatScaledDecimal(taxScaled, decimals),
    taxRateBps: bps,
    pricesIncludeTax: taxInclusive,
    ...(taxLabel ? { taxLabel } : {}),
    ...(taxJurisdiction ? { taxJurisdiction } : {}),
    ...(shippingZone ? { shippingZone } : {}),
    ...(shippingMethod ? { shippingMethod } : {}),
    ...(Array.isArray(availableShippingMethods) ? { availableShippingMethods } : {}),
    total: formatScaledDecimal(totalScaled, decimals),
    giftCardApplied: formatScaledDecimal(giftCardAppliedScaled, decimals),
    amountDue: formatScaledDecimal(amountDueScaled, decimals),
    freeShippingApplied,
    appliedPromotion,
    appliedGiftCard,
  };
}

/**
 * Build the `/.well-known/agent-commerce.json` discovery manifest for AI shopping
 * agents and headless integrations.
 */
export function buildAgentCommerceManifest({
  serverMeta,
  storefront,
  baseUrl,
  allowApply = false,
  maintenanceMode = false,
  kernel = null,
  mcpEnabled = true,
  productCount = 0,
}) {
  const origin = String(baseUrl || '').replace(/\/+$/, '');
  const displayName = storefront?.storeName || serverMeta?.serverName || 'StateSet iCommerce';
  return {
    protocol: 'stateset-agent-commerce/v1',
    store: {
      id: serverMeta?.serverId || null,
      name: displayName,
      tagline: storefront?.tagline || DEFAULT_STOREFRONT_CONFIG.tagline,
      currency: storefront?.currency || 'USD',
      locale: storefront?.locale || 'en-US',
      supportEmail: storefront?.supportEmail || null,
      activeProducts: productCount,
    },
    endpoints: {
      storefront: storefront?.enabled ? `${origin}/shop` : null,
      productPage: storefront?.enabled ? `${origin}/shop/p/{sku}` : null,
      paymentLink: storefront?.enabled ? `${origin}/pay/{slug}` : null,
      sitemap: `${origin}/sitemap.xml`,
      openapi: `${origin}/api/storefront/openapi.json`,
      apiDocs: `${origin}/api/storefront/docs`,
      storefrontConfig: `${origin}/api/storefront/config`,
      catalog: `${origin}/api/storefront/products`,
      plans: `${origin}/api/storefront/plans`,
      subscriptions: `${origin}/api/storefront/subscriptions`,
      giftCardBalance: `${origin}/api/storefront/gift-cards/balance`,
      stockAlerts: `${origin}/api/storefront/stock-alerts`,
      paymentLinks: `${origin}/api/storefront/payment-links/{slug}`,
      quote: `${origin}/api/storefront/quote`,
      checkout: `${origin}/api/storefront/checkout`,
      orderTracking: `${origin}/api/storefront/orders/{orderNumber}?email={email}`,
      orderReceipt: `${origin}/api/storefront/orders/{orderNumber}/receipt?email={email}`,
      selfServiceReturn: `${origin}/api/storefront/orders/{orderNumber}/return`,
      productReviews: `${origin}/api/storefront/products/{sku}/reviews`,
      loyaltyBalance: `${origin}/api/storefront/loyalty?orderNumber={orderNumber}&email={email}`,
      mcp: mcpEnabled ? `${origin}/mcp` : null,
      health: `${origin}/health`,
    },
    capabilities: {
      publicCatalog: Boolean(storefront?.enabled),
      publicCheckout: Boolean(
        storefront?.enabled && storefront?.checkoutEnabled && allowApply && !maintenanceMode,
      ),
      paymentMode: storefront?.paymentMode || 'invoice',
      pricesIncludeTax: Boolean(storefront?.pricesIncludeTax),
      coupons: true,
      giftCards: true,
      idempotentCheckout: true,
      multiLanguage: true,
      seoJsonLd: true,
      verifiedReviews: true,
      backInStockAlerts: true,
      shareablePaymentLinks: true,
      loyaltyRewards: true,
      selfServiceReturns: Boolean(storefront?.enabled && allowApply && !maintenanceMode),
      exactDecimalPricing: true,
      mcpStreamableHttp: Boolean(mcpEnabled),
      kernelStrictGovernance: Boolean(kernel?.strict),
    },
  };
}
