import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { it } from 'node:test';
import { A2AStore } from '../../src/a2a/store.js';
import { A2A_SCHEMA } from '../../src/a2a/store/schema.js';
import { loadDatabaseCtor } from '../../src/a2a/store/sqlite.js';
import { createSplitPaymentService } from '../../src/a2a/splits.js';
import { fromSmallestUnitExact, toSmallestUnitExact } from '../../src/a2a/assets.js';
import { allocatePercentage } from '../../src/a2a/split-money.js';

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'stateset-split-exact-'));
  const store = new A2AStore({ dbPath: join(dir, 'store.db') });
  t.after(() => {
    store.close();
    rmSync(dir, { recursive: true, force: true });
  });
  return { store, service: createSplitPaymentService(store) };
}
const recipients = [
  { address: 'alice', percent: '50' },
  { address: 'bob', percent: '50' },
];

it('persists and pays high-precision amounts beyond both JS and SQLite integer ranges', async (t) => {
  const { store, service } = fixture(t);
  const { splitPayment } = await service.createSplitPayment({
    senderAddress: 'buyer',
    asset: 'ETH',
    network: 'ethereum',
    totalAmount: '1000000000000000000.000000000000000001',
    recipients,
    platformFeePercent: '2.5',
    platformFeeAddress: 'platform',
  });
  const id = splitPayment.id;
  assert.equal(splitPayment.totalAmount, '1000000000000000000000000000000000001');
  assert.equal(splitPayment.assetDecimals, 18);
  assert.equal(
    splitPayment.recipients.reduce((sum, r) => sum + BigInt(r.shareAmount), 0n),
    BigInt(splitPayment.totalAmount),
  );
  assert.equal(
    store.db.prepare('SELECT typeof(total_amount) AS type FROM a2a_split_payments').get().type,
    'text',
  );
  store.close();
  const sent = [];
  const result = await service.executeSplitPayment(id, async (_to, amount) => {
    assert.equal(typeof amount, 'string');
    sent.push(toSmallestUnitExact(amount, 18));
    return { id: `payment-${sent.length}`, status: 'completed' };
  });
  assert.equal(result.success, true);
  assert.equal(
    sent.reduce((a, b) => a + b, 0n),
    BigInt(splitPayment.totalAmount),
  );
});

it('allocates tiny amounts without negative recipients or extra payouts', async (t) => {
  const { service } = fixture(t);
  const { splitPayment } = await service.createSplitPayment({
    senderAddress: 'buyer',
    asset: 'ETH',
    totalAmount: '0.000000000000000002',
    recipients: [
      { address: 'a', percent: '25' },
      { address: 'b', percent: '25' },
      { address: 'c', percent: '25' },
      { address: 'd', percent: '25' },
    ],
  });
  assert.deepEqual(
    splitPayment.recipients.map((r) => r.shareAmount),
    ['1', '1', '0', '0'],
  );
  const paid = [];
  await service.executeSplitPayment(splitPayment.id, async (address, amount) => {
    paid.push({ address, amount });
    return { id: address, status: 'completed' };
  });
  assert.deepEqual(paid, [
    { address: 'a', amount: '0.000000000000000001' },
    { address: 'b', amount: '0.000000000000000001' },
  ]);
});

it('conserves integer amounts over varied weights, dust and large values', () => {
  for (const total of [0n, 1n, 2n, 7n, 99n, 1000001n, 10n ** 35n + 1n]) {
    for (let first = 0; first <= 100; first++) {
      const shares = allocatePercentage(total, [String(first), String(100 - first), '0']);
      assert.equal(
        shares.reduce((a, b) => a + b, 0n),
        total,
      );
      assert.ok(shares.every((share) => share >= 0n && share <= total));
      assert.equal(shares[2], 0n);
    }
  }
});

it('rejects even one base-unit mismatch and malformed percentages before persistence', async (t) => {
  const { store, service } = fixture(t);
  for (const parts of [
    [
      { address: 'a', amount: '0.5' },
      { address: 'b', amount: '0.499999' },
    ],
    [
      { address: 'a', amount: '-0.5' },
      { address: 'b', amount: '1.5' },
    ],
  ]) {
    await assert.rejects(
      service.createSplitPayment({
        senderAddress: 'buyer',
        totalAmount: '1',
        splitType: 'fixed',
        recipients: parts,
      }),
    );
  }
  for (const weights of [
    ['-1', '101'],
    ['50', '49.9999'],
    ['NaN', '100'],
  ]) {
    await assert.rejects(
      service.createSplitPayment({
        senderAddress: 'buyer',
        totalAmount: '1',
        recipients: weights.map((percent, i) => ({ address: `r${i}`, percent })),
      }),
    );
  }
  store.init();
  assert.equal(store.db.prepare('SELECT count(*) AS n FROM a2a_split_payments').get().n, 0);
});

it('rolls back parent and recipients when allocation persistence fails', async (t) => {
  const { store, service } = fixture(t);
  store.init();
  store.db.exec(
    "CREATE TRIGGER fail_recipient BEFORE INSERT ON a2a_split_recipients WHEN NEW.recipient_address='bob' BEGIN SELECT RAISE(ABORT, 'injected disk failure'); END;",
  );
  await assert.rejects(
    service.createSplitPayment({ senderAddress: 'buyer', totalAmount: '1', recipients }),
    /injected disk failure/,
  );
  assert.equal(store.db.prepare('SELECT count(*) AS n FROM a2a_split_payments').get().n, 0);
  assert.equal(store.db.prepare('SELECT count(*) AS n FROM a2a_split_recipients').get().n, 0);
});

it('refuses a corrupted allocation before invoking a payment adapter', async (t) => {
  const { store, service } = fixture(t);
  const { splitPayment } = await service.createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: '1',
    recipients,
  });
  store.db
    .prepare('UPDATE a2a_split_recipients SET share_amount=?, share_amount_decimal=? WHERE id=?')
    .run('500001', '0.500001', splitPayment.recipients[0].id);
  let paid = false;
  await assert.rejects(
    service.executeSplitPayment(splitPayment.id, async () => {
      paid = true;
    }),
    /conserve/,
  );
  assert.equal(paid, false);
  assert.equal(store.getSplitPayment(splitPayment.id).status, 'pending');
});

it('prevents changes to recipients after the atomic claim', async (t) => {
  const { store, service } = fixture(t);
  const { splitPayment } = await service.createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: '1',
    recipients,
  });
  store.claimSplitPayment(splitPayment.id);
  assert.throws(
    () => store.updateSplitRecipient(splitPayment.recipients[0].id, { share_amount: '1' }),
    /immutable/,
  );
  assert.throws(
    () =>
      store.createSplitRecipient({
        split_payment_id: splitPayment.id,
        recipient_address: 'extra',
        share_amount: '1',
        share_amount_decimal: '0.000001',
      }),
    /pending split/,
  );
});

function legacyDatabase(path, { uncertain = false, orphan = false } = {}) {
  const Database = loadDatabaseCtor();
  const db = new Database(path);
  // Recreate the historical column contract, including INTEGER transfer units
  // and REAL display amounts, independently of the migration implementation.
  let sql = A2A_SCHEMA;
  for (const field of ['total_amount', 'platform_fee_amount', 'share_amount'])
    sql = sql.replace(`${field} TEXT`, `${field} INTEGER`);
  for (const field of [
    'total_amount_decimal',
    'platform_fee_percent',
    'share_percent',
    'share_amount_decimal',
  ])
    sql = sql.replace(`${field} TEXT`, `${field} REAL`);
  sql = sql
    .replace('  asset_decimals INTEGER,\n', '')
    .replace("  money_status TEXT NOT NULL DEFAULT 'exact',\n", '');
  db.exec(sql);
  db.prepare(
    `INSERT INTO a2a_split_payments
    (id,sender_address,total_amount,total_amount_decimal,asset,network,created_at,updated_at)
    VALUES ('legacy','buyer',1000000,?,'USDC','base','now','now')`,
  ).run(uncertain ? 1.000001 : 1);
  const insert = db.prepare(`INSERT INTO a2a_split_recipients
    (id,split_payment_id,recipient_address,share_percent,share_amount,share_amount_decimal,created_at,updated_at)
    VALUES (?,?,?,50,500000,0.5,'now','now')`);
  insert.run('a', 'legacy', 'alice');
  if (orphan) db.pragma('foreign_keys = OFF');
  insert.run('b', orphan ? 'missing' : 'legacy', 'bob');
  db.close();
}

it('migrates legacy money transactionally, preserves evidence, and resumes after reopening', async (t) => {
  const { store, service } = fixture(t);
  legacyDatabase(store.dbPath);
  store.init();
  const row = store.getSplitPayment('legacy');
  assert.equal(row.total_amount, '1000000');
  assert.equal(row.total_amount_decimal, '1');
  assert.equal(row.money_status, 'exact');
  assert.equal(
    store.db.prepare('SELECT count(*) AS n FROM a2a_money_migration_evidence').get().n,
    3,
  );
  assert.throws(() => store.db.exec('DELETE FROM a2a_money_migration_evidence'), /immutable/);
  store.close();
  assert.equal(
    (await service.executeSplitPayment('legacy', async () => ({ id: 'paid', status: 'completed' })))
      .success,
    true,
  );
  assert.equal(
    store.db.prepare('SELECT count(*) AS n FROM a2a_money_migration_evidence').get().n,
    3,
  );
});

it('quarantines legacy precision disagreements with the original amount available for review', async (t) => {
  const { store, service } = fixture(t);
  legacyDatabase(store.dbPath, { uncertain: true });
  store.init();
  assert.equal(store.getSplitPayment('legacy').money_status, 'reconciliation_required');
  const evidence = store.db
    .prepare("SELECT * FROM a2a_money_migration_evidence WHERE source_table='a2a_split_payments'")
    .get();
  assert.equal(JSON.parse(evidence.original_row).total_amount_decimal, 1.000001);
  assert.match(evidence.issues, /disagrees/);
  await assert.rejects(
    service.executeSplitPayment('legacy', async () => assert.fail('must not pay')),
    /reconciliation/,
  );
});

it('rolls back schema and evidence when migration verification fails', (t) => {
  const { store } = fixture(t);
  legacyDatabase(store.dbPath, { orphan: true });
  assert.throws(() => store.init(), /foreign.key/i);
  assert.equal(store.db, null);
  const Database = loadDatabaseCtor();
  const db = new Database(store.dbPath);
  try {
    assert.equal(
      db
        .prepare('PRAGMA table_info(a2a_split_payments)')
        .all()
        .find((c) => c.name === 'total_amount').type,
      'INTEGER',
    );
    assert.equal(
      db
        .prepare(
          "SELECT count(*) AS n FROM sqlite_master WHERE name='a2a_money_migration_evidence'",
        )
        .get().n,
      0,
    );
    assert.equal(db.prepare('SELECT count(*) AS n FROM a2a_split_recipients').get().n, 2);
  } finally {
    db.close();
  }
});

it('round trips 18-decimal amounts and refuses already-unsafe numeric input', () => {
  const amount = '12345678901234567890.123456789012345678';
  assert.equal(fromSmallestUnitExact(toSmallestUnitExact(amount, 18), 18), amount);
  assert.throws(() => toSmallestUnitExact(9007199254740992, 0), /exact decimal string/);
});
