import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

import {
  CheckoutComLiveRail,
  loadCheckoutComConfigFromEnv,
  computeCheckoutComSignature,
} from '../../src/adapters/checkout-com/index.js';

const require = createRequire(import.meta.url);
const { Commerce } = require('@stateset/embedded');

function makeSignedCkoWebhook(eventObj, secret) {
  const rawBody = JSON.stringify(eventObj);
  const signatureHeader = computeCheckoutComSignature(rawBody, secret);
  return { rawBody, signatureHeader };
}

function createMockCkoFetch() {
  const calls = [];
  let seq = 1;

  async function fetchImpl(url, options = {}) {
    const parsed = new URL(url);
    const body = options.body ? JSON.parse(options.body) : null;
    calls.push({ method: options.method, path: parsed.pathname, headers: options.headers, body });

    const reply = (payload, status = 201) => ({
      ok: status >= 200 && status < 300,
      status,
      headers: new Headers({ 'cko-request-id': `req_${seq++}` }),
      text: async () => JSON.stringify(payload),
    });

    if (options.method === 'POST' && parsed.pathname === '/payments') {
      const id = `pay_cko_${seq++}`;
      return reply({
        id,
        action_id: `act_auth_${seq++}`,
        status: body.capture ? 'Captured' : 'Authorized',
        approved: true,
        amount: body.amount,
        currency: body.currency,
        processed_on: '2026-12-01T12:00:00Z',
      });
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/captures')) {
      return reply({ action_id: `act_cap_${seq++}`, reference: body.reference }, 202);
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/refunds')) {
      return reply({ action_id: `act_ref_${seq++}`, reference: body.reference }, 202);
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/voids')) {
      return reply({ action_id: `act_void_${seq++}`, reference: body.reference }, 202);
    }
    return reply({ error_type: 'not_found' }, 404);
  }

  return { fetchImpl, calls };
}

describe('CheckoutComLiveRail operator env config', () => {
  it('refuses missing secret and refuses live keys without explicit allowLive', () => {
    assert.throws(() => loadCheckoutComConfigFromEnv({}), /CHECKOUT_COM_SECRET_KEY is required/);
    assert.throws(
      () => loadCheckoutComConfigFromEnv({ CHECKOUT_COM_SECRET_KEY: 'sk_live_prod_123' }),
      /Refusing live Checkout.com credentials/,
    );
    const live = loadCheckoutComConfigFromEnv(
      {
        CHECKOUT_COM_SECRET_KEY: 'sk_live_prod_123',
        CHECKOUT_COM_WEBHOOK_SECRET: 'cko_whsec_live',
        CHECKOUT_COM_PROCESSING_CHANNEL_ID: 'pc_live_1',
      },
      { allowLive: true, requireWebhookSecret: true },
    );
    assert.equal(live.mode, 'live');
    assert.equal(live.sandbox, false);
    assert.equal(live.processingChannelId, 'pc_live_1');

    const sandbox = loadCheckoutComConfigFromEnv({
      CHECKOUT_COM_SECRET_KEY: 'sk_sbox_test_123',
      CHECKOUT_COM_WEBHOOK_SECRET: 'cko_whsec_test',
    });
    assert.equal(sandbox.mode, 'sandbox');
    assert.equal(sandbox.sandbox, true);
  });
});

describe('CheckoutComLiveRail end-to-end lifecycle + double-entry GL reconciliation', () => {
  it('runs authorize -> capture webhook -> partial refund webhook -> dispute -> payout -> GL tie-out', async () => {
    const commerce = new Commerce(':memory:');
    const mock = createMockCkoFetch();
    const webhookSecret = 'cko_whsec_rail_secret_123';

    const rail = new CheckoutComLiveRail({
      commerce,
      config: {
        secretKey: 'sk_sbox_mock_key',
        webhookSecret,
        processingChannelId: 'pc_test_1',
        sandbox: true,
        fetchImpl: mock.fetchImpl,
      },
    });

    try {
      // 1. Authorize (manual capture)
      const auth = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        token: 'tok_visa_1',
        capture: false,
        description: 'Order #2001',
        idempotencyKey: 'cko-charge-2001',
      });
      assert.equal(auth.replayed, false);
      assert.equal(auth.payment.status, 'processing');
      assert.equal(auth.glEntry, null);

      // Idempotent replay does not call Checkout.com twice
      const authReplay = await rail.createCharge({
        amount: '100.00',
        currency: 'USD',
        token: 'tok_visa_1',
        capture: false,
        description: 'Order #2001',
        idempotencyKey: 'cko-charge-2001',
      });
      assert.equal(authReplay.replayed, true);
      assert.equal(mock.calls.length, 1);

      // Parameter mismatch on same idempotencyKey throws conflict
      await assert.rejects(
        () =>
          rail.createCharge({
            amount: '99.00',
            currency: 'USD',
            token: 'tok_visa_1',
            capture: false,
            idempotencyKey: 'cko-charge-2001',
          }),
        /Idempotency key conflict/,
      );

      // 2. Request async capture (202), then receive signed payment_captured webhook
      await rail.captureCharge({
        paymentId: auth.ckoPayment.id,
        idempotencyKey: 'cko-cap-2001',
      });

      const captureEvent = makeSignedCkoWebhook(
        {
          id: 'evt_cko_cap_1',
          type: 'payment_captured',
          created_on: '2026-12-01T12:05:00Z',
          data: {
            id: auth.ckoPayment.id,
            action_id: 'act_cap_confirmed',
            amount: 10000,
            fee_amount: 290,
            currency: 'USD',
            processed_on: '2026-12-01T12:05:00Z',
          },
        },
        webhookSecret,
      );
      const capOutcome = await rail.processWebhook(
        captureEvent.rawBody,
        captureEvent.signatureHeader,
      );
      assert.equal(capOutcome.action, 'captured');
      assert.equal(capOutcome.duplicate, false);
      assert.ok(capOutcome.glEntryId);

      // Duplicate webhook replay is idempotent
      const capReplay = await rail.processWebhook(
        captureEvent.rawBody,
        captureEvent.signatureHeader,
      );
      assert.equal(capReplay.duplicate, true);

      // Invalid signature is rejected fail-closed with 401
      await assert.rejects(
        () => rail.processWebhook(captureEvent.rawBody, '0'.repeat(64)),
        (err) => err.statusCode === 401,
      );

      // Same event ID with tampered payload raises 409 conflict
      const tamperedCapture = makeSignedCkoWebhook(
        {
          id: 'evt_cko_cap_1',
          type: 'payment_captured',
          created_on: '2026-12-01T12:05:00Z',
          data: { id: auth.ckoPayment.id, amount: 9000, currency: 'USD' },
        },
        webhookSecret,
      );
      await assert.rejects(
        () => rail.processWebhook(tamperedCapture.rawBody, tamperedCapture.signatureHeader),
        (err) => err.statusCode === 409,
      );

      // 3. Partial refund ($25.00) via API + signed payment_refunded webhook
      const refInit = await rail.refundCharge({
        paymentId: auth.ckoPayment.id,
        amount: '25.00',
        reason: 'Partial return',
        idempotencyKey: 'cko-ref-2001',
      });
      const refundEvent = makeSignedCkoWebhook(
        {
          id: 'evt_cko_ref_1',
          type: 'payment_refunded',
          created_on: '2026-12-02T10:00:00Z',
          data: {
            id: auth.ckoPayment.id,
            action_id: refInit.ckoRefund.action_id,
            amount: 2500,
            currency: 'USD',
            processed_on: '2026-12-02T10:00:00Z',
          },
        },
        webhookSecret,
      );
      const refOutcome = await rail.processWebhook(
        refundEvent.rawBody,
        refundEvent.signatureHeader,
      );
      assert.equal(refOutcome.action, 'refunded');
      assert.ok(refOutcome.glEntryId);

      // 4. Dispute received ($10.00 hold) then won (reinstated)
      const dispOpen = makeSignedCkoWebhook(
        {
          id: 'evt_cko_disp_1',
          type: 'dispute_received',
          created_on: '2026-12-03T10:00:00Z',
          data: {
            id: 'dsp_cko_1',
            payment_id: auth.ckoPayment.id,
            amount: 1000,
            currency: 'USD',
            reason_code: 'fraudulent',
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(dispOpen.rawBody, dispOpen.signatureHeader);

      const dispWon = makeSignedCkoWebhook(
        {
          id: 'evt_cko_disp_2',
          type: 'dispute_won',
          created_on: '2026-12-04T10:00:00Z',
          data: {
            id: 'dsp_cko_1',
            payment_id: auth.ckoPayment.id,
            amount: 1000,
            currency: 'USD',
          },
        },
        webhookSecret,
      );
      await rail.processWebhook(dispWon.rawBody, dispWon.signatureHeader);

      // 5. Payout net clearing ($100.00 - $2.90 fee - $25.00 refund = $72.10)
      const payoutEvent = makeSignedCkoWebhook(
        {
          id: 'evt_cko_po_1',
          type: 'payout_paid',
          created_on: '2026-12-05T10:00:00Z',
          data: { id: 'po_cko_1', amount: 7210, currency: 'USD' },
        },
        webhookSecret,
      );
      await rail.processWebhook(payoutEvent.rawBody, payoutEvent.signatureHeader);

      // 6. Full subledger <-> General Ledger tie-out
      const report = await rail.reconcile({ asOfDate: '2026-12-31', currency: 'USD' });
      assert.equal(report.reconciled, true, JSON.stringify(report));
      assert.equal(report.trialBalance.isBalanced, true);
      assert.equal(report.glBalances.CASH, '72.10');
      assert.equal(report.glBalances.CLEARING, '0.00');
      assert.equal(report.glBalances.DISPUTE_HOLD, '0.00');
      assert.equal(report.glBalances.PROCESSING_FEES, '2.90');
      assert.equal(report.glBalances.REVENUE, '100.00');
      assert.equal(report.subledger.settledGross, '100.00');
      assert.equal(report.subledger.refunded, '25.00');
      assert.equal(report.variances.revenue, '0.00');
      assert.equal(report.variances.refunds, '0.00');
      assert.equal(report.variances.disputeHold, '0.00');
    } finally {
      rail.close();
    }
  });
});
