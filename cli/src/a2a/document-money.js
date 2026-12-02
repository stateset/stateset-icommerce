import { createHash } from 'node:crypto';
import { canonicalJson } from '@stateset/embedded/canonical-json';
import { getKnownAssetDecimals, toSmallestUnitExact, fromSmallestUnitExact } from './assets.js';

const present = (value) => value !== null && value !== undefined;

export const integerMoney = (value, name, positive = false) => {
  const units = toSmallestUnitExact(value, 0);
  if (units < 0n || (positive && units === 0n))
    throw new Error(`${name} must be ${positive ? 'positive' : 'nonnegative'}`);
  return units.toString();
};

export function documentArray(value, name) {
  const parsed = typeof value === 'string' ? JSON.parse(value) : value;
  if (!Array.isArray(parsed)) throw new Error(`${name} must be an array`);
  return parsed;
}

function common(row) {
  if (row.money_status && row.money_status !== 'exact')
    throw new Error('Document money requires reconciliation');
  const asset = String(row.asset || 'USDC')
    .trim()
    .toUpperCase();
  const asset_decimals = getKnownAssetDecimals(asset);
  if (present(row.asset_decimals) && row.asset_decimals !== asset_decimals)
    throw new Error('Document asset precision mismatch');
  const accepted_networks = documentArray(
    row.accepted_networks ?? ['set_chain'],
    'accepted_networks',
  ).map((n) => {
    if (typeof n !== 'string' || !n.trim()) throw new Error('Document network is required');
    return n.trim().toLowerCase();
  });
  if (!accepted_networks.length || new Set(accepted_networks).size !== accepted_networks.length)
    throw new Error('Document networks must be nonempty and unique');
  return { ...row, asset, asset_decimals, accepted_networks, money_status: 'exact' };
}

export function normalizeRequestMoney(input) {
  const row = common(input);
  row.amount = integerMoney(row.amount, 'Request amount', true);
  if (
    present(row.amount_decimal) &&
    toSmallestUnitExact(row.amount_decimal, row.asset_decimals) !== BigInt(row.amount)
  )
    throw new Error('Request amount disagrees with stored base units');
  row.amount_decimal = fromSmallestUnitExact(row.amount, row.asset_decimals);
  row.amount_paid = integerMoney(row.amount_paid ?? '0', 'Amount paid');
  if (BigInt(row.amount_paid) > BigInt(row.amount))
    throw new Error('Request paid amount exceeds total');
  row.minimum_amount = present(row.minimum_amount)
    ? integerMoney(row.minimum_amount, 'Minimum amount', true)
    : null;
  if (![undefined, null, false, true, 0, 1].includes(row.allow_partial))
    throw new Error('Invalid partial payment policy');
  row.allow_partial = Boolean(row.allow_partial);
  if (row.minimum_amount && BigInt(row.minimum_amount) > BigInt(row.amount))
    throw new Error('Minimum amount exceeds request');
  row.payment_ids = documentArray(row.payment_ids ?? [], 'payment_ids');
  if (
    row.payment_ids.some((id) => typeof id !== 'string' || !id) ||
    new Set(row.payment_ids).size !== row.payment_ids.length
  )
    throw new Error('Invalid request payment identities');
  return row;
}

export function normalizeQuoteMoney(input) {
  const row = common(input);
  for (const field of ['fees', 'tax', 'total']) row[field] = integerMoney(row[field] ?? '0', field);
  row.subtotal = integerMoney(
    row.subtotal ?? (BigInt(row.total) - BigInt(row.fees) - BigInt(row.tax)).toString(),
    'subtotal',
  );
  if (BigInt(row.subtotal) + BigInt(row.fees) + BigInt(row.tax) !== BigInt(row.total))
    throw new Error('Quote subtotal, fees and tax do not equal total');
  if (
    present(row.total_decimal) &&
    toSmallestUnitExact(row.total_decimal, row.asset_decimals) !== BigInt(row.total)
  )
    throw new Error('Quote total disagrees with stored base units');
  row.total_decimal = fromSmallestUnitExact(row.total, row.asset_decimals);
  row.items = documentArray(row.items ?? [], 'items').map((item) => {
    const quantity = item.quantity ?? 1;
    if (!Number.isSafeInteger(quantity) || quantity <= 0)
      throw new Error('Quote quantity must be a positive safe integer');
    return { ...item, quantity, unit_price: integerMoney(item.unit_price ?? '0', 'Item price') };
  });
  row.negotiation_history = documentArray(row.negotiation_history ?? [], 'negotiation_history').map(
    (entry) => {
      const result = { ...entry };
      for (const field of ['amount', 'fees', 'tax']) {
        if (present(result[field])) {
          const units = toSmallestUnitExact(result[field], row.asset_decimals);
          integerMoney(units.toString(), field);
          result[field] = fromSmallestUnitExact(units, row.asset_decimals);
        }
      }
      return result;
    },
  );
  return row;
}

/** Binds the economic terms, while allowing settlement and fulfillment to advance. */
export function documentFingerprint(type, input) {
  const row = type === 'quote' ? normalizeQuoteMoney(input) : normalizeRequestMoney(input);
  const fields =
    type === 'quote'
      ? [
          'id',
          'buyer_address',
          'buyer_agent_id',
          'seller_address',
          'seller_agent_id',
          'items',
          'subtotal',
          'fees',
          'tax',
          'total',
          'asset',
          'asset_decimals',
          'accepted_networks',
          'terms',
          'expires_at',
          'metadata',
        ]
      : [
          'id',
          'requester_address',
          'requester_agent_id',
          'payer_address',
          'payer_agent_id',
          'amount',
          'asset',
          'asset_decimals',
          'accepted_networks',
          'allow_partial',
          'minimum_amount',
          'description',
          'expires_at',
          'metadata',
        ];
  return createHash('sha256')
    .update(canonicalJson([type, ...fields.map((field) => row[field] ?? null)]))
    .digest('hex');
}
