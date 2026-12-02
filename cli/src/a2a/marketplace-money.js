import { parseDecimal } from '../utils/exact-decimal.js';
import { quoteTotal } from './strategy-money.js';

const fraction = (value) => {
  const { units, scale } = parseDecimal(value);
  return [units, 10n ** BigInt(scale)];
};
const sum = ([an, ad], [bn, bd]) => [an * bd + bn * ad, ad * bd];
const inverse = (value, weight) => {
  if (!Number.isFinite(value) && typeof value === 'number') return [0n, 1n];
  const [n, d] = fraction(value);
  return n > 0n ? [BigInt(weight) * d, n] : [0n, 1n];
};

function score(response, criteria) {
  const { quote, reputation } = response;
  const price = quoteTotal(quote);
  if (criteria === 'best_value') {
    const [n, d] = fraction(reputation?.average_score ?? 3);
    return sum([n * 2n, d * 5n], inverse(price, 60));
  }
  if (criteria === 'fastest') {
    const time =
      quote.quoted_at && quote.created_at
        ? Date.parse(quote.quoted_at) - Date.parse(quote.created_at)
        : Infinity;
    return sum(inverse(time, 500), inverse(price, 50));
  }
  return inverse(price, 1);
}

/** Scores displayed to operators may be approximate. Awards compare the
 * underlying rational scores, so neighboring large prices cannot become ties. */
export function compareMarketplaceQuotes(a, b, criteria) {
  const [an, ad] = score(a, criteria);
  const [bn, bd] = score(b, criteria);
  const difference = bn * ad - an * bd;
  return difference < 0n ? -1 : difference > 0n ? 1 : 0;
}
