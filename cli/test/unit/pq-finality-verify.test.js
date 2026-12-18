import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import Database from 'better-sqlite3';

import {
  attestPqFinalityAgile,
  computePqFinalityDigestSha384,
  generateAgileSigningKeypair,
  verifyPqFinalityCheckpoint,
} from '../../src/sync/crypto.js';
import { createOutbox } from '../../src/sync/outbox.js';
import { readSyncStatus } from '../../src/sync/status.js';
import {
  computePqFinalityDigestSha384 as verifyBinComputeDigestSha384,
  runVerifyCli,
  verifyCnsa2PayloadOffline,
  verifyPqFinalityCheckpointOffline,
} from '../../bin/stateset-verify.js';
import { auditTools } from '../../src/tools/audit.js';
import { prepareHostEffect } from '../../src/kernel-host-catalog.js';

const REPO_ROOT = path.resolve(import.meta.dirname, '../../..');
const GOLDEN_VECTOR_PATH = path.join(
  REPO_ROOT,
  'bindings/test-vectors/pq-finality-dual-family-v1.json',
);
const CNSA2_PAYLOAD_VECTOR_PATH = path.join(
  REPO_ROOT,
  'bindings/test-vectors/cnsa2-mlkem1024-payload-v1.json',
);

describe('Dual-family PQ hard finality (VES_PQ_FINALITY_SHA384_V1)', () => {
  it('verifies the shared Rust/Node golden conformance vector via sync/crypto, offline API, and CLI', () => {
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    assert.equal(vector.schema_version, 'stateset.pq_finality_vector.v1');

    // 1. Byte-identical SHA-384 digest across Rust, sync/crypto.js, and stateset-verify.js
    const syncDigestHex = computePqFinalityDigestSha384(vector.checkpoint).toString('hex');
    const cliDigestHex = verifyBinComputeDigestSha384(vector.checkpoint).toString('hex');
    assert.equal(syncDigestHex, vector.expected_checkpoint_sha384);
    assert.equal(cliDigestHex, vector.expected_checkpoint_sha384);

    // 2. cli/src/sync/crypto.js verification
    const syncVerdict = verifyPqFinalityCheckpoint(vector.checkpoint, vector.policy);
    assert.equal(syncVerdict.finalized, true, syncVerdict.errors.join('; '));
    assert.equal(syncVerdict.checkpoint_sha384, vector.expected_checkpoint_sha384);
    assert.deepEqual(syncVerdict.verified_witnesses, [
      'witness:hash-slh-dsa',
      'witness:lattice-primary',
    ]);
    assert.deepEqual(syncVerdict.verified_families, ['hash-based', 'module-lattice']);
    assert.deepEqual(syncVerdict.errors, []);

    // 3. stateset-verify.js offline verification
    const offlineVerdict = verifyPqFinalityCheckpointOffline(vector.checkpoint, vector.policy);
    assert.equal(offlineVerdict.finalized, true, offlineVerdict.errors.join('; '));
    assert.equal(offlineVerdict.checkpoint_sha384, vector.expected_checkpoint_sha384);
    assert.deepEqual(offlineVerdict.verified_families, ['hash-based', 'module-lattice']);

    // 4. CLI envelope mode (--verify-pq-finality <vector.json> --json)
    const cliJson = runVerifyCli(['--verify-pq-finality', GOLDEN_VECTOR_PATH, '--json']);
    assert.equal(cliJson.exitCode, 0, cliJson.stderr || cliJson.stdout);
    const parsed = JSON.parse(cliJson.stdout);
    assert.equal(parsed.finalized, true);
    assert.equal(parsed.checkpoint_sha384, vector.expected_checkpoint_sha384);

    // 5. CLI split-file mode (--verify-pq-finality checkpoint.json --finality-policy policy.json)
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pq-finality-'));
    try {
      const cpPath = path.join(tmpDir, 'checkpoint.json');
      const polPath = path.join(tmpDir, 'policy.json');
      fs.writeFileSync(cpPath, JSON.stringify(vector.checkpoint, null, 2));
      fs.writeFileSync(polPath, JSON.stringify(vector.policy, null, 2));

      const splitRes = runVerifyCli(['--verify-pq-finality', cpPath, '--finality-policy', polPath]);
      assert.equal(splitRes.exitCode, 0, splitRes.stderr || splitRes.stdout);
      assert.match(splitRes.stdout, /PASS: FINALIZED dual-family PQ checkpoint/);

      // Missing policy when passing bare checkpoint fails with exitCode 2
      const missingPolicy = runVerifyCli(['--verify-pq-finality', cpPath]);
      assert.equal(missingPolicy.exitCode, 2);
      assert.match(missingPolicy.stderr, /--finality-policy/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('enforces dual-family quorum diversity (rejects lattice-only quorum) and verifies chained epochs', () => {
    const lattice1 = generateAgileSigningKeypair('mldsa87');
    const lattice2 = generateAgileSigningKeypair('mldsa87');
    const hash1 = generateAgileSigningKeypair('slh-dsa-sha2-128s');

    const policy = {
      quorum_threshold: 2,
      require_dual_family: true,
      witnesses: {
        'witness:lattice-1': {
          type: 'ml-dsa87',
          public_key: lattice1.pqPublicKey.toString('hex'),
        },
        'witness:lattice-2': {
          type: 'ml-dsa87',
          public_key: lattice2.pqPublicKey.toString('hex'),
        },
        'witness:hash-1': {
          type: 'slh-dsa-sha2-128s',
          public_key: hash1.pqPublicKey.toString('hex'),
        },
      },
    };

    const epoch1 = {
      tenant_id: 'tenant:live-pq',
      store_id: 'store:live-pq',
      epoch: 1,
      start_sequence: 1,
      end_sequence: 250,
      merkle_root_sha384: crypto.createHash('sha384').update('epoch-1-root').digest('hex'),
      attestations: [],
    };

    const attL1 = attestPqFinalityAgile(epoch1, 'witness:lattice-1', 'ml-dsa87', lattice1);
    const attL2 = attestPqFinalityAgile(epoch1, 'witness:lattice-2', 'ml-dsa87', lattice2);
    const attH1 = attestPqFinalityAgile(epoch1, 'witness:hash-1', 'slh-dsa-sha2-128s', hash1);

    // Two distinct ML-DSA-87 witnesses satisfy count >= 2, but MUST fail dual-family diversity
    epoch1.attestations = [attL1, attL2];
    const latticeOnly = verifyPqFinalityCheckpoint(epoch1, policy);
    assert.equal(latticeOnly.finalized, false);
    assert.deepEqual(latticeOnly.verified_witnesses, ['witness:lattice-1', 'witness:lattice-2']);
    assert.deepEqual(latticeOnly.verified_families, ['module-lattice']);
    assert.ok(latticeOnly.errors.some((e) => e.includes('dual-family')));

    // Duplicate attestations from the same witness do not satisfy quorum count
    const dupRes = verifyPqFinalityCheckpoint(
      { ...epoch1, attestations: [attL1, attL1] },
      { ...policy, require_dual_family: false },
    );
    assert.equal(dupRes.finalized, false);
    assert.deepEqual(dupRes.verified_witnesses, ['witness:lattice-1']);

    // Adding the FIPS 205 SLH-DSA-SHA2-128s hash-based witness achieves dual-family PQ hard finality
    epoch1.attestations = [attL1, attH1];
    const finalized1 = verifyPqFinalityCheckpoint(epoch1, policy);
    assert.equal(finalized1.finalized, true, finalized1.errors.join('; '));
    assert.deepEqual(finalized1.verified_families, ['hash-based', 'module-lattice']);

    // Chain epoch 2 to epoch 1's SHA-384 digest
    const epoch2 = {
      tenant_id: 'tenant:live-pq',
      store_id: 'store:live-pq',
      epoch: 2,
      start_sequence: 251,
      end_sequence: 500,
      merkle_root_sha384: crypto.createHash('sha384').update('epoch-2-root').digest('hex'),
      previous_checkpoint_sha384: finalized1.checkpoint_sha384,
      attestations: [],
    };
    epoch2.attestations = [
      attestPqFinalityAgile(epoch2, 'witness:lattice-2', 'ml-dsa87', lattice2),
      attestPqFinalityAgile(epoch2, 'witness:hash-1', 'slh-dsa-sha2-128s', hash1),
    ];
    const finalized2 = verifyPqFinalityCheckpointOffline(epoch2, policy);
    assert.equal(finalized2.finalized, true, finalized2.errors.join('; '));
    assert.notEqual(finalized2.checkpoint_sha384, finalized1.checkpoint_sha384);
  });

  it('rejects classical algorithms, tampered checkpoints, corrupted signatures, and digest mismatches', () => {
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));

    // Reject non-strict algorithms when attesting
    assert.throws(
      () => attestPqFinalityAgile(vector.checkpoint, 'witness:bad', 'ed25519', {}),
      /strict ml-dsa87 or slh-dsa-sha2-128s/,
    );
    assert.throws(
      () => attestPqFinalityAgile(vector.checkpoint, 'witness:bad', 'ed25519+mldsa87', {}),
      /strict ml-dsa87 or slh-dsa-sha2-128s/,
    );

    // Inverted sequence range fails closed
    const badRange = structuredClone(vector.checkpoint);
    badRange.start_sequence = 200;
    badRange.end_sequence = 100;
    const rangeRes = verifyPqFinalityCheckpoint(badRange, vector.policy);
    assert.equal(rangeRes.finalized, false);
    assert.ok(rangeRes.errors.some((e) => e.includes('start_sequence')));

    // Tampered end_sequence invalidates signatures and returns CLI exitCode 1
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pq-tamper-'));
    try {
      const tampered = structuredClone(vector);
      tampered.checkpoint.end_sequence = 101;
      const tamperedPath = path.join(tmpDir, 'tampered.json');
      fs.writeFileSync(tamperedPath, JSON.stringify(tampered, null, 2));

      const cliTampered = runVerifyCli(['--verify-pq-finality', tamperedPath, '--json']);
      assert.equal(cliTampered.exitCode, 1);
      const parsed = JSON.parse(cliTampered.stdout);
      assert.equal(parsed.finalized, false);
      assert.equal(parsed.verified_witnesses.length, 0);

      // Corrupted signature byte on hash-based witness fails dual-family quorum
      const corruptedSig = structuredClone(vector);
      const origHex = corruptedSig.checkpoint.attestations[1].signature.signature;
      corruptedSig.checkpoint.attestations[1].signature.signature =
        (origHex.startsWith('00') ? 'ff' : '00') + origHex.slice(2);
      const corruptedPath = path.join(tmpDir, 'corrupted-sig.json');
      fs.writeFileSync(corruptedPath, JSON.stringify(corruptedSig, null, 2));

      const cliCorrupted = runVerifyCli(['--verify-pq-finality', corruptedPath, '--json']);
      assert.equal(cliCorrupted.exitCode, 1);
      const parsedCorrupted = JSON.parse(cliCorrupted.stdout);
      assert.equal(parsedCorrupted.finalized, false);
      assert.deepEqual(parsedCorrupted.verified_witnesses, ['witness:lattice-primary']);
      assert.ok(parsedCorrupted.rejected_attestations.length >= 1);

      // Wrong expected_checkpoint_sha384 fails closed
      const wrongDigest = structuredClone(vector);
      wrongDigest.expected_checkpoint_sha384 = '00'.repeat(48);
      const wrongDigestPath = path.join(tmpDir, 'wrong-digest.json');
      fs.writeFileSync(wrongDigestPath, JSON.stringify(wrongDigest, null, 2));

      const cliWrongDigest = runVerifyCli(['--verify-pq-finality', wrongDigestPath, '--json']);
      assert.equal(cliWrongDigest.exitCode, 1);
      assert.ok(
        JSON.parse(cliWrongDigest.stdout).errors.some((e) =>
          e.includes('expected_checkpoint_sha384 mismatch'),
        ),
      );
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('verifies golden dual-family PQ hard finality via audit_verify_pq_finality MCP tool and enforces strict mode', async () => {
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    const tool = auditTools.find((t) => t.name === 'audit_verify_pq_finality');
    assert.ok(tool, 'audit_verify_pq_finality MCP tool must exist');
    assert.equal(tool.permission, 'read');

    // 1. Envelope verification succeeds
    const ok = await tool.handler({
      params: { checkpoint: vector, enforceStrictDualFamily: true },
    });
    assert.equal(ok.success, true);
    assert.equal(ok.verification.finalized, true);
    assert.deepEqual(ok.verification.verified_families, ['hash-based', 'module-lattice']);
    assert.equal(ok.verification.checkpoint_sha384, vector.expected_checkpoint_sha384);

    // 2. Split checkpoint + policy succeeds
    const split = await tool.handler({
      params: {
        checkpoint: vector.checkpoint,
        policy: vector.policy,
        expectedCheckpointSha384: vector.expected_checkpoint_sha384,
      },
    });
    assert.equal(split.success, true);

    // 3. Strict dual-family mode rejects require_dual_family: false
    const nonDual = await tool.handler({
      params: {
        checkpoint: vector.checkpoint,
        policy: { ...vector.policy, require_dual_family: false },
        enforceStrictDualFamily: true,
      },
    });
    assert.equal(nonDual.success, false);
    assert.ok(nonDual.verification.errors.some((e) => e.includes('require_dual_family')));

    // 4. Clean refusal on empty params (fresh-store smoke gate)
    const missing = await tool.handler({ params: {} });
    assert.equal(missing.success, false);
    assert.match(missing.error, /Provide checkpoint/);
  });

  it('persists verified PQ finality checkpoints in SQLite Outbox, surfaces status, rejects equivocation, and works via stateset-sync CLI', () => {
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-sync-finality-'));
    const dbPath = path.join(tmpDir, 'store.db');
    const syncBin = path.join(REPO_ROOT, 'cli/bin/stateset-sync.js');

    try {
      // 1. CLI preview mode verifies without writing to SQLite
      const previewRaw = execFileSync(
        process.execPath,
        [syncBin, 'verify-finality', GOLDEN_VECTOR_PATH, '--json'],
        { encoding: 'utf8' },
      );
      const preview = JSON.parse(previewRaw);
      assert.equal(preview.mode, 'preview');
      assert.equal(preview.finalized, true);
      assert.equal(preview.anchoredRecord, null);

      // 2. CLI --anchor persists epoch #1 durably into SQLite
      const anchorRaw = execFileSync(
        process.execPath,
        [syncBin, 'verify-finality', GOLDEN_VECTOR_PATH, '--anchor', '--db', dbPath, '--json'],
        { encoding: 'utf8' },
      );
      const anchored = JSON.parse(anchorRaw);
      assert.equal(anchored.mode, 'anchored');
      assert.equal(anchored.finalized, true);
      assert.equal(anchored.anchoredRecord.epoch, 1);
      assert.equal(anchored.anchoredRecord.endSequence, 100);

      // 3. CLI finality-status reflects anchored epoch across fresh process restart
      const statusCliRaw = execFileSync(
        process.execPath,
        [syncBin, 'finality-status', '--db', dbPath, '--json'],
        { encoding: 'utf8' },
      );
      const statusCli = JSON.parse(statusCliRaw);
      assert.equal(statusCli.finalizedEpoch, 1);
      assert.equal(statusCli.finalizedSequence, 100);
      assert.equal(statusCli.latestCheckpointSha384, vector.expected_checkpoint_sha384);
      assert.deepEqual(statusCli.verifiedFamilies, ['hash-based', 'module-lattice']);

      // 4. Outbox API + readSyncStatus + idempotent replay + equivocation & chain protection
      const db = new Database(dbPath);
      try {
        const outbox = createOutbox(db);
        assert.equal(outbox.isSequencePqFinalized(1), true);
        assert.equal(outbox.isSequencePqFinalized(100), true);
        assert.equal(outbox.isSequencePqFinalized(101), false);

        const syncStatus = readSyncStatus(outbox, { connected: false });
        assert.equal(syncStatus.pqFinality.finalizedEpoch, 1);
        assert.equal(syncStatus.pqFinality.finalizedSequence, 100);

        // Idempotent replay of same epoch + digest succeeds
        const replay = outbox.recordPqFinalityCheckpoint({
          checkpoint: vector.checkpoint,
          checkpointSha384: vector.expected_checkpoint_sha384,
          verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
          verifiedFamilies: ['hash-based', 'module-lattice'],
        });
        assert.equal(replay.epoch, 1);

        // Equivocation (same epoch, different SHA-384 digest) MUST fail closed
        assert.throws(
          () =>
            outbox.recordPqFinalityCheckpoint({
              checkpoint: vector.checkpoint,
              checkpointSha384: 'ff'.repeat(48),
              verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
              verifiedFamilies: ['hash-based', 'module-lattice'],
            }),
          /equivocation/,
        );

        // Epoch 2 with wrong previous_checkpoint_sha384 MUST fail closed
        assert.throws(
          () =>
            outbox.recordPqFinalityCheckpoint({
              checkpoint: {
                ...vector.checkpoint,
                epoch: 2,
                start_sequence: 101,
                end_sequence: 200,
                previous_checkpoint_sha384: '00'.repeat(48),
              },
              checkpointSha384: 'aa'.repeat(48),
              verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
              verifiedFamilies: ['hash-based', 'module-lattice'],
            }),
          /chain mismatch/,
        );
      } finally {
        db.close();
      }
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('automatically verifies and anchors PQ finality checkpoints during SyncEngine.pull() and fails closed on tamper', async () => {
    const { SyncEngine } = await import('../../src/sync/engine.js');
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pq-autopull-'));

    try {
      const db = new Database(path.join(tmpDir, 'store.db'));
      try {
        const engine = new SyncEngine({
          db,
          config: {
            sequencerUrl: 'https://sequencer.stateset.example',
            tenantId: vector.checkpoint.tenant_id,
            storeId: vector.checkpoint.store_id,
            agentId: 'agent:autopull-test',
            pqFinalityPolicy: vector.policy,
          },
        });

        // 1. Mock transport returning the golden dual-family checkpoint via getPqFinalityCheckpoints
        engine.client = {
          pull: async () => ({
            events: [],
            nextSequence: 0,
            hasMore: false,
            headSequence: 100,
          }),
          getPqFinalityCheckpoints: async ({ fromEpoch }) =>
            fromEpoch < vector.checkpoint.epoch ? [vector.checkpoint] : [],
        };

        const pull1 = await engine.pull();
        assert.strictEqual(pull1.success, true);
        assert.strictEqual(pull1.pqFinalityAnchored.length, 1);
        assert.strictEqual(pull1.pqFinalityAnchored[0].epoch, 1);
        assert.strictEqual(
          pull1.pqFinalityAnchored[0].checkpointSha384,
          vector.expected_checkpoint_sha384,
        );
        assert.strictEqual(engine.isSequencePqFinalized(100), true);
        assert.strictEqual(engine.getLatestPqFinalityCheckpoint().epoch, 1);

        // 2. Inline tampered checkpoint on a subsequent pull MUST fail closed
        const tampered = structuredClone(vector.checkpoint);
        tampered.epoch = 2;
        tampered.start_sequence = 101;
        tampered.end_sequence = 200;
        tampered.previous_checkpoint_sha384 = vector.expected_checkpoint_sha384;
        tampered.attestations = [tampered.attestations[0]]; // lattice-only, fails dual-family

        engine.client = {
          pull: async () => ({
            events: [],
            nextSequence: 0,
            hasMore: false,
            headSequence: 200,
            pqFinalityCheckpoints: [tampered],
          }),
        };

        const pullErrors = [];
        engine.on('error', (err) => pullErrors.push(err));
        const pull2 = await engine.pull();
        assert.strictEqual(pull2.success, false);
        assert.match(pull2.error, /PQ hard finality verification failed/);
        assert.strictEqual(pullErrors.length, 1);
        assert.strictEqual(engine.getPqFinalityCheckpoints().length, 1);
        assert.strictEqual(engine.isSequencePqFinalized(200), false);
      } finally {
        db.close();
      }
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('verifies CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM payload offline via stateset-verify and rejects downgrades', () => {
    const vector = JSON.parse(fs.readFileSync(CNSA2_PAYLOAD_VECTOR_PATH, 'utf8'));

    // 1. Offline API verifies & decrypts the shared golden vector
    const ok = verifyCnsa2PayloadOffline(vector);
    assert.equal(ok.valid, true, ok.errors.join('; '));
    assert.equal(ok.profile, 'cnsa-2.0');
    assert.equal(ok.kem, 'mlkem1024');
    assert.equal(ok.kdf, 'HKDF-SHA384');
    assert.equal(ok.aead, 'AES-256-GCM');
    assert.equal(ok.decrypted, true);
    assert.equal(ok.verifier_engine, 'native');

    // 2. CLI --verify-cnsa2-payload succeeds with exit 0
    const cliOk = runVerifyCli(['--verify-cnsa2-payload', CNSA2_PAYLOAD_VECTOR_PATH, '--json']);
    assert.equal(cliOk.exitCode, 0, cliOk.stderr || cliOk.stdout);
    const parsedOk = JSON.parse(cliOk.stdout);
    assert.equal(parsedOk.valid, true);
    assert.equal(parsedOk.decrypted, true);

    // 3. Tampered AAD, downgraded KDF, and classical X25519 share all fail closed with exit 1
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-cnsa2-payload-'));
    try {
      const tamperedAad = structuredClone(vector);
      tamperedAad.aad_params.entity_id = 'ord-cnsa2-tampered';
      const tamperedPath = path.join(tmpDir, 'tampered-aad.json');
      fs.writeFileSync(tamperedPath, JSON.stringify(tamperedAad, null, 2));
      const resTampered = runVerifyCli(['--verify-cnsa2-payload', tamperedPath, '--json']);
      assert.equal(resTampered.exitCode, 1);
      assert.equal(JSON.parse(resTampered.stdout).valid, false);

      const downgraded = structuredClone(vector);
      downgraded.payload_encrypted.hpke.kdf = 'HKDF-SHA256';
      const downgradedPath = path.join(tmpDir, 'downgraded-kdf.json');
      fs.writeFileSync(downgradedPath, JSON.stringify(downgraded, null, 2));
      const resDowngraded = runVerifyCli(['--verify-cnsa2-payload', downgradedPath, '--json']);
      assert.equal(resDowngraded.exitCode, 1);
      assert.ok(JSON.parse(resDowngraded.stdout).errors.some((e) => e.includes('HKDF-SHA384')));

      const hybridShare = structuredClone(vector);
      hybridShare.payload_encrypted.recipients[0].ephemeral_x25519_pk = 'aa'.repeat(32);
      const hybridRes = verifyCnsa2PayloadOffline(hybridShare);
      assert.equal(hybridRes.valid, false);
      assert.ok(hybridRes.errors.some((e) => e.includes('forbidden classical X25519')));
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('lists and durably anchors PQ finality checkpoints via governed MCP tools (preview, --apply, replay, and strict host boundary)', async () => {
    const { Commerce } = await import('@stateset/embedded');
    const vector = JSON.parse(fs.readFileSync(GOLDEN_VECTOR_PATH, 'utf8'));
    const listTool = auditTools.find((t) => t.name === 'audit_list_pq_finality_checkpoints');
    const anchorTool = auditTools.find((t) => t.name === 'audit_anchor_pq_finality');
    assert.ok(listTool, 'audit_list_pq_finality_checkpoints must exist');
    assert.ok(anchorTool, 'audit_anchor_pq_finality must exist');
    assert.equal(listTool.permission, 'read');
    assert.equal(anchorTool.permission, 'admin');

    const commerce = new Commerce(':memory:');

    // 1. Empty store returns zero anchored checkpoints
    const empty = await listTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(empty.success, true);
    assert.equal(empty.total, 0);
    assert.equal(empty.finalized_sequence, 0);
    assert.equal(empty.finalized_epoch, null);

    // 2. Preview mode (allowApply=false) verifies without persisting
    const preview = await anchorTool.handler({
      commerce,
      params: { checkpoint: vector },
      allowApply: false,
    });
    assert.equal(preview.success, true);
    assert.equal(preview.preview, true);
    assert.equal(preview.anchored, false);
    assert.equal(preview.verification.finalized, true);
    const stillEmpty = await listTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(stillEmpty.total, 0);

    // 3. Invalid lattice-only checkpoint fails closed even in preview mode
    const latticeOnly = structuredClone(vector);
    latticeOnly.checkpoint.attestations = [vector.checkpoint.attestations[0]];
    const rejected = await anchorTool.handler({
      commerce,
      params: { checkpoint: latticeOnly },
      allowApply: false,
    });
    assert.equal(rejected.success, false);
    assert.equal(rejected.anchored, false);

    // 4. --apply persists epoch #1 durably
    const applied = await anchorTool.handler({
      commerce,
      params: { checkpoint: vector },
      allowApply: true,
    });
    assert.equal(applied.success, true);
    assert.equal(applied.anchored, true);
    assert.equal(applied.idempotent_replay, false);
    assert.equal(applied.record.epoch, 1);
    assert.equal(applied.record.checkpoint_sha384, vector.expected_checkpoint_sha384);

    // 5. Idempotent replay succeeds cleanly
    const replay = await anchorTool.handler({
      commerce,
      params: { checkpoint: vector },
      allowApply: true,
    });
    assert.equal(replay.success, true);
    assert.equal(replay.anchored, true);
    assert.equal(replay.idempotent_replay, true);

    // 6. List tool reflects anchored checkpoint
    const listed = await listTool.handler({ commerce, params: { limit: 10 } });
    assert.equal(listed.success, true);
    assert.equal(listed.total, 1);
    assert.equal(listed.finalized_epoch, 1);
    assert.equal(listed.finalized_sequence, 100);
    assert.equal(listed.latest_checkpoint_sha384, vector.expected_checkpoint_sha384);

    // 7. Strict kernel host boundary enforces CNSA 2.0 checks and confirms receipt summary
    const kernelCtx = {
      kernel: {
        principal: {
          id: 'operator:pq-auditor',
          tenantId: vector.checkpoint.tenant_id,
          capabilities: ['host.audit_anchor_pq_finality'],
        },
        policy: {
          commands: {
            'host.audit_anchor_pq_finality': {
              required_capabilities: ['host.audit_anchor_pq_finality'],
            },
          },
        },
        storeId: vector.checkpoint.store_id,
        hostEffects: {},
      },
      toolContext: { commerce },
      toolDef: anchorTool,
    };

    await assert.rejects(
      prepareHostEffect(
        'audit_anchor_pq_finality',
        { checkpoint: vector, strictCnsa2: false },
        kernelCtx,
      ),
      /strict CNSA 2\.0 dual-family checks/,
    );

    const prepared = await prepareHostEffect(
      'audit_anchor_pq_finality',
      { checkpoint: vector },
      kernelCtx,
    );
    const hostResult = await prepared.invoke(prepared.args, {
      commandId: crypto.randomUUID(),
      idempotencyKey: crypto.randomUUID(),
    });
    const proof = prepared.proveResult(hostResult);
    assert.equal(proof.confirmed, true);
    assert.deepEqual(proof.summary, {
      epoch: 1,
      checkpoint_sha384: vector.expected_checkpoint_sha384,
    });
  });
});
