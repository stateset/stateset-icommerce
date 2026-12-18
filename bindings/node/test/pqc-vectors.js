const assert = require('assert');
const { createHash } = require('crypto');
const { test } = require('node:test');

const {
  vesTestVectorMlDsaPublicKey,
  vesTestVectorMlKemPublicKey,
  vesTestVectorMlDsa87PublicKey,
  vesTestVectorMlKem1024PublicKey,
  vesTestVectorSlhDsaSha2128SPublicKey,
  vesAgileGenerateSigningKeypair,
  vesAgileSignEventHash,
  vesAgileVerifyEventSignature,
  vesAgileGenerateSigningPop,
  vesAgileVerifySigningPop,
  vesAgileGenerateRecipientKeypair,
  vesAgileEncryptPayload,
  vesAgileDecryptPayload,
  vesCnsa2EncryptPayload,
  vesCnsa2DecryptPayload,
  vesSignBatchCommitmentRoot,
  vesVerifyBatchCommitmentRoot,
} = require('../index.js');

function sha256Hex(buffer) {
  return `0x${createHash('sha256').update(buffer).digest('hex')}`;
}

function u32BE(n) {
  const b = Buffer.alloc(4);
  b.writeUInt32BE(n, 0);
  return b;
}

function uuidToBytes(uuid) {
  return Buffer.from(uuid.replace(/-/g, ''), 'hex');
}

function encodeString(str) {
  const bytes = Buffer.from(str, 'utf8');
  return Buffer.concat([u32BE(bytes.length), bytes]);
}

function computePayloadAad(params) {
  const hasher = createHash('sha256');
  hasher.update(Buffer.from('VES_PAYLOAD_AAD_V1', 'ascii'));
  hasher.update(u32BE(params.vesVersion));
  hasher.update(uuidToBytes(params.tenantId));
  hasher.update(uuidToBytes(params.storeId));
  hasher.update(uuidToBytes(params.eventId));
  hasher.update(uuidToBytes(params.sourceAgentId));
  hasher.update(u32BE(params.agentKeyId));
  hasher.update(encodeString(params.entityType));
  hasher.update(encodeString(params.entityId));
  hasher.update(encodeString(params.eventType));
  hasher.update(encodeString(params.createdAt));
  hasher.update(params.payloadPlainHash);
  return hasher.digest();
}

test('PQC vector helpers expose the fixed-seed ML-DSA-65 public key', () => {
  const publicKey = vesTestVectorMlDsaPublicKey();
  assert.strictEqual(publicKey.length, 1952);
  assert.strictEqual(
    sha256Hex(publicKey),
    '0xe933697f7a3d671b8c294452465230d4d433d337afd25b99dba884175541a855',
  );
});

test('PQC vector helpers expose the fixed-seed ML-KEM-768 public key', () => {
  const publicKey = vesTestVectorMlKemPublicKey();
  assert.strictEqual(publicKey.length, 1184);
  assert.strictEqual(
    sha256Hex(publicKey),
    '0x63ae13ddb2f35156d69304a1783fa465e87414e38bf6aac6931797368235d296',
  );
});

test('PQC vector helpers derive deterministic Level 5 and SLH-DSA public keys', () => {
  const seed32 = Buffer.from(
    '0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20',
    'hex',
  );
  const mlDsa87Pk1 = vesTestVectorMlDsa87PublicKey(seed32);
  const mlDsa87Pk2 = vesTestVectorMlDsa87PublicKey(seed32);
  assert.strictEqual(mlDsa87Pk1.length, 2592);
  assert.ok(mlDsa87Pk1.equals(mlDsa87Pk2));

  const seed64 = Buffer.concat([seed32, Buffer.alloc(32, 0x21)]);
  const mlKem1024Pk1 = vesTestVectorMlKem1024PublicKey(seed64);
  const mlKem1024Pk2 = vesTestVectorMlKem1024PublicKey(seed64);
  assert.strictEqual(mlKem1024Pk1.length, 1568);
  assert.ok(mlKem1024Pk1.equals(mlKem1024Pk2));

  const seed48 = Buffer.alloc(48, 0x33);
  const slhPk1 = vesTestVectorSlhDsaSha2128SPublicKey(seed48);
  const slhPk2 = vesTestVectorSlhDsaSha2128SPublicKey(seed48);
  assert.strictEqual(slhPk1.length, 32);
  assert.ok(slhPk1.equals(slhPk2));
});

test('Agile PQC signing and PoP roundtrips for Level 5 ML-DSA-87 and FIPS 205 SLH-DSA-SHA2-128s', () => {
  const cases = [
    { alg: 'ed25519+mldsa87', pkLen: 2592, sigLen: 4627, hybrid: true },
    { alg: 'mldsa87', pkLen: 2592, sigLen: 4627, hybrid: false },
    { alg: 'ed25519+slh-dsa-sha2-128s', pkLen: 32, sigLen: 7856, hybrid: true },
    { alg: 'slh-dsa-sha2-128s', pkLen: 32, sigLen: 7856, hybrid: false },
  ];

  const hash = Buffer.alloc(32, 0x5a);
  for (const { alg, pkLen, sigLen, hybrid } of cases) {
    const kp = vesAgileGenerateSigningKeypair(alg);
    assert.strictEqual(kp.algorithm, alg);
    assert.strictEqual(kp.pqPublicKey.length, pkLen);
    assert.strictEqual(Boolean(kp.ed25519PublicKey), hybrid);

    const sig = vesAgileSignEventHash(alg, hash, kp.ed25519PrivateKey ?? null, kp.pqSeed);
    assert.strictEqual(sig.pqSignature.length, sigLen);
    assert.strictEqual(
      vesAgileVerifyEventSignature(
        alg,
        hash,
        sig.ed25519Signature ?? null,
        sig.pqSignature,
        kp.ed25519PublicKey ?? null,
        kp.pqPublicKey,
      ),
      true,
    );

    // Tampered PQ signature must fail
    const tamperedPq = Buffer.from(sig.pqSignature);
    tamperedPq[0] ^= 0xff;
    assert.strictEqual(
      vesAgileVerifyEventSignature(
        alg,
        hash,
        sig.ed25519Signature ?? null,
        tamperedPq,
        kp.ed25519PublicKey ?? null,
        kp.pqPublicKey,
      ),
      false,
    );

    // Agile proof of possession roundtrip
    const pop = vesAgileGenerateSigningPop(
      alg,
      kp.ed25519PrivateKey ?? null,
      kp.pqSeed,
      kp.ed25519PublicKey ?? null,
      kp.pqPublicKey,
    );
    assert.strictEqual(
      vesAgileVerifySigningPop(
        alg,
        pop.ed25519Signature ?? null,
        pop.pqSignature,
        kp.ed25519PublicKey ?? null,
        kp.pqPublicKey,
      ),
      true,
    );
  }
});

test('Agile Level 5 KEM encrypt/decrypt roundtrips for x25519+mlkem1024 and mlkem1024', () => {
  for (const alg of ['x25519+mlkem1024', 'mlkem1024']) {
    const rk = vesAgileGenerateRecipientKeypair(7, alg);
    assert.strictEqual(rk.pqPublicKey.length, 1568);

    const payload = JSON.stringify({ order_id: 'ORD-L5', amount: '149.95' });
    const provisionalAad = {
      vesVersion: 1,
      tenantId: '550e8400-e29b-41d4-a716-446655440000',
      storeId: '550e8400-e29b-41d4-a716-446655440001',
      eventId: '550e8400-e29b-41d4-a716-446655440002',
      sourceAgentId: '550e8400-e29b-41d4-a716-446655440003',
      agentKeyId: 1,
      entityType: 'order',
      entityId: 'ord_l5',
      eventType: 'order.created',
      createdAt: '2026-11-30T00:00:00Z',
      payloadPlainHash: Buffer.alloc(32, 0),
    };

    const recipientInput = {
      kid: 7,
      algorithm: alg,
      x25519PublicKey: rk.x25519PublicKey ?? undefined,
      pqPublicKey: rk.pqPublicKey,
    };

    const encrypted = vesAgileEncryptPayload(payload, provisionalAad, [recipientInput]);
    const parsedEnvelope = JSON.parse(encrypted.payloadEncryptedJson);
    assert.strictEqual(parsedEnvelope.enc_version, 4);

    const aadHash = computePayloadAad({
      ...provisionalAad,
      payloadPlainHash: encrypted.payloadPlainHash,
    });
    const decrypted = vesAgileDecryptPayload(
      encrypted.payloadEncryptedJson,
      aadHash,
      7,
      {
        algorithm: alg,
        x25519PrivateKey: rk.x25519PrivateKey ?? undefined,
        pqSeed: rk.pqSeed,
      },
      encrypted.payloadPlainHash,
    );
    assert.deepStrictEqual(JSON.parse(decrypted), { order_id: 'ORD-L5', amount: '149.95' });
  }
});

test('CNSA 2.0 payload encryption is ML-KEM-1024 + HKDF-SHA384 and refuses anything else', () => {
  const payload = JSON.stringify({ order_id: 'ORD-CNSA', amount: '149.95' });
  const aad = {
    vesVersion: 1,
    tenantId: '11111111-1111-1111-1111-111111111111',
    storeId: '22222222-2222-2222-2222-222222222222',
    eventId: '33333333-3333-3333-3333-333333333333',
    sourceAgentId: '44444444-4444-4444-4444-444444444444',
    agentKeyId: 1,
    entityType: 'order',
    entityId: 'ORD-CNSA',
    eventType: 'order.created',
    createdAt: '2026-12-02T00:00:00Z',
    payloadPlainHash: Buffer.alloc(32, 0),
  };
  const rk = vesAgileGenerateRecipientKeypair(7, 'mlkem1024');
  const recipient = { kid: 7, algorithm: 'mlkem1024', pqPublicKey: rk.pqPublicKey };
  const privateKey = { algorithm: 'mlkem1024', pqSeed: rk.pqSeed };

  const encrypted = vesCnsa2EncryptPayload(payload, aad, [recipient]);
  const envelope = JSON.parse(encrypted.payloadEncryptedJson);
  assert.strictEqual(envelope.enc_version, 4);
  assert.strictEqual(envelope.profile, 'cnsa-2.0');
  assert.deepStrictEqual(envelope.hpke, {
    mode: 'pqc-cnsa2',
    kem: 'mlkem1024',
    kdf: 'HKDF-SHA384',
    aead: 'AES-256-GCM',
  });
  assert.strictEqual(envelope.recipients[0].wrap_alg, 'mlkem1024+hkdf-sha384');

  const aadHash = computePayloadAad({ ...aad, payloadPlainHash: encrypted.payloadPlainHash });
  const decrypted = vesCnsa2DecryptPayload(
    encrypted.payloadEncryptedJson,
    aadHash,
    7,
    privateKey,
    encrypted.payloadPlainHash,
  );
  assert.deepStrictEqual(JSON.parse(decrypted), { order_id: 'ORD-CNSA', amount: '149.95' });

  // The agile decrypt reads the same envelope; the CNSA 2.0 decrypt does not
  // read an HKDF-SHA256 envelope addressed to the same key.
  const sha256 = vesAgileEncryptPayload(payload, aad, [recipient]);
  const sha256Aad = computePayloadAad({ ...aad, payloadPlainHash: sha256.payloadPlainHash });
  assert.throws(
    () =>
      vesCnsa2DecryptPayload(
        sha256.payloadEncryptedJson,
        sha256Aad,
        7,
        privateKey,
        sha256.payloadPlainHash,
      ),
    /HKDF-SHA384/,
  );

  // Hybrid and Level 3 recipients are refused.
  for (const algorithm of ['x25519+mlkem1024', 'mlkem768']) {
    const other = vesAgileGenerateRecipientKeypair(8, algorithm);
    assert.throws(
      () =>
        vesCnsa2EncryptPayload(payload, aad, [
          {
            kid: 8,
            algorithm,
            x25519PublicKey: other.x25519PublicKey ?? undefined,
            pqPublicKey: other.pqPublicKey,
          },
        ]),
      /ML-KEM-1024 with no classical share/,
      algorithm,
    );
  }
});

test('Shared golden cnsa2-mlkem1024-payload-v1.json vector decrypts byte-for-byte and rejects tamper', () => {
  const fs = require('fs');
  const path = require('path');
  const vecPath = path.join(
    __dirname,
    '..',
    '..',
    'test-vectors',
    'cnsa2-mlkem1024-payload-v1.json',
  );
  const vec = JSON.parse(fs.readFileSync(vecPath, 'utf8'));

  const seed = Buffer.from(vec.recipient.pq_seed_hex, 'hex');
  const derivedPk = vesTestVectorMlKem1024PublicKey(seed);
  assert.strictEqual(derivedPk.toString('hex'), vec.recipient.pq_public_key_hex);

  const plainHash = Buffer.from(vec.expected_payload_plain_hash_hex, 'hex');
  const aadHash = computePayloadAad({
    vesVersion: vec.aad_params.ves_version,
    tenantId: vec.aad_params.tenant_id,
    storeId: vec.aad_params.store_id,
    eventId: vec.aad_params.event_id,
    sourceAgentId: vec.aad_params.source_agent_id,
    agentKeyId: vec.aad_params.agent_key_id,
    entityType: vec.aad_params.entity_type,
    entityId: vec.aad_params.entity_id,
    eventType: vec.aad_params.event_type,
    createdAt: vec.aad_params.created_at,
    payloadPlainHash: plainHash,
  });
  assert.strictEqual(aadHash.toString('hex'), vec.expected_payload_aad_hex);

  const decrypted = vesCnsa2DecryptPayload(
    JSON.stringify(vec.payload_encrypted),
    aadHash,
    vec.recipient.kid,
    { algorithm: 'mlkem1024', pqSeed: seed },
    plainHash,
  );
  assert.deepStrictEqual(JSON.parse(decrypted), vec.plaintext_payload);

  const tamperedAad = Buffer.from(aadHash);
  tamperedAad[0] ^= 0xff;
  assert.throws(() =>
    vesCnsa2DecryptPayload(
      JSON.stringify(vec.payload_encrypted),
      tamperedAad,
      vec.recipient.kid,
      { algorithm: 'mlkem1024', pqSeed: seed },
      plainHash,
    ),
  );
});

test('Batch commitment root signing enforces hash-based SLH-DSA when requireHashBased is true', () => {
  const params = {
    tenantId: '550e8400-e29b-41d4-a716-446655440000',
    storeId: '550e8400-e29b-41d4-a716-446655440001',
    batchId: '550e8400-e29b-41d4-a716-446655440099',
    merkleRoot: Buffer.alloc(32, 0xab),
    previousRoot: Buffer.alloc(32, 0x01),
    startSequence: 1,
    endSequence: 500,
    eventCount: 500,
  };

  const slhHybrid = vesAgileGenerateSigningKeypair('ed25519+slh-dsa-sha2-128s');
  const slhSig = vesSignBatchCommitmentRoot(
    params,
    'ed25519+slh-dsa-sha2-128s',
    slhHybrid.ed25519PrivateKey,
    slhHybrid.pqSeed,
  );
  assert.strictEqual(
    vesVerifyBatchCommitmentRoot(
      params,
      'ed25519+slh-dsa-sha2-128s',
      slhSig.ed25519Signature,
      slhSig.pqSignature,
      slhHybrid.ed25519PublicKey,
      slhHybrid.pqPublicKey,
      true,
    ),
    true,
  );
  assert.strictEqual(
    vesVerifyBatchCommitmentRoot(
      { ...params, endSequence: 501 },
      'ed25519+slh-dsa-sha2-128s',
      slhSig.ed25519Signature,
      slhSig.pqSignature,
      slhHybrid.ed25519PublicKey,
      slhHybrid.pqPublicKey,
      true,
    ),
    false,
  );

  // Lattice-based ML-DSA-87 verifies generally, but is rejected when requireHashBased=true.
  const latticeHybrid = vesAgileGenerateSigningKeypair('ed25519+mldsa87');
  const latticeSig = vesSignBatchCommitmentRoot(
    params,
    'ed25519+mldsa87',
    latticeHybrid.ed25519PrivateKey,
    latticeHybrid.pqSeed,
  );
  assert.strictEqual(
    vesVerifyBatchCommitmentRoot(
      params,
      'ed25519+mldsa87',
      latticeSig.ed25519Signature,
      latticeSig.pqSignature,
      latticeHybrid.ed25519PublicKey,
      latticeHybrid.pqPublicKey,
      false,
    ),
    true,
  );
  assert.strictEqual(
    vesVerifyBatchCommitmentRoot(
      params,
      'ed25519+mldsa87',
      latticeSig.ed25519Signature,
      latticeSig.pqSignature,
      latticeHybrid.ed25519PublicKey,
      latticeHybrid.pqPublicKey,
      true,
    ),
    false,
  );
});
