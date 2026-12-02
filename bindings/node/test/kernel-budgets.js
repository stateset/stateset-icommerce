'use strict';
const { describe, it } = require('node:test');
const assert = require('node:assert/strict');
const { randomUUID } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { Commerce } = require('..');

describe('Native Rust Kernel Economic Budgets & Commitment Inspection', () => {
  it('provisions, enforces, lists budgets and exposes immutable commitment debits', async () => {
    const commerce = new Commerce(':memory:');
    try {
      const now = Date.now();
      const budgetDef = {
        budget_id: 'budget:node-agent-1',
        principal_id: 'agent:node-buyer',
        tenant_id: 'tenant:node',
        store_id: 'store:node',
        limit: { amount: '100.00', currency: 'USD' },
        valid_from: new Date(now - 60_000).toISOString(),
        expires_at: new Date(now + 7 * 86400_000).toISOString(),
      };

      const provisioned = await commerce.provisionEconomicBudget(budgetDef);
      assert.equal(provisioned.budget.budget_id, 'budget:node-agent-1');
      assert.equal(provisioned.committed.amount, '0');
      assert.equal(provisioned.available.amount, '100.00');

      const policy = {
        version: 'node-budget-v1',
        trusted_authority_keys: {},
        commands: {
          'payments.create': {
            required_capabilities: ['payments.create'],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: ['tenant:node'],
            allowed_store_ids: ['store:node'],
            requires_agent_delegation: true,
            requires_signed_authority: false,
          },
        },
      };

      const makeCmd = (idempotency_key, amount) => ({
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key,
        command_type: 'payments.create',
        store_id: 'store:node',
        policy_version: 'node-budget-v1',
        principal: {
          id: 'agent:node-buyer',
          kind: 'agent',
          tenant_id: 'tenant:node',
          delegated_by: 'operator:node-owner',
          capabilities: ['payments.create'],
        },
        commitment: {
          budget_id: 'budget:node-agent-1',
          amount: { amount, currency: 'USD' },
        },
        payload: {
          amount,
          currency: 'USD',
          payment_method: 'credit_card',
        },
        mode: 'apply',
        issued_at: new Date(now).toISOString(),
      });

      const ok = await commerce.executeKernelCommand(makeCmd('node-pay-1', '35.25'), policy);
      assert.equal(ok.status, 'succeeded');

      const overrun = await commerce.executeKernelCommand(makeCmd('node-pay-overrun', '80.00'), policy);
      assert.equal(overrun.status, 'rejected');
      assert.equal(overrun.error_code, 'kernel.budget_exceeded');

      const listed = await commerce.listEconomicBudgets({
        principal_id: 'agent:node-buyer',
        currency: 'USD',
        limit: 10,
      });
      assert.equal(listed.length, 1);
      assert.equal(listed[0].committed.amount, '35.25');
      assert.equal(listed[0].available.amount, '64.75');

      const commitments = await commerce.listEconomicBudgetCommitments('budget:node-agent-1', 10);
      assert.equal(commitments.length, 1);
      assert.equal(commitments[0].idempotency_key, 'node-pay-1');
      assert.equal(commitments[0].amount.amount, '35.25');
      assert.equal(commitments[0].amount.currency, 'USD');

      // Operator budget APIs must never be exposed in generated model tool descriptors
      const descriptors = JSON.parse(
        fs.readFileSync(path.join(__dirname, '..', 'tool-descriptors.json'), 'utf8'),
      );
      const toolNames = new Set(descriptors.tools.map((t) => t.name));
      assert.equal(toolNames.has('listEconomicBudgets'), false);
      assert.equal(toolNames.has('listEconomicBudgetCommitments'), false);
      assert.equal(toolNames.has('provisionEconomicBudget'), false);
    } finally {
      await commerce.close();
    }
  });
});
