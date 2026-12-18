import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

import { createKernelToolExecutor } from '../../src/kernel-tool-execution.js';
import { auditTools } from '../../src/tools/audit.js';

const REPO_ROOT = path.resolve(import.meta.dirname, '../../..');
const GOLDEN_VECTOR_PATH = path.join(
  REPO_ROOT,
  'bindings/test-vectors/pq-finality-dual-family-v1.json',
);

describe('Strict Kernel MCP E2E: host.audit_anchor_pq_finality', () => {
  it('routes audit_anchor_pq_finality through native begin/finish host-effect receipts, enforces CNSA 2.0 strictness, and replays idempotently', async () => {
    const req = createRequire(import.meta.url);
    const { Commerce } = req('@stateset/embedded');
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    const anchorTool = auditTools.find((t) => t.name === 'audit_anchor_pq_finality');
    const listTool = auditTools.find((t) => t.name === 'audit_list_pq_finality_checkpoints');
    assert.ok(anchorTool, 'audit_anchor_pq_finality must be registered');
    assert.ok(listTool, 'audit_list_pq_finality_checkpoints must be registered');

    const tenantId = vector.checkpoint.tenant_id;
    const storeId = vector.checkpoint.store_id;
    const commerce = new Commerce(':memory:');

    const policy = {
      version: 'pq-finality-e2e-v1',
      commands: {
        'host.audit_anchor_pq_finality': {
          required_capabilities: ['host.audit_anchor_pq_finality'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      },
      trusted_authority_keys: {},
    };

    const principal = {
      id: 'agent:pq-auditor',
      kind: 'agent',
      tenantId,
      delegatedBy: 'operator:security-lead',
      capabilities: ['host.audit_anchor_pq_finality'],
    };

    const getToolDefinition = (name) => auditTools.find((t) => t.name === name);
    const getToolContext = () => ({ commerce });

    // 1. Preview mode (allowApply=false) returns a previewed receipt without persisting
    const previewExec = createKernelToolExecutor({
      commerce,
      kernel: { strict: true, principal, policy, storeId, hostEffects: {} },
      allowApply: false,
      getToolContext,
      getToolDefinition,
    });

    const previewRes = await previewExec('audit_anchor_pq_finality', { checkpoint: vector });
    assert.equal(previewRes.success, true);
    assert.equal(previewRes.preview, true);
    assert.equal(previewRes.receipt.command_type, 'host.audit_anchor_pq_finality');
    assert.equal(previewRes.receipt.status, 'previewed');

    const afterPreview = await listTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(afterPreview.success, true);
    assert.equal(afterPreview.total, 0);

    // 2. Apply mode refuses CNSA 2.0 downgrade (`strictCnsa2: false`) fail-closed
    const applyExec = createKernelToolExecutor({
      commerce,
      kernel: { strict: true, principal, policy, storeId, hostEffects: {} },
      allowApply: true,
      getToolContext,
      getToolDefinition,
    });

    await assert.rejects(
      () =>
        applyExec(
          'audit_anchor_pq_finality',
          { checkpoint: vector, strictCnsa2: false },
          { idempotencyKey: 'pq-finality-downgrade-1' },
        ),
      /strict CNSA 2\.0 dual-family checks/,
    );

    // 3. Apply mode without stable idempotencyKey fails closed
    await assert.rejects(
      () => applyExec('audit_anchor_pq_finality', { checkpoint: vector }),
      /stable idempotency key/,
    );

    // 4. Apply mode commits a sealed native host-effect receipt and durably anchors epoch #1
    const first = await applyExec(
      'audit_anchor_pq_finality',
      { checkpoint: vector },
      { idempotencyKey: 'pq-finality-epoch-1' },
    );
    assert.equal(first.success, true, JSON.stringify(first));
    assert.equal(first.kernel, true);
    assert.equal(first.commandType, 'host.audit_anchor_pq_finality');
    assert.equal(first.receipt.status, 'succeeded');
    assert.match(first.receipt.audit_hash, /^[0-9a-f]{64}$/);
    assert.deepEqual(first.receipt.result.evidence.summary, {
      epoch: 1,
      checkpoint_sha384: vector.expected_checkpoint_sha384,
    });

    const listed = await listTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(listed.success, true);
    assert.equal(listed.total, 1);
    assert.equal(listed.finalized_epoch, 1);
    assert.equal(listed.finalized_sequence, 100);
    assert.equal(listed.latest_checkpoint_sha384, vector.expected_checkpoint_sha384);

    // 5. Native kernel audit chain verifies cleanly over the sealed host-effect receipt
    const chainRaw = await commerce.kernelAudit.verifyChain();
    const chain = typeof chainRaw === 'string' ? JSON.parse(chainRaw) : chainRaw;
    assert.equal(chain.valid, true);
    assert.ok(chain.entries >= 1);

    // 6. Replaying with the exact same idempotencyKey returns the sealed receipt idempotently
    const replay = await applyExec(
      'audit_anchor_pq_finality',
      { checkpoint: vector },
      { idempotencyKey: 'pq-finality-epoch-1' },
    );
    assert.equal(replay.success, true);
    assert.equal(replay.receipt.receipt_id, first.receipt.receipt_id);
    assert.equal(replay.receipt.audit_hash, first.receipt.audit_hash);

    // 7. Principal without host.audit_anchor_pq_finality capability is denied fail-closed
    const unprivilegedExec = createKernelToolExecutor({
      commerce,
      kernel: {
        strict: true,
        principal: { ...principal, capabilities: [] },
        policy,
        storeId,
        hostEffects: {},
      },
      allowApply: true,
      getToolContext,
      getToolDefinition,
    });
    await assert.rejects(
      () =>
        unprivilegedExec(
          'audit_anchor_pq_finality',
          { checkpoint: vector },
          { idempotencyKey: 'pq-finality-unauth-1' },
        ),
      /explicit grant/,
    );
  });
});
