import assert from 'node:assert/strict';
import { it } from 'node:test';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawn } from 'node:child_process';
import Database from 'better-sqlite3';
import { A2AStore } from '../../src/a2a/store.js';
import { A2A_SCHEMA } from '../../src/a2a/store/schema.js';
import { createA2AService } from '../../src/a2a/index.js';
import { makeCommerceProxy } from '../../src/a2a/agent-runtime.js';

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'a2a-document-'));
  const dbPath = join(dir, 'store.db');
  const handles = [];
  t.after(() => {
    for (const handle of handles) handle.close();
    rmSync(dir, { recursive: true, force: true });
  });
  return {
    dbPath,
    open() {
      const s = new A2AStore(dbPath);
      handles.push(s);
      s.init();
      return s;
    },
    legacy() {
      const db = new Database(dbPath);
      handles.push(db);
      db.exec(
        A2A_SCHEMA.replace(
          /CREATE TABLE IF NOT EXISTS a2a_(payment_requests|market_quotes) \([\s\S]*?\n\);/g,
          (sql) =>
            sql
              .replace(/^  (asset_decimals|money_status) .*\n/gm, '')
              .replace(
                /\b(amount|minimum_amount|amount_paid|subtotal|fees|tax|total) TEXT/g,
                '$1 INTEGER',
              )
              .replace(/\b(amount_decimal|total_decimal) TEXT/g, '$1 REAL'),
        ),
      );
      return db;
    },
  };
}

function request(db, id, extra = {}) {
  const row = {
    id,
    requester_address: 'seller',
    amount: 10000000,
    amount_decimal: 10,
    description: 'legacy work',
    expires_at: '2099-01-01T00:00:00Z',
    created_at: '2026-01-01',
    updated_at: '2026-01-01',
    ...extra,
  };
  const fields = Object.keys(row);
  db.prepare(
    `INSERT INTO a2a_payment_requests (${fields.join(',')}) VALUES (${fields.map(() => '?').join(',')})`,
  ).run(...Object.values(row));
}

it('legacy migration keeps original evidence and quarantines paid, imprecise and contradictory documents', async (t) => {
  const f = fixture(t);
  const db = f.legacy();
  request(db, 'valid');
  request(db, 'partial', {
    amount_paid: 4000000,
    payment_ids: '["old-payment"]',
    allow_partial: 1,
  });
  request(db, 'contradiction', { amount_decimal: 11 });
  request(db, 'wide', { amount: 9007199254740993n, amount_decimal: 9007199254.740993 });
  request(db, 'unknown', { asset: 'UNKNOWN' });
  request(db, 'orphan-attempt');
  // Populate the old reference before document migration using SQL, as an old
  // deployment did. The payment migration independently retains its evidence.
  db.prepare(
    `INSERT INTO a2a_payments(id,sender_address,recipient_address,amount,amount_decimal,asset_decimals,reference_type,reference_id,created_at,updated_at)
    VALUES('old-attempt','buyer','seller','10000000','10',6,'payment_request','orphan-attempt','2026-01-01','2026-01-01')`,
  ).run();
  db.prepare(
    `INSERT INTO a2a_market_quotes(id,buyer_address,seller_address,subtotal,total,total_decimal,status,expires_at,created_at,updated_at)
    VALUES('legacy-quote','buyer','seller',10000000,10000000,10,'accepted','2099-01-01','2026-01-01','2026-01-01')`,
  ).run();
  const store = f.open();
  assert.equal(store.getPaymentRequest('valid').money_status, 'exact');
  assert.equal(store.getPaymentRequest('valid').amount, '10000000');
  assert.equal(store.getPaymentRequest('partial').amount_paid, '4000000');
  assert.deepEqual(store.getPaymentRequest('partial').payment_ids, ['old-payment']);
  const service = createA2AService(makeCommerceProxy(store), { walletAddress: 'buyer' });
  for (const id of ['partial', 'contradiction', 'wide', 'unknown', 'orphan-attempt']) {
    assert.equal(store.getPaymentRequest(id).money_status, 'reconciliation_required');
    await assert.rejects(service.payRequest(id), /requires reconciliation/);
  }
  assert.equal(store.getQuote('legacy-quote').money_status, 'reconciliation_required');
  await assert.rejects(service.acceptQuote('legacy-quote'), /requires reconciliation/);
  const records = store.db
    .prepare("SELECT * FROM a2a_money_migration_evidence WHERE migration='document-exact-v1'")
    .all();
  assert.equal(records.length, 7);
  const original = JSON.parse(records.find((r) => r.record_id === 'wide').original_row);
  assert.deepEqual(original.amount, { integer: '9007199254740993' });
  assert.throws(() => store.db.exec('DELETE FROM a2a_money_migration_evidence'), /immutable/);
  const readable = await service.getPaymentRequests({ includeExpired: true });
  const quarantined = readable.find((r) => r.id === 'unknown');
  assert.equal(quarantined.reconciliationRequired, true);
  assert.equal(quarantined.amountPaid, null);
  assert.equal(
    f
      .open()
      .db.prepare(
        "SELECT COUNT(*) AS n FROM a2a_money_migration_evidence WHERE migration='document-exact-v1'",
      )
      .get().n,
    7,
  );
});

it('migration rolls back if a preserved foreign key cannot be verified', (t) => {
  const f = fixture(t);
  const db = f.legacy();
  request(db, 'valid');
  db.pragma('foreign_keys = OFF');
  db.exec(
    "CREATE TABLE document_refs(id TEXT REFERENCES a2a_payment_requests(id)); INSERT INTO document_refs VALUES('missing')",
  );
  assert.throws(() => f.open(), /foreign-key verification/);
  assert.equal(
    db
      .prepare('PRAGMA table_info(a2a_payment_requests)')
      .all()
      .find((c) => c.name === 'amount').type,
    'INTEGER',
  );
  assert.equal(
    db.prepare("SELECT amount FROM a2a_payment_requests WHERE id='valid'").get().amount,
    10000000,
  );
});

it('separate processes cannot reserve more than a request total', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const seller = createA2AService(makeCommerceProxy(store), { walletAddress: 'seller' });
  const { request: req } = await seller.requestPayment({
    amount: '10',
    description: 'concurrent',
    allowPartial: true,
  });
  // The child gets absolute module URLs. A path relative to the working
  // directory loads only when the suite starts at the repository root, and
  // `npm test` starts it in `cli/`.
  const moduleUrl = (file) =>
    JSON.stringify(new URL(`../../src/a2a/${file}`, import.meta.url).href);
  const source = `
    import { A2AStore } from ${moduleUrl('store.js')};
    import { makeCommerceProxy } from ${moduleUrl('agent-runtime.js')};
    import { createA2AService } from ${moduleUrl('index.js')};
    const store = new A2AStore(process.argv[1]); store.init();
    const service = createA2AService(makeCommerceProxy(store), { walletAddress: 'buyer' });
    process.send('ready');
    process.once('message', async () => {
      try { await service.payRequest(process.argv[2], { amount: '7', idempotencyKey: process.argv[3] }); process.send('reserved'); }
      catch(e) { process.send(e.message); }
      store.close(); process.disconnect();
    });`;
  const children = ['first', 'second'].map((key) =>
    spawn(process.execPath, ['--input-type=module', '-e', source, f.dbPath, req.id, key], {
      stdio: ['ignore', 'ignore', 'pipe', 'ipc'],
    }),
  );
  t.after(() =>
    children.forEach((child) => {
      if (child.exitCode === null) child.kill();
    }),
  );
  await Promise.all(
    children.map(
      (child) =>
        new Promise((resolve, reject) => {
          child.once('error', reject);
          child.once('message', resolve);
          child.once('exit', (code) => {
            if (code) reject(new Error(`Child exited ${code}`));
          });
        }),
    ),
  );
  const outcomes = children.map(
    (child) => new Promise((resolve) => child.once('message', resolve)),
  );
  for (const child of children) child.send('go');
  const results = await Promise.all(outcomes);
  assert.equal(results.filter((r) => r === 'reserved').length, 1);
  assert.match(
    results.find((r) => r !== 'reserved'),
    /unreserved request amount/,
  );
  assert.equal(store.listPayments().length, 1);
  assert.equal(store.getPaymentRequest(req.id).amount_paid, '0');
  await Promise.all(
    children.map(
      (child) =>
        new Promise((resolve) =>
          child.exitCode !== null ? resolve() : child.once('exit', resolve),
        ),
    ),
  );
});
