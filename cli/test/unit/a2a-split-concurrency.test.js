import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { it } from 'node:test';

import { addDecimals } from '../../src/utils/exact-decimal.js';
import { A2AStore } from '../../src/a2a/store.js';
import { createSplitPaymentService } from '../../src/a2a/splits.js';
import { createA2AServiceBinding } from '../../src/mcp/a2a-service.js';

it('claims a split once across SQLite connections and supplies recipient idempotency keys', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'stateset-split-race-'));
  const firstStore = new A2AStore({ dbPath: join(dir, 'store.db') });
  const secondStore = new A2AStore({ dbPath: firstStore.dbPath });
  t.after(() => {
    firstStore.close();
    secondStore.close();
    rmSync(dir, { recursive: true, force: true });
  });
  const first = createSplitPaymentService(createA2AServiceBinding(firstStore).a2a());
  const second = createSplitPaymentService(createA2AServiceBinding(secondStore).a2a());
  const created = await first.createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: 100,
    recipients: [
      { address: 'alice', percent: 50 },
      { address: 'bob', percent: 50 },
    ],
  });
  const splitId = created.splitPayment.id;
  const calls = [];
  const pay = async (to, amount, asset, network, memo, options) => {
    calls.push({ to, amount, ...options });
    return { id: `payment-${calls.length}`, status: 'completed' };
  };
  const attempts = await Promise.allSettled([
    first.executeSplitPayment(splitId, pay),
    second.executeSplitPayment(splitId, pay),
  ]);
  assert.equal(attempts.filter((entry) => entry.status === 'fulfilled').length, 1);
  assert.match(
    attempts.find((entry) => entry.status === 'rejected').reason.message,
    /Expected: pending/,
  );
  assert.deepEqual(calls.map(({ to }) => to).sort(), ['alice', 'bob']);
  assert.equal(addDecimals(calls.map((call) => call.amount)), '100.00');
  for (const recipient of created.splitPayment.recipients) {
    assert.equal(
      calls.find((call) => call.to === recipient.recipientAddress).idempotencyKey,
      `a2a-split:${splitId}:${recipient.id}`,
    );
  }
  firstStore.close();
  await assert.rejects(first.executeSplitPayment(splitId, pay), /status: completed/);
  assert.equal(calls.length, 2);
});
