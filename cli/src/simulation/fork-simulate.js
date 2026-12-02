/**
 * Fork-and-Simulate Snapshot Diff Engine
 *
 * Clones a live SQLite commerce database into an isolated temporary fork,
 * runs an arbitrary multi-step commerce/pricing/close plan against the fork,
 * computes an exact before/after operational & financial diff (orders,
 * customers, products, inventory stock by SKU, GL trial balance totals), and
 * guarantees the live database is NEVER mutated during simulation.
 *
 * Callers can inspect the diff and either discard (default) or explicitly
 * commit by replaying the plan against the live store.
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';

/**
 * Capture a compact operational + financial snapshot from a `Commerce` instance.
 *
 * @param {Object} commerce
 * @param {{ skus?: string[], trialBalanceDate?: string }} [options]
 */
export async function captureStoreSnapshot(commerce, options = {}) {
  const [customers, products, orders] = await Promise.all([
    commerce.customers.list(),
    commerce.products.list(),
    commerce.orders.list(),
  ]);

  let orderRevenueTotal = decimal('0');
  for (const order of orders) {
    orderRevenueTotal = orderRevenueTotal.plus(decimal(order.totalAmount ?? order.total ?? '0'));
  }

  const stockBySku = {};
  const skus = new Set(options.skus || []);
  for (const p of products) {
    for (const v of p.variants || []) {
      if (v.sku) skus.add(v.sku);
    }
  }
  for (const sku of skus) {
    try {
      const level = await commerce.inventory.getStock(sku);
      if (level) {
        stockBySku[sku] = {
          onHand: String(level.totalOnHand ?? level.onHand ?? '0'),
          available: String(level.totalAvailable ?? level.available ?? '0'),
          allocated: String(level.totalAllocated ?? level.allocated ?? '0'),
        };
      }
    } catch {
      // SKU may not have an inventory item yet
    }
  }

  let trialBalance = null;
  if (typeof commerce.generalLedger?.getTrialBalance === 'function') {
    try {
      const asOf = options.trialBalanceDate || new Date().toISOString().slice(0, 10);
      const tb = await commerce.generalLedger.getTrialBalance(asOf);
      trialBalance = {
        asOfDate: asOf,
        totalDebits: String(tb.totalDebits ?? '0'),
        totalCredits: String(tb.totalCredits ?? '0'),
        isBalanced: tb.isBalanced === true,
      };
    } catch {
      // GL may be uninitialized
    }
  }

  return {
    capturedAt: new Date().toISOString(),
    counts: {
      customers: customers.length,
      products: products.length,
      orders: orders.length,
    },
    orderRevenueTotal: orderRevenueTotal.toFixed(2),
    stockBySku,
    trialBalance,
  };
}

/**
 * Compute an exact-decimal diff between two store snapshots.
 */
export function diffStoreSnapshots(before, after) {
  const allSkus = new Set([
    ...Object.keys(before.stockBySku || {}),
    ...Object.keys(after.stockBySku || {}),
  ]);
  const stockDeltas = {};
  for (const sku of allSkus) {
    const bAvail = decimal(before.stockBySku?.[sku]?.available ?? '0');
    const aAvail = decimal(after.stockBySku?.[sku]?.available ?? '0');
    const delta = aAvail.minus(bAvail);
    if (!delta.isZero()) {
      stockDeltas[sku] = {
        beforeAvailable: bAvail.toString(),
        afterAvailable: aAvail.toString(),
        deltaAvailable: delta.toString(),
      };
    }
  }

  return {
    countsDelta: {
      customers: after.counts.customers - before.counts.customers,
      products: after.counts.products - before.counts.products,
      orders: after.counts.orders - before.counts.orders,
    },
    orderRevenueDelta: decimal(after.orderRevenueTotal)
      .minus(decimal(before.orderRevenueTotal))
      .toFixed(2),
    stockDeltas,
    trialBalanceBefore: before.trialBalance,
    trialBalanceAfter: after.trialBalance,
  };
}

/**
 * Fork a SQLite store to a temp copy, run `planFn(forkCommerce)`, return
 * `{ before, after, diff, planResult, committed }`, and clean up the fork.
 *
 * When `commit === true`, only replays `planFn` on the live DB if the fork run
 * succeeded without throwing (and optional `guard(diff, planResult)` returns true).
 *
 * @param {{
 *   Commerce: Function,
 *   sourceDbPath: string,
 *   planFn: (commerce: Object) => Promise<unknown>,
 *   skus?: string[],
 *   trialBalanceDate?: string,
 *   commit?: boolean,
 *   guard?: (diff: Object, planResult: unknown) => boolean,
 * }} params
 */
export async function forkAndSimulate({
  Commerce,
  sourceDbPath,
  planFn,
  skus = [],
  trialBalanceDate,
  commit = false,
  guard = null,
}) {
  if (!Commerce) throw new Error('forkAndSimulate requires Commerce constructor');
  if (!sourceDbPath || sourceDbPath === ':memory:') {
    throw new Error('forkAndSimulate requires a file-backed sourceDbPath');
  }
  if (!fs.existsSync(sourceDbPath)) {
    throw new Error(`Source database not found: ${sourceDbPath}`);
  }

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-fork-sim-'));
  const forkPath = path.join(tmpDir, 'fork.db');
  try {
    fs.copyFileSync(sourceDbPath, forkPath);
    for (const suffix of ['-wal', '-shm']) {
      try {
        fs.copyFileSync(`${sourceDbPath}${suffix}`, `${forkPath}${suffix}`);
      } catch (err) {
        if (err?.code !== 'ENOENT') throw err;
      }
    }

    const forkCommerce = new Commerce(forkPath);
    try {
      const before = await captureStoreSnapshot(forkCommerce, { skus, trialBalanceDate });
      const planResult = await planFn(forkCommerce);
      const after = await captureStoreSnapshot(forkCommerce, { skus, trialBalanceDate });
      const diff = diffStoreSnapshots(before, after);

      let committed = false;
      let liveResult = null;
      if (commit) {
        const approved = guard ? Boolean(await guard(diff, planResult)) : true;
        if (approved) {
          const liveCommerce = new Commerce(sourceDbPath);
          try {
            liveResult = await planFn(liveCommerce);
            committed = true;
          } finally {
            await liveCommerce.close?.();
          }
        }
      }

      return {
        before,
        after,
        diff,
        planResult,
        committed,
        liveResult,
      };
    } finally {
      await forkCommerce.close?.();
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}
