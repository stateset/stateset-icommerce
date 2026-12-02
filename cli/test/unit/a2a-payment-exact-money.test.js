import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { it } from 'node:test';
import { A2AStore } from '../../src/a2a/store.js';
import { A2A_SCHEMA } from '../../src/a2a/store/schema.js';
import { loadDatabaseCtor } from '../../src/a2a/store/sqlite.js';
import { createA2AService } from '../../src/a2a/index.js';
import { createIntegratedA2AService } from '../../src/a2a/integration.js';
import { createAgentRuntime, makeCommerceProxy } from '../../src/a2a/agent-runtime.js';
import { a2aTools } from '../../src/tools/a2a.js';
import { createSplitPaymentService } from '../../src/a2a/splits.js';
import { toSmallestUnitExact } from '../../src/a2a/assets.js';

function fixture(t) {
  const directory = mkdtempSync(join(tmpdir(), 'a2a-exact-payment-'));
  const dbPath = join(directory, 'payments.db');
  const stores = [];
  t.after(() => {
    for (const store of stores) store.close();
    rmSync(directory, { recursive: true, force: true });
  });
  const open = () => {
    const store = new A2AStore(dbPath);
    store.init();
    stores.push(store);
    return store;
  };
  return { open, dbPath };
}

const service = (store, config = {}) =>
  createA2AService(makeCommerceProxy(store), {
    walletAddress: 'buyer',
    agentId: 'buyer-agent',
    ...config,
  });
const pay = {
  to: 'seller',
  amount: '1.000000000000000001',
  asset: 'ETH',
  network: 'ethereum',
  idempotencyKey: 'purchase-1',
};

it('round trips exact wide payments, single base units and tool inputs through SQLite', async (t) => {
  const { open } = fixture(t);
  const store = open();
  const a2a = service(store);
  for (const [i, amount] of [
    '999999999999999999.000000000000000001',
    '0.000000000000000001',
  ].entries()) {
    const result = await a2a.pay({ ...pay, amount, idempotencyKey: `pay-${i}` });
    assert.equal(result.payment.amount, amount);
    const stored = store.getPayment(result.payment.id);
    assert.equal(stored.amount_decimal, amount);
    assert.equal(stored.asset_decimals, 18);
    assert.equal(stored.money_status, 'exact');
    assert.equal(
      store.db
        .prepare(
          'SELECT typeof(amount) AS units, typeof(amount_decimal) AS decimal FROM a2a_payments WHERE id=?',
        )
        .get(stored.id).units,
      'text',
    );
    assert.equal((await a2a.getPayments()).find((p) => p.id === stored.id).amount, amount);
  }
  const input = a2aTools.find((tool) => tool.name === 'a2a_pay').inputSchema.amount;
  assert.equal(input.parse(pay.amount), pay.amount);
  for (const amount of ['NaN', '1e2', '0', '-1', '1oops'])
    assert.equal(input.safeParse(amount).success, false);
  store.close();
  assert.equal(open().listPayments().length, 2);
});

it('rejects malformed, unknown-precision, sub-unit and inconsistent payment records before insertion', async (t) => {
  const { open } = fixture(t);
  const store = open();
  const a2a = service(store);
  for (const amount of [NaN, Infinity, 'oops', '0', '-1', '0.0000000000000000001']) {
    await assert.rejects(a2a.pay({ ...pay, amount }));
  }
  await assert.rejects(a2a.pay({ ...pay, asset: 'UNKNOWN' }), /Unsupported asset/);
  assert.throws(
    () =>
      store.createPayment({
        sender_address: 'buyer',
        recipient_address: 'seller',
        amount: '1000001',
        amount_decimal: '1',
        asset: 'USDC',
      }),
    /disagrees/,
  );
  assert.equal(store.listPayments().length, 0);
});

it('binds durable idempotency to transfer semantics across connections and restarts', async (t) => {
  const { open } = fixture(t);
  const first = open();
  const second = open();
  const results = await Promise.all([
    service(first).pay(pay),
    service(second).pay({ ...pay, amount: '01.000000000000000001' }),
  ]);
  assert.equal(results[0].payment.id, results[1].payment.id);
  assert.equal(results.filter((r) => r.replayed).length, 1);
  assert.equal(first.listPayments().length, 1);
  first.close();
  second.close();
  const restarted = service(open());
  assert.equal((await restarted.pay(pay)).replayed, true);
  for (const changed of [
    { to: 'another-seller' },
    { amount: '2' },
    { memo: 'changed' },
    { network: 'base' },
  ]) {
    await assert.rejects(restarted.pay({ ...pay, ...changed }), /different request/);
  }
  await assert.rejects(
    service(open(), { walletAddress: 'another-buyer' }).pay(pay),
    /different request/,
  );
});

it('does not let an integration response cache bypass durable request validation', async (t) => {
  const store = fixture(t).open();
  const integrated = createIntegratedA2AService(service(store), {
    idempotency: {
      execute: () => {
        throw new Error('Payment must not use a process-local cache');
      },
    },
  });
  await integrated.pay(pay);
  assert.equal((await integrated.pay(pay)).replayed, true);
  await assert.rejects(integrated.pay({ ...pay, amount: '2' }), /different request/);
});

it('refuses payment when integrated authorization fails or returns no decision', async (t) => {
  const store = fixture(t).open();
  for (const evaluate of [
    () => {
      throw new Error('policy unavailable');
    },
    () => null,
    () => ({}),
  ]) {
    const integrated = createIntegratedA2AService(service(store), { rules: { evaluate } });
    await assert.rejects(integrated.pay(pay), /policy unavailable|blocked by rules/);
  }
  assert.equal(store.listPayments().length, 0);
});

it('claims a transfer once and refuses changed persisted instructions', async (t) => {
  const { open } = fixture(t);
  const a = open();
  const b = open();
  const result = await service(a).pay(pay);
  assert.ok(a.claimPayment(result.payment.id));
  assert.equal(b.claimPayment(result.payment.id), null);
  assert.throws(() => b.updatePayment(result.payment.id, { status: 'pending' }), /cannot be reset/);
  const another = await service(a).pay({ ...pay, idempotencyKey: 'tampered' });
  assert.throws(() => a.updatePayment(another.payment.id, { memo: 'changed' }), /not allowed/);
  a.db
    .prepare('UPDATE a2a_payments SET recipient_address=? WHERE id=?')
    .run('changed', another.payment.id);
  assert.throws(() => b.claimPayment(another.payment.id), /fingerprint mismatch/);
});

it('keeps a claim after process death and does not automatically send again', async (t) => {
  const { open, dbPath } = fixture(t);
  const store = open();
  const result = await service(store).pay(pay);
  store.close();
  const child = spawnSync(process.execPath, [
    '--input-type=module',
    '-e',
    `
    import { A2AStore } from ${JSON.stringify(new URL('../../src/a2a/store.js', import.meta.url).href)};
    const store = new A2AStore(process.argv[1]);
    if (!store.claimPayment(process.argv[2])) process.exit(1);
    process.kill(process.pid, 'SIGKILL');
  `,
    dbPath,
    result.payment.id,
  ]);
  assert.equal(child.signal, 'SIGKILL', child.stderr.toString());
  const restarted = open();
  assert.equal(restarted.getPayment(result.payment.id).status, 'processing');
  assert.equal(restarted.claimPayment(result.payment.id), null);
  const replay = await service(restarted).pay(pay);
  assert.equal(replay.reconciliationRequired, true);
  assert.equal(replay.payment.id, result.payment.id);
});

it('allows only one claimant across separate Node processes', async (t) => {
  const { open, dbPath } = fixture(t);
  const store = open();
  const { payment } = await service(store).pay(pay);
  store.close();
  const claim = () =>
    new Promise((resolve, reject) => {
      const child = spawn(process.execPath, [
        '--input-type=module',
        '-e',
        `
      import { A2AStore } from ${JSON.stringify(new URL('../../src/a2a/store.js', import.meta.url).href)};
      const store = new A2AStore(process.argv[1]);
      process.stdout.write(JSON.stringify(Boolean(store.claimPayment(process.argv[2]))));
      store.close();
    `,
        dbPath,
        payment.id,
      ]);
      let stdout = '';
      let stderr = '';
      child.stdout.on('data', (chunk) => {
        stdout += chunk;
      });
      child.stderr.on('data', (chunk) => {
        stderr += chunk;
      });
      child.on('error', reject);
      child.on('close', (code) =>
        code === 0 ? resolve(JSON.parse(stdout)) : reject(new Error(stderr)),
      );
    });
  assert.equal((await Promise.all([claim(), claim()])).filter(Boolean).length, 1);
});

it('does not convert a status-lookup outage into a failed payment', async (t) => {
  const store = fixture(t).open();
  const a2a = service(store);
  const originalFetch = global.fetch;
  t.after(() => {
    global.fetch = originalFetch;
  });
  global.fetch = async () => {
    throw new Error('provider lookup unavailable');
  };
  for (const status of ['submitted', 'unknown', 'completed']) {
    const { payment } = await a2a.pay({
      ...pay,
      amount: '0.001',
      asset: 'BTC',
      network: 'bitcoin',
      idempotencyKey: status,
    });
    store.updatePayment(payment.id, { status, tx_hash: 'a'.repeat(64) });
    const result = await a2a.refreshPayment(payment.id);
    assert.equal(result.success, false);
    assert.equal(result.refreshed, false);
    assert.equal(result.reason, 'status_unavailable');
    assert.equal(result.onChain, null);
    assert.equal(result.payment.status, status);
    assert.equal(store.getPayment(payment.id).status, status);
    assert.match(result.payment.statusLookupError, /lookup unavailable/);
  }
});

it('stores the sequencer effect identity before submission and retains an unknown response', async (t) => {
  const { open } = fixture(t);
  const store = open();
  let submissions = 0;
  const commerce = {
    a2a: () => store,
    x402: () => ({
      getAgentByWallet: () => null,
      createIntent: (input) => ({ ...input, id: 'intent-durable' }),
      signIntent: (id) => ({ id }),
    }),
  };
  const a2a = createA2AService(commerce, {
    walletAddress: 'buyer',
    signingKey: { privateKey: 'test', publicKey: 'test' },
    sequencerClient: {
      submitPaymentIntent: async () => {
        submissions++;
        const row = store.listPayments()[0];
        assert.equal(row.intent_id, 'intent-durable');
        assert.equal(row.status, 'processing');
        throw new Error('response lost');
      },
    },
  });
  const request = { ...pay, asset: 'USDC', amount: '1' };
  await assert.rejects(a2a.pay(request), /outcome unknown/);
  assert.equal(store.listPayments()[0].status, 'unknown');
  assert.equal((await a2a.pay(request)).reconciliationRequired, true);
  assert.equal(submissions, 1);
});

it('settles wide exact amounts once through the actual runtime and retains lost outcomes', async (t) => {
  const { open } = fixture(t);
  const store = open();
  const calls = [];
  const runtime = createAgentRuntime({
    commerce: makeCommerceProxy(store),
    walletAddress: 'buyer',
    agentId: 'buyer-agent',
    settlement: {
      chainId: 'ethereum',
      getAddress: async () => 'buyer',
      hasSufficientFunds: async () => ({ sufficient: true }),
      settle: async (request) => {
        calls.push(request);
        if (request.memo === 'lose response') throw new Error('response lost');
        return { success: true, txHash: 'tx-1' };
      },
    },
  });
  t.after(() => runtime.destroy());
  const first = await runtime.pay(pay);
  assert.equal(first.payment.status, 'completed');
  assert.equal(first.payment.amount, pay.amount);
  assert.equal(calls[0].amount, pay.amount);
  assert.equal((await runtime.pay(pay)).replayed, true);
  assert.equal(calls.length, 1);
  await assert.rejects(
    runtime.pay({ ...pay, memo: 'lose response', idempotencyKey: 'lost' }),
    /response lost/,
  );
  assert.equal(store.getPaymentByIdempotencyKey('lost').status, 'unknown');
  assert.equal(
    (await runtime.pay({ ...pay, memo: 'lose response', idempotencyKey: 'lost' }))
      .reconciliationRequired,
    true,
  );
  assert.equal(calls.length, 2);
});

it('sums exact base units and refuses scalar totals across assets or networks', async (t) => {
  const store = fixture(t).open();
  const a2a = service(store);
  for (const [i, amount] of [pay.amount, '0.000000000000000001'].entries()) {
    const result = await a2a.pay({ ...pay, amount, idempotencyKey: String(i) });
    store.updatePayment(result.payment.id, { status: 'completed' });
  }
  assert.equal(store.sumPayments(), '1.000000000000000002');
  assert.equal((await a2a.getBalance()).totalSent, '1.000000000000000002');
  const other = await a2a.pay({ ...pay, amount: '2', network: 'base', idempotencyKey: 'other' });
  store.updatePayment(other.payment.id, { status: 'completed' });
  assert.throws(() => store.sumPayments(), /one asset and network/);
  const balance = await a2a.getBalance({ includeBreakdown: false });
  assert.equal(balance.totalSent, null);
  assert.equal(balance.aggregateTotalsMeaningful, false);
  assert.equal((await a2a.getBalance({ network: 'ethereum' })).netFlow, '-1.000000000000000002');
});

it('keeps locally recorded split transfers pending and reconciles without sending again', async (t) => {
  const { open } = fixture(t);
  const store = open();
  const a2a = service(store);
  const splits = createSplitPaymentService(store);
  const { splitPayment } = await splits.createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: pay.amount,
    asset: 'ETH',
    network: 'ethereum',
    recipients: [
      { address: 'alice', percent: '50' },
      { address: 'bob', percent: '50' },
    ],
  });
  let calls = 0;
  const result = await splits.executeSplitPayment(
    splitPayment.id,
    async (to, amount, asset, network, memo, { idempotencyKey }) => {
      calls++;
      return a2a.pay({ to, amount, asset, network, memo, idempotencyKey });
    },
  );
  assert.equal(result.success, false);
  assert.equal(result.splitPayment.status, 'processing');
  assert.equal(result.reconciliationRequired, true);
  const rows = store.listPayments();
  assert.equal(
    rows.reduce((sum, p) => sum + BigInt(p.amount), 0n),
    1000000000000000001n,
  );
  store.updatePayment(rows[0].id, { status: 'completed', tx_hash: 'external-evidence-1' });
  assert.equal(store.reconcileSplitPayment(splitPayment.id).status, 'processing');
  store.updatePayment(rows[1].id, { status: 'completed', tx_hash: 'external-evidence-2' });
  store.close();
  const restarted = open();
  const reconciled = restarted.reconcileSplitPayment(splitPayment.id);
  assert.equal(reconciled.status, 'completed');
  restarted.updateSplitPayment(splitPayment.id, { completed_at: '2026-01-01T00:00:00.000Z' });
  assert.equal(
    restarted.reconcileSplitPayment(splitPayment.id).completed_at,
    '2026-01-01T00:00:00.000Z',
  );
  assert.ok(reconciled.recipients.every((r) => r.status === 'completed' && r.payment_id));
  assert.equal(calls, 2);
  assert.equal(restarted.listPayments().length, 2);
});

it('does not mark malformed, rejected or ambiguous split callbacks complete', async (t) => {
  const store = fixture(t).open();
  const splits = createSplitPaymentService(store);
  for (const result of [
    null,
    { id: 'no-status' },
    { success: false },
    { success: false, payment: { id: 'contradictory', status: 'completed' } },
    { id: 'lost', status: 'unknown' },
  ]) {
    const { splitPayment } = await splits.createSplitPayment({
      senderAddress: 'buyer',
      totalAmount: '2',
      recipients: [
        { address: 'alice', percent: '50' },
        { address: 'bob', percent: '50' },
      ],
    });
    const executed = await splits.executeSplitPayment(splitPayment.id, async () => result);
    assert.equal(executed.success, false);
    assert.equal(executed.splitPayment.status, 'processing');
    assert.equal(store.reconcileSplitPayment(splitPayment.id).status, 'processing');
    assert.ok(
      store.getSplitPayment(splitPayment.id).recipients.every((r) => r.status === 'unknown'),
    );
  }
});

it('reconciles a crash between payment completion and recipient update using stable identities', async (t) => {
  const store = fixture(t).open();
  const splits = createSplitPaymentService(store);
  const a2a = service(store);
  const { splitPayment } = await splits.createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: '2',
    recipients: [
      { address: 'alice', percent: '50' },
      { address: 'bob', percent: '50' },
    ],
  });
  const claimed = store.claimSplitPayment(splitPayment.id);
  for (const recipient of claimed.recipients) {
    const payment = await a2a.pay({
      to: recipient.recipient_address,
      amount: recipient.share_amount_decimal,
      idempotencyKey: `a2a-split:${claimed.id}:${recipient.id}`,
    });
    store.updatePayment(payment.payment.id, { status: 'completed', tx_hash: `tx-${recipient.id}` });
  }
  assert.ok(store.getSplitPayment(claimed.id).recipients.every((r) => !r.payment_id));
  assert.equal(store.reconcileSplitPayment(claimed.id).status, 'completed');
  // A key alone does not make different transfer details valid evidence.
  store.db
    .prepare('UPDATE a2a_payments SET recipient_address=? WHERE id=?')
    .run('wrong', store.listPayments()[0].id);
  assert.throws(() => store.reconcileSplitPayment(claimed.id), /does not match/);
});

it('executes an exact high-precision split through the actual runtime settlement boundary', async (t) => {
  const store = fixture(t).open();
  const sent = [];
  const runtime = createAgentRuntime({
    commerce: makeCommerceProxy(store),
    walletAddress: 'buyer',
    agentId: 'buyer-agent',
    settlement: {
      chainId: 'ethereum',
      getAddress: async () => 'buyer',
      hasSufficientFunds: async () => ({ sufficient: true }),
      settle: async ({ amount }) => {
        sent.push(amount);
        return { success: true, txHash: `tx-${sent.length}` };
      },
    },
  });
  t.after(() => runtime.destroy());
  const { splitPayment } = await runtime.createSplitDeal({
    totalAmount: pay.amount,
    asset: 'ETH',
    network: 'ethereum',
    recipients: [
      { address: 'alice', percent: '50' },
      { address: 'bob', percent: '50' },
    ],
  });
  const result = await runtime.executeSplitDeal(splitPayment.id);
  assert.equal(result.success, true);
  assert.equal(
    sent.reduce((sum, amount) => sum + toSmallestUnitExact(amount, 18), 0n),
    1000000000000000001n,
  );
  assert.equal(store.listPayments().length, 2);
  assert.equal(store.reconcileSplitPayment(splitPayment.id).status, 'completed');
});

function legacyDatabase(dbPath) {
  const Database = loadDatabaseCtor();
  const db = new Database(dbPath);
  const boundary = A2A_SCHEMA.indexOf('-- Payment Requests');
  const legacy =
    A2A_SCHEMA.slice(0, boundary)
      .replace('amount TEXT', 'amount INTEGER')
      .replace('amount_decimal TEXT', 'amount_decimal REAL')
      .replace('  asset_decimals INTEGER NOT NULL,\n', '')
      .replace("  money_status TEXT NOT NULL DEFAULT 'exact',\n", '')
      .replace('  request_fingerprint TEXT,\n', '') + A2A_SCHEMA.slice(boundary);
  db.exec(legacy);
  const insert =
    db.prepare(`INSERT INTO a2a_payments (id,sender_address,recipient_address,amount,amount_decimal,asset,network,created_at,updated_at)
    VALUES (?,'buyer','seller',?,?,'USDC','base','2026-01-01','2026-01-01')`);
  insert.run('valid', 1000001, 1.000001);
  insert.run('mismatch', 1000001, 1);
  insert.run('unsafe', 9007199254740993n, 9007199254.740993);
  return db;
}

it('migrates legacy payments with immutable evidence and quarantines discrepancies', (t) => {
  const { open, dbPath } = fixture(t);
  legacyDatabase(dbPath).close();
  const store = open();
  assert.equal(store.getPayment('valid').amount, '1000001');
  assert.equal(store.getPayment('valid').money_status, 'exact');
  assert.ok(store.claimPayment('valid'));
  for (const id of ['mismatch', 'unsafe']) {
    assert.equal(store.getPayment(id).money_status, 'reconciliation_required');
    assert.throws(() => store.claimPayment(id), /requires reconciliation/);
  }
  assert.throws(() => store.sumPayments(), /requires reconciliation/);
  const evidence = store.db
    .prepare("SELECT * FROM a2a_money_migration_evidence WHERE migration='payment-exact-v1'")
    .all();
  assert.equal(evidence.length, 3);
  assert.equal(
    JSON.parse(evidence.find((e) => e.record_id === 'unsafe').original_row).amount.integer,
    '9007199254740993',
  );
  assert.throws(() => store.db.exec('DELETE FROM a2a_money_migration_evidence'), /immutable/);
  store.close();
  assert.equal(
    open()
      .db.prepare(
        "SELECT COUNT(*) AS count FROM a2a_money_migration_evidence WHERE migration='payment-exact-v1'",
      )
      .get().count,
    3,
  );
});

it('rolls back the entire migration if preserved foreign keys cannot be verified', (t) => {
  const { open, dbPath } = fixture(t);
  const db = legacyDatabase(dbPath);
  db.pragma('foreign_keys = OFF');
  db.exec(
    "CREATE TABLE legacy_payment_refs (id TEXT, payment_id TEXT REFERENCES a2a_payments(id)); INSERT INTO legacy_payment_refs VALUES ('orphan','missing')",
  );
  db.close();
  assert.throws(open, /foreign-key verification/);
  const Database = loadDatabaseCtor();
  const check = new Database(dbPath);
  t.after(() => check.close());
  assert.equal(
    check
      .prepare('PRAGMA table_info(a2a_payments)')
      .all()
      .find((c) => c.name === 'amount').type,
    'INTEGER',
  );
  assert.equal(
    check.prepare("SELECT name FROM sqlite_master WHERE name='a2a_money_migration_evidence'").get(),
    undefined,
  );
});
