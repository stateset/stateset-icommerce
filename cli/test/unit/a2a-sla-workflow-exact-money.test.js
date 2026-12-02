import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { A2AStore } from '../../src/a2a/store.js';
import { createSLAService } from '../../src/a2a/sla.js';
import { createWorkflowService } from '../../src/a2a/workflows.js';
import { createDocumentQuote } from '../helpers/a2a-documents.js';

describe('A2A SLA penalties & Workflow costs use exact decimal arithmetic (zero float drift or string concat)', () => {
  it('accumulates workflow step decimal-string costs cleanly without 0.1+0.2 float drift or string concatenation', async () => {
    const store = new A2AStore({ dbPath: ':memory:' });
    store.init();
    try {
      const a2aMock = {
        async requestQuote({ items }) {
          const desc = items[0].description;
          const total = desc === 's1' ? '0.10' : '0.20';
          return { quote: { id: `q-${desc}`, total_decimal: total } };
        },
        async pay() {
          return { payment: { id: 'p-1' } };
        },
      };
      const wfSvc = createWorkflowService(store, a2aMock);
      const { workflow } = wfSvc.createWorkflow({
        name: 'exact-cost-wf',
        steps: [
          { name: 's1', type: 'quote_request', agentAddress: '0xA', params: { description: 's1' } },
          { name: 's2', type: 'quote_request', agentAddress: '0xB', params: { description: 's2' }, dependsOn: ['s1'] },
          { name: 'sum', type: 'transform', params: { transformType: 'sum_costs' }, dependsOn: ['s1', 's2'] },
          { name: 'check', type: 'condition_check', params: { check: 'min_value', target: 's2', minValue: '0.20' }, dependsOn: ['s2'] },
        ],
      });
      const res = await wfSvc.executeWorkflow(workflow.id);
      assert.equal(res.status, 'completed');
      assert.equal(res.totalCostDecimal, '0.30');
      assert.equal(res.totalCost, 0.3);
      assert.equal(res.results.sum.totalCostDecimal, '0.30');
      assert.equal(res.results.sum.totalCost, 0.3);
      assert.equal(res.results.check.passed, true);
    } finally {
      store.close();
    }
  });

  it('computes exact-decimal SLA penalties and accumulates totalPenaltyDecimal cleanly', () => {
    const store = new A2AStore({ dbPath: ':memory:' });
    store.init();
    try {
      const svc = store.createService({
        agent_address: '0xSlaExact',
        name: 'Exact SLA Service',
        description: 'Exact decimal SLA service test',
        category: 'analytics',
        pricing_model: 'per_request',
        active: 1,
      });

      // Seed two payments (0.10 + 0.20 -> avg 0.15) and one slow quote to breach response_time_ms
      const now = Date.now();
      store.createPayment({
        id: 'pay-sla-exact-1',
        sender_address: '0xBuyer',
        recipient_address: '0xSlaExact',
        amount: '100000',
        amount_decimal: '0.10',
        asset: 'USDC',
        network: 'set_chain',
        status: 'completed',
      });
      store.createPayment({
        id: 'pay-sla-exact-2',
        sender_address: '0xBuyer',
        recipient_address: '0xSlaExact',
        amount: '200000',
        amount_decimal: '0.20',
        asset: 'USDC',
        network: 'set_chain',
        status: 'completed',
      });
      createDocumentQuote(store, {
        id: 'quote-sla-exact-1',
        buyer_address: '0xBuyer',
        seller_address: '0xSlaExact',
        status: 'fulfilled',
        total: '150000',
        total_decimal: '0.15',
        created_at: new Date(now - 5000).toISOString(),
        quoted_at: new Date(now).toISOString(),
        expires_at: new Date(now + 60_000).toISOString(),
      });

      const slaSvc = createSLAService(store);
      slaSvc.attachSLA({
        serviceId: svc.id,
        responseTimeMs: 100,
        penaltyPercent: 10,
        penaltyType: 'credit',
      });

      const detected = slaSvc.detectBreaches(svc.id);
      assert.equal(detected.newViolations, 1);
      // 10% of 0.15 = 0.015 -> rounded half-to-even to 2 dp = 0.02
      assert.equal(detected.breaches[0].penaltyAmountDecimal, '0.02');
      assert.equal(detected.breaches[0].penaltyAmount, 0.02);

      const enforced = slaSvc.enforcePenalties(svc.id);
      assert.equal(enforced.enforced, 1);
      assert.equal(enforced.totalPenaltyDecimal, '0.02');
      assert.equal(enforced.totalPenalty, 0.02);
    } finally {
      store.close();
    }
  });
});
