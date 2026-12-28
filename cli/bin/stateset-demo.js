#!/usr/bin/env node
/**
 * stateset-demo — 10-second live proof of StateSet iCommerce ("The SQLite of Commerce").
 *
 * Runs 100% locally against the real embedded Rust + SQLite engine with zero
 * network calls, zero hosted services, and zero API keys:
 *
 *   Act 1 · Zero-network SQLite store boot (catalog, stock, customer)
 *   Act 2 · Live throughput micro-benchmark on YOUR machine
 *   Act 3 · Rogue AI Agent vs. Trust Kernel (preview, apply, idempotent replay,
 *           exact-decimal budget denial, unauthorized capability denial)
 *   Act 4 · Offline SHA-256 JCS audit bundle verification + 1-cent tamper detection
 *   Act 5 · Screenshot-ready summary & copy-paste next steps
 *
 * Usage:
 *   stateset-demo
 *   stateset demo
 *   stateset-demo --fast
 *   stateset-demo --json
 *   stateset-demo --self-test
 *   stateset-demo --share
 */

import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';
import { verifyAuditBundle } from './stateset-verify.js';

const HELP = `
stateset-demo v${CLI_VERSION} — 10-second live proof of StateSet iCommerce

Runs real Rust + SQLite commerce operations in-process with zero network calls,
zero API keys, and zero external services.

Usage:
  stateset-demo [options]
  stateset demo [options]

Options:
  --db <path>   Persist the generated SQLite store to <path> instead of a temp file
  --fast        Run a shorter micro-benchmark (50 ops instead of 200)
  --json        Emit structured JSON summary (machine-readable)
  --self-test   Assert every invariant and exit non-zero on failure
  --share       Print a ready-to-post benchmark & kernel proof snippet
  --no-color    Disable ANSI colors
  -v, --version Show version
  -h, --help    Show this help
`;

function makeStyle(useColor) {
  const wrap = (code) => (text) => (useColor ? `\x1b[${code}m${text}\x1b[0m` : String(text));
  return {
    bold: wrap('1'),
    dim: wrap('2'),
    green: wrap('32'),
    brightGreen: wrap('92'),
    red: wrap('31'),
    brightRed: wrap('91'),
    yellow: wrap('33'),
    cyan: wrap('36'),
    brightCyan: wrap('96'),
    magenta: wrap('35'),
    white: wrap('97'),
  };
}

function formatUs(ms) {
  const us = ms * 1000;
  if (us < 1000) return `${us.toFixed(1)} µs`;
  return `${ms.toFixed(2)} ms`;
}

function formatNumber(n) {
  return Math.round(n).toLocaleString('en-US');
}

function boxLine(innerWidth, visibleText, styledText, border) {
  const pad = Math.max(0, innerWidth - visibleText.length);
  return `${border('║')}  ${styledText}${' '.repeat(pad)}  ${border('║')}`;
}

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function sqliteFootprintBytes(dbPath) {
  let total = 0;
  for (const suffix of ['', '-wal', '-shm']) {
    try {
      total += statSync(`${dbPath}${suffix}`).size;
    } catch {
      // sidecar file may not exist
    }
  }
  return total;
}

function operatorPolicy(commandTypes) {
  return {
    version: 'viral-demo-v1',
    trusted_authority_keys: {},
    commands: Object.fromEntries(
      commandTypes.map((type) => [
        type,
        {
          required_capabilities: [type],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: ['tenant:demo'],
          allowed_store_ids: ['store:demo'],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      ]),
    ),
  };
}

function kernelEnvelope(
  commandType,
  payload,
  capabilities,
  { mode = 'apply', idempotencyKey = randomUUID(), commitment, tenantId = 'tenant:demo' } = {},
) {
  return {
    contract_version: '1.0',
    command_id: randomUUID(),
    idempotency_key: idempotencyKey,
    command_type: commandType,
    store_id: 'store:demo',
    policy_version: 'viral-demo-v1',
    principal: {
      id: 'agent:autonomous-shopper',
      kind: 'agent',
      tenant_id: tenantId,
      delegated_by: 'operator:store-owner',
      capabilities,
    },
    payload,
    ...(commitment ? { commitment } : {}),
    mode,
    issued_at: new Date().toISOString(),
  };
}

export async function runViralDemo({
  fast = false,
  silent = false,
  useColor = true,
  dbPath: customDbPath = null,
} = {}) {
  const s = makeStyle(useColor);
  const log = (...args) => {
    if (!silent) console.log(...args);
  };

  const totalStart = performance.now();
  const loadStart = performance.now();
  const { Commerce, KernelAudit } = await import('@stateset/embedded');
  const engineLoadMs = performance.now() - loadStart;

  const keepDb = Boolean(customDbPath);
  const workDir = keepDb ? null : mkdtempSync(path.join(os.tmpdir(), 'stateset-viral-demo-'));
  const dbPath = keepDb ? path.resolve(customDbPath) : path.join(workDir, 'store.db');
  if (keepDb) {
    mkdirSync(path.dirname(dbPath), { recursive: true });
  }
  const stockIters = fast ? 100 : 400;
  const orderIters = fast ? 30 : 120;

  let commerce = null;
  let bundleJson = null;

  try {
    const titleVisible = `STATESET iCOMMERCE v${CLI_VERSION}  ·  The SQLite of Commerce`;
    const subVisible = 'Zero network · Zero API keys · Exact decimal · Offline audit chain';
    const innerWidth = Math.max(titleVisible.length, subVisible.length);
    const border = (t) => s.brightCyan(s.bold(t));
    const horiz = '═'.repeat(innerWidth + 4);

    log('');
    log(border(`╔${horiz}╗`));
    log(
      boxLine(
        innerWidth,
        titleVisible,
        s.bold(s.white('STATESET iCOMMERCE')) +
          s.dim(` v${CLI_VERSION}  ·  The SQLite of Commerce`),
        border,
      ),
    );
    log(boxLine(innerWidth, subVisible, s.dim(subVisible), border));
    log(border(`╚${horiz}╝`));
    log('');

    // ── ACT 1: Zero-Network Store Boot ──────────────────────────────────────
    log(s.bold(s.cyan('ACT 1 · Zero-Network Store Boot (Single SQLite File)')));
    const bootStart = performance.now();
    commerce = new Commerce(dbPath);

    const product = await commerce.products.create({
      name: 'Autonomous Edge DevKit',
      description: 'Embedded AI commerce hardware kit',
      variants: [{ sku: 'EDGE-KIT-01', name: 'Standard', price: 49.99 }],
    });
    await commerce.products.activate(product.id);
    await commerce.inventory.createItem({
      sku: 'EDGE-KIT-01',
      name: 'Autonomous Edge DevKit',
      initialQuantity: 5000,
    });
    const seedCustomer = await commerce.customers.create({
      email: 'ada@stateset.local',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    const bootMs = performance.now() - bootStart;

    log(
      `  ${s.brightGreen('✓')} Engine loaded in ${s.bold(`${engineLoadMs.toFixed(0)} ms`)} (in-process Rust native binding)`,
    );
    log(
      `  ${s.brightGreen('✓')} Store bootstrapped in ${s.bold(`${bootMs.toFixed(1)} ms`)} → ${s.dim(dbPath)}`,
    );
    log(
      `  ${s.brightGreen('✓')} Seeded SKU ${s.bold('EDGE-KIT-01')} ($49.99, qty 5,000) + customer ${s.bold(seedCustomer.email)}`,
    );
    log('');

    // ── ACT 2: Live Throughput Benchmark on YOUR Machine ────────────────────
    log(
      s.bold(
        s.cyan(`ACT 2 · Live Throughput Benchmark on ${os.cpus()[0]?.model?.trim() || os.arch()}`),
      ),
    );

    const stockStart = performance.now();
    for (let i = 0; i < stockIters; i += 1) {
      const level = await commerce.inventory.getStock('EDGE-KIT-01');
      assert.ok(level, 'stock query must succeed');
    }
    const stockTotalMs = performance.now() - stockStart;
    const stockAvgMs = stockTotalMs / stockIters;
    const stockOpsSec = (stockIters / stockTotalMs) * 1000;

    const orderStart = performance.now();
    for (let i = 0; i < orderIters; i += 1) {
      await commerce.orders.create({
        customerId: seedCustomer.id,
        currency: 'USD',
        items: [
          {
            productId: product.id,
            sku: 'EDGE-KIT-01',
            name: 'Autonomous Edge DevKit',
            quantity: 1,
            unitPrice: 49.99,
          },
        ],
      });
    }
    const orderTotalMs = performance.now() - orderStart;
    const orderAvgMs = orderTotalMs / orderIters;
    const orderOpsSec = (orderIters / orderTotalMs) * 1000;

    const dbBytes = sqliteFootprintBytes(dbPath);
    const dbKb = Math.max(1, Math.round(dbBytes / 1024));
    const dbSizeLabel = formatBytes(dbBytes);

    log(
      `  ${s.brightGreen('⚡')} Stock lookups  (${stockIters}×): ${s.bold(formatUs(stockAvgMs))}/op   ` +
        s.brightGreen(`${formatNumber(stockOpsSec)} ops/sec`),
    );
    log(
      `  ${s.brightGreen('⚡')} Full orders    (${orderIters}×): ${s.bold(formatUs(orderAvgMs))}/op   ` +
        s.brightGreen(`${formatNumber(orderOpsSec)} orders/sec`),
    );
    log(
      `  ${s.brightGreen('💾')} SQLite store footprint after ${orderIters} orders: ${s.bold(dbSizeLabel)} (incl. full commerce + ERP schema WAL)`,
    );
    log('');

    // ── ACT 3: Rogue AI Agent vs. Trust Kernel ──────────────────────────────
    log(s.bold(s.cyan('ACT 3 · Rogue AI Agent vs. Operator Trust Kernel ($200.00 Hard Budget)')));

    const capabilities = [
      'customers.create',
      'payments.create',
      'payments.complete',
      'payments.create_refund',
      'payments.complete_refund',
    ];
    const policy = operatorPolicy(capabilities);

    // 3.1 Preview-by-default leaves DB untouched
    const previewRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'customers.create',
        { email: 'buyer@demo.local', first_name: 'Grace', last_name: 'Hopper' },
        capabilities,
        { mode: 'preview' },
      ),
      policy,
    );
    assert.equal(previewRes.status, 'previewed');
    assert.equal(await commerce.customers.getByEmail('buyer@demo.local'), null);
    log(
      `  ${s.yellow('◐')} [PREVIEW]  Agent previews customer create   → ${s.bold('PREVIEWED')} (0 rows written)`,
    );

    // 3.2 Apply customer creation + provision exact $200.00 durable budget
    const customerRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'customers.create',
        { email: 'buyer@demo.local', first_name: 'Grace', last_name: 'Hopper' },
        capabilities,
      ),
      policy,
    );
    assert.equal(customerRes.status, 'succeeded');

    const nowMs = Date.now();
    const budgetId = 'budget:demo-agent-usd';
    const budget = await commerce.provisionEconomicBudget({
      budget_id: budgetId,
      principal_id: 'agent:autonomous-shopper',
      tenant_id: 'tenant:demo',
      store_id: 'store:demo',
      limit: { amount: '200.00', currency: 'USD' },
      valid_from: new Date(nowMs - 60_000).toISOString(),
      expires_at: new Date(nowMs + 7 * 86_400_000).toISOString(),
    });
    assert.equal(budget.available.amount, '200.00');

    // 3.3 Governed $125.50 payment succeeds atomically with exact decimal receipt
    const payKey = randomUUID();
    const payRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.create',
        {
          customer_id: customerRes.result.id,
          amount: '125.50',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        {
          idempotencyKey: payKey,
          commitment: {
            budget_id: budgetId,
            amount: { amount: '125.50', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(payRes.status, 'succeeded');
    log(
      `  ${s.brightGreen('✓')} [APPLY]    Governed payment $125.50 USD     → ${s.brightGreen('SUCCEEDED')} ` +
        s.dim(`(receipt ${String(payRes.receipt_id).slice(0, 8)}…, $74.50 left)`),
    );

    // 3.4 Double-spend replay attack with same idempotency key
    const replayRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.create',
        {
          customer_id: customerRes.result.id,
          amount: '125.50',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        {
          idempotencyKey: payKey,
          commitment: {
            budget_id: budgetId,
            amount: { amount: '125.50', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(replayRes.receipt_id, payRes.receipt_id);
    log(
      `  ${s.brightGreen('🛡')} [ATTACK 1] Double-spend replay ($125.50)    → ${s.bold('DEDUPLICATED')} ` +
        s.dim('(same receipt, $0 double-charged)'),
    );

    // 3.5 Prompt-injected over-budget attack ($9,999.00 > $74.50 remaining)
    const overBudgetRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.create',
        {
          customer_id: customerRes.result.id,
          amount: '9999.00',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        {
          commitment: {
            budget_id: budgetId,
            amount: { amount: '9999.00', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(overBudgetRes.status, 'rejected');
    assert.equal(overBudgetRes.error_code, 'kernel.budget_exceeded');
    log(
      `  ${s.brightRed('⛔')} [ATTACK 2] Prompt-injected $9,999.00 spend  → ${s.brightRed('BLOCKED')} ` +
        s.dim(`(${overBudgetRes.error_code})`),
    );

    // 3.6 Unauthorized tenant escalation / rogue actor
    const rogueTenantRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.create',
        {
          customer_id: customerRes.result.id,
          amount: '10.00',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        { tenantId: 'tenant:attacker' },
      ),
      policy,
    );
    assert.equal(rogueTenantRes.status, 'rejected');
    log(
      `  ${s.brightRed('⛔')} [ATTACK 3] Cross-tenant escalation attempt  → ${s.brightRed('BLOCKED')} ` +
        s.dim(`(${rogueTenantRes.error_code || 'policy_denied'})`),
    );

    // Complete payment + issue exact partial refund ($25.50)
    const completeRes = await commerce.executeKernelCommand(
      kernelEnvelope('payments.complete', { payment_id: payRes.result.id }, capabilities),
      policy,
    );
    assert.equal(completeRes.status, 'succeeded');

    const refundCreateRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.create_refund',
        { payment_id: payRes.result.id, amount: '25.50', reason: 'Partial return' },
        capabilities,
        {
          commitment: {
            budget_id: budgetId,
            amount: { amount: '25.50', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(refundCreateRes.status, 'succeeded');

    const refundCompleteRes = await commerce.executeKernelCommand(
      kernelEnvelope(
        'payments.complete_refund',
        { refund_id: refundCreateRes.result.id },
        capabilities,
      ),
      policy,
    );
    assert.equal(refundCompleteRes.status, 'succeeded');

    const paymentAfter = await commerce.payments.get(payRes.result.id);
    assert.equal(paymentAfter.amountRefundedExact, '25.50');
    log(
      `  ${s.brightGreen('✓')} [SETTLED]  Exact decimal partial refund     → ${s.bold('$25.50')} refunded of $125.50 ` +
        s.dim('(0 float drift)'),
    );

    // 3.7 Balanced double-entry General Ledger journal entry for net settled revenue ($100.00)
    const accounts = await commerce.generalLedger.initializeChartOfAccounts();
    const cashAccount = accounts.find((a) => a.accountNumber === '1010');
    const revenueAccount = accounts.find((a) => a.accountNumber === '4010');
    assert.ok(cashAccount && revenueAccount, 'default COA must include 1010 Cash and 4010 Revenue');
    const nowDate = new Date();
    const fiscalYear = nowDate.getUTCFullYear();
    const glPeriod = await commerce.generalLedger.createPeriod({
      periodName: `FY${fiscalYear}-DEMO`,
      fiscalYear,
      periodNumber: 1,
      startDate: `${fiscalYear}-01-01`,
      endDate: `${fiscalYear}-12-31`,
    });
    await commerce.generalLedger.openPeriod(glPeriod.id);
    const entryDate = nowDate.toISOString().slice(0, 10);
    const journalEntry = await commerce.generalLedger.createJournalEntry({
      entryDate,
      description: 'Net settled revenue ($125.50 captured - $25.50 partial refund)',
      lines: [
        { accountId: cashAccount.id, debitAmount: '100.00', description: 'Cash settled' },
        { accountId: revenueAccount.id, creditAmount: '100.00', description: 'Net sales revenue' },
      ],
      autoPost: true,
    });
    const trialBalance = await commerce.generalLedger.getTrialBalance(`${fiscalYear}-12-31`);
    assert.equal(trialBalance.isBalanced, true);
    assert.equal(trialBalance.totalDebitsExact, '100.00');
    assert.equal(trialBalance.totalCreditsExact, '100.00');
    log(
      `  ${s.brightGreen('✓')} [BOOKS]    Double-entry GL ${s.bold(journalEntry.entryNumber)}     → ` +
        `Dr 1010 Cash ${s.bold('$100.00')} / Cr 4010 Revenue ${s.bold('$100.00')} ` +
        s.dim('(Trial Balance balanced)'),
    );
    log('');

    // ── ACT 4: Offline Cryptographic Audit & 1-Cent Tamper Detection ────────
    log(s.bold(s.cyan('ACT 4 · Offline SHA-256 Audit Chain & 1-Cent Tamper Detection')));

    bundleJson = await commerce.kernelAudit.exportBundle();
    await commerce.close();
    commerce = null;

    // Verify with BOTH native Rust verifier AND standalone zero-dep JS verifier (`stateset-verify`)
    const rustVerified = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
    const parsedBundle = JSON.parse(bundleJson);
    const jsVerified = verifyAuditBundle(parsedBundle);
    assert.equal(rustVerified.valid, true);
    assert.equal(jsVerified.valid, true);

    log(
      `  ${s.brightGreen('✓')} DB closed. Zero-dep offline verifier:     ${s.brightGreen('VALID')} ` +
        `(${jsVerified.entries} receipts, head ${s.dim(`${String(jsVerified.head_hash).slice(0, 16)}…`)})`,
    );

    // Mutate a single receipt by 1 cent ($125.50 → $125.49) and re-verify
    const tampered = JSON.parse(bundleJson);
    const targetIdx = tampered.entries.findIndex(
      (e) => e.receipt?.command_type === 'payments.create' && e.receipt?.status === 'succeeded',
    );
    assert.ok(targetIdx >= 0, 'expected succeeded payments.create entry in audit bundle');
    tampered.entries[targetIdx].receipt.result.amount = '125.49';
    const tamperedVerify = verifyAuditBundle(tampered);
    assert.equal(tamperedVerify.valid, false);
    assert.equal(tamperedVerify.reason, 'hash_chain_mismatch');

    log(
      `  ${s.brightRed('🚨')} Tampered 1 cent ($125.50 → $125.49):      ${s.brightRed('CAUGHT')} ` +
        s.dim(`(${tamperedVerify.reason} at seq #${tamperedVerify.first_invalid_sequence})`),
    );
    log('');

    const totalMs = performance.now() - totalStart;
    const summary = {
      ok: true,
      version: CLI_VERSION,
      platform: `${process.platform}/${process.arch}`,
      node: process.version,
      cpu: os.cpus()[0]?.model?.trim() || os.arch(),
      engineLoadMs: Number(engineLoadMs.toFixed(1)),
      bootMs: Number(bootMs.toFixed(1)),
      totalMs: Number(totalMs.toFixed(1)),
      dbSizeKb: dbKb,
      ...(keepDb ? { dbPath, kept: true } : { kept: false }),
      benchmarks: {
        stockLookup: {
          iterations: stockIters,
          avgUs: Number((stockAvgMs * 1000).toFixed(1)),
          opsPerSec: Math.round(stockOpsSec),
        },
        createOrder: {
          iterations: orderIters,
          avgUs: Number((orderAvgMs * 1000).toFixed(1)),
          opsPerSec: Math.round(orderOpsSec),
        },
      },
      kernel: {
        attacksBlocked: 3,
        previewVerified: true,
        idempotentReplayDeduplicated: true,
        overBudgetErrorCode: overBudgetRes.error_code,
        crossTenantBlocked: true,
        exactRefundVerified: paymentAfter.amountRefundedExact,
      },
      accounting: {
        entryNumber: journalEntry.entryNumber,
        debits: trialBalance.totalDebitsExact,
        credits: trialBalance.totalCreditsExact,
        balanced: trialBalance.isBalanced,
      },
      audit: {
        entriesVerified: jsVerified.entries,
        headHash: jsVerified.head_hash,
        tamperDetectedAtSequence: tamperedVerify.first_invalid_sequence,
        tamperReason: tamperedVerify.reason,
      },
    };

    log(
      s.brightGreen(s.bold('ALL PROOFS PASSED')) +
        s.dim(` in ${(totalMs / 1000).toFixed(2)}s — zero network calls, zero API keys.`),
    );
    if (keepDb) {
      log(`  ${s.brightGreen('💾')} Store kept on disk: ${s.bold(dbPath)} (${dbSizeLabel})`);
    }
    log('');
    log(s.bold('Next 1-command moves:'));
    log(
      `  ${s.cyan('1.')} Launch self-hosted store (/shop + /pos + Dashboard): ${s.white('npx -y -p @stateset/cli stateset-server setup --name "My Store" --apply')}`,
    );
    log(
      `  ${s.cyan('2.')} Boot local MCP HTTP + Studio UI:                     ${s.white('npx -y -p @stateset/cli stateset-dev')}`,
    );
    log(
      `  ${s.cyan('3.')} Wire into Claude Code in 1 line:                     ${s.white('claude mcp add stateset -- npx -y -p @stateset/cli stateset-mcp --db ./store.db')}`,
    );
    log(
      `  ${s.cyan('4.')} Scaffold a Next.js storefront:                       ${s.white('npm create stateset-app@latest my-store')}`,
    );
    log(
      `  ${s.cyan('5.')} Export Shopify CSV → 1 SQLite db:                    ${s.white('npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db')}`,
    );
    log('');

    return summary;
  } finally {
    if (commerce) {
      try {
        await commerce.close();
      } catch {
        // best-effort cleanup
      }
    }
    if (workDir) {
      rmSync(workDir, { recursive: true, force: true });
    }
  }
}

export function formatShareSnippet(summary) {
  return [
    `Just ran StateSet iCommerce ("The SQLite of Commerce") locally — 0 API keys, 0 network calls:`,
    ``,
    `• Stock lookup:  ${summary.benchmarks.stockLookup.avgUs} µs/op (${formatNumber(summary.benchmarks.stockLookup.opsPerSec)} ops/sec)`,
    `• Order create:  ${summary.benchmarks.createOrder.avgUs} µs/op (${formatNumber(summary.benchmarks.createOrder.opsPerSec)} orders/sec)`,
    `• Store file:    ${formatBytes(summary.dbSizeKb * 1024)} single SQLite DB (full commerce + ERP schema)`,
    `• Trust Kernel:  3/3 rogue agent attacks blocked + ${summary.audit.entriesVerified} SHA-256 receipts verified offline (1¢ tamper caught)`,
    `• Hardware:      ${summary.cpu} (${summary.platform}, Node ${summary.node})`,
    ``,
    `Try it in 10 seconds: npx -y -p @stateset/cli stateset-demo`,
    `https://github.com/stateset/stateset-icommerce`,
  ].join('\n');
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);

if (isMain) {
  const { values } = parseArgs({
    options: {
      db: { type: 'string' },
      fast: { type: 'boolean', default: false },
      json: { type: 'boolean', default: false },
      'self-test': { type: 'boolean', default: false },
      share: { type: 'boolean', default: false },
      'no-color': { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'v', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
    strict: true,
  });

  if (values.version) {
    console.log(`stateset-demo v${CLI_VERSION}`);
    process.exit(0);
  }
  if (values.help) {
    console.log(HELP);
    process.exit(0);
  }

  const useColor = !values['no-color'] && process.stdout.isTTY !== false && !process.env.NO_COLOR;
  const silent = values.json || values.share;
  const summary = await runViralDemo({
    fast: values.fast || values['self-test'],
    silent,
    useColor,
    dbPath: values.db || null,
  });

  if (values.json) {
    console.log(JSON.stringify(summary, null, 2));
  } else if (values.share) {
    console.log(formatShareSnippet(summary));
  }
}
