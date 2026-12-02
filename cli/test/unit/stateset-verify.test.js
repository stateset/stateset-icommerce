import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import {
  verifyAuditBundle,
  verifyCheckpointPin,
  verifySignedCheckpoint,
} from '../../bin/stateset-verify.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VERIFY_BIN = path.resolve(__dirname, '../../bin/stateset-verify.js');
const VECTORS_PATH = path.resolve(
  __dirname,
  '../../../bindings/test-vectors/audit-bundle-v1.json',
);

async function buildGovernedBundle() {
  const commerce = new Commerce(':memory:');
  const policy = {
    version: 'verify-test-v1',
    commands: {
      'customers.create': {
        required_capabilities: ['customers.create'],
        requires_approval: false,
        requires_tenant: true,
        requires_store: true,
        allowed_tenant_ids: ['tenant:verify'],
        allowed_store_ids: ['store:verify'],
        requires_agent_delegation: true,
        requires_signed_authority: false,
      },
    },
  };

  for (let i = 0; i < 3; i += 1) {
    const cmd = {
      contract_version: '1.0',
      command_id: `00000000-0000-4000-8000-00000000000${i + 1}`,
      idempotency_key: `verify-idem-${i}`,
      command_type: 'customers.create',
      store_id: 'store:verify',
      principal: {
        id: 'agent:verify',
        kind: 'agent',
        tenant_id: 'tenant:verify',
        delegated_by: 'operator:verify',
        capabilities: ['customers.create'],
      },
      mode: 'apply',
      payload: {
        email: `auditor-${i}@example.com`,
        first_name: 'Audit',
        last_name: `User${i}`,
      },
      issued_at: '2026-06-01T00:00:00Z',
    };
    const receipt = await commerce.executeKernelCommand(cmd, policy);
    assert.equal(receipt.status, 'succeeded');
  }

  const rawCheckpoint = await commerce.kernelAudit.checkpoint();
  const rawBundle = await commerce.kernelAudit.exportBundle();
  const checkpointAfter3 =
    typeof rawCheckpoint === 'string' ? JSON.parse(rawCheckpoint) : rawCheckpoint;
  const bundle = typeof rawBundle === 'string' ? JSON.parse(rawBundle) : rawBundle;
  return { bundle, checkpointAfter3 };
}

describe('stateset-verify standalone zero-dependency CLI', () => {
  it('verifies a real KernelAudit.exportBundle(), rejects tampered receipts, and enforces exit codes', async () => {
    const dir = mkdtempSync(path.join(tmpdir(), 'stateset-verify-test-'));
    try {
      const { bundle, checkpointAfter3 } = await buildGovernedBundle();
      const bundleFile = path.join(dir, 'bundle.json');
      const checkpointFile = path.join(dir, 'checkpoint.json');
      const tamperedFile = path.join(dir, 'tampered.json');
      const forkedPinFile = path.join(dir, 'forked-checkpoint.json');

      writeFileSync(bundleFile, JSON.stringify(bundle, null, 2));
      writeFileSync(checkpointFile, JSON.stringify(checkpointAfter3, null, 2));

      // 1. Valid bundle + checkpoint pin -> exit code 0
      const ok = spawnSync(
        process.execPath,
        [VERIFY_BIN, bundleFile, '--checkpoint', checkpointFile, '--json'],
        { encoding: 'utf8' },
      );
      assert.equal(ok.status, 0, ok.stderr || ok.stdout);
      const parsedOk = JSON.parse(ok.stdout);
      assert.equal(parsedOk.valid, true);
      assert.equal(parsedOk.bundle.entries, 3);
      assert.equal(parsedOk.checkpointPin.valid, true);

      // 2. Tamper one field inside entry #2 receipt -> exit code 1
      const tampered = structuredClone(bundle);
      tampered.entries[1].receipt.status = 'rejected';
      writeFileSync(tamperedFile, JSON.stringify(tampered, null, 2));

      const bad = spawnSync(process.execPath, [VERIFY_BIN, tamperedFile, '--json'], {
        encoding: 'utf8',
      });
      assert.equal(bad.status, 1);
      const parsedBad = JSON.parse(bad.stdout);
      assert.equal(parsedBad.valid, false);
      assert.equal(parsedBad.bundle.first_invalid_sequence, tampered.entries[1].sequence);

      // 3. History-rewrite detection via pinned checkpoint with mismatched head hash -> exit code 1
      const forkedPin = { ...checkpointAfter3, head_hash: '0'.repeat(64) };
      writeFileSync(forkedPinFile, JSON.stringify(forkedPin, null, 2));
      const forkCheck = spawnSync(
        process.execPath,
        [VERIFY_BIN, bundleFile, '--checkpoint', forkedPinFile, '--json'],
        { encoding: 'utf8' },
      );
      assert.equal(forkCheck.status, 1);

      // 4. Missing file -> exit code 2
      const missing = spawnSync(
        process.execPath,
        [VERIFY_BIN, path.join(dir, 'does-not-exist.json')],
        { encoding: 'utf8' },
      );
      assert.equal(missing.status, 2);

      // 5. Direct library exports agree with frozen cross-language vectors
      const vectors = JSON.parse(readFileSync(VECTORS_PATH, 'utf8'));
      for (const tc of vectors.cases) {
        if (tc.expected === 'error') {
          assert.throws(() => verifyAuditBundle(tc.bundle));
        } else {
          const res = verifyAuditBundle(tc.bundle);
          assert.equal(res.valid, tc.expected === 'valid', tc.id);
        }
      }
      for (const sc of vectors.signed_checkpoint.cases) {
        assert.equal(
          verifySignedCheckpoint(
            sc.signed_checkpoint,
            sc.registry,
            sc.required_signer,
            sc.verify_at,
          ),
          sc.expected === 'valid',
          sc.id,
        );
      }
      assert.equal(verifyCheckpointPin(bundle, checkpointAfter3).valid, true);

      // 6. Help flag exits 0
      const help = execFileSync(process.execPath, [VERIFY_BIN, '--help'], { encoding: 'utf8' });
      assert.match(help, /stateset-verify/);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
