import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import {
  publishConnector,
  signConnectorAttestation,
  verifyConnectorAttestation,
  certifyConnector,
  installConnector,
  verifyInstalledConnectorForExecution,
  generatePublisherKeypair,
  registerTrustedPublisherKey,
  revokePublisherKey,
  listTrustedPublisherKeys,
} from '../../src/connectors/wasm-marketplace.js';

// Minimal valid WASM binary exporting `add(i32, i32) -> i32`
const ADD_WASM = Buffer.from([
  0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01,
  0x7f, 0x03, 0x02, 0x01, 0x00, 0x07, 0x07, 0x01, 0x03, 0x61, 0x64, 0x64, 0x00, 0x00, 0x0a, 0x09,
  0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
]);

async function setupWorkspace() {
  const dir = await fsp.mkdtemp(path.join(os.tmpdir(), 'stateset-wasm-pqc-'));
  const wasmPath = path.join(dir, 'adder.wasm');
  await fsp.writeFile(wasmPath, ADD_WASM);
  return { dir, wasmPath };
}

describe('Initiative #8: Asymmetric Ed25519 + CNSA 2.0 ML-DSA-87 WASM Connector Signing & KRL', () => {
  it('signs, verifies with public key only, installs, and rejects revoked Ed25519 publisher keys', async () => {
    const { dir, wasmPath } = await setupWorkspace();
    try {
      const kp = generatePublisherKeypair({ algorithm: 'ed25519', keyId: 'acme-ed25519-v1' });
      await registerTrustedPublisherKey({
        connectorHome: dir,
        keyId: kp.keyId,
        publisher: 'acme-labs',
        algorithm: kp.algorithm,
        publicKey: kp.publicKey,
      });

      await publishConnector({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
        name: 'Acme Math Connector',
        description: 'Asymmetric Ed25519 signed connector for testing verification.',
        publisher: 'acme-labs',
        wasmPath,
        actions: [{ name: 'add', exportName: 'add', args: ['a', 'b'] }],
      });

      const signed = await signConnectorAttestation({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
        algorithm: 'ed25519',
        keyId: kp.keyId,
        signedBy: 'acme-labs',
        privateKey: kp.privateKey,
      });
      assert.equal(signed.verification.valid, true);
      assert.equal(signed.verification.algorithm, 'ed25519');
      assert.equal(signed.verification.checks.keyTrusted, true);

      // Operator verifies using ONLY the public key registry (no signingKey, no privateKey!)
      const verified = await verifyConnectorAttestation({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
      });
      assert.equal(verified.verification.valid, true);

      await certifyConnector({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
        assessor: 'security-team',
      });
      await installConnector({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
        verifyStrict: true,
        requireCertified: true,
      });

      const preExec = await verifyInstalledConnectorForExecution({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
        verifyStrict: true,
        requireCertified: true,
      });
      assert.equal(preExec.attestationVerification.valid, true);

      // Revoking the publisher key immediately blocks both catalog verification and execution
      await revokePublisherKey({
        connectorHome: dir,
        keyId: kp.keyId,
        reason: 'compromised_build_host',
        revokedBy: 'secops',
      });
      const afterRevoke = await verifyConnectorAttestation({
        connectorHome: dir,
        connectorId: 'acme-math',
        version: '1.0.0',
      });
      assert.equal(afterRevoke.verification.valid, false);
      assert.equal(afterRevoke.verification.reason, 'key_revoked');

      await assert.rejects(
        () =>
          verifyInstalledConnectorForExecution({
            connectorHome: dir,
            connectorId: 'acme-math',
            version: '1.0.0',
            verifyStrict: true,
            requireCertified: true,
          }),
        /attestation/i,
      );

      const listed = await listTrustedPublisherKeys({ connectorHome: dir, includeRevoked: false });
      assert.equal(listed.keys.length, 0);
    } finally {
      await fsp.rm(dir, { recursive: true, force: true });
    }
  });

  it('signs and verifies CNSA 2.0 hybrid Ed25519 + ML-DSA-87 (SHA-384) connector attestations', async () => {
    const { dir, wasmPath } = await setupWorkspace();
    try {
      const kp = generatePublisherKeypair({
        algorithm: 'ed25519+mldsa87',
        keyId: 'cnsa2-hybrid-2026',
      });
      await registerTrustedPublisherKey({
        connectorHome: dir,
        keyId: kp.keyId,
        publisher: 'stateset-pq-publisher',
        algorithm: 'ed25519+mldsa87',
        publicKey: kp.publicKey,
      });

      await publishConnector({
        connectorHome: dir,
        connectorId: 'pq-pricing',
        version: '2.0.0',
        name: 'CNSA 2.0 Pricing Connector',
        description: 'Post-quantum hybrid Ed25519 + ML-DSA-87 signed connector.',
        publisher: 'stateset-pq-publisher',
        wasmPath,
        actions: [{ name: 'add', exportName: 'add', args: ['a', 'b'] }],
      });

      const signed = await signConnectorAttestation({
        connectorHome: dir,
        connectorId: 'pq-pricing',
        version: '2.0.0',
        algorithm: 'ed25519+mldsa87',
        keyId: kp.keyId,
        signedBy: 'stateset-pq-publisher',
        privateKey: kp.privateKey,
      });
      assert.equal(signed.verification.valid, true);
      assert.equal(signed.verification.postQuantum, true);
      assert.equal(signed.connector.attestation.digestAlgorithm, 'sha384');
      assert.equal(signed.connector.attestation.payloadSha384.length, 96);

      // Untrusted connectorHome without registered public key MUST fail closed
      const untrusted = await verifyConnectorAttestation({
        connectorHome: dir,
        connectorId: 'pq-pricing',
        version: '2.0.0',
        trustedKeys: [],
      });
      assert.equal(untrusted.verification.valid, false);
      assert.equal(untrusted.verification.reason, 'untrusted_publisher_key');
    } finally {
      await fsp.rm(dir, { recursive: true, force: true });
    }
  });
});
