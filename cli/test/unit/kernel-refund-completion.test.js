import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { Commerce } from '@stateset/embedded';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';

const capability = 'payments.complete_refund';

async function fixture(t) {
  const directory = mkdtempSync(join(tmpdir(), 'governed-refund-'));
  const dbPath = join(directory, 'store.db');
  const commerce = new Commerce(dbPath);
  const toolkits = [];
  t.after(async () => {
    for (const toolkit of toolkits) await toolkit.server.close();
    await commerce.close();
    rmSync(directory, { recursive: true, force: true });
  });
  const payment = await commerce.payments.createExact({
    amount: '0.30',
    currency: 'USD',
    paymentMethod: 'credit_card',
  });
  await commerce.payments.markCompleted(payment.id);
  const refund = await commerce.payments.createRefundExact({
    paymentId: payment.id,
    amount: '0.10',
  });
  const kernel = {
    strict: true,
    storeId: 'store:test',
    principal: {
      id: 'agent:refund',
      kind: 'agent',
      tenantId: 'tenant:test',
      delegatedBy: 'operator:test',
      capabilities: [capability],
    },
    policy: {
      version: 'refund-v1',
      trusted_authority_keys: {},
      commands: {
        [capability]: {
          required_capabilities: [capability],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          requires_agent_delegation: true,
          allowed_tenant_ids: ['tenant:test'],
          allowed_store_ids: ['store:test'],
          requires_signed_authority: false,
        },
      },
    },
  };
  function toolkit(options = {}) {
    const result = createEmbeddedAgentToolkit({
      commerce,
      dbPath,
      policyStorePath: join(directory, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      kernel,
      ...options,
    });
    toolkits.push(result);
    return result;
  }
  return { commerce, payment, refund, kernel, toolkit };
}

test('refund tools, plans and replay retain governed settlement and exact balances', async (t) => {
  const f = await fixture(t);
  const preview = await f.toolkit({ allowApply: false }).executeTool('complete_refund', {
    refundId: f.refund.id,
  });
  assert.equal(preview.preview, true, JSON.stringify(preview));
  assert.equal((await f.commerce.payments.getRefund(f.refund.id)).status, 'pending');

  const toolkit = f.toolkit();
  const direct = await toolkit.executeTool(
    'complete_refund',
    { refundId: f.refund.id },
    {
      idempotencyKey: 'refund-direct',
    },
  );
  assert.equal(direct.success, true, JSON.stringify(direct));
  assert.equal(direct.result.receipt.command_type, capability);
  assert.equal(direct.result.refund.status, 'completed');
  assert.ok(direct.result.receipt.audit_hash);
  const replay = await toolkit.executeTool('agentic_replay_mutation', {
    requestId: direct.requestId,
    tool: 'complete_refund',
    dryRun: false,
  });
  assert.equal(replay.success, true, JSON.stringify(replay));
  assert.equal((await f.commerce.payments.get(f.payment.id)).amountRefundedExact, '0.10');

  const second = await f.commerce.payments.createRefundExact({
    paymentId: f.payment.id,
    amount: '0.20',
  });
  const plan = await toolkit.executeTool('agentic_execute_plan', {
    steps: [{ tool: 'complete_refund', params: { refundId: second.id } }],
    dryRun: false,
  });
  assert.equal(plan.success, true, JSON.stringify(plan));
  assert.equal(plan.result.steps[0].result.receipt.command_type, capability);
  assert.equal((await f.commerce.payments.get(f.payment.id)).amountRefundedExact, '0.30');
  assert.equal((await f.commerce.payments.get(f.payment.id)).status, 'refunded');
  const bundle = JSON.parse(await f.commerce.kernelAudit.exportBundle());
  const settled = bundle.entries.filter(
    ({ receipt }) => receipt.command_type === capability && receipt.status === 'succeeded',
  );
  assert.equal(settled.length, 2);
  assert.equal(JSON.parse(await f.commerce.kernelAudit.verifyChain()).valid, true);
});

test('refund completion refuses missing authority and forged model capabilities', async (t) => {
  const f = await fixture(t);
  const unconfigured = await f
    .toolkit({ kernel: null })
    .executeTool('complete_refund', { refundId: f.refund.id });
  assert.equal(unconfigured.success, false, JSON.stringify(unconfigured));
  const denied = f.toolkit({
    kernel: {
      ...f.kernel,
      principal: { ...f.kernel.principal, capabilities: [] },
    },
  });
  const result = await denied.executeTool('agentic_execute_plan', {
    steps: [
      { tool: 'complete_refund', params: { refundId: f.refund.id, capabilities: [capability] } },
    ],
    dryRun: false,
  });
  assert.equal(result.success, false, JSON.stringify(result));
  assert.equal((await f.commerce.payments.getRefund(f.refund.id)).status, 'pending');
  assert.equal((await f.commerce.payments.get(f.payment.id)).amountRefundedExact, '0');
});
