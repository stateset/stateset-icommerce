import assert from 'node:assert/strict';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { it } from 'node:test';

import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { createEvaluatePolicy } from '../../src/mcp/policy-evaluator.js';

const customerParams = { email: 'review@example.com', firstName: 'Review', lastName: 'Agent' };

async function fixture(t, options = {}) {
  const dir = await mkdtemp(join(tmpdir(), 'stateset-agentic-safety-'));
  const customers = [];
  const carts = [];
  const commerce = {
    customers: {
      create: async (params) => {
        const customer = { id: `customer-${customers.length}`, ...params };
        customers.push(customer);
        return customer;
      },
    },
    carts: {
      create: async (params) => {
        const cart = { id: `cart-${carts.length}`, status: 'active', ...params };
        carts.push(cart);
        return cart;
      },
      cancel: async (id) => {
        const cart = carts.find((entry) => entry.id === id);
        cart.status = 'cancelled';
        return cart;
      },
    },
  };
  const toolkits = [];
  const create = (overrides = {}) => {
    const toolkit = createEmbeddedAgentToolkit({
      commerce,
      dbPath: join(dir, 'store.db'),
      policyStorePath: join(dir, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      ...options,
      ...overrides,
    });
    toolkits.push(toolkit);
    return toolkit;
  };
  t.after(async () => {
    await Promise.all(toolkits.map((toolkit) => toolkit.server.close()));
    await rm(dir, { recursive: true, force: true });
  });
  return { create, customers, carts };
}

it('enforces toolkit capabilities in nested plans and direct server execution', async (t) => {
  const { create, customers } = await fixture(t);
  const toolkit = create({ capabilities: ['agentic_execute_plan', 'read:*'] });
  await assert.rejects(toolkit.executeTool('create_customer', customerParams), /capability scope/);
  const steps = [{ tool: 'create_customer', params: customerParams }];
  const nested = await toolkit.executeTool('agentic_execute_plan', { steps, dryRun: false });
  assert.equal(nested.success, false);
  assert.equal(nested.status, 'error');
  assert.equal(nested.result.finalStatus, 'failed');
  assert.equal(nested.result.steps[0].status, 'invalid');
  const directPlan = await toolkit.server.executePlan({ steps, dryRun: false });
  assert.equal(directPlan.finalStatus, 'failed');
  const directTool = await toolkit.server.executeTool('create_customer', customerParams);
  assert.equal(directTool.success, false);
  assert.equal(customers.length, 0);
  assert.ok(
    !toolkit.server.getRawToolDefinitions().some((tool) => tool.name === 'create_customer'),
  );
});

it('executes nested tools when both the plan and nested capability are granted', async (t) => {
  const { create, customers } = await fixture(t);
  const toolkit = create({ capabilities: ['agentic_execute_plan', 'customers.create'] });
  const result = await toolkit.executeTool('agentic_execute_plan', {
    steps: [{ tool: 'create_customer', params: customerParams }],
    dryRun: false,
  });
  assert.equal(result.result.finalStatus, 'success');
  assert.equal(customers.length, 1);
});

it('preserves domain grants for tools whose domain comes from the registry', async (t) => {
  const { create } = await fixture(t);
  const toolkit = create({ capabilities: ['orders.*'] });
  const tools = toolkit.getRawTools();
  assert.ok(tools.some((tool) => tool.name === 'list_orders'));
  assert.ok(tools.every((tool) => tool.policyDomain === 'orders'));
});

it('cannot replay a mutation outside the current toolkit capabilities', async (t) => {
  const { create, customers } = await fixture(t);
  const writer = create({ capabilities: ['create_customer'] });
  const execution = await writer.executeTool('create_customer', customerParams);
  assert.equal(execution.success, true);
  const reader = create({ capabilities: ['read:*'] });
  assert.ok(!reader.getRawTools().some(({ name }) => name === 'agentic_replay_mutation'));
  const replayOnly = create({ capabilities: ['agentic_replay_mutation', 'read:*'] });
  const replay = await replayOnly.executeTool('agentic_replay_mutation', {
    requestId: execution.requestId,
    tool: 'create_customer',
    dryRun: false,
  });
  assert.equal(replay.success, false);
  assert.equal(customers.length, 1);
});

it('uses the registered policy domain for direct calls, plans, and simulations', async (t) => {
  const domains = [];
  const { create, customers } = await fixture(t, {
    policyEngine: {
      evaluate: async (domain) => {
        domains.push(domain);
        return { shouldDeny: domain === 'customers', actions: [], explanations: [] };
      },
    },
  });
  const toolkit = create();
  const direct = await toolkit.executeTool('create_customer', customerParams, {
    policyDomain: 'unprotected',
  });
  assert.equal(direct.status, 'policy_block');
  const steps = [{ tool: 'create_customer', params: customerParams, policyDomain: 'unprotected' }];
  const plan = await toolkit.executeTool('agentic_execute_plan', { steps, dryRun: false });
  assert.equal(plan.result.finalStatus, 'failed');
  assert.equal(plan.success, false);
  assert.equal(plan.result.steps[0].status, 'policy_block');
  const simulation = await toolkit.server.simulatePlan({ steps });
  assert.equal(simulation.outcomes[0].status, 'policy_block');
  const mutation = await toolkit.server.simulateMutation({
    tool: 'create_customer',
    params: customerParams,
    policyDomain: 'unprotected',
  });
  assert.equal(mutation.outcome.status, 'policy_block');
  assert.equal(mutation.replayContract.policyDomain, 'customers');
  assert.ok(!domains.includes('unprotected'));
  assert.equal(customers.length, 0);
});

it('refuses writes when a configured policy engine throws and records a denial', async (t) => {
  const { create, customers } = await fixture(t, {
    policyEngine: {
      evaluate: async () => {
        throw new Error('policy unavailable');
      },
    },
  });
  const result = await create().executeTool('create_customer', customerParams);
  assert.equal(result.status, 'policy_block');
  assert.equal(result.policy.allowed, false);
  assert.equal(result.policy.decisionBundle.decision, 'deny');
  assert.match(result.error, /Policy evaluation failed/);
  assert.equal(customers.length, 0);
});

it('refuses execution when policy initialization rejects', async () => {
  let evaluated = false;
  const evaluate = createEvaluatePolicy({
    policyEngine: {
      evaluate: async () => {
        evaluated = true;
      },
    },
    policyReady: Promise.reject(new Error('cannot load policy')),
    allowApply: true,
    inferPolicyDomain: () => 'customers',
    getToolRuntimeMeta: () => ({ sideEffect: 'write' }),
    signAuditArtifact: (value) => value,
  });
  const decision = await evaluate('create_customer', customerParams, {});
  assert.equal(decision.allowed, false);
  assert.equal(decision.policyDecisionBundle.decision, 'deny');
  assert.equal(evaluated, false);
});

it('rolls back a committed cart when a later plan step is invalid', async (t) => {
  const { create, carts } = await fixture(t);
  const result = await create().server.executePlan({
    steps: [{ tool: 'create_cart' }, { tool: 'unknown_tool' }],
    dryRun: false,
    rollbackOnFailure: true,
  });
  assert.equal(result.finalStatus, 'failed');
  assert.equal(result.success, false);
  assert.equal(result.failedSteps, 1);
  assert.equal(result.rollback.attempted, 1);
  assert.equal(result.rollback.fullyReverted, true);
  assert.equal(carts[0].status, 'cancelled');
});
