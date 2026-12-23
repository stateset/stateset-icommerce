import { describe, it, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { createProviderState } from '../../src/tools/providers/state-store.js';
import {
  createPaymentIntent,
  capturePaymentIntent,
  getPaymentIntent,
  listPaymentIntents,
  configurePaymentProviderState,
  closePaymentProviderState,
  __resetPaymentProviderState,
} from '../../src/tools/providers/payments.js';
import {
  calculateTaxQuote,
  commitTaxTransaction,
  getTaxTransaction,
  configureTaxProviderState,
  closeTaxProviderState,
  __resetTaxProviderState,
} from '../../src/tools/providers/tax.js';
import {
  createShippingLabel,
  trackShippingLabel,
  getShippingLabel,
  configureShippingProviderState,
  closeShippingProviderState,
  __resetShippingProviderState,
} from '../../src/tools/providers/shipping.js';

describe('provider SQLite state persistence & bounded eviction', () => {
  const tempDirs = [];

  function makeTempDb(name = 'provider-state.db') {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-provider-state-'));
    tempDirs.push(dir);
    return path.join(dir, name);
  }

  afterEach(() => {
    closePaymentProviderState();
    configurePaymentProviderState({ dbPath: null });
    __resetPaymentProviderState();

    closeTaxProviderState();
    configureTaxProviderState({ dbPath: null });
    __resetTaxProviderState();

    closeShippingProviderState();
    configureShippingProviderState({ dbPath: null });
    __resetShippingProviderState();

    while (tempDirs.length > 0) {
      fs.rmSync(tempDirs.pop(), { recursive: true, force: true });
    }
  });

  it('persists payment, tax, and shipping state across close and reload', () => {
    const dbPath = makeTempDb();

    configurePaymentProviderState({ dbPath });
    configureTaxProviderState({ dbPath });
    configureShippingProviderState({ dbPath });

    const created = createPaymentIntent({
      amount: '49.99',
      currency: 'USD',
      orderId: 'ord-persist-1',
      idempotencyKey: 'idem-pay-1',
    });
    const captured = capturePaymentIntent({
      intentId: created.intent.id,
      amount: '49.99',
      idempotencyKey: 'idem-cap-1',
    });
    assert.equal(captured.intent.status, 'succeeded');

    const quote = calculateTaxQuote({
      lineItems: [{ id: 'li-1', quantity: 1, unitPrice: '49.99' }],
      shippingAddress: { country: 'US', state: 'CA', postalCode: '94105' },
      idempotencyKey: 'idem-tax-1',
    });
    const committed = commitTaxTransaction({
      quoteId: quote.quote.id,
      transactionReference: 'ref-persist-1',
    });
    assert.equal(committed.transaction.status, 'committed');

    const label = createShippingLabel({
      orderId: 'ord-persist-1',
      originAddress: { country: 'US', state: 'CA', city: 'SF', postalCode: '94105' },
      destinationAddress: { country: 'US', state: 'NY', city: 'NYC', postalCode: '10001' },
      parcels: [{ weightGrams: 500 }],
      idempotencyKey: 'idem-ship-1',
    });
    trackShippingLabel({ labelId: label.label.id, advanceStatus: true });

    // Simulate process restart: close DBs, wipe in-memory maps via null config, then reopen DB
    closePaymentProviderState();
    closeTaxProviderState();
    closeShippingProviderState();

    configurePaymentProviderState({ dbPath: null });
    __resetPaymentProviderState();
    assert.equal(getPaymentIntent(created.intent.id), null);

    configurePaymentProviderState({ dbPath });
    configureTaxProviderState({ dbPath });
    configureShippingProviderState({ dbPath });

    const reloadedIntent = getPaymentIntent(created.intent.id);
    assert.ok(reloadedIntent);
    assert.equal(reloadedIntent.status, 'succeeded');
    assert.equal(reloadedIntent.capturedAmount, '49.99');
    assert.equal(listPaymentIntents().length, 1);

    // Idempotency survives restart
    const replay = createPaymentIntent({
      amount: '49.99',
      currency: 'USD',
      orderId: 'ord-persist-1',
      idempotencyKey: 'idem-pay-1',
    });
    assert.equal(replay.idempotent, true);
    assert.equal(replay.intent.id, created.intent.id);

    const reloadedTax = getTaxTransaction(committed.transaction.id);
    assert.ok(reloadedTax);
    assert.equal(reloadedTax.status, 'committed');

    const reloadedLabel = getShippingLabel(label.label.id);
    assert.ok(reloadedLabel);
    assert.equal(reloadedLabel.status, 'in_transit');
  });

  it('enforces bounded eviction with cascade index cleanup and preserves unbounded sequences', () => {
    const dbPath = makeTempDb('evict.db');
    const state = createProviderState('test-evict', {
      entities: {
        maxSize: 2,
        onEvict: (_k, v) => {
          state.maps.refIndex.delete(v.ref);
        },
      },
      refIndex: { maxSize: 10 },
      sequences: { maxSize: null },
    });
    state.configure({ dbPath });

    state.transaction(() => {
      state.maps.entities.set('e1', { id: 'e1', ref: 'r1' });
      state.maps.refIndex.set('r1', 'e1');
      state.maps.entities.set('e2', { id: 'e2', ref: 'r2' });
      state.maps.refIndex.set('r2', 'e2');
      state.maps.entities.set('e3', { id: 'e3', ref: 'r3' });
      state.maps.refIndex.set('r3', 'e3');
      state.maps.sequences.set('p1', 1);
      state.maps.sequences.set('p2', 2);
      state.maps.sequences.set('p3', 3);
    });

    assert.equal(state.maps.entities.size, 2);
    assert.equal(state.maps.entities.has('e1'), false);
    assert.equal(state.maps.refIndex.has('r1'), false);
    assert.equal(state.maps.refIndex.get('r3'), 'e3');
    assert.equal(state.maps.sequences.size, 3);

    // Reload from disk confirms evicted entries were deleted from SQLite too
    state.reload();
    assert.equal(state.maps.entities.size, 2);
    assert.equal(state.maps.entities.has('e1'), false);
    assert.equal(state.maps.refIndex.has('r1'), false);
    assert.equal(state.maps.sequences.get('p3'), 3);
    state.close();
  });

  it('rolls back both in-memory state and SQLite writes when a mutation throws', () => {
    const dbPath = makeTempDb('rollback.db');
    const state = createProviderState('test-rollback', {
      items: { maxSize: 10 },
    });
    state.configure({ dbPath });

    state.transaction(() => {
      state.maps.items.set('k1', { count: 1 });
    });

    assert.throws(() => {
      state.transaction(() => {
        state.touch('items', 'k1');
        state.maps.items.get('k1').count = 99;
        state.maps.items.set('k2', { count: 2 });
        throw new Error('simulated failure');
      });
    }, /simulated failure/);

    assert.equal(state.maps.items.get('k1').count, 1);
    assert.equal(state.maps.items.has('k2'), false);

    state.reload();
    assert.equal(state.maps.items.get('k1').count, 1);
    assert.equal(state.maps.items.has('k2'), false);
    state.close();
  });
});
