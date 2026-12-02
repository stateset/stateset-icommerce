import assert from 'node:assert/strict';
import { it } from 'node:test';
import { A2AStore } from '../../src/a2a/store.js';
import { createA2AService } from '../../src/a2a/index.js';
import { fromSmallestUnit, toSmallestUnit } from '../../src/a2a/assets.js';

it('converts decimal amounts with exact integer scaling', () => {
  assert.equal(toSmallestUnit('1.000001'), 1000001);
  assert.equal(toSmallestUnit('0.00000001', 8), 1);
  assert.equal(toSmallestUnit('0.000000000000000001', 18), 1);
  assert.equal(toSmallestUnit('1.2300000'), 1230000);
  assert.equal(toSmallestUnit(1e-8, 8), 1);
  assert.equal(fromSmallestUnit(1, 18), 1e-18);
  assert.equal(fromSmallestUnit(1000001), 1.000001);
});

it('refuses sub-unit, malformed, and unsafe amounts instead of rounding', () => {
  for (const value of ['1.0000001', '0.0000005']) {
    assert.throws(() => toSmallestUnit(value), /at most 6 decimal places/);
  }
  for (const value of ['1oops', '', 'NaN', Infinity, NaN, null]) {
    assert.throws(() => toSmallestUnit(value), /decimal amount|finite amount/);
  }
  assert.throws(() => toSmallestUnit('1.000000000000000001', 18), /exact numeric range/);
  assert.throws(() => toSmallestUnit('9007199254.740993'), /exact numeric range/);
  assert.throws(() => toSmallestUnit('9007199254.740991'), /exact numeric range/);
  assert.throws(() => fromSmallestUnit('9007199254740993'), /exact numeric range/);
  assert.throws(() => fromSmallestUnit(9007199254740991, 6), /exact numeric range/);
  assert.throws(() => toSmallestUnit('1', 1000), /Asset decimals/);
});

it('persists supported exact payment units and refuses sub-unit amounts', async (t) => {
  const store = new A2AStore({ dbPath: ':memory:' });
  t.after(() => store.close());
  const service = createA2AService(
    { a2a: () => store, x402: () => ({ getAgentByWallet: () => null }) },
    { walletAddress: 'buyer', agentId: 'buyer-agent' },
  );
  await assert.rejects(
    service.pay({ to: 'seller', amount: '0.0000001', asset: 'USDC' }),
    /at most 6 decimal places/,
  );
  assert.equal(store.listPayments().length, 0);
  const result = await service.pay({ to: 'seller', amount: '1.000001', asset: 'USDC' });
  const payment = store.getPayment(result.payment.id);
  assert.equal(payment.amount, '1000001');
  assert.equal(payment.amount_decimal, '1.000001');
});
