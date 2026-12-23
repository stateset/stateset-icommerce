/**
 * B2B Wholesale helpers for {{STORE_NAME}} — exact-decimal volume tiers,
 * credit limit validation, and Net-30/60 purchase order creation.
 */

function parseDecimalCents(value, fieldName) {
  const text = String(value ?? '').trim();
  if (!/^\d+(\.\d{1,2})?$/.test(text)) {
    throw new Error(`Invalid decimal amount for ${fieldName}: ${value}`);
  }
  const [whole, frac = ''] = text.split('.');
  return BigInt(whole) * 100n + BigInt(frac.padEnd(2, '0'));
}

function formatCents(cents) {
  const negative = cents < 0n;
  const abs = negative ? -cents : cents;
  const whole = abs / 100n;
  const frac = (abs % 100n).toString().padStart(2, '0');
  return `${negative ? '-' : ''}${whole}.${frac}`;
}

export const DEFAULT_VOLUME_TIERS = [
  { minQty: 1, discountBps: 0, label: 'Standard' },
  { minQty: 10, discountBps: 500, label: 'Case (5% off)' },
  { minQty: 50, discountBps: 1200, label: 'Pallet (12% off)' },
  { minQty: 250, discountBps: 2000, label: 'Container (20% off)' },
];

export const PAYMENT_TERMS_DAYS = {
  net_15: 15,
  net_30: 30,
  net_60: 60,
  prepaid: 0,
};

/**
 * Compute exact volume-tiered line and quote totals in integer cents.
 */
export function calculateWholesaleQuote(items, tiers = DEFAULT_VOLUME_TIERS) {
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('Wholesale quote requires at least one line item.');
  }
  const sortedTiers = [...tiers].sort((a, b) => b.minQty - a.minQty);
  let subtotalCents = 0n;
  let discountCents = 0n;

  const pricedItems = items.map((item) => {
    const qty = Number(item.quantity);
    if (!Number.isInteger(qty) || qty <= 0) {
      throw new Error(`Invalid wholesale quantity for SKU ${item.sku}: ${item.quantity}`);
    }
    const unitCents = parseDecimalCents(item.unitPrice, `unitPrice (${item.sku})`);
    const tier = sortedTiers.find((t) => qty >= t.minQty) || { minQty: 1, discountBps: 0, label: 'Standard' };
    const grossCents = unitCents * BigInt(qty);
    // Round discount half-up to nearest cent
    const lineDiscountCents = (grossCents * BigInt(tier.discountBps) + 5000n) / 10000n;
    const lineNetCents = grossCents - lineDiscountCents;

    subtotalCents += grossCents;
    discountCents += lineDiscountCents;

    return {
      sku: String(item.sku),
      name: String(item.name || item.sku),
      quantity: qty,
      unitPrice: formatCents(unitCents),
      tierLabel: tier.label,
      discountBps: tier.discountBps,
      lineGross: formatCents(grossCents),
      lineDiscount: formatCents(lineDiscountCents),
      lineTotal: formatCents(lineNetCents),
    };
  });

  const totalCents = subtotalCents - discountCents;
  return {
    items: pricedItems,
    subtotal: formatCents(subtotalCents),
    discountTotal: formatCents(discountCents),
    total: formatCents(totalCents),
  };
}

/**
 * Check whether an exact decimal order total fits inside a company's remaining credit.
 */
export function evaluateNetTermsCredit({ creditLimit, currentBalance, orderTotal, terms = 'net_30' }) {
  if (!(terms in PAYMENT_TERMS_DAYS)) {
    throw new Error(`Unsupported payment terms: ${terms}`);
  }
  const limitCents = parseDecimalCents(creditLimit, 'creditLimit');
  const balanceCents = parseDecimalCents(currentBalance, 'currentBalance');
  const orderCents = parseDecimalCents(orderTotal, 'orderTotal');
  const availableCents = limitCents - balanceCents;
  const approved = terms === 'prepaid' || orderCents <= availableCents;

  return {
    approved,
    terms,
    dueInDays: PAYMENT_TERMS_DAYS[terms],
    creditLimit: formatCents(limitCents),
    currentBalance: formatCents(balanceCents),
    availableCredit: formatCents(availableCents < 0n ? 0n : availableCents),
    orderTotal: formatCents(orderCents),
    remainingAfterOrder: formatCents(availableCents - orderCents),
  };
}
