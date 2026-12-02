import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import Database from 'better-sqlite3';
import { SqliteBudgetStore, budgetScope } from '@stateset/embedded/economic-budget';
import { inspectUnifiedOperationsAsync } from '../../src/a2a/store/operator-recovery.js';
import { A2AStore } from '../../src/a2a/store.js';

describe('Hash-chained economic budget audit bundle & unified multi-asset ledger', () => {
  it('chains every budget receipt with SHA-256, verifies offline, detects tamper, and enforces immutability', () => {
    const db = new Database(':memory:');
    const store = new SqliteBudgetStore(db);
    const scope = budgetScope({
      principalId: 'agent:buyer-1',
      tenantId: 'tenant:acme',
      storeId: 'store:main',
    });
    const expiresAt = new Date(Date.now() + 86_400_000).toISOString();

    store.provisionBudget(scope, {
      id: 'budget:ssusd',
      asset: 'eip155:84532001/erc20:0x1111111111111111111111111111111111111111',
      limit: '1000.000000000000000000',
      expiresAt,
    });
    store.reserve({
      scope,
      operationId: 'a2a:pay-1',
      budgetId: 'budget:ssusd',
      agentId: 'agent:buyer-1',
      fingerprint: 'fp-1',
      amount: '12.500000000000000001',
      asset: 'eip155:84532001/erc20:0x1111111111111111111111111111111111111111',
    });
    store.recordEvent(scope, 'a2a:pay-1', 'budget:ssusd', 'dispatch', { txId: 'tx-1' });
    store.finalize(scope, 'a2a:pay-1', 'budget:ssusd', 'capture', { txHash: '0xabc' });

    const bundle = store.exportAuditBundle(scope);
    assert.equal(bundle.entries.length, 4);
    assert.equal(bundle.entries[0].prev_hash, 'GENESIS');
    assert.equal(bundle.entries[1].prev_hash, bundle.entries[0].entry_hash);

    const verified = SqliteBudgetStore.verifyAuditBundle(bundle);
    assert.equal(verified.valid, true);
    assert.equal(verified.entries, 4);
    assert.equal(verified.chainHead, bundle.chainHead);

    // Tamper with payload data -> detected at exact sequence
    const tampered = structuredClone(bundle);
    tampered.entries[2].data.evidence.txId = 'tx-forged';
    const failed = SqliteBudgetStore.verifyAuditBundle(tampered);
    assert.equal(failed.valid, false);
    assert.equal(failed.firstTamperedSequence, bundle.entries[2].sequence);

    // Tamper with chainHead -> detected
    const tamperedHead = structuredClone(bundle);
    tamperedHead.chainHead = '0'.repeat(64);
    assert.equal(SqliteBudgetStore.verifyAuditBundle(tamperedHead).valid, false);

    // SQLite trigger prevents mutation or deletion of the chain table
    assert.throws(
      () =>
        db
          .prepare(
            "UPDATE _stateset_budget_receipt_chain SET entry_hash = 'evil' WHERE sequence = 1",
          )
          .run(),
      /Budget receipt chain is immutable/,
    );
    assert.throws(
      () => db.prepare('DELETE FROM _stateset_budget_receipt_chain WHERE sequence = 1').run(),
      /Budget receipt chain is immutable/,
    );

    db.close();
  });

  it('produces a unified multi-asset ledger across native Rust fiat budgets and JS 18-decimal token budgets', async () => {
    const expiresAt = new Date(Date.now() + 86_400_000).toISOString();
    const payer = '0x' + '2'.repeat(40);
    const ssusdAsset = 'eip155:84532001/erc20:' + '3'.repeat(40);

    const a2aStore = new A2AStore({
      dbPath: ':memory:',
      paymentAuthority: {
        allowApply: true,
        policyVersion: 'policy-v1',
        walletAddress: payer,
        capabilities: ['a2a.pay'],
        identity: {
          agentId: 'agent:unified',
          principalId: 'agent:unified',
          tenantId: 'tenant:unified',
          storeId: 'store:unified',
        },
        authorize: () => ({ allowed: true }),
        bindings: [
          {
            symbol: 'ssUSD',
            network: 'set_chain',
            asset: ssusdAsset,
            decimals: 18,
            payer,
            budgetIds: ['budget:ssusd-main'],
          },
        ],
      },
    });
    a2aStore.init();
    const authority = a2aStore.paymentAuthority;

    authority.budgets.provisionBudget(authority.scope, {
      id: 'budget:ssusd-main',
      asset: ssusdAsset,
      limit: '500.000000000000000000',
      expiresAt,
    });

    const mockCommerce = {
      listEconomicBudgets: async () =>
        JSON.stringify([
          {
            budget: {
              budget_id: 'budget:usd-fiat',
              principal_id: 'agent:unified',
              tenant_id: 'tenant:unified',
              store_id: 'store:unified',
              limit: { amount: '250.00', currency: 'USD' },
              valid_from: new Date(Date.now() - 60_000).toISOString(),
              expires_at: expiresAt,
            },
            committed: { amount: '50.00', currency: 'USD' },
            available: { amount: '200.00', currency: 'USD' },
          },
        ]),
      listEconomicBudgetCommitments: async () => JSON.stringify([]),
    };

    const report = await inspectUnifiedOperationsAsync({
      a2aStore,
      commerce: mockCommerce,
    });

    assert.equal(report.healthy, true);
    assert.equal(report.tokenBudgetAudit.valid, true);
    assert.equal(report.tokenBudgetAudit.entries, 1);
    assert.equal(report.unifiedLedger.entries.length, 2);
    assert.deepEqual(report.unifiedLedger.totalsByAsset.USD, {
      limit: '250',
      reserved: '0',
      committed: '50',
      available: '200',
      budgetCount: 1,
      ledgers: ['native_rust_kernel'],
    });
    assert.deepEqual(report.unifiedLedger.totalsByAsset[ssusdAsset], {
      limit: '500',
      reserved: '0',
      committed: '0',
      available: '500',
      budgetCount: 1,
      ledgers: ['js_token_budget'],
    });

    a2aStore.close();
  });
});
