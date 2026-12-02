import { createHash } from 'node:crypto';
import { fromSmallestUnitExact, getKnownAssetDecimals, toSmallestUnitExact } from './assets.js';

/** The durable transfer instruction. Never infer precision for an unknown asset. */
export function normalizePaymentMoney(payment) {
  if (payment.money_status && payment.money_status !== 'exact') {
    throw new Error('Payment money requires reconciliation');
  }
  const asset = String(payment.asset || 'USDC')
    .trim()
    .toUpperCase();
  const network = String(payment.network || 'set_chain')
    .trim()
    .toLowerCase();
  if (!network) throw new Error('Payment network is required');
  for (const field of ['sender_address', 'recipient_address']) {
    if (typeof payment[field] !== 'string' || !payment[field].trim()) {
      throw new Error(`Payment ${field} is required`);
    }
  }
  for (const field of [
    'sender_agent_id',
    'recipient_agent_id',
    'memo',
    'reference_type',
    'reference_id',
    'idempotency_key',
  ]) {
    if (
      payment[field] !== null &&
      payment[field] !== undefined &&
      typeof payment[field] !== 'string'
    ) {
      throw new Error(`Payment ${field} must be a string`);
    }
  }
  const decimals = getKnownAssetDecimals(asset);
  if (
    payment.asset_decimals !== null &&
    payment.asset_decimals !== undefined &&
    payment.asset_decimals !== decimals
  ) {
    throw new Error('Payment asset precision mismatch');
  }
  const units = toSmallestUnitExact(payment.amount, 0);
  if (units <= 0n) throw new Error('Payment amount must be positive');
  if (toSmallestUnitExact(payment.amount_decimal, decimals) !== units) {
    throw new Error('Payment amount disagrees with stored base units');
  }
  return {
    ...payment,
    amount: units.toString(),
    amount_decimal: fromSmallestUnitExact(units, decimals),
    asset,
    network,
    asset_decimals: decimals,
    money_status: 'exact',
  };
}

/** Excludes mutable outcome evidence; binds the key to the original request. */
export function paymentRequestFingerprint(payment) {
  const p = normalizePaymentMoney(payment);
  const request = [
    'a2a-payment-v1',
    p.sender_agent_id || null,
    p.sender_address,
    p.recipient_agent_id || null,
    p.recipient_address,
    p.amount,
    p.asset,
    p.network,
    p.asset_decimals,
    p.memo || null,
    p.reference_type || null,
    p.reference_id || null,
  ];
  return createHash('sha256').update(JSON.stringify(request)).digest('hex');
}

export function verifySettlementBinding(binding, actual, network) {
  const sameAddress = (a, b) =>
    /^0x[\da-f]{40}$/i.test(a || '') && /^0x[\da-f]{40}$/i.test(b || '')
      ? a.toLowerCase() === b.toLowerCase()
      : a === b;
  if (
    !actual ||
    actual.asset !== binding.asset ||
    actual.decimals !== binding.decimals ||
    !sameAddress(actual.payer, binding.payer) ||
    network !== binding.network
  ) {
    throw new Error(
      'Settlement asset, precision, payer or network does not match operator binding',
    );
  }
}
