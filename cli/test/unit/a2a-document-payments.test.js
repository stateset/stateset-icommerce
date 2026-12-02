import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { it } from 'node:test';
import { A2AStore } from '../../src/a2a/store.js';
import { createA2AService } from '../../src/a2a/index.js';
import { createAgentRuntime, makeCommerceProxy } from '../../src/a2a/agent-runtime.js';
import { documentFingerprint } from '../../src/a2a/document-money.js';
import { paymentRequestFingerprint } from '../../src/a2a/payment-money.js';
import {
  createAlwaysAcceptStrategy,
  createNegotiatorStrategy,
  createBestOfNStrategy,
} from '../../src/a2a/strategies.js';
import { compareMarketplaceQuotes } from '../../src/a2a/marketplace-money.js';

function fixture(t) {
  const store = new A2AStore(':memory:');
  const commerce = makeCommerceProxy(store);
  t.after(() => store.close());
  const buyer = createA2AService(commerce, { walletAddress: 'buyer' });
  const seller = createA2AService(commerce, { walletAddress: 'seller' });
  const runtime = (settle) => {
    const rt = createAgentRuntime({
      commerce,
      walletAddress: 'buyer',
      settlement: {
        chainId: 'base',
        hasSufficientFunds: async () => ({ sufficient: true }),
        settle,
      },
    });
    t.after(() => rt.destroy());
    return rt;
  };
  const request = (extra = {}) =>
    seller.requestPayment({ amount: '10', description: 'work', network: 'base', ...extra });
  const quote = async (extra = {}) => {
    const { quote } = await buyer.requestQuote({
      seller: 'seller',
      items: [{ description: 'work', quantity: 1 }],
      network: 'base',
    });
    await seller.provideQuote(quote.id, { total: '10', ...extra });
    return quote.id;
  };
  return { store, buyer, seller, runtime, request, quote };
}

it('requests and quotes persist large and high-precision money as exact strings', async (t) => {
  const f = fixture(t);
  const amount = '9007199254740993.000000000000000001';
  const { request } = await f.request({ asset: 'ETH', amount });
  assert.equal(request.amount, amount);
  assert.equal(f.store.getPaymentRequest(request.id).amount, '9007199254740993000000000000000001');
  const { quote } = await f.buyer.requestQuote({
    seller: 'seller',
    asset: 'ETH',
    items: [{ description: 'units', quantity: 3, unitPrice: '1.000000000000000001' }],
  });
  assert.equal(quote.total, '3.000000000000000003');
  assert.equal(f.store.getQuote(quote.id).items[0].unit_price, '1000000000000000001');
  const offered = await f.seller.provideQuote(quote.id, {
    total: amount,
    fees: '0.000000000000000001',
  });
  assert.equal(offered.quote.total, amount);
  assert.equal(offered.quote.subtotal, '9007199254740993');
});

it('a local attempt stays unpaid and a completed outcome projects exactly once', async (t) => {
  const f = fixture(t);
  const { request } = await f.request();
  const first = await f.buyer.payRequest(request.id);
  assert.equal(first.payment.status, 'pending');
  assert.equal(first.paymentPending, true);
  assert.equal(first.request.status, 'processing');
  assert.equal(first.request.amountPaid, '0');
  const replay = await f.buyer.payRequest(request.id);
  assert.equal(replay.payment.id, first.payment.id);
  assert.equal(f.store.listPayments().length, 1);
  f.store.updatePayment(first.payment.id, { status: 'completed', tx_hash: 'confirmed' });
  const completed = await f.buyer.payRequest(request.id);
  assert.equal(completed.request.amountPaid, '10');
  assert.equal(completed.request.fullyPaid, true);
  assert.deepEqual(f.store.getPaymentRequest(request.id).payment_ids, [first.payment.id]);
  assert.throws(
    () => f.store.updatePaymentRequest(request.id, { amount_paid: '999' }),
    /exceeds total|completed payment evidence/,
  );
});

it('partial attempts reserve the remaining document amount across concurrent callers', async (t) => {
  const f = fixture(t);
  const { request } = await f.request({ allowPartial: true, minimumAmount: '1' });
  const outcomes = await Promise.allSettled([
    f.buyer.payRequest(request.id, { amount: '7', idempotencyKey: 'one' }),
    f.buyer.payRequest(request.id, { amount: '7', idempotencyKey: 'two' }),
  ]);
  assert.equal(outcomes.filter((r) => r.status === 'fulfilled').length, 1);
  const first = outcomes.find((r) => r.status === 'fulfilled').value;
  const last = await f.buyer.payRequest(request.id, { amount: '3', idempotencyKey: 'last' });
  f.store.updatePayment(first.payment.id, { status: 'completed', tx_hash: 'tx-one' });
  f.store.updatePayment(last.payment.id, { status: 'completed', tx_hash: 'tx-last' });
  assert.equal(f.store.getPaymentRequest(request.id).amount_paid, '10000000');
  assert.equal(f.store.getPaymentRequest(request.id).status, 'paid');
  assert.equal(
    (await f.buyer.payRequest(request.id, { amount: '3', idempotencyKey: 'last' })).replayed,
    true,
  );
});

it('lost responses keep the request unpaid without issuing another transfer', async (t) => {
  const f = fixture(t);
  let attempts = 0;
  const runtime = f.runtime(async () => {
    attempts++;
    throw new Error('response lost');
  });
  const { request } = await f.request();
  await assert.rejects(runtime.payRequest(request.id), /response lost/);
  const replay = await runtime.payRequest(request.id);
  assert.equal(replay.payment.status, 'unknown');
  assert.equal(replay.request.amountPaid, '0');
  assert.equal(attempts, 1);
  f.store.updatePayment(replay.payment.id, { status: 'completed', tx_hash: 'verified' });
  assert.equal((await runtime.payRequest(request.id)).request.fullyPaid, true);
  assert.equal(attempts, 1);
});

it('quotes bind one payment and become accepted only after settlement', async (t) => {
  const f = fixture(t);
  const id = await f.quote();
  const result = await f.buyer.acceptQuote(id);
  assert.equal(result.quote.status, 'payment_pending');
  assert.throws(
    () => f.store.updateQuote(id, { total: '9000000', total_decimal: '9', subtotal: '9000000' }),
    /immutable/,
  );
  assert.throws(
    () => f.store.updateQuote(id, { status: 'accepted' }),
    /completed payment evidence/,
  );
  f.store.updatePayment(result.payment.id, { status: 'completed', tx_hash: 'confirmed' });
  const replay = await f.buyer.acceptQuote(id);
  assert.equal(replay.quote.status, 'accepted');
  assert.equal(replay.payment.id, result.payment.id);
  assert.equal(f.store.listPayments().length, 1);
});

it('document receipt failure rolls payment creation back', async (t) => {
  const f = fixture(t);
  const id = await f.quote();
  f.store.db.exec(
    "CREATE TRIGGER fail_document_receipt BEFORE INSERT ON a2a_document_payment_receipts BEGIN SELECT RAISE(ABORT,'document receipt unavailable'); END",
  );
  await assert.rejects(f.buyer.acceptQuote(id), /document receipt unavailable/);
  assert.equal(f.store.getQuote(id).status, 'quoted');
  assert.equal(f.store.listPayments().length, 0);
  assert.equal(
    f.store.db.prepare('SELECT COUNT(*) AS n FROM a2a_document_payment_links').get().n,
    0,
  );
});

it('changed document terms are refused before payment creation', async (t) => {
  const f = fixture(t);
  const id = await f.quote();
  const fingerprint = documentFingerprint('quote', f.store.getQuote(id));
  f.store.updateQuote(id, { terms: 'changed' });
  await assert.rejects(
    f.buyer.pay({
      to: 'seller',
      amount: '10',
      asset: 'USDC',
      network: 'base',
      referenceType: 'quote',
      referenceId: id,
      referenceFingerprint: fingerprint,
      idempotencyKey: 'stale',
    }),
    /terms changed/,
  );
  assert.equal(f.store.listPayments().length, 0);
});

it('completion, its receipt and its callback commit together and replay only once', async (t) => {
  const f = fixture(t);
  f.store.upsertWebhookConfig({
    agent_address: 'seller',
    endpoint_url: 'https://merchant.example/paid',
    secret: 'test-only-secret',
  });
  const { request } = await f.request({ callbackUrl: 'https://merchant.example/paid' });
  const attempt = await f.buyer.payRequest(request.id);
  f.store.db.exec(`CREATE TRIGGER reject_completion BEFORE INSERT ON a2a_document_payment_receipts
    WHEN NEW.action='reconcile' BEGIN SELECT RAISE(ABORT,'receipt unavailable'); END`);
  assert.throws(
    () => f.store.updatePayment(attempt.payment.id, { status: 'completed', tx_hash: 'confirmed' }),
    /receipt unavailable/,
  );
  assert.equal(f.store.getPayment(attempt.payment.id).status, 'pending');
  assert.equal(f.store.getPaymentRequest(request.id).amount_paid, '0');
  assert.equal(f.store.getNotificationLog(`payment-request:${request.id}:paid`), null);
  f.store.db.exec('DROP TRIGGER reject_completion');
  f.store.updatePayment(attempt.payment.id, { status: 'completed', tx_hash: 'confirmed' });
  const before = f.store.db
    .prepare('SELECT COUNT(*) AS n FROM a2a_document_payment_receipts')
    .get().n;
  f.store.updatePayment(attempt.payment.id, { status: 'completed', tx_hash: 'confirmed' });
  assert.equal(
    f.store.db.prepare('SELECT COUNT(*) AS n FROM a2a_document_payment_receipts').get().n,
    before,
  );
  const notification = f.store.getNotificationLog(`payment-request:${request.id}:paid`);
  assert.equal(notification.status, 'pending');
  const payload =
    typeof notification.payload === 'string'
      ? JSON.parse(notification.payload)
      : notification.payload;
  assert.equal(payload.total_paid, '10000000');
  assert.equal(payload.asset_decimals, 6);
  assert.equal(payload.notification_id, notification.id);
  assert.equal(
    notification.signature,
    createHmac('sha256', 'test-only-secret').update(notification.payload).digest('hex'),
  );
  // A completed notification may be pruned later. Replaying payment evidence
  // must not create another notification after that retention window.
  f.store.db.prepare('DELETE FROM a2a_notification_log WHERE id=?').run(notification.id);
  f.store.updatePayment(attempt.payment.id, { status: 'completed' });
  assert.equal(f.store.getNotificationLog(notification.id), null);
});

it('request policy is checked before reserving money and terminal attempts cannot reopen', async (t) => {
  const f = fixture(t);
  const { request } = await f.request({ from: 'buyer', allowPartial: true, minimumAmount: '2' });
  await assert.rejects(f.seller.payRequest(request.id), /designated payer/);
  await assert.rejects(f.buyer.payRequest(request.id, { amount: '2' }), /stable idempotencyKey/);
  await assert.rejects(
    f.buyer.payRequest(request.id, { amount: '1', idempotencyKey: 'too-small' }),
    /minimum/,
  );
  assert.equal(f.store.listPayments().length, 0);
  const failed = await f.buyer.payRequest(request.id, { amount: '10', idempotencyKey: 'declined' });
  f.store.updatePayment(failed.payment.id, { status: 'failed' });
  const paid = await f.buyer.payRequest(request.id, {
    amount: '10',
    idempotencyKey: 'replacement',
  });
  f.store.updatePayment(paid.payment.id, { status: 'completed', tx_hash: 'final' });
  assert.throws(
    () => f.store.updatePayment(failed.payment.id, { status: 'completed', tx_hash: 'late' }),
    /finalized payment/,
  );
  assert.throws(
    () => f.store.updatePayment(paid.payment.id, { status: 'failed' }),
    /finalized payment/,
  );
  assert.equal(f.store.getPaymentRequest(request.id).amount_paid, '10000000');
});

it('changed and missing committed payments refuse dispatch or reconciliation', async (t) => {
  const f = fixture(t);
  const id = await f.quote();
  const attempt = await f.buyer.acceptQuote(id);
  assert.throws(() => f.store.db.exec('DELETE FROM a2a_document_payment_links'), /immutable/);
  f.store.db
    .prepare('UPDATE a2a_payments SET recipient_address=? WHERE id=?')
    .run('intruder', attempt.payment.id);
  assert.throws(() => f.store.claimPayment(attempt.payment.id), /fingerprint mismatch/);
  assert.throws(
    () => f.store.updatePayment(attempt.payment.id, { status: 'completed', tx_hash: 'invalid' }),
    /commitment mismatch/,
  );
  // Recomputing the mutable row checksum cannot replace its immutable receipt.
  const changed = f.store.getPayment(attempt.payment.id);
  f.store.db
    .prepare('UPDATE a2a_payments SET request_fingerprint=? WHERE id=?')
    .run(paymentRequestFingerprint(changed), changed.id);
  assert.throws(() => f.store.claimPayment(changed.id), /commitment mismatch/);
  f.store.db.prepare('DELETE FROM a2a_payments WHERE id=?').run(attempt.payment.id);
  assert.throws(() => f.store.updateQuote(id, { status: 'fulfilled' }), /missing/);
});

it('quotes cannot be inserted as paid or fulfilled without a bound payment', (t) => {
  const f = fixture(t);
  for (const status of ['accepted', 'fulfilled', 'payment_pending']) {
    assert.throws(
      () =>
        f.store.createQuote({
          buyer_address: 'buyer',
          seller_address: 'seller',
          total: '1000000',
          total_decimal: '1',
          expires_at: '2099-01-01',
          status,
        }),
      /must start without payment/,
    );
  }
});

it('expiry blocks a pending dispatch but permits replay of an already completed quote', async (t) => {
  const f = fixture(t);
  const unpaidId = await f.quote();
  const unpaid = await f.buyer.acceptQuote(unpaidId);
  const paidId = await f.quote();
  const paid = await f.buyer.acceptQuote(paidId);
  f.store.updatePayment(paid.payment.id, { status: 'completed', tx_hash: 'before-expiry' });
  const later = Date.now() + 4 * 86400000;
  t.mock.method(Date, 'now', () => later);
  assert.throws(() => f.store.claimPayment(unpaid.payment.id), /expired or cancelled/);
  assert.equal(f.store.getPayment(unpaid.payment.id).status, 'pending');
  const replay = await f.buyer.acceptQuote(paidId);
  assert.equal(replay.payment.id, paid.payment.id);
  assert.equal(replay.quote.status, 'accepted');
});

it('strategy pricing distinguishes base units and preserves high precision and large amounts', () => {
  const seller = createAlwaysAcceptStrategy();
  assert.throws(
    () =>
      seller.evaluateIncomingQuote({
        items: [{ unitPrice: Number.MAX_SAFE_INTEGER + 1, quantity: 1 }],
      }),
    /Unsafe numeric amount/,
  );
  assert.equal(
    seller.evaluateIncomingQuote({
      asset_decimals: 8,
      items: [{ unit_price: '1', quantity: 3 }],
    }).total,
    '0.00000003',
  );
  const offer = createNegotiatorStrategy({ targetDiscount: '0.1' }).evaluateReceivedQuote(
    {
      total: '9007199254740993000001',
      total_decimal: '9007199254740993.000001',
      asset_decimals: 6,
    },
    {},
  );
  assert.equal(offer.total, '8106479329266893.700001');
  const best = createBestOfNStrategy();
  best.collectQuote('large', { id: 'expensive', total_decimal: '9007199254740993.000002' });
  best.collectQuote('large', { id: 'cheaper', total_decimal: '9007199254740993.000001' });
  assert.equal(best.selectBest('large').winner.id, 'cheaper');
});

it('marketplace ranking distinguishes neighboring large amounts for every criterion', () => {
  const response = (price) => ({
    quote: {
      total_decimal: price,
      created_at: '2026-01-01T00:00:00Z',
      quoted_at: '2026-01-01T00:00:01Z',
    },
    reputation: { average_score: 4 },
  });
  for (const criterion of ['cheapest', 'best_value', 'fastest'])
    assert.equal(
      compareMarketplaceQuotes(
        response('9007199254740993.000001'),
        response('9007199254740993.000002'),
        criterion,
      ),
      -1,
    );
});

it('a high-precision quote survives runtime dispatch and projects one confirmed payment', async (t) => {
  const f = fixture(t);
  const amount = '9007199254740993.000000000000000001';
  const { quote } = await f.buyer.requestQuote({
    seller: 'seller',
    asset: 'ETH',
    network: 'base',
    items: [{ description: 'work', quantity: 1 }],
  });
  await f.seller.provideQuote(quote.id, { total: amount });
  const calls = [];
  const rt = f.runtime(async (input) => {
    calls.push(input);
    return { success: true, txHash: 'precise' };
  });
  const result = await rt.acceptQuote(quote.id);
  assert.equal(calls[0].amount, amount);
  assert.equal(result.quote.status, 'accepted');
  assert.equal(result.payment.amount, amount);
  assert.equal((await rt.acceptQuote(quote.id)).payment.id, result.payment.id);
  assert.equal(calls.length, 1);
});
