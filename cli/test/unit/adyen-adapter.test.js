import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  AdyenAdapter,
  buildAdyenSigningString,
  computeAdyenHmac,
  verifyAdyenSignature,
  verifyAdyenWebhookPayload,
  processAdyenNotificationEnvelope,
  mapNotificationToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
} from '../../src/adapters/adyen/index.js';
import { listAdapters, getAdapter } from '../../src/adapters/index.js';
import {
  WebhookSource,
  WebhookSourceTemplates,
  getAdyenSourceTemplate,
} from '../../src/webhooks/server.js';

const TEST_HMAC_KEY = '44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056';

function createInMemoryIdMap() {
  const store = new Map();
  return {
    lookup(platform, entityType, externalId) {
      return store.get(`${platform}:${entityType}:${externalId}`) || null;
    },
    store(platform, entityType, externalId, statesetId, raw) {
      store.set(`${platform}:${entityType}:${externalId}`, {
        platform,
        entityType,
        externalId,
        statesetId,
        raw,
      });
    },
  };
}

function signItem(item, hmacKey = TEST_HMAC_KEY) {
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
}

describe('Adyen adapter — registry', () => {
  it('is registered in the adapter registry', () => {
    assert.ok(listAdapters().includes('adyen'));
  });

  it('can be instantiated via getAdapter()', async () => {
    const adapter = await getAdapter('adyen', { hmacKey: TEST_HMAC_KEY });
    assert.equal(adapter.platformName, 'adyen');
    assert.equal(await adapter.testConnection(), true);
  });
});

describe('Adyen adapter — HMAC-SHA256 webhook signature verification', () => {
  const baseItem = {
    pspReference: '7914073381342284',
    originalReference: '',
    merchantAccountCode: 'Test:Merchant\\EU',
    merchantReference: 'order:42',
    amount: { value: 1999, currency: 'EUR' },
    eventCode: 'AUTHORISATION',
    success: 'true',
  };

  it('escapes colons and backslashes per Adyen HMAC specification', () => {
    assert.equal(
      buildAdyenSigningString(baseItem),
      '7914073381342284::Test\\:Merchant\\\\EU:order\\:42:1999:EUR:AUTHORISATION:true',
    );
  });

  it('verifies valid single items and full NotificationRequest envelopes', () => {
    const signed = signItem(baseItem);
    assert.deepEqual(verifyAdyenSignature(signed, TEST_HMAC_KEY), { valid: true });

    const envelope = JSON.stringify({ live: 'false', notificationItems: [signed] });
    const res = verifyAdyenWebhookPayload(envelope, TEST_HMAC_KEY);
    assert.equal(res.valid, true);
    assert.equal(res.itemCount, 1);

    const adapter = new AdyenAdapter({ hmacKey: TEST_HMAC_KEY });
    assert.equal(adapter.verifyWebhookSignature(envelope).valid, true);
  });

  it('fails closed if any notificationItem in a batch is tampered or unsigned', () => {
    const validItem = signItem(baseItem);
    const tampered = signItem(baseItem);
    tampered.NotificationRequestItem.amount.value = 2000;

    const batch = JSON.stringify({ live: 'false', notificationItems: [validItem, tampered] });
    const res = verifyAdyenWebhookPayload(batch, TEST_HMAC_KEY);
    assert.equal(res.valid, false);
    assert.match(res.error, /Item 1/);
  });

  it('integrates with WebhookSourceTemplates.adyen and getAdyenSourceTemplate()', async () => {
    const signed = signItem(baseItem);
    const rawBody = JSON.stringify({ live: 'false', notificationItems: [signed] });
    const template = await getAdyenSourceTemplate();
    const source = new WebhookSource({ ...template, secret: TEST_HMAC_KEY });

    assert.equal(source.path, '/webhooks/adyen');
    assert.equal(source.verifySignature(rawBody, ''), true);
    assert.equal(source.verifySignature(rawBody.replace('1999', '2000'), ''), false);
    assert.equal(WebhookSourceTemplates.adyen.requireSignature, true);
  });
});

describe('Adyen adapter — mapper & Checkout v71 write-back', () => {
  it('maps notifications, refunds, and disputes with exact decimal conversion', () => {
    const auth = mapNotificationToStateSet({
      pspReference: '8835998556664444',
      merchantAccountCode: 'StateSetECOM',
      merchantReference: 'ord_77',
      amount: { value: 1525, currency: 'EUR' },
      eventCode: 'AUTHORISATION',
      success: 'true',
      paymentMethod: 'visa',
      eventDate: '2026-12-06T12:00:00Z',
    });
    assert.equal(auth.externalId, '8835998556664444');
    assert.equal(auth.data.amount, '15.25');
    assert.equal(auth.data.currency, 'EUR');
    assert.equal(auth.data.status, 'authorized');
    assert.equal(auth.data.orderId, 'ord_77');

    const jpyRefund = mapRefundToStateSet({
      pspReference: '8835998556669999',
      originalReference: '8835998556664444',
      amount: { value: 2500, currency: 'JPY' },
      eventCode: 'REFUND',
      success: 'true',
    });
    assert.equal(jpyRefund.externalId, '8835998556669999');
    assert.equal(jpyRefund.data.amount, '2500');
    assert.equal(jpyRefund.data.status, 'completed');

    const chargeback = mapDisputeToStateSet({
      pspReference: '8835998556668888',
      originalReference: '8835998556664444',
      amount: { value: 1525, currency: 'EUR' },
      eventCode: 'CHARGEBACK',
      reason: 'Fraud',
    });
    assert.equal(chargeback.data.status, 'lost');
    assert.equal(chargeback.data.amount, '15.25');
  });

  it('reverse-maps StateSet records and sends X-API-Key Checkout v71 requests', async () => {
    const calls = [];
    const adapter = new AdyenAdapter({
      apiKey: 'AQE_test_key',
      merchantAccount: 'StateSetECOM',
      sandbox: true,
      fetchImpl: async (url, options) => {
        calls.push({ url, options });
        return {
          ok: true,
          status: 200,
          text: async () =>
            JSON.stringify({
              pspReference: '8835998556664444',
              resultCode: 'Authorised',
              status: 'received',
            }),
        };
      },
    });

    const params = adapter.mapFromStateSet('payment', {
      amount: '49.99',
      currency: 'EUR',
      orderId: 'ord_88',
      paymentMethod: { type: 'scheme', storedPaymentMethodId: 'stored_1' },
    });
    assert.equal(params.merchantAccount, 'StateSetECOM');
    assert.deepEqual(params.amount, { currency: 'EUR', value: 4999 });
    assert.equal(params.additionalData.manualCapture, 'true');

    const res = await adapter.createPayment(params, { idempotencyKey: 'adyen_idem_88' });
    assert.equal(res.pspReference, '8835998556664444');
    assert.equal(calls[0].url, 'https://checkout-test.adyen.com/v71/payments');
    assert.equal(calls[0].options.headers['X-API-Key'], 'AQE_test_key');
    assert.equal(calls[0].options.headers['Idempotency-Key'], 'adyen_idem_88');

    await adapter.capturePayment(
      '8835998556664444',
      { amount: { currency: 'EUR', value: 4999 } },
      { idempotencyKey: 'cap_88' },
    );
    await adapter.refundPayment(
      '8835998556664444',
      { amount: { currency: 'EUR', value: 1000 } },
      { idempotencyKey: 'ref_88' },
    );
    await adapter.cancelPayment('8835998556664444', {}, { idempotencyKey: 'can_88' });
    assert.equal(calls.length, 4);
    assert.ok(calls[1].url.endsWith('/payments/8835998556664444/captures'));
    assert.ok(calls[2].url.endsWith('/payments/8835998556664444/refunds'));
    assert.ok(calls[3].url.endsWith('/payments/8835998556664444/cancels'));
  });

  it('requires livePrefix in live mode when apiBaseUrl is not set', async () => {
    const liveNoPrefix = new AdyenAdapter({
      apiKey: 'AQE_live',
      merchantAccount: 'StateSetECOM',
      sandbox: false,
    });
    await assert.rejects(() => liveNoPrefix.listPaymentMethods(), /livePrefix/);

    const liveWithPrefix = new AdyenAdapter({
      apiKey: 'AQE_live',
      merchantAccount: 'StateSetECOM',
      sandbox: false,
      livePrefix: '1797a841fbb37ca7-StateSet',
    });
    assert.equal(
      liveWithPrefix._baseUrl(),
      'https://1797a841fbb37ca7-StateSet-checkout-live.adyenpayments.com/checkout/v71',
    );
  });

  it('processes full NotificationRequest envelope and returns [accepted]', async () => {
    const completedIds = [];
    const createdRefunds = [];
    const commerce = {
      payments: {
        create: async (data) => ({ id: 'ss_adyen_pay_1', ...data }),
        markCompleted: async (id) => {
          completedIds.push(id);
          return { id, status: 'completed' };
        },
        createRefund: async (data) => {
          createdRefunds.push(data);
          return { id: 'ss_adyen_ref_1', ...data };
        },
      },
    };
    const idMap = createInMemoryIdMap();
    const adapter = new AdyenAdapter();
    const handlers = adapter.createWebhookHandlers(commerce, idMap);

    const envelope = {
      live: 'false',
      notificationItems: [
        signItem({
          pspReference: 'psp_auth_1',
          merchantAccountCode: 'StateSetECOM',
          merchantReference: 'ord_1',
          amount: { value: 5000, currency: 'EUR' },
          eventCode: 'AUTHORISATION',
          success: 'true',
        }),
        signItem({
          pspReference: 'psp_cap_1',
          originalReference: 'psp_auth_1',
          merchantAccountCode: 'StateSetECOM',
          merchantReference: 'ord_1',
          amount: { value: 5000, currency: 'EUR' },
          eventCode: 'CAPTURE',
          success: 'true',
        }),
        signItem({
          pspReference: 'psp_ref_1',
          originalReference: 'psp_auth_1',
          merchantAccountCode: 'StateSetECOM',
          merchantReference: 'ord_1',
          amount: { value: 1250, currency: 'EUR' },
          eventCode: 'REFUND',
          success: 'true',
        }),
      ],
    };

    const outcome = await processAdyenNotificationEnvelope(envelope, handlers);
    assert.equal(outcome.notificationResponse, '[accepted]');
    assert.equal(outcome.results.length, 3);
    assert.equal(outcome.results[0].action, 'created');
    assert.equal(outcome.results[1].action, 'updated');
    assert.deepEqual(completedIds, ['ss_adyen_pay_1']);
    assert.equal(outcome.results[2].action, 'created');
    assert.equal(createdRefunds[0].paymentId, 'ss_adyen_pay_1');
    assert.equal(createdRefunds[0].amount, '12.50');
  });
});
