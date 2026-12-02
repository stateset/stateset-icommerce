import {
  normalizeRequestMoney,
  normalizeQuoteMoney,
  documentFingerprint,
} from './document-money.js';
import { toSmallestUnitExact, fromSmallestUnitExact } from './assets.js';

/** Shared by the direct service and settlement runtime. Payment persistence
 * binds and projects the document atomically; this layer never increments paid totals. */
export async function payDocument({ commerce, walletAddress, pay, type, id, options = {} }) {
  const store = commerce.a2a();
  const original = type === 'quote' ? await store.getQuote(id) : await store.getPaymentRequest(id);
  if (!original)
    throw new Error(type === 'quote' ? 'Quote not found' : 'Payment request not found');
  const row = type === 'quote' ? normalizeQuoteMoney(original) : normalizeRequestMoney(original);
  const payer = type === 'quote' ? row.buyer_address : row.payer_address;
  if (payer && payer !== walletAddress)
    throw new Error(
      type === 'quote'
        ? 'Only the buyer can accept a quote'
        : 'Only the designated payer can pay this request',
    );
  const explicitAmount = options.amount !== undefined && options.amount !== null;
  if (type === 'payment_request' && explicitAmount && !options.idempotencyKey)
    throw new Error('Partial payments require a stable idempotencyKey');
  const key = options.idempotencyKey || `a2a-${type}:${id}:${walletAddress}`;
  const existing = await store.getPaymentByIdempotencyKey?.(key);
  if (
    existing &&
    (existing.reference_type !== type ||
      existing.reference_id !== id ||
      existing.sender_address !== walletAddress)
  )
    throw new Error('Payment idempotency key is bound to a different document');
  if (!existing) {
    const allowed = type === 'quote' ? ['quoted'] : ['pending', 'processing'];
    if (!allowed.includes(row.status))
      throw new Error(`Cannot pay ${type} in status: ${row.status}`);
    if (!Number.isFinite(Date.parse(row.expires_at)) || Date.parse(row.expires_at) <= Date.now())
      throw new Error(type === 'quote' ? 'Quote has expired' : 'Payment request has expired');
  }
  const units = explicitAmount
    ? toSmallestUnitExact(options.amount, row.asset_decimals)
    : existing
      ? BigInt(existing.amount)
      : type === 'quote'
        ? BigInt(row.total)
        : BigInt(row.amount) - BigInt(row.amount_paid);
  if (units <= 0n) throw new Error('Invalid payment amount');
  if (type === 'payment_request' && !row.allow_partial && units !== BigInt(row.amount))
    throw new Error('Partial payments not allowed for this request');
  const metadata = row.metadata ? JSON.parse(row.metadata) : {};
  const recipient = type === 'quote' ? row.seller_address : row.requester_address;
  const recipientId = type === 'quote' ? row.seller_agent_id : row.requester_agent_id;
  const paymentAddress =
    type === 'quote' ? metadata.seller_payment_address : metadata.requester_payment_address;
  const result = await pay({
    to: recipientId
      ? { id: recipientId, wallet_address: recipient, paymentAddress }
      : paymentAddress || recipient,
    amount: fromSmallestUnitExact(units, row.asset_decimals),
    asset: row.asset,
    network: row.accepted_networks[0],
    memo: type === 'quote' ? `Payment for quote ${id}` : `Payment for: ${row.description}`,
    referenceType: type,
    referenceId: id,
    referenceFingerprint: documentFingerprint(type, row),
    idempotencyKey: key,
    eventContext: type === 'quote' ? { quoteId: id } : { requestId: id },
  });
  const current = type === 'quote' ? await store.getQuote(id) : await store.getPaymentRequest(id);
  const base = {
    ...result,
    paymentPending: !['completed', 'failed'].includes(result.payment?.status),
    reconciliationRequired: Boolean(result.reconciliationRequired),
  };
  return type === 'quote'
    ? {
        ...base,
        quote: {
          id,
          status: current.status,
          total: row.total_decimal,
          asset: row.asset,
          network: row.accepted_networks[0],
        },
      }
    : {
        ...base,
        request: {
          id,
          status: current.status,
          amountPaid: fromSmallestUnitExact(current.amount_paid, row.asset_decimals),
          amountRemaining: fromSmallestUnitExact(
            BigInt(row.amount) - BigInt(current.amount_paid),
            row.asset_decimals,
          ),
          fullyPaid: current.status === 'paid',
        },
      };
}
