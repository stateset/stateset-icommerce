const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { test } = require('node:test');
const { Commerce, KernelAudit } = require('../index.js');

const vectors = JSON.parse(
  readFileSync(path.join(__dirname, '../../test-vectors/audit-bundle-v1.json'), 'utf8'),
);
test('full-store audit artifacts are absent from generated agent tools', () => {
  const descriptors = JSON.parse(
    readFileSync(path.join(__dirname, '../tool-descriptors.json'), 'utf8'),
  );
  assert.ok(!descriptors.tools.some((tool) => tool.module === 'kernelAudit'));
});
for (const vector of vectors.cases) {
  test(`native audit conformance: ${vector.id}`, async () => {
    const input = JSON.stringify(vector.bundle);
    if (vector.expected === 'error') {
      await assert.rejects(KernelAudit.verifyBundle(input));
    } else {
      const result = JSON.parse(await KernelAudit.verifyBundle(input));
      assert.equal(result.valid, vector.expected === 'valid');
    }
  });
}

test('exports real governed receipts, checks tampering, and verifies after the database closes', async () => {
  const commerce = new Commerce(':memory:');
  const audit = commerce.kernelAudit;
  try {
    assert.equal(JSON.parse(await audit.verifyChain()).entries, 0);
    const policy = {
      version: 'audit-test',
      trusted_authority_keys: {},
      commands: {
        'payments.create': {
          required_capabilities: ['payments.create'],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: ['tenant:test'],
          allowed_store_ids: ['store:test'],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      },
    };
    const command = {
      contract_version: '1.0',
      command_id: randomUUID(),
      idempotency_key: randomUUID(),
      command_type: 'payments.create',
      store_id: 'store:test',
      policy_version: 'audit-test',
      principal: {
        id: 'agent:audit',
        kind: 'agent',
        tenant_id: 'tenant:test',
        delegated_by: 'operator:test',
        capabilities: ['payments.create'],
      },
      payload: { amount: '12.34', currency: 'USD', payment_method: 'credit_card' },
      mode: 'apply',
      issued_at: new Date().toISOString(),
    };
    const receipt = await commerce.executeKernelCommand(command, policy);
    assert.equal(receipt.status, 'succeeded');
    const bundleJson = await audit.exportBundle();
    const bundle = JSON.parse(bundleJson);
    assert.equal(bundle.entries.length, 1);
    assert.equal(bundle.entries[0].receipt.receipt_id, receipt.receipt_id);
    assert.equal(bundle.entries[0].receipt.result.amount, '12.34');
    assert.equal(await audit.verifyCheckpoint(await audit.checkpoint()), true);
    const edSigned = JSON.parse(
      await audit.signedCheckpointEd25519Hex('operator:node-ed', 'ed-key-1', '42'.repeat(32)),
    );
    assert.equal(edSigned.public_key_hex.length, 64);
    assert.equal(edSigned.signed_checkpoint.signer_id, 'operator:node-ed');
    assert.equal(edSigned.signed_checkpoint.key_id, 'ed-key-1');
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(bundleJson)).valid, true);
    bundle.entries[0].receipt.result.amount = '12.35';
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(bundle))).valid, false);
    await commerce.close();
    await assert.rejects(audit.exportBundle(), { code: 'PRECONDITION_FAILED' });
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(bundleJson)).valid, true);
  } finally {
    await commerce.close();
  }
});
