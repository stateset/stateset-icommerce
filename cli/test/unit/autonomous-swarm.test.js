import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createAutonomousSwarm } from '../../src/server/autonomous-swarm.js';
import { handleOpsRoutes } from '../../src/server/routes/ops.js';

describe('Governed Autonomous Back-Office Swarm Orchestrator', () => {
  it('enforces preview-first, spending escalations, capability isolation, and SHA-384 receipts', async () => {
    const createdPos = [];
    const approvedReturns = [];

    const commerce = {
      inventory: {
        list: async () => [
          { sku: 'TEE-BLK-M', onHand: 4, reorderPoint: 10, reorderQty: 50, unitCost: '20.00' }, // $1000 -> auto
          { sku: 'JACKET-LUX', onHand: 1, reorderPoint: 5, reorderQty: 40, unitCost: '250.00' }, // $10000 -> escalate
          { sku: 'CAP-NVY-OS', onHand: 80, reorderPoint: 10, reorderQty: 20, unitCost: '10.00' }, // healthy
        ],
      },
      purchaseOrders: {
        create: async (po) => createdPos.push(po),
      },
      returns: {
        listPending: async () => [
          { id: 'ret-1', amount: '45.00', customerReturnCount: 1 }, // auto
          { id: 'ret-2', amount: '600.00', customerReturnCount: 1 }, // escalate (amount)
        ],
        approve: async (id) => approvedReturns.push(id),
      },
      gl: {
        trialBalance: async () => ({
          totalDebits: '12500.00',
          totalCredits: '12500.00',
          unpostedEntries: 0,
        }),
      },
    };

    const swarm = createAutonomousSwarm({
      storeId: 'store:flagship',
      policy: {
        maxAutoSpend: '5000.00',
        maxAutoRefund: '250.00',
        capabilities: ['auto_replenishment', 'fraud_return_defense', 'month_end_close_readiness'],
      },
      commerce,
    });

    // 1. Preview mode must not execute mutations
    const preview = await swarm.runPlaybook('auto_replenishment', { apply: false });
    assert.equal(preview.mode, 'preview');
    assert.equal(preview.actions.length, 1);
    assert.equal(preview.actions[0].executed, false);
    assert.equal(preview.escalations.length, 1);
    assert.equal(preview.escalations[0].sku, 'JACKET-LUX');
    assert.equal(preview.receipt_sha384.length, 96);
    assert.equal(createdPos.length, 0);

    // 2. Apply mode executes within-budget PO and still escalates over-budget PO
    const applied = await swarm.runPlaybook('auto_replenishment', { apply: true });
    assert.equal(applied.actions[0].executed, true);
    assert.equal(createdPos.length, 1);
    assert.equal(createdPos[0].sku, 'TEE-BLK-M');

    // 3. Fraud/return defense auto-approves small return & escalates high-value return
    const retRun = await swarm.runPlaybook('fraud_return_defense', { apply: true });
    assert.deepEqual(approvedReturns, ['ret-1']);
    assert.equal(retRun.escalations.length, 1);
    assert.equal(retRun.escalations[0].returnId, 'ret-2');

    // 4. Month-end close readiness verifies balanced GL
    const closeRun = await swarm.runPlaybook('month_end_close_readiness');
    assert.equal(closeRun.status, 'completed');
    assert.equal(closeRun.actions[0].ready, true);

    // 5. Missing capability fails closed
    const denied = await swarm.runPlaybook('ap_ar_reconciliation', { apply: true });
    assert.equal(denied.status, 'denied');
  });

  it('exposes /api/ops/swarm/playbooks and /api/ops/swarm/run via handleOpsRoutes with preview-first default', async () => {
    const responses = [];
    const ctx = {
      allowApply: true,
      meta: { serverName: 'store:ops-test' },
      commerce: {
        gl: {
          trialBalance: async () => ({
            totalDebits: '500.00',
            totalCredits: '500.00',
            unpostedEntries: 0,
          }),
        },
      },
      requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
      readJsonBody: async () => ({ playbook: 'month_end_close_readiness' }),
      sendJson: (_res, status, payload) => responses.push({ status, payload }),
    };

    const handledList = await handleOpsRoutes({}, {}, '/api/ops/swarm/playbooks', 'GET', new URL('http://localhost/api/ops/swarm/playbooks'), ctx);
    assert.equal(handledList, true);
    assert.equal(responses[0].status, 200);
    assert.equal(responses[0].payload.playbooks.length, 4);

    const handledRun = await handleOpsRoutes({}, {}, '/api/ops/swarm/run', 'POST', new URL('http://localhost/api/ops/swarm/run'), ctx);
    assert.equal(handledRun, true);
    assert.equal(responses[1].status, 200);
    assert.equal(responses[1].payload.mode, 'preview');
    assert.equal(responses[1].payload.actions[0].ready, true);
  });
});
