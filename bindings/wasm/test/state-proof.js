// Offline CNSA 2.0 state-proof & VES outbox verification tests for WebAssembly.
//
// Verifies all three cross-language golden vectors under `bindings/test-vectors/`
// directly inside the compiled `wasm32-unknown-unknown` WebAssembly module, plus
// live Ed25519, FIPS 204 Level 5 ML-DSA-87, hybrid Ed25519+ML-DSA-87, M-of-N
// quorum attestation, and SHA-384 JCS VES outbox tamper detection.

'use strict';

const assert = require('node:assert/strict');
const { test } = require('node:test');
const fs = require('node:fs');
const path = require('node:path');

const {
  verifyStateProof,
  verifySignedStateProof,
  verifySignedStateProofMlDsa87,
  verifySignedStateProofHybrid,
  verifySignedStateProofWithPolicy,
  verifyQuorumStateProof,
  verifyQuorumStateProofWithPolicy,
  verifyPqFinalityCheckpoint,
  generateMlKem1024Keypair,
  encryptPayloadCnsa2,
  decryptPayloadCnsa2,
  buildStateProof,
  signStateProofEd25519,
  signStateProofMlDsa87,
  signStateProofMlDsa87Sha384,
  signStateProofHybrid,
  signStateProofHybridSha384,
  signStateProofQuorumEd25519,
  signStateProofQuorumWithSeeds,
  WasmCheckoutOutbox,
  verifyVesOutboxChain,
} = require('../pkg-node/stateset_embedded_wasm.js');

const VECTORS_DIR = path.join(__dirname, '..', '..', 'test-vectors');

function readVector(filename) {
  return JSON.parse(fs.readFileSync(path.join(VECTORS_DIR, filename), 'utf8'));
}

test('golden state-proof-cnsa2-v1 vector verifies offline and detects tampering', () => {
  const proof = readVector('state-proof-cnsa2-v1.json');
  const result = verifyStateProof(JSON.stringify(proof));
  assert.equal(result.valid, true, `unexpected errors: ${JSON.stringify(result.errors)}`);
  assert.equal(result.expected_root, proof.merkle_root_sha384);
  assert.equal(result.actual_root, proof.merkle_root_sha384);
  assert.equal(result.actual_root.length, 96);

  // Tamper a leaf field -> checksum + merkle root check fails closed
  const tampered = structuredClone(proof);
  tampered.leaves[3].summary.totals_by_currency.USD = '999.00';
  const tamperedResult = verifyStateProof(JSON.stringify(tampered));
  assert.equal(tamperedResult.valid, false);
  assert.ok(tamperedResult.errors.some((e) => e.includes('checksum mismatch')));

  // Unbalanced GL trial balance fails even with freshly recomputed root
  const unbalancedLeaves = [
    {
      domain: 'gl_trial_balance',
      record_count: 2,
      summary: { total_debits: '199.95', total_credits: '100.00' },
    },
  ];
  const unbalancedJson = buildStateProof(
    'store:unbalanced',
    'a'.repeat(96),
    2,
    true,
    JSON.stringify(unbalancedLeaves),
  );
  const unbalancedResult = verifyStateProof(unbalancedJson);
  assert.equal(unbalancedResult.valid, false);
  assert.ok(unbalancedResult.errors.some((e) => e.includes('out of balance')));
});

test('golden signed-state-proof-ed25519-v1 vector verifies and rejects tamper/wrong key', () => {
  const vec = readVector('signed-state-proof-ed25519-v1.json');
  const signedJson = JSON.stringify(vec.signed_state_proof);

  const ok = verifySignedStateProof(signedJson, vec.public_key_hex);
  assert.equal(ok.valid, true, `unexpected errors: ${JSON.stringify(ok.errors)}`);

  const wrongKey = '00'.repeat(32);
  const badKey = verifySignedStateProof(signedJson, wrongKey);
  assert.equal(badKey.valid, false);

  const tampered = structuredClone(vec.signed_state_proof);
  tampered.proof.store_id = 'store:tampered';
  const badStore = verifySignedStateProof(JSON.stringify(tampered), vec.public_key_hex);
  assert.equal(badStore.valid, false);
});

test('golden quorum-state-proof-ed25519-v1 2-of-3 vector verifies and rejects 3-of-3 / duplicate', () => {
  const vec = readVector('quorum-state-proof-ed25519-v1.json');
  const quorumJson = JSON.stringify(vec.quorum_state_proof);
  const trustedJson = JSON.stringify(vec.trusted_keys);

  const ok = verifyQuorumStateProof(quorumJson, trustedJson, vec.required_threshold);
  assert.equal(ok.valid, true, `unexpected errors: ${JSON.stringify(ok.errors)}`);
  assert.deepEqual(ok.valid_signers, ['cfo@stateset.example', 'auditor@stateset.example']);

  // 3-of-3 fails with only 2 signatures
  const short = verifyQuorumStateProof(quorumJson, trustedJson, 3);
  assert.equal(short.valid, false);
  assert.ok(short.errors.some((e) => e.includes('quorum not met')));

  // Duplicate signer attack fails
  const dup = structuredClone(vec.quorum_state_proof);
  dup.signatures[1] = structuredClone(dup.signatures[0]);
  const dupRes = verifyQuorumStateProof(JSON.stringify(dup), trustedJson, 2);
  assert.equal(dupRes.valid, false);
  assert.ok(dupRes.errors.some((e) => e.includes('duplicate signer')));

  // Classical Ed25519 quorum is rejected under cnsa2_strict
  const edTrustedPqc = Object.fromEntries(
    Object.entries(vec.trusted_keys).map(([signer, pk]) => [
      signer,
      { algorithm: 'ed25519', public_key_hex: pk },
    ]),
  );
  const strictRejected = verifyQuorumStateProofWithPolicy(
    quorumJson,
    JSON.stringify(edTrustedPqc),
    2,
    'cnsa2_strict',
  );
  assert.equal(strictRejected.valid, false);
  assert.ok(strictRejected.errors.some((e) => e.includes('violates security policy')));
});

test('golden quorum-state-proof-mldsa87-cnsa2-v1 2-of-3 PQ vector verifies under cnsa2_strict', () => {
  const vec = readVector('quorum-state-proof-mldsa87-cnsa2-v1.json');
  const quorumJson = JSON.stringify(vec.quorum_state_proof);
  const trustedJson = JSON.stringify(vec.trusted_pqc_keys);

  const ok = verifyQuorumStateProofWithPolicy(
    quorumJson,
    trustedJson,
    vec.required_threshold,
    vec.security_policy,
  );
  assert.equal(ok.valid, true, `unexpected errors: ${JSON.stringify(ok.errors)}`);
  assert.deepEqual(ok.valid_signers, ['cfo@stateset.example', 'auditor@stateset.example']);

  // 3-of-3 threshold must fail
  const short = verifyQuorumStateProofWithPolicy(quorumJson, trustedJson, 3, 'cnsa2_strict');
  assert.equal(short.valid, false);
  assert.ok(short.errors.some((e) => e.includes('quorum not met')));

  // Duplicate signer attack must fail
  const dup = structuredClone(vec.quorum_state_proof);
  dup.signatures[1] = structuredClone(dup.signatures[0]);
  const dupRes = verifyQuorumStateProofWithPolicy(
    JSON.stringify(dup),
    trustedJson,
    2,
    'cnsa2_strict',
  );
  assert.equal(dupRes.valid, false);
  assert.ok(dupRes.errors.some((e) => e.includes('duplicate signer')));

  // Tampered proof fails closed
  const tampered = structuredClone(vec.quorum_state_proof);
  tampered.proof.store_id = 'store:tampered';
  const bad = verifyQuorumStateProofWithPolicy(
    JSON.stringify(tampered),
    trustedJson,
    2,
    'cnsa2_strict',
  );
  assert.equal(bad.valid, false);
});

test('live WASM build, Ed25519, FIPS 204 Level 5 ML-DSA-87, hybrid, and quorum roundtrips', () => {
  const proofJson = buildStateProof(
    'store:wasm-edge-1',
    'b'.repeat(96),
    12,
    true,
    JSON.stringify([
      {
        domain: 'gl_trial_balance',
        record_count: 4,
        summary: { total_debits: '425.00', total_credits: '425.00' },
      },
      {
        domain: 'orders_ledger',
        record_count: 3,
        summary: { totals_by_currency: { USD: '425.00' } },
      },
    ]),
  );
  assert.equal(verifyStateProof(proofJson).valid, true);

  // 1. Ed25519
  const edSeed = '42'.repeat(32);
  const edEnv = JSON.parse(signStateProofEd25519(proofJson, 'edge:node-ed', edSeed));
  assert.equal(
    verifySignedStateProof(JSON.stringify(edEnv.signed_state_proof), edEnv.public_key_hex).valid,
    true,
  );

  // 2. Pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87
  const pqSeed = '55'.repeat(32);
  const wrongPqSeed = '66'.repeat(32);
  const pqEnv = JSON.parse(signStateProofMlDsa87(proofJson, 'edge:node-cnsa2', pqSeed));
  const wrongPqEnv = JSON.parse(signStateProofMlDsa87(proofJson, 'edge:node-other', wrongPqSeed));
  assert.equal(pqEnv.signed_state_proof.signature_algorithm, 'mldsa87');
  assert.equal(
    verifySignedStateProofMlDsa87(JSON.stringify(pqEnv.signed_state_proof), pqEnv.public_key_hex)
      .valid,
    true,
  );
  assert.equal(
    verifySignedStateProofMlDsa87(
      JSON.stringify(pqEnv.signed_state_proof),
      wrongPqEnv.public_key_hex,
    ).valid,
    false,
  );

  // 3. Hybrid Ed25519 + ML-DSA-87
  const hybEnv = JSON.parse(signStateProofHybrid(proofJson, 'edge:node-hybrid', edSeed, pqSeed));
  assert.equal(hybEnv.signed_state_proof.signature_algorithm, 'ed25519+mldsa87');
  assert.equal(
    verifySignedStateProofHybrid(
      JSON.stringify(hybEnv.signed_state_proof),
      hybEnv.ed25519_public_key_hex,
      hybEnv.mldsa87_public_key_hex,
    ).valid,
    true,
  );
  // Reject if either classical or post-quantum key does not match
  assert.equal(
    verifySignedStateProofHybrid(
      JSON.stringify(hybEnv.signed_state_proof),
      '00'.repeat(32),
      hybEnv.mldsa87_public_key_hex,
    ).valid,
    false,
  );
  assert.equal(
    verifySignedStateProofHybrid(
      JSON.stringify(hybEnv.signed_state_proof),
      hybEnv.ed25519_public_key_hex,
      wrongPqEnv.public_key_hex,
    ).valid,
    false,
  );

  // 4. M-of-N Ed25519 quorum signing & verification
  const seed1 = '11'.repeat(32);
  const seed2 = '22'.repeat(32);
  const pk1 = JSON.parse(signStateProofEd25519(proofJson, 's1', seed1)).public_key_hex;
  const pk2 = JSON.parse(signStateProofEd25519(proofJson, 's2', seed2)).public_key_hex;
  const quorumJson = signStateProofQuorumEd25519(
    proofJson,
    2,
    JSON.stringify([
      { signer_id: 'cfo@edge', seed_hex: seed1 },
      { signer_id: 'auditor@edge', seed_hex: seed2 },
    ]),
  );
  const qRes = verifyQuorumStateProof(
    quorumJson,
    JSON.stringify({ 'cfo@edge': pk1, 'auditor@edge': pk2 }),
    2,
  );
  assert.equal(qRes.valid, true);
  assert.deepEqual(qRes.valid_signers, ['cfo@edge', 'auditor@edge']);

  // 5. Full 48-byte SHA-384 CNSA 2.0 Level 5 ML-DSA-87 + Hybrid + PQ Quorum under cnsa2_strict
  const fullPqEnv = JSON.parse(signStateProofMlDsa87Sha384(proofJson, 'edge:cnsa2-full', pqSeed));
  assert.equal(fullPqEnv.signed_state_proof.signature_algorithm, 'mldsa87-sha384');
  assert.equal(
    verifySignedStateProofWithPolicy(
      JSON.stringify(fullPqEnv.signed_state_proof),
      JSON.stringify({ algorithm: 'mldsa87', public_key_hex: fullPqEnv.public_key_hex }),
      'cnsa2_strict',
    ).valid,
    true,
  );
  // Legacy 32-byte truncated mldsa87 must be rejected under cnsa2_strict
  assert.equal(
    verifySignedStateProofWithPolicy(
      JSON.stringify(pqEnv.signed_state_proof),
      JSON.stringify({ algorithm: 'mldsa87', public_key_hex: pqEnv.public_key_hex }),
      'cnsa2_strict',
    ).valid,
    false,
  );

  const fullHybEnv = JSON.parse(
    signStateProofHybridSha384(proofJson, 'edge:hybrid-full', edSeed, pqSeed),
  );
  assert.equal(fullHybEnv.signed_state_proof.signature_algorithm, 'ed25519+mldsa87-sha384');
  assert.equal(
    verifySignedStateProofWithPolicy(
      JSON.stringify(fullHybEnv.signed_state_proof),
      JSON.stringify({
        algorithm: 'ed25519+mldsa87',
        ed25519_public_key_hex: fullHybEnv.ed25519_public_key_hex,
        mldsa87_public_key_hex: fullHybEnv.mldsa87_public_key_hex,
      }),
      'cnsa2_strict',
    ).valid,
    true,
  );

  const pqQuorumJson = signStateProofQuorumWithSeeds(
    proofJson,
    2,
    JSON.stringify([
      { algorithm: 'mldsa87-sha384', signer_id: 'cfo@cnsa2', seed_hex: pqSeed },
      {
        algorithm: 'ed25519+mldsa87-sha384',
        signer_id: 'auditor@cnsa2',
        ed25519_seed_hex: edSeed,
        mldsa87_seed_hex: wrongPqSeed,
      },
    ]),
  );
  const pqQRes = verifyQuorumStateProofWithPolicy(
    pqQuorumJson,
    JSON.stringify({
      'cfo@cnsa2': { algorithm: 'mldsa87', public_key_hex: fullPqEnv.public_key_hex },
      'auditor@cnsa2': {
        algorithm: 'ed25519+mldsa87',
        ed25519_public_key_hex: fullHybEnv.ed25519_public_key_hex,
        mldsa87_public_key_hex: wrongPqEnv.public_key_hex,
      },
    }),
    2,
    'cnsa2_strict',
  );
  assert.equal(pqQRes.valid, true, `unexpected errors: ${JSON.stringify(pqQRes.errors)}`);
  assert.deepEqual(pqQRes.valid_signers, ['cfo@cnsa2', 'auditor@cnsa2']);
});

test('WasmCheckoutOutbox recomputes SHA-384 JCS digests and detects payload tampering', () => {
  const outbox = new WasmCheckoutOutbox('edge-browser-1', 'store:web-flagship');
  outbox.recordCheckout(
    'ord-edge-1',
    JSON.stringify([{ sku: 'TEE-BLK-M', quantity: 2, unit_price: '35.00' }]),
    'USD',
    '5.00',
    '0.0825',
  );
  outbox.recordCheckout(
    'ord-edge-2',
    JSON.stringify([{ sku: 'CAP-NVY-OS', quantity: 1, unit_price: '25.00' }]),
    'USD',
    '0',
    '0',
  );
  assert.equal(outbox.verifyChain(), true);

  const exportedJson = outbox.pendingEvents();
  assert.equal(verifyVesOutboxChain(exportedJson), true);

  // Tamper total in exported event -> verifyVesOutboxChain must fail
  const tamperedEvents = JSON.parse(exportedJson);
  tamperedEvents[0].payload.total = '0.01';
  assert.equal(verifyVesOutboxChain(JSON.stringify(tamperedEvents)), false);

  // buildStateProof rejects non-integer / negative audit_chain_entries
  assert.throws(() => buildStateProof('store:bad', null, -1, true, '[]'), /safe integer/);
  assert.throws(() => buildStateProof('store:bad', null, 1.5, true, '[]'), /safe integer/);
});

test('verifyPqFinalityCheckpoint verifies golden dual-family vector in WASM and rejects lattice-only quorum', () => {
  const vec = JSON.parse(
    fs.readFileSync(path.join(VECTORS_DIR, 'pq-finality-dual-family-v1.json'), 'utf8'),
  );
  const ok = verifyPqFinalityCheckpoint(
    JSON.stringify(vec.checkpoint),
    JSON.stringify(vec.policy),
  );
  assert.equal(ok.finalized, true, `unexpected errors: ${JSON.stringify(ok.errors)}`);
  assert.equal(ok.checkpoint_sha384, vec.expected_checkpoint_sha384);
  assert.deepEqual(ok.verified_families, ['hash-based', 'module-lattice']);
  assert.deepEqual(ok.verified_witnesses, ['witness:hash-slh-dsa', 'witness:lattice-primary']);

  const latticeOnly = structuredClone(vec.checkpoint);
  latticeOnly.attestations = [vec.checkpoint.attestations[0]];
  const bad = verifyPqFinalityCheckpoint(
    JSON.stringify(latticeOnly),
    JSON.stringify(vec.policy),
  );
  assert.equal(bad.finalized, false);
  assert.deepEqual(bad.verified_families, ['module-lattice']);
});

test('CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM golden vector & roundtrip in WASM', () => {
  const vec = readVector('cnsa2-mlkem1024-payload-v1.json');
  const dec = JSON.parse(
    decryptPayloadCnsa2(
      JSON.stringify(vec.payload_encrypted),
      vec.expected_payload_aad_hex,
      vec.recipient.kid,
      vec.recipient.pq_seed_hex,
      vec.expected_payload_plain_hash_hex,
    ),
  );
  assert.deepEqual(dec, vec.plaintext_payload);

  // Tampered AAD must fail closed
  const badAad =
    (vec.expected_payload_aad_hex.startsWith('ff') ? '00' : 'ff') +
    vec.expected_payload_aad_hex.slice(2);
  assert.throws(() =>
    decryptPayloadCnsa2(
      JSON.stringify(vec.payload_encrypted),
      badAad,
      vec.recipient.kid,
      vec.recipient.pq_seed_hex,
      vec.expected_payload_plain_hash_hex,
    ),
  );

  // Live WASM ML-KEM-1024 keygen + encrypt + decrypt roundtrip
  const kp = JSON.parse(generateMlKem1024Keypair(41));
  assert.equal(kp.algorithm, 'mlkem1024');
  assert.equal(kp.pq_public_key_hex.length, 1568 * 2);
  const enc = JSON.parse(
    encryptPayloadCnsa2(
      JSON.stringify({ order_id: 'ORD-WASM-LIVE', total: '125.00' }),
      JSON.stringify(vec.aad_params),
      JSON.stringify([
        { kid: 41, algorithm: 'mlkem1024', pq_public_key_hex: kp.pq_public_key_hex },
      ]),
    ),
  );
  assert.equal(enc.profile, 'cnsa-2.0');
  assert.equal(enc.payload_encrypted.hpke.kem, 'mlkem1024');
  assert.equal(enc.payload_encrypted.hpke.kdf, 'HKDF-SHA384');

  const rt = JSON.parse(
    decryptPayloadCnsa2(
      JSON.stringify(enc.payload_encrypted),
      enc.payload_aad_hex,
      41,
      kp.pq_seed_hex,
      enc.payload_plain_hash_hex,
    ),
  );
  assert.deepEqual(rt, { order_id: 'ORD-WASM-LIVE', total: '125.00' });
});
