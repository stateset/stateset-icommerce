import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { NativeProtocolOrderBridge } from '../src/native-bridge.mjs';

function createInMemoryStore() {
  const tables = new Map();
  return {
    collection(name) {
      if (!tables.has(name)) tables.set(name, new Map());
      const map = tables.get(name);
      return {
        get: (k) => map.get(k) ?? null,
        set: (k, v) => map.set(k, v),
      };
    },
  };
}

describe('NativeProtocolOrderBridge', () => {
  it('materializes native order linkage on ICP quote acceptance, is idempotent, and hands off to fulfillment', async () => {
    const store = createInMemoryStore();
    const calls = { accept: 0, fulfill: 0 };

    const checkout = {
      async accept({ quoteId }) {
        calls.accept++;
        return {
          id: 'op-1',
          status: 'succeeded',
          orderId: 'ord-native-42',
          receipt: { receipt_id: 'rcpt-42', result: { order_id: 'ord-native-42', quoteId } },
        };
      },
    };
    const fulfillment = {
      async fulfill({ orderId, trackingNumber }) {
        calls.fulfill++;
        return { status: 'shipped', shipmentId: 'shp-42', orderId, trackingNumber };
      },
    };
    const commerce = {
      orders: {
        async get(id) {
          return { id, status: 'confirmed', totalAmount: '99.00' };
        },
      },
    };

    const bridge = new NativeProtocolOrderBridge({ store, checkout, fulfillment, commerce });

    const first = await bridge.acceptAndMaterializeOrder({
      intentId: 'intent-1',
      quoteId: 'quote-1',
    });
    assert.equal(first.linked, true);
    assert.equal(first.existing, false);
    assert.equal(first.link.orderId, 'ord-native-42');
    assert.equal(first.nativeOrder.status, 'confirmed');
    assert.equal(calls.accept, 1);

    // Retry with same intent & quote returns persisted link without double checkout
    const retry = await bridge.acceptAndMaterializeOrder({
      intentId: 'intent-1',
      quoteId: 'quote-1',
    });
    assert.equal(retry.existing, true);
    assert.equal(calls.accept, 1);

    // Conflicting quote for same intent fails closed
    await assert.rejects(
      () => bridge.acceptAndMaterializeOrder({ intentId: 'intent-1', quoteId: 'quote-other' }),
      /different quote/,
    );

    const lookup = await bridge.getOrderForIntent('intent-1');
    assert.equal(lookup.link.orderId, 'ord-native-42');
    assert.equal(lookup.nativeOrder.id, 'ord-native-42');

    const shipped = await bridge.fulfillIntent('intent-1', { trackingNumber: '1ZTRACK' });
    assert.equal(calls.fulfill, 1);
    assert.equal(shipped.link.shipmentId, 'shp-42');
    assert.equal(shipped.link.fulfillmentStatus, 'shipped');
  });
});
