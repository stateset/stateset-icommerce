#!/usr/bin/env node
/**
 * Governed Commerce Journeys — end-to-end self-test.
 *
 * Exercises three operator-governed commerce lifecycles against real SQLite
 * storage with zero external services:
 *   1. Governed selling + return/refund lifecycle: preview, apply, idempotent
 *      replay, exact high-precision money, and offline audit-bundle verification.
 *   2. Budgeted buying with interruption & operator recovery: shared durable
 *      budget hold, simulated process restart, aging-hold alert detection,
 *      unified operation inspection, and authoritative settlement reconciliation.
 *   3. Tamper-evident receipt verification after the database is closed.
 *
 * Operator identity, policy, and budgets are configured outside agent inputs.
 *
 * Run from the repository root:
 *   node examples/governed-journeys/demo.mjs --self-test
 */
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, '..', '..');
const require = createRequire(import.meta.url);

const { Commerce, KernelAudit } = require(join(repoRoot, 'bindings', 'node'));
const { SqliteBudgetStore, budgetScope } = await import(
  join(repoRoot, 'bindings', 'node', 'economic-budget.mjs')
);
const { PaymentAuthority } = await import(
  join(repoRoot, 'cli', 'src', 'a2a', 'store', 'payment-authority.js')
);
const { A2AStore } = await import(join(repoRoot, 'cli', 'src', 'a2a', 'store.js'));
const { inspectUnifiedOperationsAsync } = await import(
  join(repoRoot, 'cli', 'src', 'a2a', 'store', 'operator-recovery.js')
);
const { loadDatabaseCtor } = await import(
  join(repoRoot, 'cli', 'src', 'a2a', 'store', 'sqlite.js')
);
const Database = loadDatabaseCtor();

function operatorPolicy(commandTypes) {
  return {
    version: 'journeys-v1',
    trusted_authority_keys: {},
    commands: Object.fromEntries(
      commandTypes.map((type) => [
        type,
        {
          required_capabilities: [type],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: ['tenant:journeys'],
          allowed_store_ids: ['store:journeys'],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      ]),
    ),
  };
}

function envelope(
  commandType,
  payload,
  capabilities,
  { mode = 'apply', idempotencyKey = randomUUID(), commitment } = {},
) {
  return {
    contract_version: '1.0',
    command_id: randomUUID(),
    idempotency_key: idempotencyKey,
    command_type: commandType,
    store_id: 'store:journeys',
    policy_version: 'journeys-v1',
    principal: {
      id: 'agent:commerce-worker',
      kind: 'agent',
      tenant_id: 'tenant:journeys',
      delegated_by: 'operator:commerce-owner',
      capabilities,
    },
    payload,
    ...(commitment ? { commitment } : {}),
    mode,
    issued_at: new Date().toISOString(),
  };
}

async function runGovernedSellingAndRefundJourney(workDir) {
  const dbPath = join(workDir, 'governed-store.db');
  const capabilities = [
    'customers.create',
    'payments.create',
    'payments.complete',
    'payments.create_refund',
    'payments.complete_refund',
  ];
  const policy = operatorPolicy(capabilities);
  const commerce = new Commerce(dbPath);
  let bundleJson;

  try {
    // 1. Preview customer creation does not persist state.
    const customerKey = randomUUID();
    const customerPreview = await commerce.executeKernelCommand(
      envelope(
        'customers.create',
        { email: 'ada@journeys.example', first_name: 'Ada', last_name: 'Lovelace' },
        capabilities,
        { mode: 'preview', idempotencyKey: customerKey },
      ),
      policy,
    );
    assert.equal(customerPreview.status, 'previewed');
    assert.equal(await commerce.customers.getByEmail('ada@journeys.example'), null);

    // 2. Apply customer creation and prove idempotent replay returns same receipt.
    const customerApplyKey = randomUUID();
    const customerApply = await commerce.executeKernelCommand(
      envelope(
        'customers.create',
        { email: 'ada@journeys.example', first_name: 'Ada', last_name: 'Lovelace' },
        capabilities,
        { mode: 'apply', idempotencyKey: customerApplyKey },
      ),
      policy,
    );
    assert.equal(customerApply.status, 'succeeded');
    const customerReplay = await commerce.executeKernelCommand(
      envelope(
        'customers.create',
        { email: 'ada@journeys.example', first_name: 'Ada', last_name: 'Lovelace' },
        capabilities,
        { mode: 'apply', idempotencyKey: customerApplyKey },
      ),
      policy,
    );
    assert.equal(customerReplay.receipt_id, customerApply.receipt_id);

    // 2b. Operator provisions a durable native Rust economic budget ($200.00 USD).
    const nowMs = Date.now();
    const budgetId = 'budget:journeys-usd';
    const provisionedBudget = await commerce.provisionEconomicBudget({
      budget_id: budgetId,
      principal_id: 'agent:commerce-worker',
      tenant_id: 'tenant:journeys',
      store_id: 'store:journeys',
      limit: { amount: '200.00', currency: 'USD' },
      valid_from: new Date(nowMs - 60_000).toISOString(),
      expires_at: new Date(nowMs + 7 * 86400_000).toISOString(),
    });
    assert.equal(provisionedBudget.available.amount, '200.00');

    // 3. Exact high-precision payment + completion + governed refund lifecycle against native budget.
    const paymentReceipt = await commerce.executeKernelCommand(
      envelope(
        'payments.create',
        {
          customer_id: customerApply.result.id,
          amount: '125.50',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        {
          commitment: {
            budget_id: budgetId,
            amount: { amount: '125.50', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(paymentReceipt.status, 'succeeded');
    const paymentId = paymentReceipt.result.id;

    const completedPayment = await commerce.executeKernelCommand(
      envelope('payments.complete', { payment_id: paymentId }, capabilities),
      policy,
    );
    assert.equal(completedPayment.status, 'succeeded');

    const refundCreated = await commerce.executeKernelCommand(
      envelope(
        'payments.create_refund',
        { payment_id: paymentId, amount: '25.50', reason: 'Partial return' },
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
    assert.equal(refundCreated.status, 'succeeded');
    const refundId = refundCreated.result.id;

    // Attempting an over-budget payment ($60 > $49 remaining) is rejected atomically.
    const overBudget = await commerce.executeKernelCommand(
      envelope(
        'payments.create',
        {
          customer_id: customerApply.result.id,
          amount: '60.00',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        capabilities,
        {
          commitment: {
            budget_id: budgetId,
            amount: { amount: '60.00', currency: 'USD' },
          },
        },
      ),
      policy,
    );
    assert.equal(overBudget.status, 'rejected');
    assert.equal(overBudget.error_code, 'kernel.budget_exceeded');

    // Preview refund completion leaves payment balance untouched.
    const refundPreview = await commerce.executeKernelCommand(
      envelope('payments.complete_refund', { refund_id: refundId }, capabilities, {
        mode: 'preview',
      }),
      policy,
    );
    assert.equal(refundPreview.status, 'previewed');
    assert.equal((await commerce.payments.get(paymentId)).amountRefundedExact, '0');

    // Apply refund completion updates balance atomically and replays idempotently.
    const refundApplyKey = randomUUID();
    const refundApplied = await commerce.executeKernelCommand(
      envelope('payments.complete_refund', { refund_id: refundId }, capabilities, {
        mode: 'apply',
        idempotencyKey: refundApplyKey,
      }),
      policy,
    );
    assert.equal(refundApplied.status, 'succeeded');
    const refundReplayed = await commerce.executeKernelCommand(
      envelope('payments.complete_refund', { refund_id: refundId }, capabilities, {
        mode: 'apply',
        idempotencyKey: refundApplyKey,
      }),
      policy,
    );
    assert.equal(refundReplayed.receipt_id, refundApplied.receipt_id);

    const updatedPayment = await commerce.payments.get(paymentId);
    assert.equal(updatedPayment.amountRefundedExact, '25.50');
    assert.equal(updatedPayment.status, 'partially_refunded');

    // 4. Export tamper-evident audit bundle and verify checkpoint.
    const audit = commerce.kernelAudit;
    const chain = JSON.parse(await audit.verifyChain());
    assert.equal(chain.valid, true);
    assert.ok(chain.entries >= 5);
    const checkpoint = await audit.checkpoint();
    assert.equal(await audit.verifyCheckpoint(checkpoint), true);
    bundleJson = await audit.exportBundle();
  } finally {
    await commerce.close();
  }

  // 5. Offline verification works after the database is closed, and detects tampering.
  const verified = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
  assert.equal(verified.valid, true);

  const tampered = JSON.parse(bundleJson);
  tampered.entries[1].receipt.result.amount = '999.99';
  const tamperedResult = JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(tampered)));
  assert.equal(tamperedResult.valid, false);
  console.log(`journey 1 (governed selling + refund + offline audit): PASS (${verified.entries} receipts verified)`);
}

function runBudgetedBuyingAndRecoveryJourney(workDir) {
  const budgetDbPath = join(workDir, 'budget-ledger.db');
  const identity = {
    principalId: 'operator:treasury',
    tenantId: 'tenant:journeys',
    storeId: 'store:journeys',
    agentId: 'agent:buyer-1',
  };
  const asset = 'eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913';
  const scope = budgetScope(identity);
  let now = Date.parse('2026-11-22T09:00:00.000Z');

  const payment = {
    id: 'pay-journey-1',
    status: 'pending',
    idempotency_key: 'idem-journey-1',
    sender_address: '0xBuyerWallet',
    sender_agent_id: 'agent:buyer-1',
    recipient_address: '0xMerchantWallet',
    amount: 40_000_000,
    amount_decimal: '40',
    asset: 'USDC',
    asset_decimals: 6,
    network: 'base',
    memo: 'Governed journey purchase',
  };

  const makeAuthority = (db) =>
    new PaymentAuthority(db, {
      identity,
      policyVersion: 'budget-policy-v1',
      walletAddress: '0xBuyerWallet',
      capabilities: ['a2a.pay'],
      allowApply: true,
      allowSimulation: false,
      clock: () => now,
      authorize: () => ({ allowed: true, reason: 'within_operator_policy' }),
      bindings: [
        {
          symbol: 'USDC',
          network: 'base',
          decimals: 6,
          asset,
          payer: '0xBuyerWallet',
          budgetIds: ['daily-usdc'],
          maxAmount: '50',
        },
      ],
    });

  // Phase A: provision budget, reserve + dispatch, then simulate process interruption (close DB).
  {
    const db = new Database(budgetDbPath);
    db.exec(`
      CREATE TABLE a2a_payments (
        id TEXT PRIMARY KEY,
        status TEXT NOT NULL,
        amount_decimal TEXT,
        asset TEXT,
        network TEXT,
        intent_id TEXT,
        tx_hash TEXT,
        reconciliation_required INTEGER DEFAULT 0
      );
    `);
    const budgets = new SqliteBudgetStore(db);
    budgets.provisionBudget(
      scope,
      { id: 'daily-usdc', asset, limit: '100', expiresAt: '2027-01-01T00:00:00.000Z' },
      now,
    );
    const authority = makeAuthority(db);
    db.prepare(
      'INSERT INTO a2a_payments(id, status, amount_decimal, asset, network) VALUES (?, ?, ?, ?, ?)',
    ).run(payment.id, 'submitted', '40', 'USDC', 'base');
    authority.reserve(payment);
    authority.dispatched(payment);
    db.close();
  }

  // Phase B: fresh process reopens DB 30 minutes later, detects aging hold, inspects and reconciles.
  now += 30 * 60 * 1000;
  {
    const db = new Database(budgetDbPath);
    try {
      const authority = makeAuthority(db);
      const alertsBefore = authority.alerts({ maxHoldAgeMs: 15 * 60 * 1000 });
      assert.equal(alertsBefore.alerts.some((a) => a.type === 'aging_budget_hold'), true);
      assert.equal(alertsBefore.alerts.some((a) => a.type === 'unresolved_payment'), true);

      const ops = authority.inspectOperations({ includeSettled: false, maxHoldAgeMs: 15 * 60 * 1000 });
      assert.equal(ops.length, 1);
      assert.equal(ops[0].paymentId, payment.id);
      assert.equal(ops[0].budgetStatus, 'active_hold');
      assert.ok(ops[0].recommendedActions.includes('reconcile_provider_outcome'));

      db.prepare('UPDATE a2a_payments SET status=?, tx_hash=? WHERE id=?').run(
        'completed',
        '0xjourney_settlement_tx',
        payment.id,
      );
      authority.outcome(payment, {
        status: 'completed',
        tx_hash: '0xjourney_settlement_tx',
        intent_id: 'intent-journey-1',
      });

      const alertsAfter = authority.alerts({ maxHoldAgeMs: 15 * 60 * 1000 });
      assert.equal(alertsAfter.alertCount, 0);
      const budget = new SqliteBudgetStore(db).budget(scope, 'daily-usdc');
      assert.equal(budget.reserved, '0');
      assert.equal(budget.spent, '40');
      assert.equal(budget.available, '60');
    } finally {
      db.close();
    }
  }
  console.log('journey 2 (budgeted buying + restart + aging alert + reconciliation): PASS');
}

async function runUnifiedRecoveryAndExactA2AJourney(workDir) {
  const commerce = new Commerce(join(workDir, 'governed-store.db'));
  const a2aStore = new A2AStore({ dbPath: join(workDir, 'a2a-unified.db') });
  try {
    a2aStore.init();
    const now = new Date().toISOString();
    const future = new Date(Date.now() + 86400_000).toISOString();
    const escrow = a2aStore.createEscrow({
      buyer_address: '0xBuyerJourney',
      seller_address: '0xSellerJourney',
      amount: '9007199254740993000000000000000001',
      amount_decimal: '9007199254740993.000000000000000001',
      asset: 'DAI',
      network: 'base',
      expires_at: future,
      created_at: now,
      updated_at: now,
    });
    assert.equal(escrow.amount_decimal, '9007199254740993.000000000000000001');
    assert.equal(escrow.money_status, 'exact');

    const report = await inspectUnifiedOperationsAsync({
      a2aStore,
      commerce,
      kernelAuditVerifier: KernelAudit,
    });
    assert.equal(report.healthy, true);
    assert.equal(report.nativeAudit.valid, true);
    assert.ok(report.nativeAudit.receiptCount >= 5);
    assert.equal(report.nativeBudgets.length, 1);
    assert.equal(report.nativeBudgets[0].budgetId, 'budget:journeys-usd');
    assert.equal(report.nativeBudgets[0].committed, '151.00');
    assert.equal(report.nativeBudgets[0].available, '49.00');
    assert.equal(report.nativeBudgets[0].commitments.length, 2);
    assert.equal(report.quarantinedRecords.length, 0);
    console.log(
      `journey 3 (unified native Rust KernelAudit + EconomicBudget + A2A recovery inspection): PASS (${report.nativeAudit.receiptCount} receipts, ${report.nativeBudgets[0].commitments.length} budget debits, 0 alerts)`,
    );
  } finally {
    a2aStore.close();
    await commerce.close();
  }
}

async function main() {
  const workDir = mkdtempSync(join(tmpdir(), 'stateset-governed-journeys-'));
  try {
    await runGovernedSellingAndRefundJourney(workDir);
    runBudgetedBuyingAndRecoveryJourney(workDir);
    await runUnifiedRecoveryAndExactA2AJourney(workDir);
    console.log('GOVERNED COMMERCE JOURNEYS: PASS');
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(`GOVERNED COMMERCE JOURNEYS: FAIL\n${error.stack ?? error}`);
  process.exit(1);
});
