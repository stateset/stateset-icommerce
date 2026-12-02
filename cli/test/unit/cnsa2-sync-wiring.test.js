/**
 * cnsa-2.0 profile wiring through key generation and the outbox.
 *
 * The profile was validated in pqc.js but key generation and signing had no
 * branch for it, so both fell through to legacy Ed25519. These tests pin the
 * wiring: ML-DSA-87 / ML-KEM-1024 keys with no classical half, an ML-DSA-87
 * signature with an empty legacy field, and no classical fallback.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import {
  bufferToHex,
  hasNativeAgilePqcSupport,
  verifyAgileSigningPop,
  verifyEventSignatureAgile,
} from '../../src/sync/crypto.js';
import { AgentKeyManager } from '../../src/sync/keys.js';
import { Outbox } from '../../src/sync/outbox.js';
import {
  KEY_ALGORITHM_ED25519,
  KEY_ALGORITHM_ED25519_ML_DSA_87,
  KEY_ALGORITHM_ML_DSA_87,
  KEY_ALGORITHM_ML_KEM_1024,
  SECURITY_PROFILE_CNSA2,
  SIGNATURE_SCHEME_ML_DSA_87,
  assertEventMatchesSecurityProfile,
} from '../../src/sync/pqc.js';

const AGENT_ID = '550e8400-e29b-41d4-a716-446655440087';
const SIGNING_HASH = Buffer.alloc(32, 0x42);

// The profile methods only read `securityProfile` and the counters, so they
// can be exercised without opening a database.
function outboxFor(profile) {
  const outbox = Object.create(Outbox.prototype);
  outbox.securityProfile = profile;
  outbox._encryptionProfileCounts = {};
  outbox._signatureProfileCounts = {};
  return outbox;
}

async function withKeyManager(options, fn) {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'stateset-cnsa2-keys-'));
  try {
    return await fn(new AgentKeyManager(dir, options));
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
}

describe('cnsa-2.0 sync wiring', () => {
  it('generates ML-DSA-87 and ML-KEM-1024 keys with no classical half, at any pqcSecurityLevel', async (t) => {
    if (!hasNativeAgilePqcSupport()) {
      t.skip('native agile PQC support unavailable');
      return;
    }
    for (const pqcSecurityLevel of [undefined, 'level3', 'level5']) {
      await withKeyManager(
        { securityProfile: SECURITY_PROFILE_CNSA2, pqcSecurityLevel },
        async (manager) => {
          const signingKey = await manager.generateSigningKey(AGENT_ID);
          assert.equal(signingKey.keyAlgorithm, KEY_ALGORITHM_ML_DSA_87);
          assert.equal(signingKey.publicKeyBundle.pqSigningPublicKey.length, 2592);
          assert.equal(signingKey.publicKeyBundle.ed25519PublicKey, undefined);

          const encryptionKey = await manager.generateEncryptionKey(AGENT_ID);
          assert.equal(encryptionKey.keyAlgorithm, KEY_ALGORITHM_ML_KEM_1024);
          assert.equal(encryptionKey.publicKeyBundle.pqEncryptionPublicKey.length, 1568);
          assert.equal(encryptionKey.publicKeyBundle.x25519PublicKey, undefined);

          const exported = await manager.exportSigningPublicKey(AGENT_ID, signingKey.keyId);
          assert.equal(exported.keyAlgorithm, KEY_ALGORITHM_ML_DSA_87);
          assert.equal(
            verifyAgileSigningPop(
              'mldsa87',
              { pqSignature: exported.proofOfPossessionBundle.pqPop },
              { pqPublicKey: signingKey.publicKeyBundle.pqSigningPublicKey },
            ),
            true,
          );
        },
      );
    }
  });

  it('signs with ML-DSA-87 only and leaves the legacy signature field empty', async (t) => {
    if (!hasNativeAgilePqcSupport()) {
      t.skip('native agile PQC support unavailable');
      return;
    }
    await withKeyManager({ securityProfile: SECURITY_PROFILE_CNSA2 }, async (manager) => {
      const signingKey = await manager.generateSigningKey(AGENT_ID);
      const signed = outboxFor(SECURITY_PROFILE_CNSA2)._signEventForProfile(
        SIGNING_HASH,
        signingKey,
      );

      assert.equal(signed.agentSignatureScheme, SIGNATURE_SCHEME_ML_DSA_87);
      assert.equal(signed.agentSignature.length, 0);
      assert.equal(bufferToHex(signed.agentSignature), '0x');
      assert.deepEqual(Object.keys(signed.agentSignatureBundle), ['pqSignature']);

      const pqSignature = Buffer.from(signed.agentSignatureBundle.pqSignature.slice(2), 'hex');
      assert.equal(pqSignature.length, 4627);
      assert.equal(
        verifyEventSignatureAgile(
          'mldsa87',
          SIGNING_HASH,
          { pqSignature },
          { pqPublicKey: signingKey.publicKeyBundle.pqSigningPublicKey },
        ),
        true,
      );

      // The event as it is stored and pushed (hex strings) passes the profile.
      assert.doesNotThrow(() =>
        assertEventMatchesSecurityProfile(
          {
            agentSignature: bufferToHex(signed.agentSignature),
            agentSignatureScheme: signed.agentSignatureScheme,
            agentSignatureBundle: signed.agentSignatureBundle,
          },
          SECURITY_PROFILE_CNSA2,
        ),
      );
    });
  });

  it('refuses to sign with a classical or hybrid key instead of falling back', () => {
    const outbox = outboxFor(SECURITY_PROFILE_CNSA2);
    for (const keyAlgorithm of [
      KEY_ALGORITHM_ED25519,
      KEY_ALGORITHM_ED25519_ML_DSA_87,
      undefined,
    ]) {
      assert.throws(
        () =>
          outbox._signEventForProfile(SIGNING_HASH, {
            keyId: 1,
            keyAlgorithm,
            privateKey: Buffer.alloc(32, 7),
            privateKeyBundle: {
              ed25519PrivateKey: Buffer.alloc(32, 7),
              pqSeed: Buffer.alloc(32, 9),
            },
          }),
        /cnsa-2\.0 profile requires an ML-DSA-87 signing key/,
      );
    }
  });

  it('refuses encrypted payloads instead of wrapping with X25519', () => {
    const outbox = outboxFor(SECURITY_PROFILE_CNSA2);
    const aad = { payloadPlainHash: Buffer.alloc(32, 1) };
    assert.throws(
      () => outbox._encryptPayloadForProfile({ a: 1 }, aad, { keyId: 1 }, { encrypt: true }),
      /cnsa-2\.0 profile does not support encrypted payloads yet/,
    );
    // Plaintext events are unaffected.
    assert.equal(outbox._encryptPayloadForProfile({ a: 1 }, aad, { keyId: 1 }, {}).payloadKind, 0);
  });

  it('does not count a bare "0x" legacy signature as Ed25519 material', () => {
    const event = {
      agentSignature: '0x',
      agentSignatureScheme: SIGNATURE_SCHEME_ML_DSA_87,
      agentSignatureBundle: { ed25519Signature: '0x', pqSignature: '0x' + '02'.repeat(4627) },
    };
    assert.doesNotThrow(() => assertEventMatchesSecurityProfile(event, SECURITY_PROFILE_CNSA2));
  });
});
