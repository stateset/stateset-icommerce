import { fromSmallestUnitExact, getKnownAssetDecimals, toSmallestUnitExact } from './assets.js';

const present = (value) => value !== null && value !== undefined;

/**
 * Normalize and validate an A2A subscription's exact monetary fields.
 * Stores exact integer base units (`amount`, `total_billed`) and canonical
 * decimal strings (`amount_decimal`, `total_billed_decimal`) as TEXT, pinning
 * `asset_decimals` and `money_status`.
 *
 * @param {object} sub
 * @returns {object}
 */
export function normalizeSubscriptionMoney(sub) {
  if (sub.money_status && sub.money_status !== 'exact') {
    throw new Error('Subscription money requires reconciliation');
  }
  const asset = String(sub.asset || 'USDC')
    .trim()
    .toUpperCase();
  const network = String(sub.network || 'set_chain')
    .trim()
    .toLowerCase();
  if (!network) throw new Error('Subscription network is required');
  for (const field of ['subscriber_address', 'provider_address']) {
    if (typeof sub[field] !== 'string' || !sub[field].trim()) {
      throw new Error(`Subscription ${field} is required`);
    }
  }
  const asset_decimals = getKnownAssetDecimals(asset);
  if (present(sub.asset_decimals) && Number(sub.asset_decimals) !== asset_decimals) {
    throw new Error('Subscription asset precision mismatch');
  }

  let amountUnits;
  if (present(sub.amount) && present(sub.amount_decimal)) {
    amountUnits = toSmallestUnitExact(sub.amount, 0);
    if (amountUnits <= 0n) throw new Error('Subscription amount must be positive');
    if (toSmallestUnitExact(sub.amount_decimal, asset_decimals) !== amountUnits) {
      throw new Error('Subscription amount disagrees with stored base units');
    }
  } else if (present(sub.amount_decimal)) {
    amountUnits = toSmallestUnitExact(sub.amount_decimal, asset_decimals);
  } else if (present(sub.amount)) {
    amountUnits = toSmallestUnitExact(sub.amount, 0);
  } else {
    throw new Error('Subscription amount is required');
  }
  if (amountUnits <= 0n) throw new Error('Subscription amount must be positive');

  let totalBilledUnits;
  if (present(sub.total_billed) && present(sub.total_billed_decimal)) {
    totalBilledUnits = toSmallestUnitExact(sub.total_billed, 0);
    if (totalBilledUnits < 0n) throw new Error('Subscription total_billed cannot be negative');
    if (toSmallestUnitExact(sub.total_billed_decimal, asset_decimals) !== totalBilledUnits) {
      throw new Error('Subscription total_billed disagrees with stored base units');
    }
  } else if (present(sub.total_billed_decimal)) {
    totalBilledUnits = toSmallestUnitExact(sub.total_billed_decimal, asset_decimals);
  } else if (present(sub.total_billed)) {
    totalBilledUnits = toSmallestUnitExact(sub.total_billed, 0);
  } else {
    totalBilledUnits = 0n;
  }
  if (totalBilledUnits < 0n) throw new Error('Subscription total_billed cannot be negative');

  return {
    ...sub,
    amount: amountUnits.toString(),
    amount_decimal: fromSmallestUnitExact(amountUnits, asset_decimals),
    total_billed: totalBilledUnits.toString(),
    total_billed_decimal: fromSmallestUnitExact(totalBilledUnits, asset_decimals),
    asset,
    network,
    asset_decimals,
    money_status: 'exact',
  };
}

/**
 * Accumulate one exact billing cycle onto a subscription using BigInt base-unit
 * arithmetic (zero IEEE-754 floating-point drift).
 *
 * @param {object} sub
 * @returns {{ total_billed: string, total_billed_decimal: string, totalBilledUnits: bigint, asset_decimals: number }}
 */
export function addSubscriptionBillingExact(sub) {
  if (sub.money_status && sub.money_status !== 'exact') {
    throw new Error('Cannot bill subscription whose money requires reconciliation');
  }
  const asset = String(sub.asset || 'USDC')
    .trim()
    .toUpperCase();
  const asset_decimals = present(sub.asset_decimals)
    ? Number(sub.asset_decimals)
    : getKnownAssetDecimals(asset);

  const cycleUnits = present(sub.amount)
    ? toSmallestUnitExact(sub.amount, 0)
    : toSmallestUnitExact(sub.amount_decimal, asset_decimals);
  if (cycleUnits <= 0n) throw new Error('Subscription cycle amount must be positive');

  const priorUnits = present(sub.total_billed)
    ? toSmallestUnitExact(sub.total_billed, 0)
    : present(sub.total_billed_decimal)
      ? toSmallestUnitExact(sub.total_billed_decimal, asset_decimals)
      : 0n;
  if (priorUnits < 0n) throw new Error('Subscription total_billed cannot be negative');

  const totalBilledUnits = priorUnits + cycleUnits;
  return {
    total_billed: totalBilledUnits.toString(),
    total_billed_decimal: fromSmallestUnitExact(totalBilledUnits, asset_decimals),
    totalBilledUnits,
    asset_decimals,
  };
}
