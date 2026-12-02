import { documentFingerprint } from '../../src/a2a/document-money.js';

/** Historical analytics fixtures still use the real payment projection. */
export function createDocumentQuote(store, input) {
  const completed = ['accepted', 'fulfilled'].includes(input.status);
  const quote = store.createQuote(
    completed
      ? {
          ...input,
          status: 'quoted',
          payment_id: null,
          accepted_at: null,
          fulfilled_at: null,
        }
      : input,
  );
  if (!completed) return quote;
  const payment = store.createPayment({
    sender_address: quote.buyer_address,
    recipient_address: quote.seller_address,
    amount: quote.total,
    amount_decimal: quote.total_decimal,
    asset: quote.asset,
    network: quote.accepted_networks[0],
    reference_type: 'quote',
    reference_id: quote.id,
    reference_fingerprint: documentFingerprint('quote', quote),
  });
  store.updatePayment(payment.id, { status: 'completed', tx_hash: `fixture-${payment.id}` });
  return store.updateQuote(quote.id, { status: input.status, fulfilled_at: input.fulfilled_at });
}
