import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  CheckoutComAdapter,
  computeCheckoutComSignature,
  verifyCheckoutComSignature,
  mapPaymentToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
  mapCustomerToStateSet,
} from '../../src/adapters/checkout-com/index.js';
import { listAdapters, getAdapter } from '../../src/adapters/index.js';
import {
  WebhookSource,
  WebhookSourceTemplates,
  getCheckoutComSourceTemplate,
} from '../../src/webhooks/server.js';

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

describe('Checkout.com adapter — registry & aliases', () => {
  it('is registered in the adapter registry alongside stripe and adyen', () => {
    const adapters = listAdapters();
    assert.ok(adapters.includes('stripe'));
    assert.ok(adapters.includes('checkout-com'));
    assert.ok(adapters.includes('adyen'));
  });

  it('can be instantiated via canonical name and checkout.com / checkout_com aliases', async () => {
    for (const alias of ['checkout-com', 'checkout.com', 'checkout_com', 'Checkout.com']) {
      const adapter = await getAdapter(alias, { webhookSecret: 'cko_whsec_test' });
      assert.equal(adapter.platformName, 'checkout-com');
      assert.equal(await adapter.testConnection(), true);
    }
  });
});

describe('Checkout.com adapter — signature verification', () => {
  const secret = 'cko_webhook_sig_secret_123';
  const rawBody = JSON.stringify({
    id: 'evt_1',
    type: 'payment_captured',
    data: { id: 'pay_cko_1', amount: 4999, currency: 'USD' },
  });

  it('verifies valid Cko-Signature HMAC-SHA256 hex digest', () => {
    const sig = computeCheckoutComSignature(rawBody, secret);
    assert.deepEqual(verifyCheckoutComSignature(rawBody, sig, secret), { valid: true });
    assert.deepEqual(verifyCheckoutComSignature(rawBody, sig.toUpperCase(), secret), {
      valid: true,
    });
  });

  it('rejects tampered payloads, wrong secrets, and malformed headers', () => {
    const sig = computeCheckoutComSignature(rawBody, secret);
    assert.equal(verifyCheckoutComSignature(rawBody + ' ', sig, secret).valid, false);
    assert.equal(verifyCheckoutComSignature(rawBody, sig, 'wrong_secret').valid, false);
    assert.equal(verifyCheckoutComSignature(rawBody, 'not-hex', secret).valid, false);
    assert.equal(verifyCheckoutComSignature(rawBody, '', secret).valid, false);
  });

  it('verifies optional Authorization header when configured', () => {
    const sig = computeCheckoutComSignature(rawBody, secret);
    assert.equal(
      verifyCheckoutComSignature(rawBody, sig, secret, {
        authorizationKey: 'auth_token_1',
        authorizationHeader: 'auth_token_1',
      }).valid,
      true,
    );
    assert.equal(
      verifyCheckoutComSignature(rawBody, sig, secret, {
        authorizationKey: 'auth_token_1',
        authorizationHeader: 'wrong',
      }).valid,
      false,
    );
  });

  it('integrates with WebhookSourceTemplates.checkoutCom and getCheckoutComSourceTemplate()', async () => {
    const template = await getCheckoutComSourceTemplate();
    const source = new WebhookSource({ ...template, secret });
    const sig = computeCheckoutComSignature(rawBody, secret);
    assert.equal(source.path, '/webhooks/checkout-com');
    assert.equal(source.signatureHeader, 'cko-signature');
    assert.equal(source.verifySignature(rawBody, sig), true);
    assert.equal(source.verifySignature(rawBody, '0'.repeat(64)), false);
    assert.equal(WebhookSourceTemplates.checkoutCom.requireSignature, true);
  });
});

describe('Checkout.com adapter — mapper & write-back', () => {
  it('maps payment, refund, dispute, and customer entities with exact decimal precision', () => {
    const payment = mapPaymentToStateSet({
      type: 'payment_captured',
      created_on: '2026-12-06T10:00:00Z',
      data: {
        id: 'pay_cko_123',
        action_id: 'act_cap_1',
        amount: 12345,
        currency: 'KWD',
        status: 'Captured',
        approved: true,
        source: { type: 'card' },
        metadata: { stateset_order_id: 'ord_99' },
      },
    });
    assert.equal(payment.externalId, 'pay_cko_123');
    assert.equal(payment.data.amount, '12.345');
    assert.equal(payment.data.currency, 'KWD');
    assert.equal(payment.data.status, 'completed');
    assert.equal(payment.data.orderId, 'ord_99');

    const refund = mapRefundToStateSet({
      type: 'payment_refunded',
      data: { id: 'pay_cko_123', action_id: 'act_ref_1', amount: 2500, currency: 'USD' },
    });
    assert.equal(refund.externalId, 'act_ref_1');
    assert.equal(refund.data.amount, '25.00');
    assert.equal(refund.data.status, 'completed');

    const dispute = mapDisputeToStateSet({
      type: 'dispute_received',
      data: {
        id: 'dsp_1',
        payment_id: 'pay_cko_123',
        amount: 4999,
        currency: 'USD',
        status: 'evidence_required',
        reason_code: 'fraudulent',
      },
    });
    assert.equal(dispute.externalId, 'dsp_1');
    assert.equal(dispute.data.amount, '49.99');
    assert.equal(dispute.data.status, 'open');

    const customer = mapCustomerToStateSet({
      id: 'cus_cko_1',
      email: 'ada@example.com',
      name: 'Ada Lovelace',
    });
    assert.equal(customer.externalId, 'cus_cko_1');
    assert.equal(customer.data.firstName, 'Ada');
    assert.equal(customer.data.lastName, 'Lovelace');
  });

  it('reverse-maps StateSet records and sends authenticated REST API calls', async () => {
    const calls = [];
    const adapter = new CheckoutComAdapter({
      secretKey: 'sk_sbox_test_key',
      processingChannelId: 'pc_test_1',
      sandbox: true,
      fetchImpl: async (url, options) => {
        calls.push({ url, options });
        return {
          ok: true,
          status: 201,
          headers: new Headers({ 'cko-request-id': 'req_1' }),
          text: async () =>
            JSON.stringify({
              id: 'pay_cko_live_1',
              action_id: 'act_1',
              status: 'Authorized',
              approved: true,
              amount: 5000,
              currency: 'USD',
            }),
        };
      },
    });

    const params = adapter.mapFromStateSet('payment', {
      amount: '50.00',
      currency: 'USD',
      token: 'tok_visa_1',
      orderId: 'ord_42',
    });
    assert.equal(params.amount, 5000);
    assert.equal(params.currency, 'USD');
    assert.equal(params.capture, false);
    assert.equal(params.processing_channel_id, 'pc_test_1');
    assert.deepEqual(params.source, { type: 'token', token: 'tok_visa_1' });

    const created = await adapter.requestPayment(params, { idempotencyKey: 'idem_42' });
    assert.equal(created.id, 'pay_cko_live_1');
    assert.equal(calls.length, 1);
    assert.equal(calls[0].url, 'https://api.sandbox.checkout.com/payments');
    assert.equal(calls[0].options.headers.Authorization, 'Bearer sk_sbox_test_key');
    assert.equal(calls[0].options.headers['Cko-Idempotency-Key'], 'idem_42');

    await adapter.capturePayment('pay_cko_live_1', { amount: 5000 }, { idempotencyKey: 'cap_42' });
    await adapter.refundPayment('pay_cko_live_1', { amount: 1000 }, { idempotencyKey: 'ref_42' });
    await adapter.voidPayment('pay_cko_live_1', {}, { idempotencyKey: 'void_42' });
    assert.equal(calls.length, 4);
    assert.ok(calls[1].url.endsWith('/payments/pay_cko_live_1/captures'));
    assert.ok(calls[2].url.endsWith('/payments/pay_cko_live_1/refunds'));
    assert.ok(calls[3].url.endsWith('/payments/pay_cko_live_1/voids'));
  });

  it('processes webhook lifecycle idempotently through createWebhookHandlers()', async () => {
    const createdPayments = [];
    const completedIds = [];
    const createdRefunds = [];
    const commerce = {
      payments: {
        create: async (data) => {
          createdPayments.push(data);
          return { id: 'ss_pay_1', ...data };
        },
        markCompleted: async (id) => {
          completedIds.push(id);
          return { id, status: 'completed' };
        },
        createRefund: async (data) => {
          createdRefunds.push(data);
          return { id: 'ss_ref_1', ...data };
        },
      },
    };
    const idMap = createInMemoryIdMap();
    const adapter = new CheckoutComAdapter();
    const handlers = adapter.createWebhookHandlers(commerce, idMap);

    const approved = await handlers.payment_approved({
      type: 'payment_approved',
      data: { id: 'pay_cko_7', amount: 3000, currency: 'USD', approved: true },
    });
    assert.equal(approved.action, 'created');
    assert.equal(approved.statesetId, 'ss_pay_1');

    const captured = await handlers.payment_captured({
      type: 'payment_captured',
      data: { id: 'pay_cko_7', amount: 3000, currency: 'USD', approved: true },
    });
    assert.equal(captured.action, 'updated');
    assert.deepEqual(completedIds, ['ss_pay_1']);

    const refunded = await handlers.payment_refunded({
      type: 'payment_refunded',
      data: { id: 'pay_cko_7', action_id: 'act_ref_7', amount: 1000, currency: 'USD' },
    });
    assert.equal(refunded.action, 'created');
    assert.equal(createdRefunds[0].paymentId, 'ss_pay_1');
    assert.equal(createdRefunds[0].amount, '10.00');

    // Duplicate refund is skipped idempotently
    const replay = await handlers.payment_refunded({
      type: 'payment_refunded',
      data: { id: 'pay_cko_7', action_id: 'act_ref_7', amount: 1000, currency: 'USD' },
    });
    assert.equal(replay.action, 'skipped');
    assert.equal(createdRefunds.length, 1);
  });
});
