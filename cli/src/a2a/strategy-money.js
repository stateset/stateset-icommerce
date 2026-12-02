import {
  addDecimals,
  subtractDecimals,
  multiplyDecimals,
  compareDecimals,
  roundDecimal,
} from '../utils/exact-decimal.js';
import { fromSmallestUnitExact, toSmallestUnitExact } from './assets.js';

function checked(value) {
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || Math.abs(value) > Number.MAX_SAFE_INTEGER)
  )
    throw new RangeError('Unsafe numeric amount; send an exact decimal string');
  return value;
}
export const add = (a, b) => addDecimals(checked(a), checked(b));
export const sub = (a, b) => subtractDecimals(checked(a), checked(b));
export const mul = (a, b) => multiplyDecimals(checked(a), checked(b));
export function compare(a, b) {
  if (a === Infinity || b === -Infinity) return a === b ? 0 : 1;
  if (a === -Infinity || b === Infinity) return a === b ? 0 : -1;
  return compareDecimals(checked(a), checked(b));
}
export const maximum = (a, b) => (compare(a, b) >= 0 ? a : b);
export const quoteTotal = (quote) => checked(quote.total_decimal ?? quote.total ?? '0');
export function rounded(value, quote = {}) {
  const decimals = quote.asset_decimals ?? quote.assetDecimals ?? 2;
  return fromSmallestUnitExact(
    toSmallestUnitExact(roundDecimal(checked(value), decimals), decimals),
    decimals,
  );
}
export function itemTotal(quote) {
  return addDecimals(
    (Array.isArray(quote.items) ? quote.items : []).map((item) => {
      const quantity = item.quantity ?? 1;
      if (!Number.isSafeInteger(quantity) || quantity < 1)
        throw new Error('Invalid quote quantity');
      const price =
        item.unitPrice ??
        ((quote.asset_decimals ?? quote.assetDecimals) !== undefined
          ? fromSmallestUnitExact(
              item.unit_price ?? '0',
              quote.asset_decimals ?? quote.assetDecimals,
            )
          : (item.unit_price ?? '0'));
      return mul(price, String(quantity));
    }),
  );
}
/** Exact comparison of reputation * .6 + 40 / price, without floating division. */
export function compareValue(a, b) {
  const aPrice = maximum(quoteTotal(a), '0.01');
  const bPrice = maximum(quoteTotal(b), '0.01');
  const reputationDifference = subtractDecimals(
    a._sellerReputation ?? '3',
    b._sellerReputation ?? '3',
  );
  return compareDecimals(
    addDecimals(
      multiplyDecimals(
        multiplyDecimals(reputationDifference, '0.6'),
        multiplyDecimals(aPrice, bPrice),
      ),
      multiplyDecimals('40', subtractDecimals(bPrice, aPrice)),
    ),
    '0',
  );
}
