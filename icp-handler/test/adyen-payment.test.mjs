import test from 'node:test';
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { createAdyenPaymentLookup } from '../src/adyen-payment.mjs';

const HMAC_KEY = '44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056';

const terms = {
  amount: '25.00',
  currency: 'EUR',
  cartId: 'cart-1',
  cartFingerprint: `sha256:${'b'.repeat(64)}`,
  buyer: 'buyer-1',
};

function sign(item, hmacKey = HMAC_KEY) {
  const escape = (v) =>
    v === null || v === undefined ? '' : String(v).replace(/\\/g, '\\\\').replace(/:/g, '\\:');
  const signingString = [
    item.pspReference || '',
    item.originalReference || '',
    item.merchantAccountCode || '',
    item.merchantReference || '',
    item.amount?.value ?? '',
    item.amount?.currency || '',
    item.eventCode || '',
    item.success ?? '',
  ]
    .map(escape)
    .join(':');
  const sig = createHmac('sha256', Buffer.from(hmacKey, 'hex'))
    .update(signingString, 'utf-8')
    .digest('base64');
  return {
    live: 'false',
    NotificationRequestItem: {
      ...structuredClone(item),
      additionalData: {
        ...(item.additionalData || {}),
        hmacSignature: sig,
      },
    },
  };
}

function authItem() {
  return {
    pspReference: '8835998556664444',
    originalReference: '',
    merchantAccountCode: 'StateSetEU',
    merchantReference: 'ord-1',
    amount: { value: 2500, currency: 'EUR' },
    eventCode: 'AUTHORISATION',
    success: 'true',
    paymentMethod: 'visa',
    additionalData: {
      'metadata.stateset_cart_id': terms.cartId,
      'metadata.stateset_cart_fingerprint': terms.cartFingerprint,
      'metadata.stateset_buyer': terms.buyer,
    },
  };
}

function captureItem() {
  return {
    pspReference: '8835998556669999',
    originalReference: '8835998556664444',
    merchantAccountCode: 'StateSetEU',
    merchantReference: 'ord-1',
    amount: { value: 2500, currency: 'EUR' },
    eventCode: 'CAPTURE',
    success: 'true',
    paymentMethod: 'visa',
  };
}

function makeProvider(items) {
  return createAdyenPaymentLookup({
    merchantAccount: 'StateSetEU',
    hmacKey: HMAC_KEY,
    livemode: false,
    listNotifications: async () => items,
  });
}

test('Adyen lookup verifies HMAC-signed AUTHORISATION + CAPTURE and returns allowlisted evidence', async () => {
  const provider = makeProvider([sign(authItem()), sign(captureItem())]);
  const result = await provider.lookup('8835998556664444', terms);
  assert.equal(result.status, 'succeeded');
  assert.equal(result.evidence.provider, provider.identity);
  assert.equal(result.evidence.reference, '8835998556664444');
  assert.equal(result.evidence.transactionId, '8835998556669999');
  assert.equal(result.evidence.amount, '25.00');
  assert.equal(result.evidence.currency, 'EUR');
  assert.doesNotMatch(JSON.stringify(result), /hmac|44782DEF|2500/);
});

test('Adyen lookup returns pending when only AUTHORISATION arrived and needs_attention on failure', async () => {
  const pending = makeProvider([sign(authItem())]);
  assert.equal((await pending.lookup('8835998556664444', terms)).status, 'pending');

  const empty = makeProvider([]);
  assert.equal((await empty.lookup('8835998556664444', terms)).status, 'pending');

  const failedCap = captureItem();
  failedCap.success = 'false';
  const attention = makeProvider([sign(authItem()), sign(failedCap)]);
  assert.equal((await attention.lookup('8835998556664444', terms)).status, 'needs_attention');
});

test('Adyen lookup rejects tampered HMAC, wrong merchant, wrong metadata, non-card, and reversals', async () => {
  const tampered = sign(captureItem());
  tampered.NotificationRequestItem.amount.value = 2499;
  await assert.rejects(
    makeProvider([sign(authItem()), tampered]).lookup('8835998556664444', terms),
    /HMAC/,
  );

  const wrongMerchant = authItem();
  wrongMerchant.merchantAccountCode = 'OtherMerchant';
  await assert.rejects(
    makeProvider([sign(wrongMerchant), sign(captureItem())]).lookup('8835998556664444', terms),
    /merchantAccountCode/,
  );

  const wrongBuyer = authItem();
  wrongBuyer.additionalData['metadata.stateset_buyer'] = 'other';
  await assert.rejects(
    makeProvider([sign(wrongBuyer), sign(captureItem())]).lookup('8835998556664444', terms),
    /metadata/,
  );

  const sepaAuth = authItem();
  sepaAuth.paymentMethod = 'sepadirectdebit';
  await assert.rejects(
    makeProvider([sign(sepaAuth), sign(captureItem())]).lookup('8835998556664444', terms),
    /card profile/,
  );

  const refunded = sign({
    pspReference: '8835998556667777',
    originalReference: '8835998556664444',
    merchantAccountCode: 'StateSetEU',
    merchantReference: 'ord-1',
    amount: { value: 2500, currency: 'EUR' },
    eventCode: 'REFUND',
    success: 'true',
  });
  await assert.rejects(
    makeProvider([sign(authItem()), sign(captureItem()), refunded]).lookup(
      '8835998556664444',
      terms,
    ),
    /reversed/,
  );
});
