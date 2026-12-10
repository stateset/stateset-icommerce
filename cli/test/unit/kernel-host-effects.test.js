import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hostEffectDigest } from '../../src/kernel-host-digest.js';
import { executeHostEffect } from '../../src/kernel-host-effects.js';

function driver(invoke, proveResult) {
  const args = { amount: '12.50', token: 'secret-source-token' };
  const publicIntent = {
    args_digest: hostEffectDigest(args),
    context_digest: hostEffectDigest('store'),
    effect: { amount: args.amount },
  };
  const prepared = { args, publicIntent, invoke, proveResult };
  const command = {
    command_id: 'c1',
    command_type: 'host.a2a_pay',
    mode: 'apply',
    idempotency_key: 'same-key',
    payload: publicIntent,
  };
  const receipt = {
    receipt_id: 'dispatch',
    command_type: command.command_type,
    command_id: 'c1',
    idempotency_key: 'same-key',
    status: 'pending',
    audit_hash: 'sealed-claim',
    result: { intent: publicIntent },
  };
  const claims = [];
  let latest;
  const commerce = {
    async beginKernelHostEffect(envelope) {
      if (envelope.mode === 'preview' && !latest)
        return { receipt: { ...receipt, status: 'previewed' } };
      if (latest) return { receipt: structuredClone(latest) };
      latest = receipt;
      return { receipt: structuredClone(receipt), claim_token: 'worker-secret' };
    },
    async finishKernelHostEffect(_envelope, _policy, confirmation) {
      assert.equal(confirmation.claim_token, 'worker-secret');
      claims.push(confirmation.evidence);
      const confirmed = confirmation.evidence.outcome === 'confirmed';
      latest = {
        ...receipt,
        receipt_id: 'settled',
        audit_hash: 'sealed-outcome',
        status: confirmed ? 'succeeded' : 'failed',
        result: { ...receipt.result, evidence: confirmation.evidence },
        error_code: confirmed ? null : 'kernel.host_effect_uncertain',
      };
      return structuredClone(latest);
    },
  };
  const run = (opts = {}) =>
    executeHostEffect({ commerce, command, prepared, policy: {}, ...opts });
  return { claims, run, command, prepared, commerce };
}

test('a worker resumed after its dispatch authority expires records a definite failure', async () => {
  for (const claim of ['deadline', 'authority', 'approval', 'mandate']) {
    let sent = 0;
    const d = driver(
      () => {
        sent++;
      },
      () => ({ confirmed: true }),
    );
    const expires = '2020-01-01T00:00:00Z';
    const value = claim === 'deadline' ? expires : { expires_at: expires };
    const result = await d.run({ command: { ...d.command, [claim]: value } });
    assert.equal(sent, 0);
    assert.equal(result.success, false);
    assert.equal(d.claims[0].outcome, 'failed');
    assert.equal(d.claims[0].summary.reason, 'host_dispatch_authority_expired');
  }
});

test('external effect binds scope and args, redacts provider data, and never reissues on exact replay', async () => {
  let count = 0;
  const result = {
    success: true,
    providerReceipt: 'R1',
    privateKey: 'private-provider-credential',
  };
  const d = driver(
    async (args, execution) => {
      count++;
      assert.equal(args.token, 'secret-source-token');
      assert.equal(execution.idempotencyKey, 'same-key');
      return result;
    },
    async (value) => ({ confirmed: true, summary: { reference: value.providerReceipt } }),
  );
  assert.equal((await d.run({ command: { ...d.command, mode: 'preview' } })).preview, true);
  assert.equal(count, 0);
  const settled = await d.run();
  assert.equal(settled.reference, 'R1');
  assert.equal(d.claims[0].result_digest, hostEffectDigest(result));
  assert.equal(settled.success, true);
  assert.doesNotMatch(
    JSON.stringify(settled),
    /worker-secret|secret-source-token|private-provider-credential/,
  );
  assert.deepEqual(await d.run(), settled);
  assert.deepEqual(
    await d.run({ command: { ...d.command, mode: 'preview' }, replayOf: settled.receipt }),
    settled,
  );
  assert.equal(count, 1);
  await assert.rejects(
    d.run({
      command: { ...d.command, payload: { ...d.command.payload, context_digest: '0'.repeat(64) } },
    }),
    /does not match/,
  );
});

test('an uncertain provider response stays failed on retry and errors retain no secret provider message', async () => {
  let count = 0;
  const d = driver(
    async () => {
      count++;
      throw new Error('secret-after-dispatch');
    },
    () => ({ confirmed: true, summary: {} }),
  );
  const settled = await d.run();
  assert.equal(settled.success, false);
  assert.equal(d.claims[0].outcome, 'unknown');
  assert.doesNotMatch(JSON.stringify(settled), /secret-after-dispatch/);
  await d.run();
  assert.equal(count, 1);
});

test('a lost acknowledgement or malformed proof cannot result in another dispatch', async () => {
  let count = 0;
  let unblock;
  const waiting = new Promise((resolve) => {
    unblock = resolve;
  });
  const d = driver(
    async () => {
      count++;
      await waiting;
      return { id: 'R2' };
    },
    () => ({ confirmed: true, summary: { invalid: new Date() } }),
  );
  const original = d.run();
  const second = await d.run();
  assert.equal(second.success, false);
  assert.equal(second.code, 'kernel.host_effect_pending');
  unblock();
  const result = await original;
  assert.equal(result.success, false);
  assert.equal(d.claims[0].outcome, 'unknown');
  assert.equal(count, 1);
});

test('host digest binds order-independent objects and rejects lossy numeric or non-JSON arguments', () => {
  assert.equal(hostEffectDigest({ a: 1, b: [2, 3] }), hostEffectDigest({ b: [2, 3], a: 1 }));
  for (const value of [NaN, Infinity, 2 ** 54, { value: undefined }, new Date(), Array(1)]) {
    assert.throws(() => hostEffectDigest(value));
  }
});

test('claims are never consumed by replay with apply or by conflicting idempotency keys', async () => {
  const d = driver(
    async () => ({ id: 'R3' }),
    () => ({ confirmed: true, summary: { reference: 'R3' } }),
  );
  await assert.rejects(d.run({ replayOf: {} }), /preview envelope/);
  d.prepared.args.idempotencyKey = 'different';
  await assert.rejects(d.run(), /idempotency key must match/);
  delete d.prepared.args.idempotencyKey;
  d.prepared.publicResult = () => ({ artifact: 'store:export/R3' });
  const completed = await d.run();
  assert.equal(completed.artifact, 'store:export/R3');
  assert.equal((await d.run()).artifact, undefined);
});

test('lost finish acknowledgements retry only the confirmation and preserve the dispatch receipt', async () => {
  let calls = 0;
  const d = driver(
    async () => {
      calls++;
      return { id: 'R5' };
    },
    () => ({ confirmed: true, summary: { reference: 'R5' } }),
  );
  const finish = d.commerce.finishKernelHostEffect;
  let tries = 0;
  d.commerce.finishKernelHostEffect = async (...args) => {
    tries++;
    if (tries === 1) throw new Error('dropped confirmation');
    return finish(...args);
  };
  assert.equal((await d.run()).success, true);
  assert.equal(tries, 2);
  assert.equal(calls, 1);
  const unavailable = driver(
    async () => ({ id: 'R6' }),
    () => ({ confirmed: true, summary: { reference: 'R6' } }),
  );
  unavailable.commerce.finishKernelHostEffect = async () => {
    throw new Error('store unavailable');
  };
  const pending = await unavailable.run();
  assert.equal(pending.success, false);
  assert.equal(pending.receipt.status, 'pending');
  assert.equal(pending.receipt.idempotency_key, 'same-key');
});
