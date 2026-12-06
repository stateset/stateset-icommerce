import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

import {
  AdyenLiveRail,
  loadAdyenConfigFromEnv,
  computeAdyenHmac,
} from '../../src/adapters/adyen/index.js';

const require = createRequire(import.meta.url);
const { Commerce } = require('@stateset/embedded');

const TEST_HMAC_KEY = '44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056';

function signEnvelope(items, hmacKey = TEST_HMAC_KEY) {
  const notificationItems = items.map((item) => {
    const cloned = structuredClone(item);
    const sig = computeAdyenHmac(cloned, hmacKey);
    return {
      NotificationRequestItem: {
        ...cloned,
        additionalData: {
          ...(cloned.additionalData || {}),
          hmacSignature: sig,
        },
      },
    };
  });
  return JSON.stringify({ live: 'false', notificationItems });
}

function createMockAdyenFetch() {
  const calls = [];
  let seq = 1;

  async function fetchImpl(url, options = {}) {
    const parsed = new URL(url);
    const body = options.body ? JSON.parse(options.body) : null;
    calls.push({ method: options.method, path: parsed.pathname, headers: options.headers, body });

    const reply = (payload, status = 200) => ({
      ok: status >= 200 && status < 300,
      status,
      text: async () => JSON.stringify(payload),
    });

    if (options.method === 'POST' && parsed.pathname.endsWith('/payments')) {
      return reply({
        pspReference: `883599855666000${seq++}`,
        resultCode: 'Authorised',
        amount: body.amount,
      });
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/captures')) {
      return reply(
        {
          merchantAccount: body.merchantAccount,
          pspReference: `883599855666100${seq++}`,
          status: 'received',
          amount: body.amount,
        },
        201,
      );
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/refunds')) {
      return reply(
        {
          merchantAccount: body.merchantAccount,
          pspReference: `883599855666200${seq++}`,
          status: 'received',
          amount: body.amount,
        },
        201,
      );
    }
    if (options.method === 'POST' && parsed.pathname.endsWith('/cancels')) {
      return reply(
        {
          merchantAccount: body.merchantAccount,
          pspReference: `883599855666300${seq++}`,
          status: 'received',
        },
        201,
      );
    }
    return reply({ message: 'Not found' }, 404);
  }

  return { fetchImpl, calls };
}

describe('AdyenLiveRail operator env config', () => {
  it('enforces required credentials, hex HMAC key, allowLive, and livePrefix', () => {
    assert.throws(() => loadAdyenConfigFromEnv({}), /ADYEN_API_KEY is required/);
    assert.throws(
      () => loadAdyenConfigFromEnv({ ADYEN_API_KEY: 'AQE_test' }),
      /ADYEN_MERCHANT_ACCOUNT is required/,
    );
    assert.throws(
      () =>
        loadAdyenConfigFromEnv({
          ADYEN_API_KEY: 'AQE_live',
          ADYEN_MERCHANT_ACCOUNT: 'StateSetEU',
          ADYEN_ENVIRONMENT: 'live',
        }),
      /Refusing live Adyen credentials/,
    );
    assert.throws(
      () =>
        loadAdyenConfigFromEnv(
          {
            ADYEN_API_KEY: 'AQE_live',
            ADYEN_MERCHANT_ACCOUNT: 'StateSetEU',
            ADYEN_ENVIRONMENT: 'live',
          },
          { allowLive: true },
        ),
      /ADYEN_LIVE_PREFIX is required/,
    );

    const live = loadAdyenConfigFromEnv(
      {
        ADYEN_API_KEY: 'AQE_live',
        ADYEN_MERCHANT_ACCOUNT: 'StateSetEU',
        ADYEN_ENVIRONMENT: 'live',
        ADYEN_LIVE_PREFIX: '1797a841fbb37ca7-StateSet',
        ADYEN_HMAC_KEY: TEST_HMAC_KEY,
      },
      { allowLive: true, requireHmacKey: true },
    );
    assert.equal(live.mode, 'live');
    assert.equal(live.sandbox, false);
    assert.equal(live.livePrefix, '1797a841fbb37ca7-StateSet');

    assert.throws(
      () =>
        loadAdyenConfigFromEnv({
          ADYEN_API_KEY: 'AQE_test',
          ADYEN_MERCHANT_ACCOUNT: 'StateSetEU',
          ADYEN_HMAC_KEY: 'not-hex!',
        }),
      /valid hex string/,
    );
  });
});

describe('AdyenLiveRail end-to-end lifecycle + double-entry GL reconciliation', () => {
  it('runs authorize -> CAPTURE webhook -> partial REFUND webhook -> CHARGEBACK + REVERSED -> PAYOUT -> GL tie-out', async () => {
    const commerce = new Commerce(':memory:');
    const mock = createMockAdyenFetch();

    const rail = new AdyenLiveRail({
      commerce,
      config: {
        apiKey: 'AQE_test_key',
        merchantAccount: 'StateSetEU',
        hmacKey: TEST_HMAC_KEY,
        sandbox: true,
        fetchImpl: mock.fetchImpl,
      },
    });

    try {
      // 1. Authorize via Checkout v71
      const auth = await rail.createCharge({
        amount: '100.00',
        currency: 'EUR',
        paymentMethod: { type: 'scheme', storedPaymentMethodId: 'stored_eu_1' },
        idempotencyKey: 'adyen-charge-3001',
      });
      assert.equal(auth.replayed, false);
      assert.equal(auth.payment.status, 'processing');
      assert.equal(auth.glEntry, null);

      const pspRef = auth.adyenPayment.pspReference;

      // Idempotent replay
      const replay = await rail.createCharge({
        amount: '100.00',
        currency: 'EUR',
        paymentMethod: { type: 'scheme', storedPaymentMethodId: 'stored_eu_1' },
        idempotencyKey: 'adyen-charge-3001',
      });
      assert.equal(replay.replayed, true);
      assert.equal(mock.calls.length, 1);

      // 2. Submit async capture, then process signed CAPTURE notification with fee (EUR 2.50)
      await rail.captureCharge({ pspReference: pspRef, idempotencyKey: 'adyen-cap-3001' });

      const captureWebhook = signEnvelope([
        {
          pspReference: '8835998556669001',
          originalReference: pspRef,
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'adyen-charge-3001',
          amount: { value: 10000, currency: 'EUR' },
          eventCode: 'CAPTURE',
          success: 'true',
          eventDate: '2026-12-01T12:05:00Z',
          additionalData: { feeAmount: '250' },
        },
      ]);

      const capOut = await rail.processWebhook(captureWebhook);
      assert.equal(capOut.notificationResponse, '[accepted]');
      assert.equal(capOut.results[0].action, 'captured');
      assert.equal(capOut.results[0].duplicate, false);
      assert.ok(capOut.results[0].glEntryId);

      // Replay is idempotent
      const capReplay = await rail.processWebhook(captureWebhook);
      assert.equal(capReplay.results[0].duplicate, true);

      // Tampered HMAC is refused fail-closed with 401
      await assert.rejects(
        () => rail.processWebhook(captureWebhook.replace('10000', '9999')),
        (err) => err.statusCode === 401,
      );

      // Same pspReference + eventCode with different signed amount raises 409 conflict
      const conflictCapture = signEnvelope([
        {
          pspReference: '8835998556669001',
          originalReference: pspRef,
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'adyen-charge-3001',
          amount: { value: 9500, currency: 'EUR' },
          eventCode: 'CAPTURE',
          success: 'true',
          eventDate: '2026-12-01T12:05:00Z',
        },
      ]);
      await assert.rejects(
        () => rail.processWebhook(conflictCapture),
        (err) => err.statusCode === 409,
      );

      // 3. Partial refund (EUR 20.00) via API + signed REFUND webhook
      const refInit = await rail.refundCharge({
        pspReference: pspRef,
        amount: '20.00',
        reason: 'Partial return',
        idempotencyKey: 'adyen-ref-3001',
      });
      const refundWebhook = signEnvelope([
        {
          pspReference: refInit.adyenRefund.pspReference,
          originalReference: pspRef,
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'adyen-ref-3001',
          amount: { value: 2000, currency: 'EUR' },
          eventCode: 'REFUND',
          success: 'true',
          eventDate: '2026-12-02T10:00:00Z',
        },
      ]);
      const refOut = await rail.processWebhook(refundWebhook);
      assert.equal(refOut.results[0].action, 'refunded');

      // 4. Chargeback withdrawn (EUR 15.00) then reversed (merchant won)
      const cbBatch = signEnvelope([
        {
          pspReference: '8835998556669010',
          originalReference: pspRef,
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'adyen-charge-3001',
          amount: { value: 1500, currency: 'EUR' },
          eventCode: 'CHARGEBACK',
          success: 'true',
          eventDate: '2026-12-03T10:00:00Z',
        },
        {
          pspReference: '8835998556669011',
          originalReference: pspRef,
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'adyen-charge-3001',
          amount: { value: 1500, currency: 'EUR' },
          eventCode: 'CHARGEBACK_REVERSED',
          success: 'true',
          eventDate: '2026-12-04T10:00:00Z',
        },
      ]);
      const cbOut = await rail.processWebhook(cbBatch);
      assert.equal(cbOut.results[0].action, 'chargeback_withdrawn');
      assert.equal(cbOut.results[1].action, 'chargeback_reversed');

      // 5. Payout net clearing (EUR 100.00 - 2.50 fee - 20.00 refund = EUR 77.50)
      const payoutWebhook = signEnvelope([
        {
          pspReference: '8835998556669099',
          merchantAccountCode: 'StateSetEU',
          merchantReference: 'payout-batch-1',
          amount: { value: 7750, currency: 'EUR' },
          eventCode: 'PAYOUT_THIRDPARTY',
          success: 'true',
          eventDate: '2026-12-05T10:00:00Z',
        },
      ]);
      const payoutOut = await rail.processWebhook(payoutWebhook);
      assert.equal(payoutOut.results[0].action, 'payout_settled');

      // 6. Full subledger <-> General Ledger tie-out
      const report = await rail.reconcile({ asOfDate: '2026-12-31', currency: 'EUR' });
      assert.equal(report.reconciled, true, JSON.stringify(report));
      assert.equal(report.trialBalance.isBalanced, true);
      assert.equal(report.glBalances.CASH, '77.50');
      assert.equal(report.glBalances.CLEARING, '0.00');
      assert.equal(report.glBalances.DISPUTE_HOLD, '0.00');
      assert.equal(report.glBalances.PROCESSING_FEES, '2.50');
      assert.equal(report.glBalances.REVENUE, '100.00');
      assert.equal(report.subledger.settledGross, '100.00');
      assert.equal(report.subledger.refunded, '20.00');
      assert.equal(report.variances.revenue, '0.00');
      assert.equal(report.variances.refunds, '0.00');
      assert.equal(report.variances.disputeHold, '0.00');
    } finally {
      rail.close();
    }
  });
});
