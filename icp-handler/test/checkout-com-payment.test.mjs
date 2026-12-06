import test from 'node:test';
import assert from 'node:assert/strict';
import { createCheckoutComPaymentLookup } from '../src/checkout-com-payment.mjs';

const terms = {
  amount: '25.00',
  currency: 'USD',
  cartId: 'cart-1',
  cartFingerprint: `sha256:${'a'.repeat(64)}`,
  buyer: 'buyer-1',
};

function paymentObject() {
  return {
    id: 'pay_cko_test1',
    processing_channel_id: 'pc_test_1',
    amount: 2500,
    currency: 'USD',
    status: 'Captured',
    approved: true,
    source: { type: 'card', last4: '4242' },
    balances: {
      total_authorized: 2500,
      total_captured: 2500,
      total_refunded: 0,
      total_voided: 0,
    },
    metadata: {
      stateset_cart_id: terms.cartId,
      stateset_cart_fingerprint: terms.cartFingerprint,
      stateset_buyer: terms.buyer,
    },
  };
}

function actionsList() {
  return [
    { id: 'act_auth_1', type: 'Authorization', approved: true, amount: 2500 },
    { id: 'act_cap_1', type: 'Capture', approved: true, amount: 2500 },
  ];
}

function fixture({ payment = paymentObject(), actions = actionsList(), ok = true } = {}) {
  const requests = [];
  const provider = createCheckoutComPaymentLookup({
    secretKey: 'sk_sbox_secret_fixture',
    processingChannelId: 'pc_test_1',
    livemode: false,
    fetchImpl: async (url, options) => {
      requests.push({ url, options });
      return {
        ok,
        json: async () => (url.endsWith('/actions') ? actions : payment),
      };
    },
  });
  return { requests, provider };
}

test('Checkout.com lookup verifies captured card payment and returns allowlisted evidence', async () => {
  const { provider, requests } = fixture();
  const result = await provider.lookup('pay_cko_test1', terms);
  assert.equal(result.status, 'succeeded');
  assert.equal(result.evidence.provider, provider.identity);
  assert.equal(result.evidence.transactionId, 'act_cap_1');
  assert.equal(result.evidence.amount, '25.00');
  assert.doesNotMatch(JSON.stringify(result), /secret|last4|2500/);
  assert.equal(requests.length, 2);
  for (const { url, options } of requests) {
    assert.match(url, /^https:\/\/api\.sandbox\.checkout\.com\/payments\//);
    assert.equal(options.method, 'GET');
    assert.equal(options.redirect, 'error');
    assert.equal(options.headers.Authorization, 'Bearer sk_sbox_secret_fixture');
  }
});

for (const [label, mutate] of [
  [
    'amount',
    (p) => {
      p.amount = 2499;
    },
  ],
  [
    'captured balance',
    (p) => {
      p.balances.total_captured = 2000;
    },
  ],
  [
    'refunded balance',
    (p) => {
      p.balances.total_refunded = 1;
    },
  ],
  [
    'voided balance',
    (p) => {
      p.balances.total_voided = 1;
    },
  ],
  [
    'currency',
    (p) => {
      p.currency = 'EUR';
    },
  ],
  [
    'processing channel',
    (p) => {
      p.processing_channel_id = 'pc_other';
    },
  ],
  [
    'cart id',
    (p) => {
      p.metadata.stateset_cart_id = 'other';
    },
  ],
  [
    'cart fingerprint',
    (p) => {
      p.metadata.stateset_cart_fingerprint = 'other';
    },
  ],
  [
    'buyer',
    (p) => {
      p.metadata.stateset_buyer = 'other';
    },
  ],
  [
    'non-card source',
    (p) => {
      p.source.type = 'sepa';
    },
  ],
  [
    'unapproved flag',
    (p) => {
      p.approved = false;
    },
  ],
]) {
  test(`Checkout.com lookup refuses ${label}`, async () => {
    const payment = paymentObject();
    mutate(payment);
    await assert.rejects(fixture({ payment }).provider.lookup('pay_cko_test1', terms));
  });
}

test('Checkout.com lookup returns pending/needs_attention for non-captured states and refuses refunded actions', async () => {
  for (const status of ['Pending', 'Authorized', 'Card Verified']) {
    const payment = paymentObject();
    payment.status = status;
    assert.equal(
      (await fixture({ payment }).provider.lookup('pay_cko_test1', terms)).status,
      'pending',
    );
  }
  for (const status of ['Declined', 'Canceled', 'Voided', 'Expired']) {
    const payment = paymentObject();
    payment.status = status;
    assert.equal(
      (await fixture({ payment }).provider.lookup('pay_cko_test1', terms)).status,
      'needs_attention',
    );
  }
  await assert.rejects(
    fixture({
      actions: [...actionsList(), { id: 'act_ref_1', type: 'Refund', approved: true, amount: 500 }],
    }).provider.lookup('pay_cko_test1', terms),
    /refunded or voided/,
  );
  await assert.rejects(
    fixture({ ok: false }).provider.lookup('pay_cko_test1', terms),
    /lookup unavailable/,
  );
});

test('Checkout.com lookup refuses invalid references and sub-cent amounts before HTTP', async () => {
  const f = fixture();
  for (const bad of ['25.001', '0.00', '1e2', 25]) {
    await assert.rejects(f.provider.lookup('pay_cko_test1', { ...terms, amount: bad }));
  }
  await assert.rejects(f.provider.lookup('../payments', terms));
  await assert.rejects(f.provider.lookup('pay_cko_test1', { ...terms, currency: 'USDC' }));
  assert.equal(f.requests.length, 0);
});
