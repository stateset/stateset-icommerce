import { fromSmallestUnitExact, getKnownAssetDecimals, toSmallestUnitExact } from './assets.js';
import { compareDecimals, parseDecimal } from '../utils/exact-decimal.js';

export function percentage(value) {
  if (compareDecimals(value, '0') < 0 || compareDecimals(value, '100') > 0) {
    throw new RangeError('Percentage must be between 0 and 100');
  }
  return parseDecimal(value);
}

/** Nonnegative fee, rounded half up once at the base-unit boundary. */
export function percentageFee(units, value) {
  const p = percentage(value);
  const denominator = 100n * 10n ** BigInt(p.scale);
  return (units * p.units * 2n + denominator) / (2n * denominator);
}

/** Largest-remainder allocation, ties resolved by original recipient order. */
export function allocatePercentage(units, values) {
  const parsed = values.map(percentage);
  const scale = Math.max(...parsed.map((p) => p.scale));
  const weights = parsed.map((p) => p.units * 10n ** BigInt(scale - p.scale));
  const denominator = 100n * 10n ** BigInt(scale);
  if (weights.reduce((sum, weight) => sum + weight, 0n) !== denominator) {
    throw new Error('Recipient percentages must sum to 100 exactly');
  }
  const shares = weights.map((weight) => (units * weight) / denominator);
  let remainder = units - shares.reduce((sum, share) => sum + share, 0n);
  const ranked = weights.map((weight, index) => ({
    index,
    remainder: (units * weight) % denominator,
  }));
  ranked.sort((a, b) =>
    a.remainder === b.remainder ? a.index - b.index : a.remainder > b.remainder ? -1 : 1,
  );
  for (const entry of ranked) {
    if (remainder === 0n) break;
    shares[entry.index] += 1n;
    remainder -= 1n;
  }
  return shares;
}

/** Validate persisted evidence before any callback can move money. */
export function validateSplitAmounts(split, recipients = split.recipients) {
  if (split.money_status && split.money_status !== 'exact') {
    throw new Error('Split money requires operator reconciliation before execution');
  }
  const decimals = getKnownAssetDecimals(split.asset);
  if (
    split.asset_decimals !== null &&
    split.asset_decimals !== undefined &&
    split.asset_decimals !== decimals
  ) {
    throw new Error('Split asset precision does not match its stored contract');
  }
  const total = toSmallestUnitExact(split.total_amount, 0);
  if (total <= 0n || toSmallestUnitExact(split.total_amount_decimal, decimals) !== total) {
    throw new Error('Split total does not match exact base units');
  }
  if (!Array.isArray(recipients) || recipients.length < 2)
    throw new Error('Split recipients are incomplete');
  let sum = 0n;
  for (const recipient of recipients) {
    const amount = toSmallestUnitExact(recipient.share_amount, 0);
    if (amount < 0n || toSmallestUnitExact(recipient.share_amount_decimal, decimals) !== amount) {
      throw new Error('Split recipient amount does not match exact base units');
    }
    sum += amount;
  }
  if (sum !== total)
    throw new Error('Split recipient amounts must exactly conserve the authorized total');
  const fee = toSmallestUnitExact(split.platform_fee_amount ?? '0', 0);
  if (fee < 0n || fee > total || fee !== percentageFee(total, split.platform_fee_percent ?? '0')) {
    throw new Error('Split fee does not match the authorized percentage');
  }
  if (
    fee > 0n &&
    !recipients.some(
      (r) =>
        r.recipient_address === split.platform_fee_address &&
        toSmallestUnitExact(r.share_amount, 0) === fee,
    )
  ) {
    throw new Error('Split platform fee recipient is missing');
  }
  return { total: total.toString(), amount: fromSmallestUnitExact(total, decimals), decimals };
}
