#!/usr/bin/env node
/**
 * StateSet iCommerce — Reproducible 3-Second Laptop Benchmark
 *
 * Runs real in-process Rust + SQLite commerce workloads through `@stateset/embedded`
 * on your own hardware (zero network, zero external services) and prints a
 * screenshot-ready scorecard + optional `--share` social/markdown snippet.
 *
 * Usage:
 *   npm run bench:laptop
 *   node examples/benchmarks/laptop-bench.mjs
 *   node examples/benchmarks/laptop-bench.mjs --share
 *   node examples/benchmarks/laptop-bench.mjs --json
 *   node examples/benchmarks/laptop-bench.mjs --self-test
 */

import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..', '..');
const require = createRequire(import.meta.url);

function loadEmbedded() {
  try {
    return require(path.join(repoRoot, 'bindings', 'node'));
  } catch {
    return require('@stateset/embedded');
  }
}

function percentile(sorted, p) {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx];
}

function sqliteBytes(dbPath) {
  let total = 0;
  for (const suffix of ['', '-wal', '-shm']) {
    try {
      total += statSync(`${dbPath}${suffix}`).size;
    } catch {
      // ignore absent sidecars
    }
  }
  return total;
}

async function bench(label, iterations, fn) {
  // Warm up 5 iterations
  for (let i = 0; i < Math.min(5, iterations); i += 1) {
    await fn(i);
  }
  const samplesUs = new Array(iterations);
  const startAll = performance.now();
  for (let i = 0; i < iterations; i += 1) {
    const t0 = performance.now();
    await fn(i);
    samplesUs[i] = (performance.now() - t0) * 1000;
  }
  const totalMs = performance.now() - startAll;
  samplesUs.sort((a, b) => a - b);
  return {
    label,
    iterations,
    p50Us: Number(percentile(samplesUs, 50).toFixed(1)),
    p95Us: Number(percentile(samplesUs, 95).toFixed(1)),
    opsPerSec: Math.round((iterations / totalMs) * 1000),
  };
}

function fmtLatency(us) {
  return us >= 1000 ? `${(us / 1000).toFixed(2)} ms` : `${us.toFixed(1)} µs`;
}

function padRight(s, n) {
  return String(s).padEnd(n, ' ');
}

function padLeft(s, n) {
  return String(s).padStart(n, ' ');
}

export async function runLaptopBenchmark({ quick = false } = {}) {
  const { Commerce } = loadEmbedded();
  const workDir = mkdtempSync(path.join(os.tmpdir(), 'stateset-laptop-bench-'));
  const dbPath = path.join(workDir, 'bench.db');
  const commerce = new Commerce(dbPath);

  try {
    const product = await commerce.products.create({
      name: 'Benchmark Widget',
      description: 'Reproducible local SQLite benchmark item',
      variants: [{ sku: 'BENCH-01', name: 'Standard', price: 29.99 }],
    });
    await commerce.products.activate(product.id);
    await commerce.inventory.createItem({
      sku: 'BENCH-01',
      name: 'Benchmark Widget',
      initialQuantity: 100_000,
    });
    const customer = await commerce.customers.create({
      email: 'bench@stateset.local',
      firstName: 'Ada',
      lastName: 'Bench',
    });

    const policy = {
      version: 'bench-v1',
      trusted_authority_keys: {},
      commands: {
        'payments.create': {
          required_capabilities: ['payments.create'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: ['tenant:bench'],
          allowed_store_ids: ['store:bench'],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      },
    };

    const nowMs = Date.now();
    await commerce.provisionEconomicBudget({
      budget_id: 'budget:bench',
      principal_id: 'agent:bench',
      tenant_id: 'tenant:bench',
      store_id: 'store:bench',
      limit: { amount: '1000000.00', currency: 'USD' },
      valid_from: new Date(nowMs - 60_000).toISOString(),
      expires_at: new Date(nowMs + 86_400_000).toISOString(),
    });

    const rollbackOrder = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [
        {
          productId: product.id,
          sku: 'BENCH-01',
          name: 'Benchmark Widget',
          quantity: 1,
          unitPriceExact: '29.99',
        },
      ],
    });
    const replayIdempotencyKey = randomUUID();
    const replaySeed = await commerce.executeKernelCommand(
      {
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: replayIdempotencyKey,
        command_type: 'payments.create',
        store_id: 'store:bench',
        policy_version: 'bench-v1',
        principal: {
          id: 'agent:bench',
          kind: 'agent',
          tenant_id: 'tenant:bench',
          delegated_by: 'operator:bench',
          capabilities: ['payments.create'],
        },
        payload: {
          customer_id: customer.id,
          amount: '10.00',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        commitment: {
          budget_id: 'budget:bench',
          amount: { amount: '10.00', currency: 'USD' },
        },
        mode: 'apply',
        issued_at: new Date().toISOString(),
      },
      policy,
    );
    assert.equal(replaySeed.status, 'succeeded');

    let seq = 0;
    const results = [
      await bench('Inventory stock lookup', quick ? 100 : 500, async () => {
        const stock = await commerce.inventory.getStock('BENCH-01');
        assert.ok(stock);
      }),
      await bench('Sales analytics summary', quick ? 60 : 250, async () => {
        const summary = await commerce.analytics.salesSummary({ period: 'all_time' });
        assert.ok(summary);
      }),
      await bench('Create customer (SQLite write)', quick ? 30 : 120, async () => {
        seq += 1;
        await commerce.customers.create({
          email: `user-${seq}-${randomUUID().slice(0, 8)}@bench.local`,
          firstName: 'Bench',
          lastName: `User${seq}`,
        });
      }),
      await bench('Create order (exact decimal)', quick ? 30 : 120, async () => {
        await commerce.orders.create({
          customerId: customer.id,
          currency: 'USD',
          items: [
            {
              productId: product.id,
              sku: 'BENCH-01',
              name: 'Benchmark Widget',
              quantity: 1,
              unitPrice: 29.99,
            },
          ],
        });
      }),
      await bench('Governed kernel payment + receipt', quick ? 20 : 80, async () => {
        const res = await commerce.executeKernelCommand(
          {
            contract_version: '1.0',
            command_id: randomUUID(),
            idempotency_key: randomUUID(),
            command_type: 'payments.create',
            store_id: 'store:bench',
            policy_version: 'bench-v1',
            principal: {
              id: 'agent:bench',
              kind: 'agent',
              tenant_id: 'tenant:bench',
              delegated_by: 'operator:bench',
              capabilities: ['payments.create'],
            },
            payload: {
              customer_id: customer.id,
              amount: '10.00',
              currency: 'USD',
              payment_method: 'credit_card',
            },
            commitment: {
              budget_id: 'budget:bench',
              amount: { amount: '10.00', currency: 'USD' },
            },
            mode: 'apply',
            issued_at: new Date().toISOString(),
          },
          policy,
        );
        assert.equal(res.status, 'succeeded');
      }),
      await bench('Idempotent replay (0 dup writes)', quick ? 20 : 80, async () => {
        const replayed = await commerce.executeKernelCommand(
          {
            contract_version: '1.0',
            command_id: randomUUID(),
            idempotency_key: replayIdempotencyKey,
            command_type: 'payments.create',
            store_id: 'store:bench',
            policy_version: 'bench-v1',
            principal: {
              id: 'agent:bench',
              kind: 'agent',
              tenant_id: 'tenant:bench',
              delegated_by: 'operator:bench',
              capabilities: ['payments.create'],
            },
            payload: {
              customer_id: customer.id,
              amount: '10.00',
              currency: 'USD',
              payment_method: 'credit_card',
            },
            commitment: {
              budget_id: 'budget:bench',
              amount: { amount: '10.00', currency: 'USD' },
            },
            mode: 'apply',
            issued_at: new Date().toISOString(),
          },
          policy,
        );
        assert.equal(replayed.receipt_id, replaySeed.receipt_id);
      }),
      await bench('Atomic over-ship rollback', quick ? 20 : 60, async () => {
        let rejected = false;
        try {
          await commerce.orders.shipLines(rollbackOrder.id, 'BENCH-BAD', [
            { orderItemId: rollbackOrder.items[0].id, quantity: 2 },
          ]);
        } catch {
          rejected = true;
        }
        assert.equal(rejected, true);
      }),
    ];

    // Confirm zero state drift after repeated atomic rollbacks
    const orderAfterRollbacks = await commerce.orders.get(rollbackOrder.id);
    assert.equal(orderAfterRollbacks.status, 'pending');
    assert.equal(orderAfterRollbacks.version, 1);
    assert.equal(orderAfterRollbacks.items[0].shippedQuantity, 0);

    // Measure cold restart recovery + offline SHA-256 audit verification
    const { KernelAudit } = loadEmbedded();
    const footprintKb = Math.max(1, Math.round(sqliteBytes(dbPath) / 1024));
    await commerce.close();

    const reopenStart = performance.now();
    const reopened = new Commerce(dbPath);
    const recoveredReplay = await reopened.executeKernelCommand(
      {
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: replayIdempotencyKey,
        command_type: 'payments.create',
        store_id: 'store:bench',
        policy_version: 'bench-v1',
        principal: {
          id: 'agent:bench',
          kind: 'agent',
          tenant_id: 'tenant:bench',
          delegated_by: 'operator:bench',
          capabilities: ['payments.create'],
        },
        payload: {
          customer_id: customer.id,
          amount: '10.00',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        commitment: {
          budget_id: 'budget:bench',
          amount: { amount: '10.00', currency: 'USD' },
        },
        mode: 'apply',
        issued_at: new Date().toISOString(),
      },
      policy,
    );
    assert.equal(recoveredReplay.receipt_id, replaySeed.receipt_id);
    const coldRecoveryMs = Number((performance.now() - reopenStart).toFixed(2));

    const bundleJson = await reopened.kernelAudit.exportBundle();
    await reopened.close();
    const auditStart = performance.now();
    const auditVerified = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
    const offlineVerifyMs = Number((performance.now() - auditStart).toFixed(2));
    assert.equal(auditVerified.valid, true);

    const compactKb = Math.max(1, Math.round(sqliteBytes(dbPath) / 1024));

    return {
      ok: true,
      hardware: {
        cpu: os.cpus()[0]?.model?.trim() || os.arch(),
        cores: os.cpus().length,
        platform: `${process.platform}/${process.arch}`,
        node: process.version,
      },
      footprintKb,
      compactKb,
      recovery: {
        coldRestartReplayMs: coldRecoveryMs,
        offlineAuditVerifyMs: offlineVerifyMs,
        auditEntriesVerified: auditVerified.entries,
        rollbackZeroDriftVerified: true,
      },
      results,
      note: 'Measured via Node.js N-API binding (includes JS<->Rust marshaling). Pure Rust Criterion medians in docs/src/guides/benchmarks.md are faster still (e.g. 19.0 µs stock lookup, 463 µs order create).',
    };
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

function fmtBytes(kb) {
  return kb >= 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb} KB`;
}

export function renderScorecard(report) {
  const lines = [
    '',
    'StateSet iCommerce — Local Embedded Benchmark (Zero Network, 1 SQLite File)',
    `Hardware: ${report.hardware.cpu} (${report.hardware.cores} threads, ${report.hardware.platform}, Node ${report.hardware.node})`,
    '',
    '┌────────────────────────────────────┬──────────┬──────────┬──────────────┐',
    '│ Workload                           │   Median │      p95 │   Throughput │',
    '├────────────────────────────────────┼──────────┼──────────┼──────────────┤',
  ];
  for (const r of report.results) {
    lines.push(
      `│ ${padRight(r.label, 34)} │ ${padLeft(fmtLatency(r.p50Us), 8)} │ ${padLeft(fmtLatency(r.p95Us), 8)} │ ${padLeft(`${r.opsPerSec.toLocaleString('en-US')} op/s`, 12)} │`,
    );
  }
  lines.push('└────────────────────────────────────┴──────────┴──────────┴──────────────┘');
  if (report.recovery) {
    lines.push(
      `Recovery: cold-restart replay ${report.recovery.coldRestartReplayMs} ms · offline SHA-256 verify ${report.recovery.offlineAuditVerifyMs} ms (${report.recovery.auditEntriesVerified} receipts) · rollback zero-drift OK`,
    );
  }
  lines.push(
    `SQLite footprint: ${fmtBytes(report.compactKb)} (incl. full commerce + ERP schema WAL)`,
  );
  lines.push(`Note: ${report.note}`);
  lines.push('');
  return lines.join('\n');
}

export function renderShareCard(report) {
  const stock = report.results[0];
  const order = report.results[3];
  const kernel = report.results[4];
  return [
    `Benchmarked StateSet iCommerce ("The SQLite of Commerce") locally on ${report.hardware.cpu}:`,
    ``,
    `• Stock lookup:          ${fmtLatency(stock.p50Us)} median (${stock.opsPerSec.toLocaleString('en-US')} ops/sec)`,
    `• Create order (SQLite): ${fmtLatency(order.p50Us)} median (${order.opsPerSec.toLocaleString('en-US')} ops/sec)`,
    `• Governed AI payment:   ${fmtLatency(kernel.p50Us)} median (${kernel.opsPerSec.toLocaleString('en-US')} ops/sec, w/ SHA-256 receipt)`,
    `• SQLite store file:     ${fmtBytes(report.compactKb)}`,
    ``,
    `Zero network. Zero API keys. Run it yourself: npm run bench:laptop`,
    `https://github.com/stateset/stateset-icommerce`,
  ].join('\n');
}

const isMain =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));

if (isMain) {
  const { values } = parseArgs({
    options: {
      quick: { type: 'boolean', default: false },
      'self-test': { type: 'boolean', default: false },
      json: { type: 'boolean', default: false },
      share: { type: 'boolean', default: false },
    },
    strict: true,
  });

  const report = await runLaptopBenchmark({ quick: values.quick || values['self-test'] });
  if (values.json) {
    console.log(JSON.stringify(report, null, 2));
  } else if (values.share) {
    console.log(renderShareCard(report));
  } else {
    console.log(renderScorecard(report));
  }
}
