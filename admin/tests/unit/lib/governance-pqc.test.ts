// @vitest-environment node

import fs from 'node:fs';
import path from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  computePqFinalityDigestSha384Admin,
  computeVesPayloadAadHexAdmin,
  getGovernancePqcPosture,
  verifyCnsa2PayloadOfflineAdmin,
  verifyPqFinalityOfflineAdmin,
  verifySignedCheckpointOfflineAdmin,
  verifyStateProofOfflineAdmin,
} from '@/lib/governance-pqc';

const VECTORS_DIR = path.resolve(process.cwd(), '..', 'bindings', 'test-vectors');

function readVector(filename: string): string {
  return fs.readFileSync(path.join(VECTORS_DIR, filename), 'utf8');
}

afterEach(() => {
  vi.unstubAllEnvs();
});

describe('governance-pqc offline verifier & CNSA 2.0 posture', () => {
  it('reflects STATESET_SECURITY_PROFILE=cnsa-2.0 in live PQC posture', () => {
    vi.stubEnv('STATESET_SECURITY_PROFILE', '');
    vi.stubEnv('STATESET_KERNEL_CNSA2_STRICT', '');
    vi.stubEnv('STATESET_CNSA2_STRICT', '');
    const agile = getGovernancePqcPosture();
    expect(agile.strictMode).toBe(false);
    expect(agile.defaultPolicy).toBe('legacy_compatible');
    expect(agile.postQuantumAvailable).toBe(true);
    expect(agile.hashAlgorithm).toBe('sha384-jcs-v1');

    vi.stubEnv('STATESET_SECURITY_PROFILE', 'cnsa-2.0');
    const strict = getGovernancePqcPosture();
    expect(strict.strictMode).toBe(true);
    expect(strict.defaultPolicy).toBe('cnsa2_strict');
    expect(strict.signatureSuites).toEqual(['mldsa87-sha384', 'ed25519+mldsa87-sha384']);
  });

  it('verifies the unsigned CNSA 2.0 SHA-384 golden vector and rejects tamper or unbalanced GL', () => {
    const raw = readVector('state-proof-cnsa2-v1.json');
    const ok = verifyStateProofOfflineAdmin({ documentJson: raw });
    expect(ok.mode).toBe('unsigned');
    expect(ok.valid).toBe(true);
    expect(ok.actualRoot).toHaveLength(96);
    expect(ok.errors).toEqual([]);

    const tampered = JSON.parse(raw) as {
      leaves: Array<{ domain: string; summary: Record<string, unknown> }>;
    };
    const inv = tampered.leaves.find((l) => l.domain === 'inventory_on_hand');
    expect(inv).toBeDefined();
    inv!.summary = { on_hand_by_sku: { 'TEE-BLK-M': '9999' } };
    const bad = verifyStateProofOfflineAdmin({ documentJson: JSON.stringify(tampered) });
    expect(bad.valid).toBe(false);
    expect(bad.errors.some((e) => e.includes('checksum mismatch'))).toBe(true);
  });

  it('verifies classical Ed25519 signed & quorum vectors under legacy_compatible and rejects them under cnsa2_strict', () => {
    const signedRaw = readVector('signed-state-proof-ed25519-v1.json');
    const signedOk = verifyStateProofOfflineAdmin({
      documentJson: signedRaw,
      securityPolicy: 'legacy_compatible',
    });
    expect(signedOk.mode).toBe('signed');
    expect(signedOk.valid).toBe(true);
    expect(signedOk.signerId).toBe('operator:conformance-node-1');

    const signedStrict = verifyStateProofOfflineAdmin({
      documentJson: signedRaw,
      securityPolicy: 'cnsa2_strict',
    });
    expect(signedStrict.valid).toBe(false);
    expect(signedStrict.errors.some((e) => e.includes('violates security policy'))).toBe(true);

    const quorumRaw = readVector('quorum-state-proof-ed25519-v1.json');
    const quorumOk = verifyStateProofOfflineAdmin({
      documentJson: quorumRaw,
      securityPolicy: 'legacy_compatible',
    });
    expect(quorumOk.mode).toBe('quorum');
    expect(quorumOk.valid).toBe(true);
    expect(quorumOk.validSigners).toEqual([
      'cfo@stateset.example',
      'auditor@stateset.example',
    ]);

    const quorumStrict = verifyStateProofOfflineAdmin({
      documentJson: quorumRaw,
      securityPolicy: 'cnsa2_strict',
    });
    expect(quorumStrict.valid).toBe(false);
  });

  it('verifies the golden CNSA 2.0 pure ML-DSA-87 SHA-384 2-of-3 quorum vector under cnsa2_strict and rejects tamper', () => {
    const pqRaw = readVector('quorum-state-proof-mldsa87-cnsa2-v1.json');
    const parsed = JSON.parse(pqRaw) as {
      quorum_state_proof: {
        proof: Record<string, unknown>;
        signatures: Array<{
          signer_id: string;
          signature_algorithm: string;
          signature_hex: string;
          signed_at: string;
        }>;
        threshold: number;
      };
      trusted_pqc_keys: Record<string, { algorithm: string; public_key_hex: string }>;
      required_threshold: number;
    };

    // 1. Direct golden conformance vector paste under cnsa2_strict
    const direct = verifyStateProofOfflineAdmin({
      documentJson: pqRaw,
      securityPolicy: 'cnsa2_strict',
    });
    expect(direct.mode).toBe('quorum');
    expect(direct.valid).toBe(true);
    expect(direct.securityPolicy).toBe('cnsa2_strict');
    expect(direct.validSigners).toEqual([
      'cfo@stateset.example',
      'auditor@stateset.example',
    ]);

    // 2. Separate quorum_state_proof + explicit trustedKeysJson + threshold
    const split = verifyStateProofOfflineAdmin({
      documentJson: JSON.stringify(parsed.quorum_state_proof),
      trustedKeysJson: JSON.stringify(parsed.trusted_pqc_keys),
      requiredThreshold: 2,
      securityPolicy: 'cnsa2_strict',
    });
    expect(split.valid).toBe(true);

    // 3. Single-signer mldsa87-sha384 extracted from the golden vector
    const cfoSig = parsed.quorum_state_proof.signatures[0];
    const single = verifyStateProofOfflineAdmin({
      documentJson: JSON.stringify({
        proof: parsed.quorum_state_proof.proof,
        signer_id: cfoSig.signer_id,
        signature_algorithm: cfoSig.signature_algorithm,
        signature_hex: cfoSig.signature_hex,
        signed_at: cfoSig.signed_at,
      }),
      trustedKeysJson: parsed.trusted_pqc_keys[cfoSig.signer_id].public_key_hex,
      securityPolicy: 'cnsa2_strict',
    });
    expect(single.mode).toBe('signed');
    expect(single.valid).toBe(true);
    expect(single.signerId).toBe('cfo@stateset.example');

    // 4. Tampered ML-DSA-87 signature must fail closed
    const tampered = structuredClone(parsed.quorum_state_proof);
    const origHex = tampered.signatures[0].signature_hex;
    tampered.signatures[0].signature_hex = `${origHex.startsWith('00') ? 'ff' : '00'}${origHex.slice(2)}`;
    const failed = verifyStateProofOfflineAdmin({
      documentJson: JSON.stringify(tampered),
      trustedKeysJson: JSON.stringify(parsed.trusted_pqc_keys),
      requiredThreshold: 2,
      securityPolicy: 'cnsa2_strict',
    });
    expect(failed.valid).toBe(false);
    expect(failed.validSigners).toEqual(['auditor@stateset.example']);
  });

  it('verifies classical signed audit checkpoints under legacy_compatible and rejects them under cnsa2_strict', async () => {
    const bundleVectors = JSON.parse(readVector('audit-bundle-v1.json')) as {
      signed_checkpoint: {
        cases: Array<{
          expected: string;
          signed_checkpoint: Record<string, unknown>;
          registry: Record<string, unknown>;
          required_signer: string;
          verify_at: string;
        }>;
      };
    };
    const validCase = bundleVectors.signed_checkpoint.cases.find((c) => c.expected === 'valid');
    expect(validCase).toBeDefined();

    const legacyOk = await verifySignedCheckpointOfflineAdmin({
      signedCheckpointJson: JSON.stringify(validCase!.signed_checkpoint),
      registryJson: JSON.stringify(validCase!.registry),
      requiredSigner: validCase!.required_signer,
      verifyAt: validCase!.verify_at,
      securityPolicy: 'legacy_compatible',
    });
    expect(legacyOk.valid).toBe(true);
    expect(legacyOk.algorithm).toBe('ed25519');

    const strictRejected = await verifySignedCheckpointOfflineAdmin({
      signedCheckpointJson: JSON.stringify(validCase!.signed_checkpoint),
      registryJson: JSON.stringify(validCase!.registry),
      requiredSigner: validCase!.required_signer,
      verifyAt: validCase!.verify_at,
      securityPolicy: 'cnsa2_strict',
    });
    expect(strictRejected.valid).toBe(false);
    expect(strictRejected.error).toMatch(/violates security policy/i);
  });

  it('verifies the golden dual-family PQ hard finality vector and rejects tamper or single-family quorum', () => {
    const raw = readVector('pq-finality-dual-family-v1.json');
    const parsed = JSON.parse(raw) as {
      expected_checkpoint_sha384: string;
      policy: Record<string, unknown>;
      checkpoint: {
        end_sequence: number;
        attestations: Array<Record<string, unknown>>;
      };
    };

    // 1. Byte-identical SHA-384 checkpoint digest
    const digestHex = computePqFinalityDigestSha384Admin(
      parsed.checkpoint as unknown as Record<string, unknown>,
    ).toString('hex');
    expect(digestHex).toBe(parsed.expected_checkpoint_sha384);

    // 2. Direct conformance envelope verifies finalized under dual-family quorum
    const ok = verifyPqFinalityOfflineAdmin({
      checkpointJson: raw,
      enforceStrictDualFamily: true,
    });
    expect(ok.finalized).toBe(true);
    expect(ok.checkpointSha384).toBe(parsed.expected_checkpoint_sha384);
    expect(ok.epoch).toBe(1);
    expect(ok.startSequence).toBe(1);
    expect(ok.endSequence).toBe(100);
    expect(ok.verifiedFamilies).toEqual(['hash-based', 'module-lattice']);
    expect(ok.verifiedWitnesses).toEqual(['witness:hash-slh-dsa', 'witness:lattice-primary']);
    expect(ok.errors).toEqual([]);

    // 3. Separate checkpoint + policy JSON inputs also verify
    const split = verifyPqFinalityOfflineAdmin({
      checkpointJson: JSON.stringify(parsed.checkpoint),
      policyJson: JSON.stringify(parsed.policy),
      enforceStrictDualFamily: true,
    });
    expect(split.finalized).toBe(true);

    // 4. Lattice-only attestation fails closed under require_dual_family
    const latticeOnly = structuredClone(parsed);
    latticeOnly.checkpoint.attestations = [parsed.checkpoint.attestations[0]];
    const latticeRes = verifyPqFinalityOfflineAdmin({
      checkpointJson: JSON.stringify(latticeOnly),
      enforceStrictDualFamily: true,
    });
    expect(latticeRes.finalized).toBe(false);
    expect(latticeRes.verifiedFamilies).toEqual(['module-lattice']);
    expect(latticeRes.errors.some((e) => e.includes('Dual-family'))).toBe(true);

    // 5. Tampering end_sequence fails closed
    const tampered = structuredClone(parsed);
    tampered.checkpoint.end_sequence = 101;
    const tamperedRes = verifyPqFinalityOfflineAdmin({
      checkpointJson: JSON.stringify(tampered),
      enforceStrictDualFamily: true,
    });
    expect(tamperedRes.finalized).toBe(false);
    expect(tamperedRes.verifiedWitnesses).toEqual([]);

    // 6. Strict mode rejects policy.require_dual_family = false
    const nonDual = structuredClone(parsed);
    nonDual.policy.require_dual_family = false;
    const nonDualRes = verifyPqFinalityOfflineAdmin({
      checkpointJson: JSON.stringify(nonDual),
      enforceStrictDualFamily: true,
    });
    expect(nonDualRes.finalized).toBe(false);
    expect(nonDualRes.errors.some((e) => e.includes('require_dual_family'))).toBe(true);
  });

  it('verifies and decrypts the golden CNSA 2.0 ML-KEM-1024 payload vector and rejects downgrades', () => {
    const raw = readVector('cnsa2-mlkem1024-payload-v1.json');
    const parsed = JSON.parse(raw) as {
      aad_params: Record<string, unknown>;
      expected_payload_plain_hash_hex: string;
      expected_payload_aad_hex: string;
      payload_encrypted: {
        hpke: { kdf: string };
        recipients: Array<Record<string, unknown>>;
      };
    };

    const aadHex = computeVesPayloadAadHexAdmin(
      parsed.aad_params,
      parsed.expected_payload_plain_hash_hex,
    );
    expect(aadHex).toBe(parsed.expected_payload_aad_hex);

    const ok = verifyCnsa2PayloadOfflineAdmin({ documentJson: raw });
    expect(ok.valid).toBe(true);
    expect(ok.profile).toBe('cnsa-2.0');
    expect(ok.kem).toBe('mlkem1024');
    expect(ok.kdf).toBe('HKDF-SHA384');
    expect(ok.aead).toBe('AES-256-GCM');
    expect(ok.recipientCount).toBe(1);
    expect(ok.decrypted).toBe(true);
    expect(['native', 'wasm']).toContain(ok.verifierEngine);
    expect(ok.aadHex).toBe(parsed.expected_payload_aad_hex);
    expect(ok.errors).toEqual([]);

    // Tampered AAD must fail closed
    const tamperedAad = structuredClone(parsed);
    tamperedAad.aad_params.entity_id = 'ord-cnsa2-tampered';
    const badAad = verifyCnsa2PayloadOfflineAdmin({ documentJson: JSON.stringify(tamperedAad) });
    expect(badAad.valid).toBe(false);
    expect(badAad.errors.some((e) => e.includes('expected_payload_aad_hex mismatch'))).toBe(true);

    // KDF downgrade to HKDF-SHA256 must fail closed
    const downgradedKdf = structuredClone(parsed);
    downgradedKdf.payload_encrypted.hpke.kdf = 'HKDF-SHA256';
    const badKdf = verifyCnsa2PayloadOfflineAdmin({ documentJson: JSON.stringify(downgradedKdf) });
    expect(badKdf.valid).toBe(false);
    expect(badKdf.errors.some((e) => e.includes('HKDF-SHA384'))).toBe(true);

    // Classical X25519 share under cnsa-2.0 must fail closed
    const hybridShare = structuredClone(parsed);
    hybridShare.payload_encrypted.recipients[0].ephemeral_x25519_pk = 'aa'.repeat(32);
    const badHybrid = verifyCnsa2PayloadOfflineAdmin({
      documentJson: JSON.stringify(hybridShare),
    });
    expect(badHybrid.valid).toBe(false);
    expect(badHybrid.errors.some((e) => e.includes('forbidden classical X25519'))).toBe(true);
  });
});
