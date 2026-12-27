import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

import {
  StripeAdapter,
  StripeLiveRail,
  StripeRailStore,
  loadStripeConfigFromEnv,
  computeSignature,
  centsToDecimal,
} from '../../src/adapters/stripe/index.js';
import {
  toMinorUnits,
  fromMinorUnits,
  fromSignedMinorUnits,
} from '../../src/tools/providers/money.js';
import { WebhookSource, WebhookServer, WebhookSourceTemplates } from '../../src/webhooks/server.js';
import { stripeHostOperations } from '../../src/kernel-host/provider-handler.js';

const require = createRequire(import.meta.url);
const { Commerce } = require('@stateset/embedded');

function makeSignedWebhook(eventObj, secret, timestamp = Math.floor(Date.now() / 1000)) {
  const rawBody = JSON.stringify(eventObj);
  const sig = computeSignature(rawBody, timestamp, secret);
  return { rawBody, signatureHeader: `t=${timestamp},v1=${sig}` };
}

function createMockStripeFetch() {
  const calls = [];
  const state = {
    intents: new Map(),
    refunds: new Map(),
    refundsByIdempotencyKey: new Map(),
    disputes: new Map(),
    seq: 1,
  };

  async function fetchImpl(url, options = {}) {
    const parsed = new URL(url);
    const params = new URLSearchParams(options.body || '');
    calls.push({
      method: options.method,
      path: parsed.pathname,
      headers: options.headers || {},
      body: Object.fromEntries(params.entries()),
    });

    const jsonResponse = (payload, status = 200) => ({
      ok: status >= 200 && status < 300,
      status,
      headers: new Map([['request-id', `req_mock_${state.seq++}`]]),
      async json() {
        return payload;
      },
    });

    // POST /v1/payment_intents
    if (options.method === 'POST' && parsed.pathname === '/v1/payment_intents') {
      const id = `pi_mock_${state.seq++}`;
      const amount = Number(params.get('amount'));
      const currency = params.get('currency') || 'usd';
      const captureMethod = params.get('capture_method') || 'automatic';
      const confirm = params.get('confirm') === 'true';
      const status = confirm
        ? captureMethod === 'manual'
          ? 'requires_capture'
          : 'succeeded'
        : 'requires_payment_method';
      const intent = {
        id,
        object: 'payment_intent',
        amount,
        amount_received: status === 'succeeded' ? amount : 0,
        currency,
        status,
        created: 1796083200, // 2026-12-01
        latest_charge:
          status === 'succeeded'
            ? {
                id: `ch_mock_${state.seq++}`,
                object: 'charge',
                amount,
                currency,
                balance_transaction: {
                  id: `txn_mock_${state.seq++}`,
                  amount,
                  fee: 320, // $3.20 fee
                  net: amount - 320,
                  currency,
                },
              }
            : null,
      };
      state.intents.set(id, intent);
      return jsonResponse(intent);
    }

    // POST /v1/payment_intents/:id/capture
    const captureMatch = parsed.pathname.match(/^\/v1\/payment_intents\/([^/]+)\/capture$/);
    if (options.method === 'POST' && captureMatch) {
      const id = decodeURIComponent(captureMatch[1]);
      const intent = state.intents.get(id);
      if (!intent) return jsonResponse({ error: { message: 'Not found' } }, 404);
      const captured = params.get('amount_to_capture')
        ? Number(params.get('amount_to_capture'))
        : intent.amount;
      intent.status = 'succeeded';
      intent.amount_received = captured;
      intent.latest_charge = {
        id: `ch_mock_${state.seq++}`,
        object: 'charge',
        amount: captured,
        currency: intent.currency,
        balance_transaction: {
          id: `txn_mock_${state.seq++}`,
          amount: captured,
          fee: 290, // $2.90 fee
          net: captured - 290,
          currency: intent.currency,
        },
      };
      return jsonResponse(intent);
    }

    // POST /v1/payment_intents/:id/cancel
    const cancelMatch = parsed.pathname.match(/^\/v1\/payment_intents\/([^/]+)\/cancel$/);
    if (options.method === 'POST' && cancelMatch) {
      const id = decodeURIComponent(cancelMatch[1]);
      const intent = state.intents.get(id);
      if (!intent) return jsonResponse({ error: { message: 'Not found' } }, 404);
      intent.status = 'canceled';
      return jsonResponse(intent);
    }

    // POST /v1/refunds
    if (options.method === 'POST' && parsed.pathname === '/v1/refunds') {
      const idemKey =
        options.headers?.['Idempotency-Key'] || options.headers?.['idempotency-key'] || null;
      if (idemKey && state.refundsByIdempotencyKey.has(idemKey)) {
        return jsonResponse(state.refundsByIdempotencyKey.get(idemKey));
      }
      const id = `re_mock_${state.seq++}`;
      const piId = params.get('payment_intent');
      const intent = state.intents.get(piId);
      const amount = params.get('amount') ? Number(params.get('amount')) : intent.amount;
      const refund = {
        id,
        object: 'refund',
        payment_intent: piId,
        amount,
        currency: intent?.currency || 'usd',
        status: 'succeeded',
        reason: params.get('reason') || 'requested_by_customer',
        created: 1796083200,
      };
      state.refunds.set(id, refund);
      if (idemKey) {
        state.refundsByIdempotencyKey.set(idemKey, refund);
      }
      return jsonResponse(refund);
    }

    // POST /v1/disputes/:id
    const disputeMatch = parsed.pathname.match(/^\/v1\/disputes\/([^/]+)$/);
    if (options.method === 'POST' && disputeMatch) {
      const id = decodeURIComponent(disputeMatch[1]);
      const dispute = {
        id,
        object: 'dispute',
        amount: 5000,
        currency: 'usd',
        status: 'under_review',
        reason: 'fraudulent',
        payment_intent: state.disputes.get(id)?.payment_intent || null,
        charge: state.disputes.get(id)?.charge || 'ch_mock_dispute',
        evidence_details: { due_by: 1797000000 },
      };
      state.disputes.set(id, dispute);
      return jsonResponse(dispute);
    }

    return jsonResponse(
      { error: { message: `Unhandled mock route: ${options.method} ${parsed.pathname}` } },
      404,
    );
  }

  return { fetchImpl, calls, state };
}

describe('Stripe operator env config & exact money conversions', () => {
  it('enforces operator-owned env keys and refuses live keys without allowLive', () => {
    assert.throws(() => loadStripeConfigFromEnv({}), /STRIPE_SECRET_KEY is required/);
    assert.throws(
      () => loadStripeConfigFromEnv({ STRIPE_SECRET_KEY: 'invalid_key' }),
      /must start with/,
    );
    assert.throws(
      () => loadStripeConfigFromEnv({ STRIPE_SECRET_KEY: 'sk_live_secret_123' }),
      /Refusing live Stripe key/,
    );

    const liveCfg = loadStripeConfigFromEnv(
      {
        STRIPE_SECRET_KEY: 'sk_live_secret_123',
        STRIPE_WEBHOOK_SECRET: 'whsec_live_123',
        STRIPE_ACCOUNT_ID: 'acct_123',
      },
      { allowLive: true, requireWebhookSecret: true },
    );
    assert.equal(liveCfg.mode, 'live');
    assert.equal(liveCfg.stripeAccountId, 'acct_123');

    const testCfg = loadStripeConfigFromEnv({
      STRIPE_SECRET_KEY: 'sk_test_123',
      STRIPE_WEBHOOK_SECRET: 'whsec_test_123',
    });
    assert.equal(testCfg.mode, 'test');
  });

  it('converts exact decimals to and from minor units across 0, 2, and 3 decimal currencies', () => {
    assert.equal(toMinorUnits('19.99', 'USD'), 1999);
    assert.equal(toMinorUnits('100.00', 'USD'), 10000);
    assert.equal(toMinorUnits('500', 'JPY'), 500);
    assert.equal(toMinorUnits('12.345', 'KWD'), 12345);
    assert.throws(() => toMinorUnits('19.999', 'USD'), /exceeds USD precision/);
    assert.throws(() => toMinorUnits('500.5', 'JPY'), /exceeds JPY precision/);

    assert.equal(fromMinorUnits(1999, 'USD'), '19.99');
    assert.equal(fromMinorUnits(500, 'JPY'), '500');
    assert.equal(fromMinorUnits(12345, 'KWD'), '12.345');
    assert.equal(fromSignedMinorUnits(-1500, 'USD'), '-15.00');

    assert.equal(centsToDecimal(500, 'JPY'), '500');
    assert.equal(centsToDecimal(12345, 'KWD'), '12.345');

    const adapter = new StripeAdapter();
    assert.deepEqual(
      adapter.mapFromStateSet('payment_intent', { amount: '19.99', currency: 'USD', id: 'o1' })
        .amount,
      1999,
    );
    assert.deepEqual(
      adapter.mapFromStateSet('payment_intent', { amount: '500', currency: 'JPY', id: 'o2' })
        .amount,
      500,
    );
  });
});

describe('WebhookSource fail-closed signature verification', () => {
  it('rejects requests when requireSignature is true and secret is null', async () => {
    const server = new WebhookServer({ port: 0, autoStart: false });
    const source = server.registerSource({
      ...WebhookSourceTemplates.stripe,
      secret: null,
    });
    assert.equal(source.requireSignature, true);
    assert.equal(source.verifySignature('{"type":"payment_intent.succeeded"}', ''), false);

    const req = {
      method: 'POST',
      url: '/webhooks/stripe',
      headers: { host: 'localhost:3000' },
      destroy() {},
      async *[Symbol.asyncIterator]() {
        yield Buffer.from('{"id":"evt_1","type":"payment_intent.succeeded","data":{"object":{}}}');
      },
    };
    const res = {
      statusCode: null,
      body: '',
      writeHead(code) {
        this.statusCode = code;
      },
      end(body) {
        this.body = body;
      },
    };
    await server.handleRequest(req, res);
    assert.equal(res.statusCode, 401);
  });

  it('still allows opt-in unsigned legacy sources when requireSignature is false', () => {
    const src = new WebhookSource({ name: 'legacy', path: '/wh', secret: null });
    assert.equal(src.verifySignature('body', ''), true);
  });
});

describe('StripeLiveRail end-to-end lifecycle + double-entry GL reconciliation', () => {
  it('runs authorize -> capture -> partial refund -> payout -> idempotent replay -> GL tie-out', async () => {
    const commerce = new Commerce(':memory:');
    const mock = createMockStripeFetch();
    const webhookSecret = 'whsec_test_rail_secret';

    const rail = new StripeLiveRail({
      commerce,
      config: {
        apiKey: 'sk_test_mock_key',
        webhookSecret,
        stripeAccountId: 'acct_test_1',
        fetchImpl: mock.fetchImpl,
      },
    });

    try {
      // 1. Authorize (manual capture)
      const auth = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        captureMethod: 'manual',
        confirm: true,
        paymentMethod: 'pm_card_visa',
        description: 'Order #1001',
        idempotencyKey: 'charge-1001',
        entryDate: '2026-12-01',
      });
      assert.equal(auth.replayed, false);
      assert.equal(auth.paymentIntent.status, 'requires_capture');
      assert.equal(auth.payment.status, 'processing');
      assert.equal(auth.payment.externalId, auth.paymentIntent.id);
      assert.equal(auth.glEntry, null); // Not yet captured

      // Verify Stripe-Account, Stripe-Version, and Idempotency-Key headers were sent
      assert.equal(mock.calls[0].headers['Idempotency-Key'], 'charge-1001');
      assert.equal(mock.calls[0].headers['Stripe-Account'], 'acct_test_1');
      assert.ok(mock.calls[0].headers['Stripe-Version']);

      // Identical retry replays stored result without issuing another HTTP call
      const authReplay = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        captureMethod: 'manual',
        confirm: true,
        paymentMethod: 'pm_card_visa',
        description: 'Order #1001',
        idempotencyKey: 'charge-1001',
        entryDate: '2026-12-01',
      });
      assert.equal(authReplay.replayed, true);
      assert.equal(mock.calls.length, 1);

      // Conflicting params on the same idempotency key must throw
      await assert.rejects(
        () =>
          rail.createCharge({
            amount: '200.00',
            currency: 'USD',
            captureMethod: 'manual',
            confirm: true,
            paymentMethod: 'pm_card_visa',
            description: 'Order #1001',
            idempotencyKey: 'charge-1001',
          }),
        /Idempotency key conflict/,
      );

      // 2. Capture authorized PaymentIntent ($100.00 gross, $2.90 fee -> $97.10 clearing)
      const captured = await rail.captureCharge({
        paymentIntentId: auth.paymentIntent.id,
        idempotencyKey: 'capture-1001',
        entryDate: '2026-12-01',
      });
      assert.equal(captured.payment.status, 'completed');
      assert.ok(captured.glEntry);
      assert.equal(captured.glEntry.totalDebits, '100.00');
      assert.equal(captured.glEntry.totalCredits, '100.00');

      // 3. Partial refund ($25.00)
      const refunded = await rail.refundCharge({
        paymentIntentId: auth.paymentIntent.id,
        amount: '25.00',
        reason: 'requested_by_customer',
        idempotencyKey: 'refund-1001-a',
        entryDate: '2026-12-01',
      });
      assert.equal(refunded.refund.status, 'completed');
      assert.equal(refunded.payment.status, 'partially_refunded');
      assert.equal(refunded.payment.amountRefundedExact, '25.00');
      assert.ok(refunded.glEntry);

      // 4. Bank payout webhook ($72.10 = $97.10 net - $25.00 refund)
      const payoutEvt = {
        id: 'evt_payout_1001',
        type: 'payout.paid',
        created: 1796083200,
        data: {
          object: {
            id: 'po_1001',
            amount: 7210,
            currency: 'usd',
            arrival_date: 1796083200,
          },
        },
      };
      const signedPayout = makeSignedWebhook(payoutEvt, webhookSecret);
      const payoutRes = await rail.processWebhook(
        signedPayout.rawBody,
        signedPayout.signatureHeader,
      );
      assert.equal(payoutRes.duplicate, false);
      assert.equal(payoutRes.result.action, 'payout_settled');

      // Duplicate webhook replay must NOT double-post
      const payoutReplay = await rail.processWebhook(
        signedPayout.rawBody,
        signedPayout.signatureHeader,
      );
      assert.equal(payoutReplay.duplicate, true);
      const webhook = stripeHostOperations(rail).ingest_payment_provider_webhook;
      const args = {
        eventType: payoutEvt.type,
        eventId: payoutEvt.id,
        payload: { rawBody: signedPayout.rawBody, signature: signedPayout.signatureHeader },
      };
      assert.equal((await webhook({ args, commandId: 'webhook-retry' })).reference, payoutEvt.id);
      await assert.rejects(webhook({ args: { ...args, eventType: 'charge.refunded' } }), /scope/);
      await assert.rejects(
        webhook({ args: { ...args, payload: { ...args.payload, signature: 'unverified' } } }),
        /signature/,
      );

      // Tampered payload with same event ID must throw conflict
      const tampered = makeSignedWebhook(
        { ...payoutEvt, data: { object: { ...payoutEvt.data.object, amount: 9999 } } },
        webhookSecret,
      );
      await assert.rejects(
        () => rail.processWebhook(tampered.rawBody, tampered.signatureHeader),
        /Stripe webhook conflict/,
      );

      // 5. Reconcile subledger against General Ledger
      const recon = await rail.reconcile({ asOfDate: '2026-12-31', currency: 'USD' });
      assert.equal(recon.reconciled, true);
      assert.equal(recon.trialBalance.isBalanced, true);
      assert.equal(recon.glBalances.CASH, '72.10');
      assert.equal(recon.glBalances.CLEARING, '0.00');
      assert.equal(recon.glBalances.PROCESSING_FEES, '2.90');
      assert.equal(recon.glBalances.REVENUE, '100.00');
      assert.equal(recon.variances.revenue, '0.00');
      assert.equal(recon.variances.refunds, '0.00');
      assert.equal(recon.variances.disputeHold, '0.00');

      // 6. Cancel an uncaptured PaymentIntent
      const uncaptured = await rail.createCharge({
        amount: '40.00',
        currency: 'USD',
        captureMethod: 'manual',
        confirm: false,
        idempotencyKey: 'charge-cancel-1',
      });
      const cancelled = await rail.cancelCharge({
        paymentIntentId: uncaptured.paymentIntent.id,
        idempotencyKey: 'cancel-1',
      });
      assert.equal(cancelled.payment.status, 'cancelled');
    } finally {
      rail.close();
    }
  });

  it('handles full dispute won and lost lifecycles with fail-closed webhook security and GL tie-out', async () => {
    const commerce = new Commerce(':memory:');
    const mock = createMockStripeFetch();
    const webhookSecret = 'whsec_test_dispute_secret';

    const rail = new StripeLiveRail({
      commerce,
      config: {
        apiKey: 'sk_test_mock_key',
        webhookSecret,
        fetchImpl: mock.fetchImpl,
      },
    });

    try {
      // Fail-closed: reject bad signature & stale timestamp
      const badSig = makeSignedWebhook(
        { id: 'evt_bad', type: 'payout.paid', data: { object: {} } },
        'whsec_wrong',
      );
      await assert.rejects(
        () => rail.processWebhook(badSig.rawBody, badSig.signatureHeader),
        /Invalid Stripe webhook signature/,
      );
      const stale = makeSignedWebhook(
        { id: 'evt_stale', type: 'payout.paid', data: { object: {} } },
        webhookSecret,
        Math.floor(Date.now() / 1000) - 600,
      );
      await assert.rejects(
        () => rail.processWebhook(stale.rawBody, stale.signatureHeader),
        /Timestamp outside tolerance/,
      );

      // Two immediate captures ($100.00 each, $3.20 fee each)
      const charge1 = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        confirm: true,
        paymentMethod: 'pm_card_visa',
        idempotencyKey: 'disp-charge-1',
        entryDate: '2026-12-01',
      });
      const charge2 = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        confirm: true,
        paymentMethod: 'pm_card_visa',
        idempotencyKey: 'disp-charge-2',
        entryDate: '2026-12-01',
      });

      // --- Dispute 1: WON (created -> funds_withdrawn + $15 fee -> submit evidence -> reinstated -> closed won) ---
      const d1Created = makeSignedWebhook(
        {
          id: 'evt_d1_created',
          type: 'charge.dispute.created',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_won_1',
              payment_intent: charge1.paymentIntent.id,
              charge: 'ch_1',
              amount: 5000,
              currency: 'usd',
              status: 'needs_response',
              reason: 'fraudulent',
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d1Created.rawBody, d1Created.signatureHeader);
      assert.equal((await commerce.payments.get(charge1.payment.id)).status, 'disputed');

      const d1Withdrawn = makeSignedWebhook(
        {
          id: 'evt_d1_withdrawn',
          type: 'charge.dispute.funds_withdrawn',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_won_1',
              payment_intent: charge1.paymentIntent.id,
              charge: 'ch_1',
              amount: 5000,
              currency: 'usd',
              status: 'needs_response',
              balance_transactions: [{ id: 'txn_d1_w', amount: -5000, fee: 1500 }],
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d1Withdrawn.rawBody, d1Withdrawn.signatureHeader);

      // Mid-dispute reconciliation: $50.00 sitting in Dispute Hold asset
      const midRecon = await rail.reconcile({ asOfDate: '2026-12-31' });
      assert.equal(midRecon.reconciled, true);
      assert.equal(midRecon.glBalances.DISPUTE_HOLD, '50.00');
      assert.equal(midRecon.glBalances.CHARGEBACK_LOSS, '15.00');

      // Submit evidence via Stripe API
      const evRes = await rail.submitDisputeEvidence({
        disputeId: 'dp_won_1',
        evidence: { product_description: 'Signed delivery proof' },
        submit: true,
        idempotencyKey: 'ev-dp-won-1',
      });
      assert.equal(evRes.dispute.status, 'under_review');

      // Reinstated + closed won
      const d1Reinstated = makeSignedWebhook(
        {
          id: 'evt_d1_reinstated',
          type: 'charge.dispute.funds_reinstated',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_won_1',
              payment_intent: charge1.paymentIntent.id,
              amount: 5000,
              currency: 'usd',
              status: 'won',
              balance_transactions: [{ id: 'txn_d1_r', amount: 5000, fee: -1500 }],
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d1Reinstated.rawBody, d1Reinstated.signatureHeader);

      const d1Closed = makeSignedWebhook(
        {
          id: 'evt_d1_closed',
          type: 'charge.dispute.closed',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_won_1',
              payment_intent: charge1.paymentIntent.id,
              amount: 5000,
              currency: 'usd',
              status: 'won',
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d1Closed.rawBody, d1Closed.signatureHeader);
      assert.equal((await commerce.payments.get(charge1.payment.id)).status, 'completed');

      // --- Dispute 2: LOST (created -> funds_withdrawn -> closed lost) ---
      const d2Withdrawn = makeSignedWebhook(
        {
          id: 'evt_d2_withdrawn',
          type: 'charge.dispute.funds_withdrawn',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_lost_2',
              payment_intent: charge2.paymentIntent.id,
              charge: 'ch_2',
              amount: 3000,
              currency: 'usd',
              status: 'needs_response',
              balance_transactions: [{ id: 'txn_d2_w', amount: -3000, fee: 1500 }],
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d2Withdrawn.rawBody, d2Withdrawn.signatureHeader);

      const d2Lost = makeSignedWebhook(
        {
          id: 'evt_d2_lost',
          type: 'charge.dispute.closed',
          created: 1796083200,
          data: {
            object: {
              id: 'dp_lost_2',
              payment_intent: charge2.paymentIntent.id,
              amount: 3000,
              currency: 'usd',
              status: 'lost',
            },
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(d2Lost.rawBody, d2Lost.signatureHeader);

      // Final GL tie-out: Dispute Hold is $0.00, Chargeback Losses = $30 principal + $15 fee = $45.00
      const finalRecon = await rail.reconcile({ asOfDate: '2026-12-31' });
      assert.equal(finalRecon.reconciled, true);
      assert.equal(finalRecon.trialBalance.isBalanced, true);
      assert.equal(finalRecon.glBalances.DISPUTE_HOLD, '0.00');
      assert.equal(finalRecon.glBalances.CHARGEBACK_LOSS, '45.00');
      assert.equal(finalRecon.glBalances.REVENUE, '200.00');
      assert.equal(finalRecon.glBalances.PROCESSING_FEES, '6.40');
      assert.equal(finalRecon.variances.revenue, '0.00');
      assert.equal(finalRecon.variances.disputeHold, '0.00');
    } finally {
      rail.close();
    }
  });

  it('persists durable webhook inbox across StripeRailStore restarts', () => {
    const store = new StripeRailStore(':memory:');
    try {
      const claim1 = store.claimWebhookEvent({
        eventId: 'evt_persist_1',
        eventType: 'payment_intent.succeeded',
        payloadHash: 'abc123',
      });
      assert.equal(claim1.claimed, true);
      store.completeWebhookEvent('evt_persist_1', { ok: true });

      const claim2 = store.claimWebhookEvent({
        eventId: 'evt_persist_1',
        eventType: 'payment_intent.succeeded',
        payloadHash: 'abc123',
      });
      assert.equal(claim2.claimed, false);
      assert.equal(claim2.duplicate, true);
      assert.deepEqual(claim2.result, { ok: true });
    } finally {
      store.close();
    }
  });

  it('records exact scoped payout items once across pagination and rejects overlapping batches', async () => {
    const store = new StripeRailStore(':memory:');
    const adapter = {
      config: { stripeAccountId: 'acct_test' },
      retrievePayout: async (id) => ({
        id,
        status: 'paid',
        currency: 'usd',
        arrival_date: 1796083200,
      }),
      async listBalanceTransactions(params) {
        assert.equal(params.payout, 'po_sample');
        assert.deepEqual(params.expand, ['data.source']);
        const second = Boolean(params.starting_after);
        return {
          has_more: !second,
          data: [
            {
              id: second ? 'txn_2' : 'txn_1',
              net: second ? -123 : 1045,
              currency: 'usd',
              source: { payment_intent: second ? 'pi_2' : 'pi_1' },
            },
          ],
        };
      },
    };
    try {
      const settle = stripeHostOperations({ store, adapter }).create_payment_settlement_batch;
      const args = { providerId: 'stripe', payoutReference: 'po_sample' };
      const first = await settle({ args });
      assert.equal(first.result.totalSettledAmount, '9.22');
      assert.equal(first.result.count, 2);
      assert.deepEqual(await settle({ args }), first);
      await assert.rejects(settle({ args: { ...args, intentIds: ['pi_other'] } }), /matching/);
      await assert.rejects(settle({ args: { ...args, intentIds: ['pi_1'] } }), /unique/i);
      assert.equal(
        store.db.prepare('SELECT COUNT(*) AS n FROM kernel_stripe_settlement_batches').get().n,
        1,
      );
      assert.equal(
        store.db.prepare('SELECT COUNT(*) AS n FROM kernel_stripe_settlement_items').get().n,
        2,
      );
    } finally {
      store.close();
    }
  });

  it('replays omitted-amount full refund and recovers interrupted refund without conflict', async () => {
    const commerce = new Commerce(':memory:');
    const { fetchImpl, calls } = createMockStripeFetch();
    const rail = new StripeLiveRail({
      commerce,
      config: {
        apiKey: 'sk_test_refund_recovery',
        webhookSecret: 'whsec_test_refund_recovery',
        fetchImpl,
      },
      autoReconcileGl: false,
    });

    try {
      const customer = await commerce.customers.create({
        email: 'refund-recovery@example.com',
        firstName: 'Grace',
        lastName: 'Hopper',
      });
      const order = await commerce.orders.create({
        customerId: customer.id,
        currency: 'USD',
        items: [
          {
            productId: '00000000-0000-4000-8000-000000000120',
            sku: 'RECOVERY-120',
            name: 'Item 120',
            quantity: 1,
            unitPrice: 120,
          },
        ],
      });

      // 1. Charge $120.00
      const charge = await rail.createCharge({
        orderId: order.id,
        customerId: customer.id,
        amount: '120.00',
        currency: 'USD',
        confirm: true,
        paymentMethod: 'pm_card_visa',
        idempotencyKey: 'charge-120-recovery',
      });
      const paymentIntentId = charge.paymentIntent.id;
      const callsBeforeRefund = calls.length;

      // 2. Full refund with OMITTED amount (`amount` not provided)
      const firstRefund = await rail.refundCharge({
        paymentIntentId,
        reason: 'requested_by_customer',
        idempotencyKey: 'refund-120-omitted',
      });
      assert.equal(firstRefund.replayed, false);
      assert.equal(firstRefund.stripeRefund.amount, 12000);
      assert.equal(calls.length, callsBeforeRefund + 1);

      // 3. Retry with OMITTED amount + same idempotencyKey -> clean replay, zero extra Stripe calls
      const replayedOmitted = await rail.refundCharge({
        paymentIntentId,
        reason: 'requested_by_customer',
        idempotencyKey: 'refund-120-omitted',
      });
      assert.equal(replayedOmitted.replayed, true);
      assert.equal(replayedOmitted.stripeRefund.id, firstRefund.stripeRefund.id);
      assert.equal(calls.length, callsBeforeRefund + 1);

      // 4. Retry with explicit matching '120.00' + same idempotencyKey -> clean replay
      const replayedExplicit = await rail.refundCharge({
        paymentIntentId,
        amount: '120.00',
        reason: 'requested_by_customer',
        idempotencyKey: 'refund-120-omitted',
      });
      assert.equal(replayedExplicit.replayed, true);
      assert.equal(replayedExplicit.stripeRefund.id, firstRefund.stripeRefund.id);

      // 5. Retry with conflicting explicit amount '50.00' -> idempotency conflict
      await assert.rejects(
        rail.refundCharge({
          paymentIntentId,
          amount: '50.00',
          reason: 'requested_by_customer',
          idempotencyKey: 'refund-120-omitted',
        }),
        /Idempotency key conflict/,
      );

      // 6. Simulate interrupted operation (marked failed after local payment was already refunded)
      // Retrying with omitted amount must reuse saved resolvedAmount ('120.00'), not recalculate 0.00.
      rail.store.failOperation('refund-120-omitted', 'simulated crash before completeOperation');
      const recovered = await rail.refundCharge({
        paymentIntentId,
        reason: 'requested_by_customer',
        idempotencyKey: 'refund-120-omitted',
      });
      assert.equal(recovered.replayed, false);
      assert.equal(recovered.stripeRefund.amount, 12000);
    } finally {
      rail.close();
    }
  });
});
