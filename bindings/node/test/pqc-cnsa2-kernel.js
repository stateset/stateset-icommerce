const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { test } = require('node:test');

const {
  Commerce,
  KernelAudit,
  vesAgileGenerateSigningKeypair,
  vesAgileSignSha384Digest,
  vesAgileVerifySha384Digest,
} = require('../index.js');

const GOLDEN_PQ_QUORUM_PATH = path.resolve(
  __dirname,
  '..',
  '..',
  'test-vectors',
  'quorum-state-proof-mldsa87-cnsa2-v1.json',
);

test('vesAgileSignSha384Digest & vesAgileVerifySha384Digest round-trip full 48-byte SHA-384 digests', () => {
  const digest = createHash('sha384').update('stateset-cnsa2-level5-full-sha384').digest();
  assert.equal(digest.length, 48);

  // Pure ML-DSA-87 over 48-byte SHA-384
  const pqKp = vesAgileGenerateSigningKeypair('mldsa87');
  const pqSig = vesAgileSignSha384Digest('mldsa87', digest, null, pqKp.pqSeed);
  assert.equal(
    vesAgileVerifySha384Digest('mldsa87', digest, null, pqSig.pqSignature, null, pqKp.pqPublicKey),
    true,
  );
  const badDigest = Buffer.from(digest);
  badDigest[47] ^= 0xff; // Flip byte 47 (beyond 32-byte truncation boundary!)
  assert.equal(
    vesAgileVerifySha384Digest(
      'mldsa87',
      badDigest,
      null,
      pqSig.pqSignature,
      null,
      pqKp.pqPublicKey,
    ),
    false,
    'flipping byte 47 of the 48-byte SHA-384 digest must invalidate signature (zero truncation)',
  );

  // Hybrid Ed25519 + ML-DSA-87 over 48-byte SHA-384
  const hybKp = vesAgileGenerateSigningKeypair('ed25519+mldsa87');
  const hybSig = vesAgileSignSha384Digest(
    'ed25519+mldsa87',
    digest,
    hybKp.ed25519PrivateKey,
    hybKp.pqSeed,
  );
  assert.equal(
    vesAgileVerifySha384Digest(
      'ed25519+mldsa87',
      digest,
      hybSig.ed25519Signature,
      hybSig.pqSignature,
      hybKp.ed25519PublicKey,
      hybKp.pqPublicKey,
    ),
    true,
  );
  assert.equal(
    vesAgileVerifySha384Digest(
      'ed25519+mldsa87',
      badDigest,
      hybSig.ed25519Signature,
      hybSig.pqSignature,
      hybKp.ed25519PublicKey,
      hybKp.pqPublicKey,
    ),
    false,
  );
});

test('KernelAudit native CNSA 2.0 state proofs, policy enforcement, golden PQ quorum, and PQ checkpoints', async () => {
  const commerce = new Commerce(':memory:');
  const audit = commerce.kernelAudit;

  const pqSeedHex = '42'.repeat(32);
  const edSeedHex = '24'.repeat(32);

  // 1. Legacy 32-byte mldsa87 state proof: passes post_quantum_required, rejected by cnsa2_strict
  const legacyEnv = JSON.parse(
    await audit.exportSignedStateProofMldsa87('node:legacy', pqSeedHex, 'store:node-cnsa2'),
  );
  assert.equal(legacyEnv.signed_state_proof.signature_algorithm, 'mldsa87');
  const legacyPqOk = JSON.parse(
    await KernelAudit.verifySignedStateProofMldsa87WithPolicy(
      JSON.stringify(legacyEnv.signed_state_proof),
      legacyEnv.public_key_hex,
      'post_quantum_required',
    ),
  );
  assert.equal(legacyPqOk.valid, true);
  const legacyStrictFail = JSON.parse(
    await KernelAudit.verifySignedStateProofMldsa87WithPolicy(
      JSON.stringify(legacyEnv.signed_state_proof),
      legacyEnv.public_key_hex,
      'cnsa2_strict',
    ),
  );
  assert.equal(legacyStrictFail.valid, false);

  // 2. Full 48-byte SHA-384 pure mldsa87-sha384 state proof: passes cnsa2_strict
  const fullPqEnv = JSON.parse(
    await audit.exportSignedStateProofMldsa87Sha384('node:cnsa2-pq', pqSeedHex, 'store:node-cnsa2'),
  );
  assert.equal(fullPqEnv.signed_state_proof.signature_algorithm, 'mldsa87-sha384');
  const fullPqOk = JSON.parse(
    await KernelAudit.verifySignedStateProofMldsa87WithPolicy(
      JSON.stringify(fullPqEnv.signed_state_proof),
      fullPqEnv.public_key_hex,
      'cnsa2_strict',
    ),
  );
  assert.equal(fullPqOk.valid, true);

  // 3. Full 48-byte SHA-384 hybrid ed25519+mldsa87-sha384 state proof: passes cnsa2_strict
  const fullHybEnv = JSON.parse(
    await audit.exportSignedStateProofHybridSha384(
      'node:cnsa2-hybrid',
      edSeedHex,
      pqSeedHex,
      'store:node-cnsa2',
    ),
  );
  assert.equal(fullHybEnv.signed_state_proof.signature_algorithm, 'ed25519+mldsa87-sha384');
  const fullHybOk = JSON.parse(
    await KernelAudit.verifySignedStateProofHybridWithPolicy(
      JSON.stringify(fullHybEnv.signed_state_proof),
      fullHybEnv.ed25519_public_key_hex,
      fullHybEnv.mldsa87_public_key_hex,
      'cnsa2_strict',
    ),
  );
  assert.equal(fullHybOk.valid, true);

  // 4. Golden cross-language pure-PQ 2-of-3 quorum vector passes under cnsa2_strict
  const golden = JSON.parse(fs.readFileSync(GOLDEN_PQ_QUORUM_PATH, 'utf8'));
  const quorumRes = JSON.parse(
    await KernelAudit.verifyQuorumStateProofWithPolicy(
      JSON.stringify(golden.quorum_state_proof),
      JSON.stringify(golden.trusted_pqc_keys),
      golden.required_threshold,
      'cnsa2_strict',
    ),
  );
  assert.equal(quorumRes.valid, true);
  assert.deepEqual(quorumRes.valid_signers, [
    'cfo@stateset.example',
    'auditor@stateset.example',
  ]);

  // 5. Full 48-byte SHA-384 ML-DSA-87 & hybrid kernel audit checkpoints + PqcCheckpointKeyRegistry
  const pqCpEnv = JSON.parse(
    await audit.signedCheckpointMldsa87Sha384('operator:node-cnsa2', 'pq-k1', pqSeedHex),
  );
  assert.equal(pqCpEnv.signed_checkpoint.algorithm, 'mldsa87-sha384');

  const hybCpEnv = JSON.parse(
    await audit.signedCheckpointHybridSha384(
      'operator:node-cnsa2',
      'hyb-k1',
      edSeedHex,
      pqSeedHex,
    ),
  );
  assert.equal(hybCpEnv.signed_checkpoint.algorithm, 'ed25519+mldsa87-sha384');

  const registry = {
    version: '2.0',
    keys: {
      'pq-k1': {
        signer_id: 'operator:node-cnsa2',
        algorithm: 'mldsa87-sha384',
        mldsa87_public_key_hex: pqCpEnv.public_key_hex,
        valid_from: '2020-01-01T00:00:00Z',
        valid_until: '2099-01-01T00:00:00Z',
        revoked: false,
      },
      'hyb-k1': {
        signer_id: 'operator:node-cnsa2',
        algorithm: 'ed25519+mldsa87-sha384',
        ed25519_public_key_hex: hybCpEnv.ed25519_public_key_hex,
        mldsa87_public_key_hex: hybCpEnv.mldsa87_public_key_hex,
        valid_from: '2020-01-01T00:00:00Z',
        valid_until: '2099-01-01T00:00:00Z',
        revoked: false,
      },
    },
  };

  assert.equal(
    await KernelAudit.verifySignedCheckpointPqc(
      JSON.stringify(pqCpEnv.signed_checkpoint),
      JSON.stringify(registry),
      'operator:node-cnsa2',
      'cnsa2_strict',
    ),
    true,
  );
  assert.equal(
    await KernelAudit.verifySignedCheckpointPqc(
      JSON.stringify(hybCpEnv.signed_checkpoint),
      JSON.stringify(registry),
      'operator:node-cnsa2',
      'cnsa2_strict',
    ),
    true,
  );

  // Revoked key must fail closed
  const revokedRegistry = structuredClone(registry);
  revokedRegistry.keys['pq-k1'].revoked = true;
  assert.equal(
    await KernelAudit.verifySignedCheckpointPqc(
      JSON.stringify(pqCpEnv.signed_checkpoint),
      JSON.stringify(revokedRegistry),
      'operator:node-cnsa2',
      'cnsa2_strict',
    ),
    false,
  );
});

test('KernelAudit.verifyPqFinalityCheckpoint verifies golden dual-family vector and rejects lattice-only quorum', async () => {
  const vecPath = path.join(__dirname, '..', '..', 'test-vectors', 'pq-finality-dual-family-v1.json');
  const vec = JSON.parse(fs.readFileSync(vecPath, 'utf8'));

  const ok = JSON.parse(
    await KernelAudit.verifyPqFinalityCheckpoint(
      JSON.stringify(vec.checkpoint),
      JSON.stringify(vec.policy),
    ),
  );
  assert.equal(ok.finalized, true, `unexpected errors: ${JSON.stringify(ok.errors)}`);
  assert.equal(ok.checkpoint_sha384, vec.expected_checkpoint_sha384);
  assert.deepEqual(ok.verified_families, ['hash-based', 'module-lattice']);
  assert.deepEqual(ok.verified_witnesses, ['witness:hash-slh-dsa', 'witness:lattice-primary']);

  // Dropping hash-based witness fails dual-family quorum
  const latticeOnly = structuredClone(vec.checkpoint);
  latticeOnly.attestations = [vec.checkpoint.attestations[0]];
  const bad = JSON.parse(
    await KernelAudit.verifyPqFinalityCheckpoint(
      JSON.stringify(latticeOnly),
      JSON.stringify(vec.policy),
    ),
  );
  assert.equal(bad.finalized, false);
  assert.deepEqual(bad.verified_families, ['module-lattice']);

  // Durable anchoring + idempotent replay + listing in SQLite via instance method
  const commerce = new Commerce(':memory:');
  const audit = commerce.kernelAudit;
  const emptyList = JSON.parse(await audit.listPqFinalityCheckpoints(10));
  assert.equal(emptyList.total, 0);
  assert.equal(emptyList.finalized_sequence, 0);

  const anchored = JSON.parse(
    await audit.anchorPqFinalityCheckpoint(
      JSON.stringify(vec.checkpoint),
      JSON.stringify(vec.policy),
      vec.expected_checkpoint_sha384,
      true,
    ),
  );
  assert.equal(anchored.anchored, true);
  assert.equal(anchored.idempotent_replay, false);
  assert.equal(anchored.record.epoch, 1);

  const replayed = JSON.parse(
    await audit.anchorPqFinalityCheckpoint(
      JSON.stringify(vec.checkpoint),
      JSON.stringify(vec.policy),
      vec.expected_checkpoint_sha384,
      true,
    ),
  );
  assert.equal(replayed.anchored, true);
  assert.equal(replayed.idempotent_replay, true);

  const listAfter = JSON.parse(await audit.listPqFinalityCheckpoints(10));
  assert.equal(listAfter.total, 1);
  assert.equal(listAfter.finalized_epoch, 1);
  assert.equal(listAfter.finalized_sequence, 100);
  assert.equal(listAfter.latest_checkpoint_sha384, vec.expected_checkpoint_sha384);
});
