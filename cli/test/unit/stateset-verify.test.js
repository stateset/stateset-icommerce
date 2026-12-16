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
const REPO_ROOT = path.resolve(__dirname, '../../..');
const VERIFY_BIN = path.resolve(__dirname, '../../bin/stateset-verify.js');
const VECTORS_PATH = path.resolve(__dirname, '../../../bindings/test-vectors/audit-bundle-v1.json');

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
      assert.match(help, /--crypto-inventory/);

      // 7. NSA / CNSA 2.0 Cryptographic Inventory (CBOM) — JSON, Markdown, and gap reporting
      const cbomJsonRaw = execFileSync(
        process.execPath,
        [VERIFY_BIN, '--crypto-inventory', '--json', '--root', REPO_ROOT],
        { encoding: 'utf8' },
      );
      const cbom = JSON.parse(cbomJsonRaw);
      assert.equal(cbom.schema, 'stateset-cbom-v1');
      assert.equal(cbom.workspaceDetected, true);
      assert.equal(cbom.summary.cnsa2ReadyOrEnabled, cbom.summary.totalSurfaces);
      // A surface that still enables or defaults to algorithms outside CNSA 2.0
      // (Ed25519, X25519, ChaCha20, SHA-256) is reported as available, not
      // complete, and every such gap costs points.
      const gapCount = cbom.surfaces.reduce((n, s) => n + s.gaps.length, 0);
      assert.equal(cbom.summary.openCnsa2Gaps, gapCount);
      assert.equal(cbom.summary.score, 100 - 2 * gapCount);
      for (const s of cbom.surfaces) {
        assert.equal(
          s.cnsa2Status === 'cnsa-2.0-complete',
          s.gaps.length === 0,
          `${s.surface}: complete must mean no open gaps`,
        );
      }
      const tls = cbom.surfaces.find((s) => s.surface.includes('TLS 1.3'));
      assert.equal(tls.cnsa2Status, 'cnsa-2.0-available');
      assert.ok(
        tls.gaps.some((g) => g.includes('X25519')),
        'TLS should name its X25519 fallbacks as a CNSA 2.0 gap',
      );
      assert.ok(cbom.summary.score < 100, 'open gaps must keep the score below 100');
      assert.match(cbom.claimsBoundary.notClaimed.join(' '), /Exclusive use of CNSA 2\.0/);
      assert.ok(
        cbom.surfaces.some(
          (s) => s.surface.includes('PQ Hard Finality') && s.cnsa2Status === 'cnsa-2.0-complete',
        ),
        'Dual-family PQ Hard Finality quorum should report cnsa-2.0-complete',
      );

      const cbomMd = execFileSync(
        process.execPath,
        [VERIFY_BIN, '--crypto-inventory', '--markdown', '--root', REPO_ROOT],
        { encoding: 'utf8' },
      );
      assert.match(cbomMd, /Cryptographic Bill of Materials/);
      const escapedGrade = cbom.summary.grade.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      assert.match(cbomMd, new RegExp(`${cbom.summary.score}/100 \\(${escapedGrade}\\)`));
      assert.match(cbomMd, /Open CNSA 2\.0 Gaps/);
      assert.match(cbomMd, /MLKEM1024/);
      assert.match(cbomMd, /LMS-SHA256/);

      // 8. CNSA 2.0 sha384-jcs-v1 audit bundle + ML-DSA-87 signed checkpoint verification
      const { createHash } = await import('node:crypto');
      const { vesAgileGenerateSigningKeypair, vesAgileSignEventHash } =
        await import('@stateset/embedded');
      const sha384Canon = (val) =>
        createHash('sha384')
          .update(
            JSON.stringify(
              Object.fromEntries(Object.entries(val).sort(([a], [b]) => a.localeCompare(b))),
            ),
          )
          .digest('hex');
      const reqHash = '1'.repeat(96);
      const rcp = { ok: true };
      const auditHash1 = sha384Canon({
        algorithm: 'sha384-jcs-v1',
        previous_audit_hash: null,
        request_hash: reqHash,
        receipt: rcp,
      });
      const cp384 = {
        contract_version: '1.0',
        algorithm: 'sha384-jcs-v1',
        entries: 1,
        head_hash: auditHash1,
        generated_at: '2026-12-02T12:00:00Z',
      };
      cp384.checkpoint_hash = sha384Canon(cp384);
      const bundle384 = {
        contract_version: '1.0',
        algorithm: 'sha384-jcs-v1',
        entries: [
          {
            sequence: 1,
            previous_audit_hash: null,
            request_hash: reqHash,
            receipt: rcp,
            audit_hash: auditHash1,
          },
        ],
        checkpoint: cp384,
      };
      assert.equal(verifyAuditBundle(bundle384).valid, true);

      const mldsaKp = vesAgileGenerateSigningKeypair('mldsa87');
      const cpDigest = createHash('sha256')
        .update(
          JSON.stringify(
            Object.fromEntries(Object.entries(cp384).sort(([a], [b]) => a.localeCompare(b))),
          ),
        )
        .digest();
      const sigBundle = vesAgileSignEventHash('mldsa87', cpDigest, null, mldsaKp.pqSeed);
      const signedPqCp = {
        checkpoint: cp384,
        signer_id: 'kernel:cnsa2',
        key_id: 'cnsa2-k1',
        algorithm: 'mldsa87',
        signature: sigBundle.pqSignature.toString('hex'),
      };
      const pqRegistry = {
        'cnsa2-k1': {
          signer_id: 'kernel:cnsa2',
          pq_public_key_hex: mldsaKp.pqPublicKey.toString('hex'),
          valid_from: '2026-01-01T00:00:00Z',
          valid_until: '2028-01-01T00:00:00Z',
          revoked: false,
        },
      };
      assert.equal(
        verifySignedCheckpoint(signedPqCp, pqRegistry, 'kernel:cnsa2', '2026-12-02T12:05:00Z'),
        true,
      );
      // Policy enforcement: post_quantum_required accepts legacy 32-byte mldsa87,
      // while cnsa2_strict requires full 48-byte SHA-384 (mldsa87-sha384 / ed25519+mldsa87-sha384).
      assert.equal(
        verifySignedCheckpoint(signedPqCp, pqRegistry, 'kernel:cnsa2', '2026-12-02T12:05:00Z', {
          securityPolicy: 'post_quantum_required',
        }),
        true,
      );
      assert.equal(
        verifySignedCheckpoint(signedPqCp, pqRegistry, 'kernel:cnsa2', '2026-12-02T12:05:00Z', {
          securityPolicy: 'cnsa2_strict',
        }),
        false,
      );
      // Classical Ed25519 signed checkpoints are rejected under post_quantum_required & cnsa2_strict
      const validEdCp = vectors.signed_checkpoint.cases.find((c) => c.expected === 'valid');
      assert.ok(validEdCp, 'valid Ed25519 checkpoint test vector must exist');
      assert.equal(
        verifySignedCheckpoint(
          validEdCp.signed_checkpoint,
          validEdCp.registry,
          validEdCp.required_signer,
          validEdCp.verify_at,
          { securityPolicy: 'cnsa2_strict' },
        ),
        false,
      );
      assert.equal(
        verifySignedCheckpoint(
          { ...signedPqCp, signature: `00${signedPqCp.signature.slice(2)}` },
          pqRegistry,
          'kernel:cnsa2',
          '2026-12-02T12:05:00Z',
        ),
        false,
      );
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
