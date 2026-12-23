import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

import { createKernelToolExecutor } from '../../src/kernel-tool-execution.js';
import { auditTools } from '../../src/tools/audit.js';

describe('Strict Kernel MCP E2E: approvals & durable outbox control plane', () => {
  it('enforces preview-by-default, principal-bound identity, non-self-approval, minted evidence, and governed outbox redrive', async () => {
    const req = createRequire(import.meta.url);
    const { Commerce } = req('@stateset/embedded');
    const commerce = new Commerce(':memory:');
    const tenantId = 'tenant:acme';
    const storeId = 'store:prod';

    const getToolDefinition = (name) => auditTools.find((t) => t.name === name);
    const getToolContext = () => ({ commerce });

    const policy = {
      version: 'approvals-outbox-e2e-v1',
      commands: {
        'host.kernel_create_approval': {
          required_capabilities: ['host.kernel_create_approval'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
        'host.kernel_decide_approval': {
          required_capabilities: ['host.kernel_decide_approval'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
          requires_agent_delegation: false,
          requires_signed_authority: false,
        },
        'host.outbox_redrive_dead_letter': {
          required_capabilities: ['host.outbox_redrive_dead_letter'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
          requires_agent_delegation: false,
          requires_signed_authority: false,
        },
      },
      trusted_authority_keys: {},
    };

    const agentPrincipal = {
      id: 'agent:refund-bot',
      kind: 'agent',
      tenantId,
      delegatedBy: 'operator:alice',
      capabilities: ['host.kernel_create_approval', 'host.kernel_decide_approval'],
    };

    const operatorPrincipal = {
      id: 'operator:alice',
      kind: 'human',
      tenantId,
      capabilities: ['host.kernel_decide_approval', 'host.outbox_redrive_dead_letter'],
    };

    // 1. Preview mode returns a previewed receipt without creating an approval
    const agentPreview = createKernelToolExecutor({
      commerce,
      kernel: { strict: true, principal: agentPrincipal, policy, storeId, hostEffects: {} },
      allowApply: false,
      getToolContext,
      getToolDefinition,
    });
    const previewRes = await agentPreview('kernel_create_approval', {
      commandType: 'payments.create_refund',
      targetIdempotencyKey: 'mcp-approval-req-1',
      reason: 'Customer return verified',
      amountExact: '149.99',
      currency: 'USD',
    });
    assert.equal(previewRes.success, true);
    assert.equal(previewRes.preview, true);
    assert.equal(previewRes.receipt.command_type, 'host.kernel_create_approval');

    const listTool = getToolDefinition('kernel_list_approvals');
    assert.equal((await listTool.handler({ commerce, params: {} })).count, 0);

    // 2. Apply mode refuses spoofing another requester identity fail-closed
    const agentApply = createKernelToolExecutor({
      commerce,
      kernel: { strict: true, principal: agentPrincipal, policy, storeId, hostEffects: {} },
      allowApply: true,
      getToolContext,
      getToolDefinition,
    });
    await assert.rejects(
      () =>
        agentApply(
          'kernel_create_approval',
          {
            commandType: 'payments.create_refund',
            targetIdempotencyKey: 'mcp-approval-req-spoof',
            requestedBy: 'operator:alice',
          },
          { idempotencyKey: 'create-spoof-1' },
        ),
      /requester identity must match/,
    );

    // 3. Agent enqueues approval cleanly under its bound principal
    const created = await agentApply(
      'kernel_create_approval',
      {
        commandType: 'payments.create_refund',
        targetIdempotencyKey: 'mcp-approval-req-1',
        reason: 'Damaged shipment',
        amountExact: '149.99',
        currency: 'USD',
        payloadSummary: { order_id: 'ord-mcp-1' },
      },
      { idempotencyKey: 'create-approval-1' },
    );
    assert.equal(created.success, true);
    assert.equal(created.commandType, 'host.kernel_create_approval');
    assert.equal(created.receipt.status, 'succeeded');
    const approvalId = created.receipt.result.evidence.summary.approval_id;
    assert.ok(approvalId);
    assert.equal(created.receipt.result.evidence.summary.status, 'pending');
    const createdRecord = await commerce.approvals.get(approvalId);
    assert.equal(createdRecord?.requestedBy, 'agent:refund-bot');

    // 4. Agent CANNOT spoof operator:alice as decidedBy and CANNOT self-approve
    await assert.rejects(
      () =>
        agentApply(
          'kernel_decide_approval',
          { id: approvalId, decision: 'approve', decidedBy: 'operator:alice' },
          { idempotencyKey: 'decide-spoof-1' },
        ),
      /decision identity must match/,
    );

    const selfDecision = await agentApply(
      'kernel_decide_approval',
      { id: approvalId, decision: 'approve' },
      { idempotencyKey: 'decide-self-1' },
    );
    assert.equal(selfDecision.success, false);

    // 5. Operator approves cleanly -> mints ApprovalEvidence + sealed host receipt
    const operatorApply = createKernelToolExecutor({
      commerce,
      kernel: { strict: true, principal: operatorPrincipal, policy, storeId, hostEffects: {} },
      allowApply: true,
      getToolContext,
      getToolDefinition,
    });
    const approved = await operatorApply(
      'kernel_decide_approval',
      { id: approvalId, decision: 'approve', note: 'Verified return photo' },
      { idempotencyKey: 'decide-approve-1' },
    );
    assert.equal(approved.success, true, JSON.stringify(approved));
    assert.equal(approved.commandType, 'host.kernel_decide_approval');
    assert.equal(approved.receipt.status, 'succeeded');
    assert.deepEqual(approved.receipt.result.evidence.summary, {
      approval_id: approvalId,
      status: 'approved',
      decided_by: 'operator:alice',
    });

    // 6. Read tool fetches approval + evidence
    const getTool = getToolDefinition('kernel_get_approval');
    const fetched = await getTool.handler({
      commerce,
      params: { id: approvalId, includeEvidence: true },
    });
    assert.equal(fetched.success, true);
    assert.equal(fetched.approval.status, 'approved');
    assert.equal(fetched.evidence.approved_by, 'operator:alice');

    // 7. Outbox health, dead-letter inspection, and governed redrive
    const healthTool = getToolDefinition('outbox_delivery_health');
    const healthBefore = await healthTool.handler({ commerce, params: {} });
    assert.equal(healthBefore.success, true);
    assert.ok(healthBefore.health.ready >= 2);

    const claimed = await commerce.outbox.claimPending('mcp-worker-1', 1, 30);
    assert.equal(claimed.length, 1);
    await commerce.outbox.recordFailureBy(
      claimed[0].id,
      claimed[0].leaseOwner,
      'webhook timeout',
      0,
      1,
    );

    const deadListTool = getToolDefinition('outbox_list_dead_letters');
    const deadBefore = await deadListTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(deadBefore.success, true);
    assert.equal(deadBefore.count, 1);
    assert.equal(deadBefore.events[0].id, claimed[0].id);

    const redriven = await operatorApply(
      'outbox_redrive_dead_letter',
      { id: claimed[0].id, resetAttempts: true },
      { idempotencyKey: 'redrive-dead-1' },
    );
    assert.equal(redriven.success, true);
    assert.equal(redriven.commandType, 'host.outbox_redrive_dead_letter');
    assert.equal(redriven.receipt.status, 'succeeded');
    assert.deepEqual(redriven.receipt.result.evidence.summary, {
      event_id: claimed[0].id,
      redriven: true,
    });

    const deadAfter = await deadListTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(deadAfter.count, 0);

    commerce.close();
  });
});
