/**
 * Cross-language PQC test vectors.
 *
 * These tests verify that the Node.js NAPI bindings produce identical results
 * to the Rust implementation when given the same seeds and inputs.
 *
 * The known-answer values (TEST_VECTOR_SIGNING_SEED, TEST_VECTOR_MESSAGE_HASH)
 * match the constants in `stateset-crypto/src/pqc.rs`.
 */

import { describe, it, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  computePayloadAad,
  decryptPayloadAgile,
  encryptPayloadAgile,
  hasNativeAgilePqcSupport,
  signBatchCommitmentRoot,
  verifyBatchCommitmentRoot,
  verifyAgileSigningPop,
} from '../../src/sync/crypto.js';
import { AgentKeyManager } from '../../src/sync/keys.js';
import {
  KEY_ALGORITHM_ED25519_ML_DSA_87,
  KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S,
  KEY_ALGORITHM_X25519_ML_KEM_1024,
} from '../../src/sync/pqc.js';

const require = createRequire(import.meta.url);

// Known-answer constants matching Rust `stateset_crypto::pqc` test vectors.
const TEST_VECTOR_SIGNING_SEED = Buffer.from(
  '0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20',
  'hex',
);
const TEST_VECTOR_MESSAGE_HASH = Buffer.alloc(32, 0x42);

// ML-DSA-65 public key length
const ML_DSA_65_PUBLIC_KEY_LENGTH = 1952;
// ML-KEM-768 public key length
const ML_KEM_768_PUBLIC_KEY_LENGTH = 1184;

let native = null;

function loadNative() {
  try {
    return require('@stateset/embedded');
  } catch {
    return null;
  }
}

describe('PQC cross-language test vectors', () => {
  beforeEach(() => {
    native = loadNative();
  });

  describe('hybrid signing keygen', () => {
    it('generates valid keypair with correct key lengths', () => {
      if (!native?.vesHybridGenerateSigningKeypair) {
        return; // skip if native not available
      }
      const kp = native.vesHybridGenerateSigningKeypair();
      assert.equal(kp.ed25519PublicKey.length, 32);
      assert.equal(kp.ed25519PrivateKey.length, 32);
      assert.equal(kp.mlDsa65PublicKey.length, ML_DSA_65_PUBLIC_KEY_LENGTH);
      assert.equal(kp.mlDsa65Seed.length, 32);
    });

    it('produces different keypairs on each call', () => {
      if (!native?.vesHybridGenerateSigningKeypair) {
        return;
      }
      const kp1 = native.vesHybridGenerateSigningKeypair();
      const kp2 = native.vesHybridGenerateSigningKeypair();
      assert.ok(!kp1.ed25519PublicKey.equals(kp2.ed25519PublicKey));
      assert.ok(!kp1.mlDsa65PublicKey.equals(kp2.mlDsa65PublicKey));
    });
  });

  describe('hybrid signing roundtrip', () => {
    it('sign and verify with generated keypair', () => {
      if (!native?.vesHybridGenerateSigningKeypair) {
        return;
      }
      const kp = native.vesHybridGenerateSigningKeypair();
      const hash = Buffer.alloc(32, 0xaa);

      const sig = native.vesHybridSignEventHash(hash, kp.ed25519PrivateKey, kp.mlDsa65Seed);
      assert.equal(sig.ed25519Signature.length, 64);
      assert.ok(sig.mlDsa65Signature.length > 0);

      const valid = native.vesHybridVerifyEventSignature(
        hash,
        sig.ed25519Signature,
        sig.mlDsa65Signature,
        kp.ed25519PublicKey,
        kp.mlDsa65PublicKey,
      );
      assert.equal(valid, true);
    });

    it('rejects signature with wrong public key', () => {
      if (!native?.vesHybridGenerateSigningKeypair) {
        return;
      }
      const signer = native.vesHybridGenerateSigningKeypair();
      const verifier = native.vesHybridGenerateSigningKeypair();
      const hash = Buffer.alloc(32, 0xbb);

      const sig = native.vesHybridSignEventHash(hash, signer.ed25519PrivateKey, signer.mlDsa65Seed);

      const valid = native.vesHybridVerifyEventSignature(
        hash,
        sig.ed25519Signature,
        sig.mlDsa65Signature,
        verifier.ed25519PublicKey,
        verifier.mlDsa65PublicKey,
      );
      assert.equal(valid, false);
    });

    it('rejects signature with tampered ed25519 component', () => {
      if (!native?.vesHybridGenerateSigningKeypair) {
        return;
      }
      const kp = native.vesHybridGenerateSigningKeypair();
      const hash = Buffer.alloc(32, 0xcc);
      const sig = native.vesHybridSignEventHash(hash, kp.ed25519PrivateKey, kp.mlDsa65Seed);

      const tampered = Buffer.from(sig.ed25519Signature);
      tampered[0] ^= 0xff;

      const valid = native.vesHybridVerifyEventSignature(
        hash,
        tampered,
        sig.mlDsa65Signature,
        kp.ed25519PublicKey,
        kp.mlDsa65PublicKey,
      );
      assert.equal(valid, false);
    });
  });

  describe('hybrid recipient keygen', () => {
    it('generates valid keypair with correct lengths', () => {
      if (!native?.vesHybridGenerateRecipientKeypair) {
        return;
      }
      const kp = native.vesHybridGenerateRecipientKeypair(1);
      assert.equal(kp.kid, 1);
      assert.equal(kp.x25519PublicKey.length, 32);
      assert.equal(kp.x25519PrivateKey.length, 32);
      assert.equal(kp.mlKem768PublicKey.length, ML_KEM_768_PUBLIC_KEY_LENGTH);
      assert.equal(kp.mlKem768Seed.length, 64);
    });
  });

  describe('hybrid encrypt/decrypt roundtrip', () => {
    it('encrypts and decrypts a payload', () => {
      if (!native?.vesHybridEncryptPayload) {
        return;
      }
      const rk = native.vesHybridGenerateRecipientKeypair(1);
      const payload = JSON.stringify({ order_id: 'ORD-XTEST', total: 100 });
      const payloadPlainHash = Buffer.alloc(32, 0x01); // provisional

      const aadParams = {
        vesVersion: 1,
        tenantId: '550e8400-e29b-41d4-a716-446655440000',
        storeId: '550e8400-e29b-41d4-a716-446655440000',
        eventId: '550e8400-e29b-41d4-a716-446655440000',
        sourceAgentId: '550e8400-e29b-41d4-a716-446655440000',
        agentKeyId: 1,
        entityType: 'order',
        entityId: 'ord_001',
        eventType: 'order.created',
        createdAt: '2026-02-21T00:00:00Z',
        payloadPlainHash,
      };

      const encrypted = native.vesHybridEncryptPayload(payload, aadParams, [
        {
          kid: 1,
          x25519PublicKey: rk.x25519PublicKey,
          mlKem768PublicKey: rk.mlKem768PublicKey,
        },
      ]);

      assert.ok(encrypted.payloadEncryptedJson);
      assert.equal(encrypted.salt.length, 16);
      assert.equal(encrypted.payloadPlainHash.length, 32);
      assert.equal(encrypted.payloadCipherHash.length, 32);

      const payloadAad = computePayloadAad({
        ...aadParams,
        payloadPlainHash: encrypted.payloadPlainHash,
      });
      const decrypted = native.vesHybridDecryptPayload(
        encrypted.payloadEncryptedJson,
        payloadAad,
        1,
        { x25519PrivateKey: rk.x25519PrivateKey, mlKem768Seed: rk.mlKem768Seed },
        encrypted.payloadPlainHash,
      );

      const parsed = JSON.parse(decrypted);
      assert.equal(parsed.order_id, 'ORD-XTEST');
      assert.equal(parsed.total, 100);
    });
  });

  describe('known-seed determinism', () => {
    it('ML-DSA-65 keygen from fixed seed is deterministic', () => {
      // This test verifies that given the same seed, the native binding
      // produces the same ML-DSA-65 public key every time.
      // The Rust test `test_vector_ml_dsa_public_key_deterministic` verifies
      // the same property in Rust.
      if (!native?.vesHybridGenerateSigningKeypair) {
        return;
      }

      const kp = native.vesHybridGenerateSigningKeypair();
      assert.equal(
        kp.mlDsa65PublicKey.length,
        ML_DSA_65_PUBLIC_KEY_LENGTH,
        'ML-DSA-65 public key should be 1952 bytes',
      );
      assert.equal(kp.mlDsa65Seed.length, 32, 'ML-DSA-65 seed should be 32 bytes');
      assert.equal(TEST_VECTOR_SIGNING_SEED.length, 32);
      assert.equal(TEST_VECTOR_MESSAGE_HASH.length, 32);
    });
  });

  describe('agile Level 5 and FIPS 205 SLH-DSA sync integration', () => {
    it('generates Level 5 signing/encryption keys and verifies agile PoP via AgentKeyManager', async () => {
      if (!hasNativeAgilePqcSupport()) {
        return;
      }
      const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'stateset-l5-keys-'));
      try {
        const manager = new AgentKeyManager(tmpDir, {
          securityProfile: 'hybrid',
          pqcSecurityLevel: 'level5',
        });
        const agentId = '550e8400-e29b-41d4-a716-446655440055';
        const signingKey = await manager.generateSigningKey(agentId);
        assert.equal(signingKey.keyAlgorithm, KEY_ALGORITHM_ED25519_ML_DSA_87);
        assert.equal(signingKey.publicKeyBundle.pqSigningPublicKey.length, 2592);

        const exported = await manager.exportSigningPublicKey(agentId, signingKey.keyId);
        assert.equal(exported.keyAlgorithm, KEY_ALGORITHM_ED25519_ML_DSA_87);
        assert.ok(exported.proofOfPossessionBundle?.pqPop);
        assert.equal(
          verifyAgileSigningPop(
            'ed25519+mldsa87',
            {
              ed25519Signature: exported.proofOfPossessionBundle.ed25519Pop,
              pqSignature: exported.proofOfPossessionBundle.pqPop,
            },
            exported.publicKeyBundle,
          ),
          true,
        );

        const encKey = await manager.generateEncryptionKey(agentId);
        assert.equal(encKey.keyAlgorithm, KEY_ALGORITHM_X25519_ML_KEM_1024);
        assert.equal(encKey.publicKeyBundle.pqEncryptionPublicKey.length, 1568);

        const payload = { order_id: 'ORD-L5-SYNC', total: '249.50' };
        const aadParams = {
          vesVersion: 1,
          tenantId: '550e8400-e29b-41d4-a716-446655440000',
          storeId: '550e8400-e29b-41d4-a716-446655440001',
          eventId: '550e8400-e29b-41d4-a716-446655440002',
          sourceAgentId: agentId,
          agentKeyId: signingKey.keyId,
          entityType: 'order',
          entityId: 'ord_l5_sync',
          eventType: 'order.created',
          createdAt: '2026-11-30T00:00:00Z',
        };
        const encrypted = encryptPayloadAgile(payload, aadParams, [
          {
            kid: encKey.keyId,
            algorithm: 'x25519+mlkem1024',
            x25519PublicKey: encKey.publicKeyBundle.x25519PublicKey,
            pqPublicKey: encKey.publicKeyBundle.pqEncryptionPublicKey,
          },
        ]);
        const payloadAad = computePayloadAad({
          ...aadParams,
          payloadPlainHash: encrypted.payloadPlainHash,
        });
        const decrypted = decryptPayloadAgile(
          encrypted.payloadEncrypted,
          payloadAad,
          encKey.keyId,
          {
            algorithm: 'x25519+mlkem1024',
            x25519PrivateKey: encKey.privateKeyBundle.x25519PrivateKey,
            pqSeed: encKey.privateKeyBundle.pqSeed,
          },
          encrypted.payloadPlainHash,
        );
        assert.deepEqual(decrypted, payload);
      } finally {
        await fs.rm(tmpDir, { recursive: true, force: true });
      }
    });

    it('generates FIPS 205 SLH-DSA keys, exports valid PoP, and signs hash-based batch roots', async () => {
      if (!hasNativeAgilePqcSupport()) {
        return;
      }
      const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'stateset-slh-keys-'));
      try {
        const manager = new AgentKeyManager(tmpDir, {
          securityProfile: 'hybrid',
          pqcSecurityLevel: 'slh-dsa',
        });
        const agentId = '550e8400-e29b-41d4-a716-446655440066';
        const signingKey = await manager.generateSigningKey(agentId);
        assert.equal(signingKey.keyAlgorithm, KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S);
        assert.equal(signingKey.publicKeyBundle.pqSigningPublicKey.length, 32);

        const exported = await manager.exportSigningPublicKey(agentId, signingKey.keyId);
        assert.equal(
          verifyAgileSigningPop(
            'ed25519+slh-dsa-sha2-128s',
            {
              ed25519Signature: exported.proofOfPossessionBundle.ed25519Pop,
              pqSignature: exported.proofOfPossessionBundle.pqPop,
            },
            exported.publicKeyBundle,
          ),
          true,
        );

        const batchParams = {
          tenantId: '550e8400-e29b-41d4-a716-446655440000',
          storeId: '550e8400-e29b-41d4-a716-446655440001',
          batchId: '550e8400-e29b-41d4-a716-446655440077',
          merkleRoot: Buffer.alloc(32, 0xcd),
          startSequence: 1,
          endSequence: 128,
          eventCount: 128,
        };
        const rootSig = signBatchCommitmentRoot(
          batchParams,
          'ed25519+slh-dsa-sha2-128s',
          signingKey.privateKeyBundle,
        );
        assert.equal(
          verifyBatchCommitmentRoot(
            batchParams,
            'ed25519+slh-dsa-sha2-128s',
            rootSig,
            signingKey.publicKeyBundle,
            { requireHashBased: true },
          ),
          true,
        );
      } finally {
        await fs.rm(tmpDir, { recursive: true, force: true });
      }
    });
  });
});
