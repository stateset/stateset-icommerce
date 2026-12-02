import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import Database from 'better-sqlite3';
import {
  SqliteBudgetStore,
  budgetScope,
} from '@stateset/embedded/economic-budget';
import { PaymentAuthority } from '../../src/a2a/store/payment-authority.js';

function createAuthority(db, clock) {
  const identity = {
    principalId: 'operator:treasury',
    tenantId: 'tenant:acme',
    storeId: 'store:main',
    agentId: 'agent:buyer-1',
  };
  const scope = budgetScope(identity);
  const budgets = new SqliteBudgetStore(db);
  budgets.provisionBudget(
    scope,
    {
      id: 'usdc-daily',
      asset: 'eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913',
      limit: '100.00',
      expiresAt: '2027-01-01T00:00:00.000Z',
    },
    clock(),
  );
  const authority = new PaymentAuthority(db, {
    identity,
    policyVersion: 'policy-v1',
    walletAddress: '0xBuyerWallet',
    capabilities: ['a2a.pay'],
    allowApply: true,
    allowSimulation: false,
    clock,
    authorize: () => ({ allowed: true, reason: 'policy_ok' }),
    bindings: [
      {
        symbol: 'USDC',
        network: 'base',
        decimals: 6,
        asset: 'eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913',
        payer: '0xBuyerWallet',
        budgetIds: ['usdc-daily'],
        maxAmount: '50.00',
      },
    ],
  });
  return { identity, scope, budgets, authority };
}

describe('operator recovery inspection and aging hold alerts', () => {
  it('inspects operations with principal, policy, holds, receipts and detects aging holds', () => {
    const db = new Database(':memory:');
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
    let now = Date.parse('2026-11-22T10:00:00.000Z');
    const { scope, budgets, authority } = createAuthority(db, () => now);

    const payment = {
      id: 'pay-stuck-1',
      status: 'pending',
      idempotency_key: 'idem-stuck-1',
      sender_address: '0xBuyerWallet',
      sender_agent_id: 'agent:buyer-1',
      recipient_address: '0xSellerWallet',
      amount: 25_000_000,
      amount_decimal: '25',
      asset: 'USDC',
      asset_decimals: 6,
      network: 'base',
      memo: 'Order 1',
    };
    db.prepare(
      'INSERT INTO a2a_payments(id, status, amount_decimal, asset, network) VALUES (?, ?, ?, ?, ?)',
    ).run(payment.id, 'submitted', '25', 'USDC', 'base');

    authority.reserve(payment);
    authority.dispatched(payment);

    // Immediately after dispatch: unresolved, not yet aging.
    const initialAlerts = authority.alerts({ maxHoldAgeMs: 10 * 60 * 1000 });
    assert.equal(initialAlerts.alerts.some((a) => a.type === 'unresolved_payment'), true);
    assert.equal(initialAlerts.alerts.some((a) => a.type === 'aging_budget_hold'), false);

    // Advance clock 20 minutes: aging hold alert fires and operation view exposes full evidence.
    now += 20 * 60 * 1000;
    const ops = authority.inspectOperations({ includeSettled: false, maxHoldAgeMs: 10 * 60 * 1000 });
    assert.equal(ops.length, 1);
    assert.equal(ops[0].paymentId, 'pay-stuck-1');
    assert.equal(ops[0].principal.principalId, 'operator:treasury');
    assert.equal(ops[0].policyVersion, 'policy-v1');
    assert.equal(ops[0].budgetStatus, 'active_hold');
    assert.equal(ops[0].unresolved, true);
    assert.equal(ops[0].aging, true);
    assert.equal(ops[0].maxHoldAgeMs, 20 * 60 * 1000);
    assert.ok(ops[0].recommendedActions.includes('reconcile_provider_outcome'));
    assert.ok(ops[0].recommendedActions.includes('inspect_aging_hold'));
    assert.equal(ops[0].receipts.length, 2); // reserve + dispatch

    const agingAlerts = authority.alerts({ maxHoldAgeMs: 10 * 60 * 1000 });
    assert.equal(agingAlerts.alerts.some((a) => a.type === 'aging_budget_hold'), true);
    assert.equal(agingAlerts.alerts.some((a) => a.type === 'unresolved_payment'), true);

    // Reconcile authoritative completion: hold captures and alerts clear.
    db.prepare('UPDATE a2a_payments SET status=?, tx_hash=? WHERE id=?').run(
      'completed',
      '0xsettledhash1',
      payment.id,
    );
    authority.outcome(payment, {
      status: 'completed',
      tx_hash: '0xsettledhash1',
      intent_id: 'intent-1',
    });

    const settledView = budgets.inspectOperation(scope, `a2a:${payment.id}`, { now });
    assert.equal(settledView.status, 'settled');
    assert.equal(
      settledView.totalsByAsset['eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913'].spent,
      '25',
    );
    assert.equal(authority.alerts({ maxHoldAgeMs: 10 * 60 * 1000 }).alertCount, 0);
    assert.equal(authority.inspectOperations({ includeSettled: false }).length, 0);
    assert.equal(authority.inspectOperations({ includeSettled: true }).length, 1);
    db.close();
  });

  it('surfaces non-A2A purchase aging holds through budget store and authority alerts', () => {
    const db = new Database(':memory:');
    let now = Date.parse('2026-11-22T12:00:00.000Z');
    const { scope, budgets, authority } = createAuthority(db, () => now);

    budgets.reserve(
      {
        scope,
        operationId: 'purchase:ord-999',
        budgetId: 'usdc-daily',
        agentId: 'agent:buyer-1',
        fingerprint: 'fp-purchase-999',
        amount: '15.50',
        asset: 'eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913',
      },
      now,
    );

    now += 30 * 60 * 1000;
    const aging = budgets.agingHolds(scope, { maxAgeMs: 15 * 60 * 1000, now });
    assert.equal(aging.length, 1);
    assert.equal(aging[0].operationId, 'purchase:ord-999');
    assert.equal(aging[0].ageMs, 30 * 60 * 1000);

    const report = authority.alerts({ maxHoldAgeMs: 15 * 60 * 1000 });
    assert.equal(report.alertCount, 1);
    assert.equal(report.alerts[0].type, 'aging_budget_hold');
    assert.equal(report.alerts[0].operationId, 'purchase:ord-999');
    db.close();
  });
});
