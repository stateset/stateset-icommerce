// The pieces of stateset-network a federated seller depends on: the canonical
// text the network verifies receipts over, and listing names and prices the
// network accepts.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createPublicKey, verify } from 'node:crypto';
import { canonical, offerName, offerPrice, signReceipt, storeKey } from '../bin/stateset-network.js';

test('canonical text sorts keys at every level', () => {
  assert.equal(canonical({ b: 1, a: { d: [2, { z: 1, y: 2 }], c: 'x' } }), '{"a":{"c":"x","d":[2,{"y":2,"z":1}]},"b":1}');
});

test('listing names and prices fit the network rules', () => {
  assert.equal(offerName('Café sensor <v2> & co'), 'Caf sensor v2 co');
  assert.equal(offerName('_hidden'), 'Item _hidden');
  assert.equal(offerName(''), 'Store item');
  assert.ok(offerName('x'.repeat(80)).length <= 48);
  assert.equal(offerPrice(18.5), '18.50');
  assert.equal(offerPrice('42'), '42.00');
  assert.equal(offerPrice(999), '150.00');
  assert.equal(offerPrice(0), null);
});

test('a receipt signed with the store key verifies against its public key', () => {
  const state = {};
  const { publicKey } = storeKey(state);
  const receipt = { orderId: 'o1', storeId: 'store-1', totalAmount: '37.00', items: [{ sku: 'FS-1', quantity: 2 }] };
  const signature = signReceipt(state, receipt);
  const key = createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: publicKey }, format: 'jwk' });
  assert.equal(verify(null, Buffer.from(canonical(receipt)), key, Buffer.from(signature, 'base64url')), true);
  assert.equal(storeKey(state).publicKey, publicKey, 'the key persists in state');
});
