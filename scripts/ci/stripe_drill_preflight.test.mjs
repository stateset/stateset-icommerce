import test from 'node:test';
import assert from 'node:assert/strict';
import { evaluateStripeDrillEnv } from './stripe_drill_preflight.mjs';

const READY = {
  STRIPE_SECRET_KEY: 'sk_test_fixture',
  STRIPE_WEBHOOK_SECRET: 'whsec_fixture',
  STRIPE_ACCOUNT_ID: 'acct_fixture',
};

test('ready only with complete test-mode operator env', () => {
  assert.equal(evaluateStripeDrillEnv(READY).ok, true);
});

test('fails closed with each missing variable named', () => {
  const result = evaluateStripeDrillEnv({});
  assert.equal(result.ok, false);
  assert.deepEqual(result.missing, ['STRIPE_SECRET_KEY', 'STRIPE_WEBHOOK_SECRET', 'STRIPE_ACCOUNT_ID']);
});

test('refuses live keys outright', () => {
  const result = evaluateStripeDrillEnv({ ...READY, STRIPE_SECRET_KEY: 'sk_live_fixture' });
  assert.equal(result.ok, false);
  assert.match(result.refused.join(' '), /test-mode/);
});

test('refuses malformed account ids and blank values', () => {
  assert.equal(evaluateStripeDrillEnv({ ...READY, STRIPE_ACCOUNT_ID: 'nope' }).ok, false);
  assert.equal(evaluateStripeDrillEnv({ ...READY, STRIPE_WEBHOOK_SECRET: '  ' }).ok, false);
});
