/**
 * Exact-money storage, BigInt accumulation, lossless legacy migration, and
 * unified operator recovery tests for A2A Escrows and Subscriptions.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import Database from 'better-sqlite3';

import { A2AStore } from '../../src/a2a/store.js';
import { createEscrowService } from '../../src/a2a/escrow.js';
import { createA2ASubscriptionService } from '../../src/a2a/subscriptions.js';
import { createBillingExecutor } from '../../src/a2a/billing-executor.js';
import { escrowEconomicFingerprint } from '../../src/a2a/escrow-money.js';
import { inspectUnifiedOperations } from '../../src/a2a/store/operator-recovery.js';

function tmpDb(prefix) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  return { dir, dbPath: path.join(dir, 'a2a.db') };
}

describe('A2A Escrows exact-money storage and lossless migration', () => {
  it('round-trips high-precision 18-dp DAI and large USDC amounts losslessly in SQLite', async () => {
    const { dir, dbPath } = tmpDb('stateset-escrow-exact-');
    const store = new A2AStore({ dbPath });
    try {
      const escrowSvc = createEscrowService(store);
      const largeDai = '9007199254740993.000000000000000001';
      const created = await escrowSvc.createEscrow({
        buyerAddress: '0xBuyerExact',
        sellerAddress: '0xSellerExact',
        amount: largeDai,
        asset: 'DAI',
        network: 'base',
        conditions: [{ type: 'buyer_confirmed' }],
      });

      assert.equal(created.success, true);
      assert.equal(created.escrow.amountDecimal, largeDai);
      assert.equal(created.escrow.amountBaseUnits, '9007199254740993000000000000000001');
      assert.equal(created.escrow.assetDecimals, 18);
      assert.equal(created.escrow.moneyStatus, 'exact');

      // Verify persisted raw SQLite row types are TEXT, not float/integer
      const raw = store.db
        .prepare('SELECT typeof(amount) as ta, typeof(amount_decimal) as td, amount, amount_decimal FROM a2a_escrows WHERE id = ?')
        .get(created.escrow.id);
      assert.equal(raw.ta, 'text');
      assert.equal(raw.td, 'text');
      assert.equal(raw.amount, '9007199254740993000000000000000001');
      assert.equal(raw.amount_decimal, largeDai);

      // Fingerprint is deterministic and binds exact economic terms
      const row = store.getEscrow(created.escrow.id);
      assert.equal(escrowEconomicFingerprint(row), escrowEconomicFingerprint({ ...row }));

      // Full lifecycle: fund -> confirm -> auto-release preserves exact decimal
      await escrowSvc.fundEscrow(created.escrow.id);
      const confirmed = await escrowSvc.confirmCondition(created.escrow.id, 0);
      assert.equal(confirmed.success, true);
      const afterConfirm = await escrowSvc.getEscrow(created.escrow.id);
      assert.equal(afterConfirm.status, 'released');
      assert.equal(afterConfirm.amountDecimal, largeDai);
    } finally {
      store.close();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it('migrates legacy INTEGER/REAL a2a_escrows losslessly and quarantines unsafe rows', async () => {
    const { dir, dbPath } = tmpDb('stateset-escrow-mig-');
    // Seed a legacy schema with INTEGER/REAL monetary columns and no asset_decimals/money_status
    const legacyDb = new Database(dbPath);
    const now = new Date().toISOString();
    const future = new Date(Date.now() + 86400000).toISOString();
    legacyDb.exec(`
      CREATE TABLE a2a_escrows (
        id TEXT PRIMARY KEY,
        status TEXT NOT NULL DEFAULT 'created',
        quote_id TEXT,
        payment_id TEXT,
        buyer_address TEXT NOT NULL,
        seller_address TEXT NOT NULL,
        amount INTEGER NOT NULL,
        amount_decimal REAL NOT NULL,
        asset TEXT NOT NULL DEFAULT 'USDC',
        network TEXT NOT NULL DEFAULT 'set_chain',
        release_conditions TEXT NOT NULL DEFAULT '[]',
        funded_at TEXT,
        released_at TEXT,
        disputed_at TEXT,
        dispute_id TEXT,
        expires_at TEXT NOT NULL,
        auto_release_after TEXT,
        metadata TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      );
    `);
    legacyDb
      .prepare(
        `INSERT INTO a2a_escrows (id, status, buyer_address, seller_address, amount, amount_decimal, asset, network, release_conditions, expires_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, '[]', ?, ?, ?)`,
      )
      .run('esc-clean', 'funded', '0xBuyer', '0xSeller', 25500000, 25.5, 'USDC', 'set_chain', future, now, now);
    legacyDb
      .prepare(
        `INSERT INTO a2a_escrows (id, status, buyer_address, seller_address, amount, amount_decimal, asset, network, release_conditions, expires_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, '[]', ?, ?, ?)`,
      )
      .run('esc-mismatch', 'funded', '0xBuyer', '0xSeller', 50000000, 99.9, 'USDC', 'set_chain', future, now, now);
    legacyDb.close();

    const store = new A2AStore({ dbPath });
    try {
      store.init();
      const clean = store.getEscrow('esc-clean');
      assert.equal(clean.money_status, 'exact');
      assert.equal(clean.amount, '25500000');
      assert.equal(clean.amount_decimal, '25.5');
      assert.equal(clean.asset_decimals, 6);

      const quarantined = store.getEscrow('esc-mismatch');
      assert.equal(quarantined.money_status, 'reconciliation_required');

      // Immutable migration evidence archived for both rows
      const evidence = store.db
        .prepare("SELECT * FROM a2a_money_migration_evidence WHERE migration = 'escrow-exact-v1'")
        .all();
      assert.equal(evidence.length, 2);

      // Atomic release & refund refuse quarantined escrow
      assert.throws(() => store.releaseEscrowAtomic('esc-mismatch'), /reconciliation/i);
      assert.throws(() => store.refundEscrowAtomic('esc-mismatch'), /reconciliation/i);

      // Clean migrated escrow still releases cleanly
      const released = store.releaseEscrowAtomic('esc-clean');
      assert.equal(released.status, 'released');
    } finally {
      store.close();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe('A2A Subscriptions exact-money storage, BigInt billing and migration', () => {
  it('eliminates IEEE-754 drift (3 x 0.1 = "0.3") and handles large 18-dp subscriptions', async () => {
    const { dir, dbPath } = tmpDb('stateset-sub-exact-');
    const store = new A2AStore({ dbPath });
    try {
      const subs = createA2ASubscriptionService(store);
      const past = new Date(Date.now() - 3600_000).toISOString();

      // 1. Classic float drift test: 0.1 USDC billed 3 times must equal exact "0.3"
      const created = await subs.createSubscription({
        subscriberAddress: '0xSub',
        providerAddress: '0xProv',
        planName: 'Micro Plan',
        amount: '0.1',
        asset: 'USDC',
        billingInterval: 'monthly',
      });
      assert.equal(created.subscription.amount, '100000');
      assert.equal(created.subscription.amountDecimal, '0.1');

      for (let cycle = 1; cycle <= 3; cycle++) {
        store.updateSubscription(created.subscription.id, { next_billing_date: past });
        const billing = await subs.processBilling();
        assert.equal(billing.succeeded, 1);
      }
      const after3 = store.getSubscription(created.subscription.id);
      assert.equal(after3.total_billed, '300000');
      assert.equal(after3.total_billed_decimal, '0.3');
      assert.equal(after3.billing_count, 3);

      // 2. Large 18-dp DAI subscription billed twice via BillingExecutor
      const big = await subs.createSubscription({
        subscriberAddress: '0xWhale',
        providerAddress: '0xCloud',
        planName: 'Enterprise AI',
        amount: '9007199254740993.000001',
        asset: 'DAI',
        billingInterval: 'monthly',
      });
      const mockA2A = {
        pay: async () => ({ success: true, payment: { id: 'pay-exact-1' } }),
      };
      const executor = createBillingExecutor(store, mockA2A);
      for (let i = 0; i < 2; i++) {
        store.updateSubscription(big.subscription.id, { next_billing_date: past });
        const tick = await executor.tick();
        assert.equal(tick.billed, 1);
      }
      const bigAfter = store.getSubscription(big.subscription.id);
      assert.equal(bigAfter.total_billed_decimal, '18014398509481986.000002');
      assert.equal(bigAfter.billing_count, 2);
    } finally {
      store.close();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it('migrates legacy a2a_subscriptions and refuses billing quarantined records', async () => {
    const { dir, dbPath } = tmpDb('stateset-sub-mig-');
    const legacyDb = new Database(dbPath);
    const now = new Date().toISOString();
    const past = new Date(Date.now() - 3600_000).toISOString();
    legacyDb.exec(`
      CREATE TABLE a2a_subscriptions (
        id TEXT PRIMARY KEY,
        subscriber_address TEXT NOT NULL,
        provider_address TEXT NOT NULL,
        service_id TEXT,
        plan_name TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'active',
        amount INTEGER NOT NULL,
        amount_decimal REAL NOT NULL,
        asset TEXT NOT NULL DEFAULT 'USDC',
        network TEXT NOT NULL DEFAULT 'set_chain',
        billing_interval TEXT NOT NULL DEFAULT 'monthly',
        trial_end_date TEXT,
        current_period_start TEXT NOT NULL,
        current_period_end TEXT NOT NULL,
        next_billing_date TEXT NOT NULL,
        cancel_at_period_end INTEGER NOT NULL DEFAULT 0,
        cancelled_at TEXT,
        past_due_since TEXT,
        max_past_due_cycles INTEGER NOT NULL DEFAULT 3,
        total_billed INTEGER NOT NULL DEFAULT 0,
        total_billed_decimal REAL NOT NULL DEFAULT 0,
        billing_count INTEGER NOT NULL DEFAULT 0,
        last_payment_id TEXT,
        metadata TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      );
    `);
    legacyDb
      .prepare(
        `INSERT INTO a2a_subscriptions (id, subscriber_address, provider_address, plan_name, status, amount, amount_decimal, asset, network, billing_interval, current_period_start, current_period_end, next_billing_date, total_billed, total_billed_decimal, billing_count, created_at, updated_at)
         VALUES (?, ?, ?, ?, 'active', ?, ?, 'USDC', 'set_chain', 'monthly', ?, ?, ?, 0, 0, 0, ?, ?)`,
      )
      .run('sub-bad', '0xSub', '0xProv', 'Corrupt Legacy', 1000000, 99.0, now, past, past, now, now);
    legacyDb.close();

    const store = new A2AStore({ dbPath });
    try {
      store.init();
      const row = store.getSubscription('sub-bad');
      assert.equal(row.money_status, 'reconciliation_required');

      const subs = createA2ASubscriptionService(store);
      const res = await subs.processBilling();
      assert.equal(res.failed, 1);
      assert.equal(res.succeeded, 0);

      // Unified operator recovery surfaces the quarantined subscription alert
      const report = inspectUnifiedOperations({
        a2aStore: store,
        commerce: {
          kernelAudit: {
            exportBundle: () => JSON.stringify({ receipts: [{ hash: 'abc123', decision: 'allowed' }] }),
            verifyBundle: () => ({ valid: true, receiptCount: 1, lastReceiptHash: 'abc123' }),
          },
        },
      });
      assert.equal(report.healthy, false);
      assert.equal(report.nativeAudit.valid, true);
      assert.equal(report.nativeAudit.receiptCount, 1);
      assert.equal(report.quarantinedRecords.length, 1);
      assert.equal(report.quarantinedRecords[0].recordType, 'subscription');
      assert.ok(report.alerts.some((a) => a.type === 'money_reconciliation_required'));
    } finally {
      store.close();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
