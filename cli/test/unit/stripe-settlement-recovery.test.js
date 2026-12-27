import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { StripeLiveRail } from '../../src/adapters/stripe/live-rail.js';
import { decimal, formatMoney } from '../../src/tools/providers/money.js';

const request = { paymentIntentId: 'pi_test', idempotencyKey: 'operation-1' };

// Use a real SQLite operation log. The payment mirror deduplicates by the
// Stripe refund ID just like the native payments repository.
function fixture(t, { refunded = '0.00', status = 'completed' } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'stripe-settlement-'));
  const store = join(dir, 'rail.db');
  const payment = {
    id: 'local-payment',
    currency: 'USD',
    amountExact: '120.00',
    amountRefundedExact: refunded,
    status,
  };
  const refunds = new Map();
  const calls = [];
  const payments = {
    getByExternalId: () => ({ ...payment }),
    get: () => ({ ...payment }),
    markCompleted() {
      payment.status = 'completed';
      return { ...payment };
    },
    createRefundExact({ amount, idempotencyKey }) {
      if (!refunds.has(idempotencyKey)) {
        refunds.set(idempotencyKey, {
          id: 'local-' + idempotencyKey,
          amountExact: amount,
          status: 'pending',
        });
      }
      const refund = refunds.get(idempotencyKey);
      assert.equal(refund.amountExact, amount);
      return { ...refund };
    },
    completeRefund(id) {
      const refund = [...refunds.values()].find((r) => r.id === id);
      assert.equal(refund.status, 'pending');
      payment.amountRefundedExact = formatMoney(
        decimal(payment.amountRefundedExact).plus(refund.amountExact),
      );
      refund.status = 'completed';
      return { ...refund };
    },
  };
  const adapter = {
    config: { stripeAccountId: 'acct_test' },
    createRefund(params, options) {
      calls.push({ ...params, ...options });
      return { ...params, id: 're_' + calls.length, status: 'succeeded', currency: 'usd' };
    },
    capturePaymentIntent(id, params, options) {
      calls.push({ ...params, ...options });
      return {
        id,
        status: 'succeeded',
        amount_received: params.amount_to_capture ?? 12000,
        currency: 'usd',
      };
    },
  };
  let rail;
  const open = () => {
    rail?.close();
    rail = new StripeLiveRail({ store, commerce: { payments }, adapter, autoReconcileGl: false });
    return rail;
  };
  t.after(() => {
    rail?.close();
    rmSync(dir, { recursive: true, force: true });
  });
  return { open, payment, payments, refunds, calls, adapter };
}

test('remaining refund replays after restart and rejects changed instructions', async (t) => {
  const { open, calls } = fixture(t, { refunded: '30.00' });
  const result = await open().refundCharge(request);
  assert.equal(result.refund.amountExact, '90.00');
  const rail = open();
  assert.deepEqual(await rail.refundCharge(request), { ...result, replayed: true });
  for (const changes of [{ amount: '90' }, { reason: 'duplicate' }, { feeRebate: '0.01' }]) {
    await assert.rejects(rail.refundCharge({ ...request, ...changes }), /Idempotency key conflict/);
  }
  assert.equal(calls.length, 1);
});

test('a completed pre-upgrade refund resolves its original amount on retry', async (t) => {
  const { open, calls } = fixture(t, { refunded: '120.00' });
  const { store } = open();
  const hash = createHash('sha256')
    .update(
      JSON.stringify({
        amount: '90.00',
        paymentIntentId: 'pi_test',
        reason: 'requested_by_customer',
      }),
    )
    .digest('hex');
  store.checkOrReserveOperation({
    idempotencyKey: request.idempotencyKey,
    operation: 'refund_charge',
    requestHash: hash,
  });
  store.completeOperation(request.idempotencyKey, {
    response: {
      stripeRefund: { id: 're_old', amount: 9000 },
      refund: { amountExact: '90.00' },
    },
  });
  const rail = open();
  assert.equal((await rail.refundCharge(request)).stripeRefund.id, 're_old');
  await assert.rejects(rail.refundCharge({ ...request, amount: '40' }), /Idempotency key conflict/);
  assert.equal(calls.length, 0);
});

test('retry after local refund completion resumes without a new refund or POST', async (t) => {
  const { open, payment, refunds, calls } = fixture(t);
  const rail = open();
  rail.store.completeOperation = () => {
    throw new Error('lost local acknowledgement');
  };
  await assert.rejects(rail.refundCharge(request), /lost local acknowledgement/);
  assert.equal(payment.amountRefundedExact, '120.00');
  const recovered = await open().refundCharge(request);
  assert.equal(recovered.refund.amountExact, '120.00');
  assert.equal(recovered.refund.status, 'completed');
  assert.equal(refunds.size, 1);
  assert.equal(calls.length, 1);
});

test('explicit partial refund can resume after provider success before local creation', async (t) => {
  const { open, payment, payments, calls } = fixture(t, { refunded: '30.00' });
  const original = payments.createRefundExact;
  payments.createRefundExact = () => {
    throw new Error('local DB offline');
  };
  await assert.rejects(open().refundCharge({ ...request, amount: '40.00' }), /DB offline/);
  payments.createRefundExact = original;
  const rail = open();
  await assert.rejects(rail.refundCharge(request), /Idempotency key conflict/);
  await assert.rejects(rail.refundCharge({ ...request, amount: '30' }), /Idempotency key conflict/);
  const recovered = await rail.refundCharge({ ...request, amount: '40' });
  assert.equal(recovered.stripeRefund.id, 're_1');
  assert.equal(payment.amountRefundedExact, '70.00');
  assert.equal(calls.length, 1);
  assert.equal(calls[0].amount, 4000);
  assert.equal((await rail.refundCharge({ ...request, amount: '40' })).replayed, true);
  await rail.refundCharge({ ...request, idempotencyKey: 'operation-2' });
  assert.equal(calls[1].amount, 5000);
});

test('capture success survives a local outage and resumes only local work', async (t) => {
  const { open, payments, calls } = fixture(t, { status: 'processing' });
  const original = payments.markCompleted;
  payments.markCompleted = () => {
    throw new Error('local DB offline');
  };
  await assert.rejects(open().captureCharge(request), /DB offline/);
  payments.markCompleted = original;
  assert.equal((await open().captureCharge(request)).payment.status, 'completed');
  assert.equal((await open().captureCharge(request)).replayed, true);
  assert.equal(calls.length, 1);
});

test('an uncertain refund prevents same-key and competing dispatch after restart', async (t) => {
  const { open, adapter, refunds } = fixture(t);
  let attempts = 0;
  adapter.createRefund = () => {
    attempts++;
    throw new Error('provider timeout');
  };
  await assert.rejects(open().refundCharge(request), /provider timeout/);
  const rail = open();
  await assert.rejects(rail.refundCharge(request), /reconciliation/);
  await assert.rejects(
    rail.refundCharge({ ...request, idempotencyKey: 'other' }),
    /reconciliation/,
  );
  assert.equal(attempts, 1);
  assert.equal(refunds.size, 0);
});

test('provider amount mismatch creates no local refund and blocks redispatch', async (t) => {
  const { open, adapter, refunds, calls } = fixture(t);
  const original = adapter.createRefund;
  adapter.createRefund = (...args) => ({ ...original(...args), amount: 1000 });
  await assert.rejects(open().refundCharge(request), /does not match/);
  await assert.rejects(open().refundCharge(request), /reconciliation/);
  assert.equal(refunds.size, 0);
  assert.equal(calls.length, 1);
});

test('a definitive refusal can be corrected under a new key', async (t) => {
  const { open, adapter } = fixture(t);
  const original = adapter.createRefund;
  adapter.createRefund = () => {
    throw Object.assign(new Error('invalid Stripe request'), {
      status: 400,
      stripeType: 'invalid_request_error',
    });
  };
  await assert.rejects(open().refundCharge(request), /invalid Stripe request/);
  adapter.createRefund = original;
  const response = await open().refundCharge({ ...request, idempotencyKey: 'fresh' });
  assert.equal(response.refund.status, 'completed');
});

test('a pending refund holds the claim until the original refund is confirmed', async (t) => {
  const { open, adapter, refunds, calls } = fixture(t);
  const original = adapter.createRefund;
  let result;
  adapter.createRefund = (...args) => {
    result = original(...args);
    return { ...result, status: 'pending' };
  };
  await assert.rejects(open().refundCharge(request), /reconciliation/);
  const rail = open();
  await assert.rejects(
    rail.refundCharge({ ...request, idempotencyKey: 'other' }),
    /reconciliation/,
  );
  await assert.rejects(rail.refundCharge(request), /reconciliation/);
  for (const changes of [
    { id: 're_wrong' },
    { payment_intent: 'pi_wrong' },
    { amount: 10 },
    { currency: 'eur' },
  ]) {
    adapter.retrieveRefund = () => ({ ...result, ...changes });
    await assert.rejects(rail.refundCharge(request), /does not match/);
  }
  assert.equal(refunds.size, 0);
  adapter.retrieveRefund = (id) => {
    assert.equal(id, result.id);
    return result;
  };
  assert.equal((await rail.refundCharge(request)).refund.status, 'completed');
  assert.equal((await rail.refundCharge(request)).replayed, true);
  assert.equal(calls.length, 1);
  assert.equal(refunds.size, 1);
});

test('a processing capture recovers by GET while a stale response cannot overwrite success', async (t) => {
  const { open, payment, adapter, calls } = fixture(t, { status: 'processing' });
  const original = adapter.capturePaymentIntent;
  let result;
  adapter.capturePaymentIntent = (...args) => {
    result = original(...args);
    return { ...result, status: 'processing', amount_received: 0 };
  };
  await assert.rejects(open().captureCharge(request), /reconciliation/);
  const rail = open();
  await assert.rejects(
    rail.captureCharge({ ...request, idempotencyKey: 'other' }),
    /reconciliation/,
  );
  assert.equal(payment.status, 'processing');
  let finish;
  const pending = new Promise((resolve) => {
    finish = resolve;
  });
  let signal;
  const started = new Promise((resolve) => {
    signal = resolve;
  });
  adapter.retrievePaymentIntent = (id) => {
    assert.equal(id, request.paymentIntentId);
    signal();
    return pending;
  };
  const stale = rail.captureCharge(request);
  await started;
  adapter.retrievePaymentIntent = () => result;
  assert.equal((await rail.captureCharge(request)).payment.status, 'completed');
  finish({ ...result, status: 'processing', amount_received: 0 });
  await assert.rejects(stale, /no longer active/);
  assert.equal((await rail.captureCharge(request)).replayed, true);
  assert.equal(calls.length, 1);
});

test('a failed refund leaves no local refund and releases only for a new key', async (t) => {
  const { open, adapter, calls, refunds } = fixture(t);
  const original = adapter.createRefund;
  adapter.createRefund = (...args) => ({ ...original(...args), status: 'failed' });
  await assert.rejects(open().refundCharge(request), /failed/);
  adapter.createRefund = original;
  const rail = open();
  await assert.rejects(rail.refundCharge(request), /new idempotency key/);
  assert.equal(refunds.size, 0);
  assert.equal(
    (await rail.refundCharge({ ...request, idempotencyKey: 'new' })).refund.status,
    'completed',
  );
  assert.equal(calls.length, 2);
});

test('partial capture cannot mark the entire authorization completed', async (t) => {
  const { open, payment, calls } = fixture(t, { status: 'processing' });
  await assert.rejects(open().captureCharge({ ...request, amount: '40' }), /Partial capture/);
  assert.equal(payment.status, 'processing');
  assert.equal(calls.length, 0);
});

test('an incomplete provider success is never posted locally', async (t) => {
  for (const key of ['currency', 'amount', 'payment_intent']) {
    const { open, adapter, calls, refunds } = fixture(t);
    const original = adapter.createRefund;
    adapter.createRefund = (...args) => ({ ...original(...args), [key]: undefined });
    await assert.rejects(open().refundCharge(request), /does not match/);
    await assert.rejects(open().refundCharge(request), /reconciliation/);
    assert.equal(refunds.size, 0);
    assert.equal(calls.length, 1);
  }
});
