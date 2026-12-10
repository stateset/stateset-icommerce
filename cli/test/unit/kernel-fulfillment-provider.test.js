import assert from 'node:assert/strict';
import { generateKeyPairSync, randomUUID, verify } from 'node:crypto';
import { test } from 'node:test';
import Database from 'better-sqlite3';
import {
  createHostProviderHandler,
  easyPostHostOperations,
  stripeTaxHostOperations,
} from '../../src/kernel-host/provider-handler.js';
import { hostEffectDigest } from '../../src/kernel-host-digest.js';

const scope = { principal: 'fulfillment-agent', tenant: 'merchant', store: 'ca' };
const protocol = 'stateset.host-effect.v1';
function provider(t, operations) {
  const db = new Database(':memory:');
  t.after(() => db.close());
  const { privateKey, publicKey } = generateKeyPairSync('ed25519');
  const token = 'test-fulfillment-authentication';
  const receiver = createHostProviderHandler({
    token,
    db,
    scope,
    providerId: 'fulfillment',
    operations: operations(db),
    signingKey: privateKey.export({ type: 'pkcs8', format: 'pem' }),
  });
  return async function send(tool, args, key = randomUUID()) {
    const request = {
      protocol,
      tool,
      provider: 'fulfillment',
      scope,
      args,
      command_id: key,
      idempotency_key: key,
      intent: {
        effect: { tool },
        context_digest: hostEffectDigest(scope),
        args_digest: hostEffectDigest(args),
      },
    };
    const res = await receiver(
      new Request('https://merchant.invalid/effects', {
        method: 'POST',
        headers: { authorization: 'Bearer ' + token, 'idempotency-key': key },
        body: JSON.stringify(request),
      }),
    );
    const body = await res.json();
    if (res.ok) {
      assert.equal(body.acknowledgement.request_digest, hostEffectDigest(request));
      assert.equal(body.acknowledgement.result_digest, hostEffectDigest(body.result));
      assert.ok(
        verify(
          null,
          Buffer.from(protocol + '\n' + hostEffectDigest(body.acknowledgement)),
          publicKey,
          Buffer.from(body.signature, 'base64'),
        ),
      );
    }
    return { status: res.status, ...body };
  };
}

test('Stripe Tax commit and full reversal are bound to the account, original transaction, operation key and signed response', async (t) => {
  const calls = [];
  const send = provider(t, (db) =>
    stripeTaxHostOperations({
      db,
      apiKey: 'sk_scoped',
      stripeAccountId: 'acct_store',
      fetchImpl: async (url, options) => {
        const params = Object.fromEntries(new URLSearchParams(options.body));
        calls.push({ url, options, params });
        return Response.json({
          id: params.mode ? 'tax_reversal' : 'tax_original',
          object: 'tax.transaction',
          livemode: true,
          reference: params.reference,
          type: params.mode ? 'reversal' : 'transaction',
          ...(params.mode
            ? { reversal: { original_transaction: params.original_transaction } }
            : {}),
        });
      },
    }),
  );
  const args = {
    quoteId: 'taxcalc_order',
    providerId: 'stripe_tax',
    transactionReference: 'order-123',
  };
  const first = await send('commit_tax_transaction', args, 'checkout');
  assert.equal(first.result.transaction.status, 'committed');
  assert.equal(first.acknowledgement.reference, 'tax_original');
  assert.deepEqual(await send('commit_tax_transaction', args, 'checkout'), first);
  assert.equal(
    (await send('commit_tax_transaction', { ...args, quoteId: 'taxcalc_other' }, 'checkout'))
      .status,
    409,
  );
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, 'https://api.stripe.com/v1/tax/transactions/create_from_calculation');
  assert.equal(calls[0].options.method, 'POST');
  assert.equal(calls[0].options.headers['Stripe-Account'], 'acct_store');
  assert.equal(calls[0].options.headers['Idempotency-Key'], 'checkout');
  assert.equal(calls[0].options.headers.Authorization, 'Bearer sk_scoped');
  assert.deepEqual(calls[0].params, { calculation: 'taxcalc_order', reference: 'order-123' });
  const reversal = await send('void_tax_transaction', { transactionId: 'tax_original' }, 'undo');
  assert.equal(reversal.result.transaction.status, 'voided');
  assert.equal(calls[1].url, 'https://api.stripe.com/v1/tax/transactions/create_reversal');
  assert.deepEqual(calls[1].params, {
    mode: 'full',
    original_transaction: 'tax_original',
    reference: 'undo',
  });
});

test('account-authenticated webhooks reject caller-provided state, deduplicate events and enforce provider mode', async (t) => {
  const object = { object: 'tax.settings', status: 'active', livemode: true };
  const event = {
    id: 'evt_tax',
    object: 'event',
    type: 'tax.settings.updated',
    livemode: true,
    data: { object },
  };
  const tracker = { id: 'trk_order', object: 'Tracker', status: 'in_transit' };
  const shippingEvent = {
    id: 'evt_carrier',
    object: 'Event',
    description: 'tracker.updated',
    mode: 'production',
    result: tracker,
  };
  let taxRequests = 0,
    shippingRequests = 0;
  const send = provider(t, (db) => ({
    ...stripeTaxHostOperations({
      db,
      apiKey: 'sk_store',
      fetchImpl: async (url, opts) => {
        taxRequests++;
        assert.equal(url, 'https://api.stripe.com/v1/events/evt_tax');
        assert.equal(opts.method, 'GET');
        assert.equal(opts.headers.Authorization, 'Bearer sk_store');
        return Response.json(event);
      },
    }),
    ...easyPostHostOperations({
      db,
      apiKey: 'EZAKstore',
      fetchImpl: async (url, opts) => {
        shippingRequests++;
        assert.equal(url, 'https://api.easypost.com/v2/events/evt_carrier');
        assert.equal(opts.method, 'GET');
        assert.equal(
          opts.headers.authorization,
          'Basic ' + Buffer.from('EZAKstore:').toString('base64'),
        );
        return Response.json(shippingEvent);
      },
    }),
  }));
  const args = { eventId: 'evt_tax', eventType: 'tax.settings.updated' };
  assert.equal(
    (
      await send('ingest_tax_provider_webhook', {
        ...args,
        payload: { ...object, status: 'pending' },
      })
    ).status,
    409,
  );
  assert.equal(
    (await send('ingest_tax_provider_webhook', { ...args, payload: object })).result.objectId,
    'tax.settings',
  );
  assert.equal((await send('ingest_tax_provider_webhook', args)).result.status, 'active');
  assert.equal(
    (await send('ingest_tax_provider_webhook', { ...args, eventType: 'tax.fake' })).status,
    409,
  );
  assert.equal(taxRequests, 2);
  const carrierArgs = { eventId: 'evt_carrier', eventType: 'tracker.updated', payload: tracker };
  shippingEvent.mode = 'test';
  assert.equal((await send('ingest_shipping_provider_webhook', carrierArgs)).status, 409);
  shippingEvent.mode = 'production';
  assert.equal(
    (await send('ingest_shipping_provider_webhook', carrierArgs)).result.status,
    'in_transit',
  );
  assert.equal(
    (
      await send('ingest_shipping_provider_webhook', {
        ...carrierArgs,
        payload: { ...tracker, status: 'delivered' },
      })
    ).status,
    409,
  );
  assert.equal(shippingRequests, 2);
});

test('EasyPost buys the quoted rate exactly once, verifies the exact price and retains uncertain refunds for reconciliation', async (t) => {
  const rate = {
    id: 'rate_one',
    mode: 'production',
    shipment_id: 'shp_one',
    rate: '2.500001',
    currency: 'USD',
    service: 'Ground',
  };
  const calls = [];
  let refundStatus = null,
    buyPrice = rate.rate;
  const send = provider(t, (db) =>
    easyPostHostOperations({
      db,
      apiKey: 'EZAKone',
      fetchImpl: async (url, opts) => {
        const path = new URL(url).pathname;
        calls.push({ path, opts });
        if (path === '/v2/rates/rate_one') return Response.json(rate);
        if (path === '/v2/shipments/shp_one/buy')
          return Response.json({
            id: 'shp_one',
            mode: 'production',
            tracking_code: '111',
            postage_label: { id: 'pl_one' },
            selected_rate: { ...rate, rate: buyPrice },
          });
        if (path === '/v2/shipments/shp_one/refund') refundStatus = 'submitted';
        if (path === '/v2/shipments/shp_one/refund' || path === '/v2/shipments/shp_one')
          return Response.json({ id: 'shp_one', mode: 'production', refund_status: refundStatus });
        throw new Error('Unexpected carrier request');
      },
    }),
  );
  const args = { rateId: rate.id, currency: 'USD', providerId: 'easypost' };
  const first = await send('create_shipping_label', args, 'buy');
  assert.equal(first.result.label.amount, '2.500001');
  assert.equal(first.result.label.trackingNumber, '111');
  assert.deepEqual(await send('create_shipping_label', args, 'buy'), first);
  assert.equal(calls.length, 2);
  assert.deepEqual(JSON.parse(calls[1].opts.body), { rate: { id: 'rate_one' } });
  assert.equal(calls[1].opts.headers['Idempotency-Key'], 'buy');
  assert.equal(calls[1].opts.redirect, 'error');
  const cancel = { labelId: 'shp_one' };
  assert.equal((await send('void_shipping_label', cancel, 'refund')).status, 409);
  refundStatus = 'refunded';
  assert.equal((await send('void_shipping_label', cancel, 'refund')).status, 409);
  assert.equal(calls.length, 4);
  assert.equal(
    (await send('void_shipping_label', cancel, 'confirmed-refund')).result.label.status,
    'voided',
  );
  assert.equal(calls.filter((call) => call.path.endsWith('/refund')).length, 1);
  buyPrice = '2.500002';
  assert.equal((await send('create_shipping_label', args, 'wrong-price')).status, 409);
});

test('EasyPost resolves a service quote from physical units before buying its rate', async (t) => {
  const rate = {
    id: 'rate_quote',
    mode: 'production',
    shipment_id: 'shp_quote',
    rate: '1.25',
    currency: 'USD',
    service: 'Ground',
  };
  const calls = [];
  const send = provider(t, (db) =>
    easyPostHostOperations({
      db,
      apiKey: 'EZAKstore',
      fetchImpl: async (url, opts) => {
        calls.push({ url, opts });
        if (url.endsWith('/v2/shipments'))
          return Response.json({ id: 'shp_quote', mode: 'production', rates: [rate] });
        return Response.json({
          id: 'shp_quote',
          mode: 'production',
          tracking_code: '123',
          postage_label: { id: 'pl_1' },
          selected_rate: rate,
        });
      },
    }),
  );
  const address = {
    name: 'Customer',
    line1: '201 Market',
    city: 'Seattle',
    state: 'WA',
    country: 'US',
    postalCode: '98101',
  };
  const args = {
    originAddress: address,
    destinationAddress: address,
    parcels: [{ weightGrams: 28.349523125, lengthCm: 2.54 }],
    serviceCode: 'Ground',
    orderId: 'order-123',
  };
  assert.equal((await send('create_shipping_label', args, 'quote')).result.label.rateId, rate.id);
  const { shipment } = JSON.parse(calls[0].opts.body);
  assert.deepEqual(shipment.parcel, { weight: '1.0000', length: '1.0000' });
  assert.equal(shipment.reference, 'order-123');
  assert.equal(shipment.to_address.zip, '98101');
  assert.deepEqual(JSON.parse(calls[1].opts.body), { rate: { id: rate.id } });
  assert.notEqual(
    calls[0].opts.headers['Idempotency-Key'],
    calls[1].opts.headers['Idempotency-Key'],
  );
  assert.equal(
    (await send('create_shipping_label', { ...args, serviceCode: 'Other' })).status,
    409,
  );
  assert.equal(calls.filter((c) => c.url.endsWith('/buy')).length, 1);
});
