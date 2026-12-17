#!/usr/bin/env node
/**
 * End-to-End CNSA 2.0 Strict Commerce Walkthrough (`STATESET_CNSA2_STRICT=1`)
 *
 * Demonstrates a complete post-quantum (NSA CNSA 2.0 Level 5) embedded commerce
 * lifecycle running 100% locally in a single SQLite database file:
 *   1. Embedded checkout (product, inventory, customer, cart -> order)
 *   2. Full 48-byte SHA-384 pure ML-DSA-87 (`mldsa87-sha384`) & hybrid
 *      (`ed25519+mldsa87-sha384`) state proof export + `cnsa2_strict` verification
 *   3. Fail-closed rejection of legacy 32-byte-truncated `mldsa87` under `cnsa2_strict`
 *   4. Cross-language golden pure-PQ 2-of-3 quorum verification (`quorum-state-proof-mldsa87-cnsa2-v1.json`)
 *   5. Full 48-byte SHA-384 PQ & hybrid kernel audit checkpoint minting, verification
 *      against `PqcCheckpointKeyRegistry` (native Rust + standalone `stateset-verify`),
 *      key revocation rejection, and classical Ed25519 rejection under `cnsa2_strict`
 *   6. Live NSA CNSA 2.0 CBOM score (`100/100 A+` under strict mode)
 *
 * Run from repo root:
 *   node examples/cnsa2-strict-commerce/demo.mjs
 *   node examples/cnsa2-strict-commerce/demo.mjs --self-test
 */

import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  buildCryptoInventory,
  verifyPqFinalityCheckpointOffline,
  verifyQuorumStateProofWithPolicy,
  verifySignedCheckpoint,
} from '../../cli/bin/stateset-verify.js';

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, '..', '..');
const require = createRequire(import.meta.url);
const selfTest = process.argv.includes('--self-test');

async function main() {
  process.env.STATESET_CNSA2_STRICT = '1';
  process.env.STATESET_SECURITY_PROFILE = 'cnsa-2.0';

  const {
    Commerce,
    KernelAudit,
    vesCnsa2DecryptPayload,
    vesCnsa2EncryptPayload,
    vesAgileGenerateRecipientKeypair,
  } = require(join(repoRoot, 'bindings', 'node'));
  assert.equal(
    typeof KernelAudit?.verifySignedCheckpointPqc,
    'function',
    'Native @stateset/embedded must be built with CNSA 2.0 exports (run: npm --prefix bindings/node run build:debug)',
  );

  const workDir = mkdtempSync(join(tmpdir(), 'stateset-cnsa2-strict-'));
  const dbPath = join(workDir, 'cnsa2-store.db');

  try {
    const commerce = new Commerce(dbPath);
    const audit = commerce.kernelAudit;

    // 1. Real embedded commerce checkout
    const product = await commerce.products.create({
      name: 'Quantum-Safe Hardware Key',
      description: 'FIPS 204 ML-DSA-87 signing module',
      variants: [{ sku: 'QKEY-L5', name: 'Level 5', price: 149.0 }],
    });
    await commerce.products.activate(product.id);
    await commerce.inventory.createItem({
      sku: 'QKEY-L5',
      name: 'Quantum-Safe Hardware Key',
      initialQuantity: 25,
    });
    const customer = await commerce.customers.create({
      email: 'ciso@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const cart = await commerce.carts.create({
      customerId: customer.id,
      customerEmail: customer.email,
      currency: 'USD',
    });
    await commerce.carts.addItem(cart.id, {
      productId: product.id,
      sku: 'QKEY-L5',
      name: 'Quantum-Safe Hardware Key',
      quantity: 2,
      unitPrice: 149.0,
      requiresShipping: true,
    });
    await commerce.carts.setShipping(cart.id, {
      shippingAddress: {
        firstName: 'Grace',
        lastName: 'Hopper',
        line1: '1 CNSA Way',
        city: 'Arlington',
        state: 'VA',
        postalCode: '22201',
        country: 'US',
        email: customer.email,
      },
      shippingMethod: 'standard',
      shippingAmount: 0,
    });
    await commerce.carts.reserveInventory(cart.id);
    await commerce.carts.setPayment(cart.id, {
      paymentMethod: 'credit_card',
      paymentToken: 'tok_cnsa2_demo',
    });
    await commerce.carts.recalculate(cart.id);
    await commerce.carts.beginCheckout(cart.id);
    await commerce.carts.markReadyForPayment(cart.id);
    const checkout = await commerce.carts.complete(cart.id);
    assert.ok(checkout?.orderId, 'checkout must create an order');

    // Deterministic demo seeds (NEVER hardcode seeds in production — load from HSM / KMS)
    const mldsaSeedHex = '42'.repeat(32);
    const edSeedHex = '24'.repeat(32);

    // 2. Full 48-byte SHA-384 pure ML-DSA-87 state proof -> PASS under cnsa2_strict
    const purePqEnv = JSON.parse(
      await audit.exportSignedStateProofMldsa87Sha384(
        'node:cnsa2-primary',
        mldsaSeedHex,
        'store:cnsa2-flagship',
      ),
    );
    assert.equal(purePqEnv.signed_state_proof.signature_algorithm, 'mldsa87-sha384');
    const purePqVerify = JSON.parse(
      await KernelAudit.verifySignedStateProofMldsa87WithPolicy(
        JSON.stringify(purePqEnv.signed_state_proof),
        purePqEnv.public_key_hex,
        'cnsa2_strict',
      ),
    );
    assert.equal(purePqVerify.valid, true, 'mldsa87-sha384 proof must pass cnsa2_strict');

    // 3. Full 48-byte SHA-384 hybrid Ed25519+ML-DSA-87 state proof -> PASS under cnsa2_strict
    const hybridEnv = JSON.parse(
      await audit.exportSignedStateProofHybridSha384(
        'node:cnsa2-hybrid',
        edSeedHex,
        mldsaSeedHex,
        'store:cnsa2-flagship',
      ),
    );
    assert.equal(hybridEnv.signed_state_proof.signature_algorithm, 'ed25519+mldsa87-sha384');
    const hybridVerify = JSON.parse(
      await KernelAudit.verifySignedStateProofHybridWithPolicy(
        JSON.stringify(hybridEnv.signed_state_proof),
        hybridEnv.ed25519_public_key_hex,
        hybridEnv.mldsa87_public_key_hex,
        'cnsa2_strict',
      ),
    );
    assert.equal(hybridVerify.valid, true, 'ed25519+mldsa87-sha384 proof must pass cnsa2_strict');

    // 4. Legacy 32-byte-truncated mldsa87 state proof -> REJECTED under cnsa2_strict
    const legacyEnv = JSON.parse(
      await audit.exportSignedStateProofMldsa87(
        'node:legacy-truncated',
        mldsaSeedHex,
        'store:cnsa2-flagship',
      ),
    );
    const legacyStrictCheck = JSON.parse(
      await KernelAudit.verifySignedStateProofMldsa87WithPolicy(
        JSON.stringify(legacyEnv.signed_state_proof),
        legacyEnv.public_key_hex,
        'cnsa2_strict',
      ),
    );
    assert.equal(
      legacyStrictCheck.valid,
      false,
      'legacy 32-byte truncated mldsa87 must fail closed under cnsa2_strict',
    );

    // 5. Golden pure-PQ 2-of-3 quorum verification (native Rust + standalone stateset-verify)
    const goldenPq = JSON.parse(
      readFileSync(
        join(repoRoot, 'bindings', 'test-vectors', 'quorum-state-proof-mldsa87-cnsa2-v1.json'),
        'utf8',
      ),
    );
    const nativeQuorum = JSON.parse(
      await KernelAudit.verifyQuorumStateProofWithPolicy(
        JSON.stringify(goldenPq.quorum_state_proof),
        JSON.stringify(goldenPq.trusted_pqc_keys),
        goldenPq.required_threshold,
        'cnsa2_strict',
      ),
    );
    assert.equal(nativeQuorum.valid, true);
    const cliQuorum = verifyQuorumStateProofWithPolicy(
      goldenPq.quorum_state_proof,
      goldenPq.trusted_pqc_keys,
      goldenPq.required_threshold,
      'cnsa2_strict',
    );
    assert.equal(cliQuorum.valid, true);

    // 6. Signed CNSA 2.0 kernel audit checkpoints (pure PQ + hybrid) + registry revocation
    const pqCpEnv = JSON.parse(
      await audit.signedCheckpointMldsa87Sha384('operator:cnsa2-prod', 'cnsa2-pq-k1', mldsaSeedHex),
    );
    const hybCpEnv = JSON.parse(
      await audit.signedCheckpointHybridSha384(
        'operator:cnsa2-prod',
        'cnsa2-hyb-k1',
        edSeedHex,
        mldsaSeedHex,
      ),
    );
    const registry = {
      version: '2.0',
      keys: {
        'cnsa2-pq-k1': {
          signer_id: 'operator:cnsa2-prod',
          algorithm: 'mldsa87-sha384',
          mldsa87_public_key_hex: pqCpEnv.public_key_hex,
          valid_from: '2020-01-01T00:00:00Z',
          valid_until: '2099-01-01T00:00:00Z',
          revoked: false,
        },
        'cnsa2-hyb-k1': {
          signer_id: 'operator:cnsa2-prod',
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
        'operator:cnsa2-prod',
        'cnsa2_strict',
      ),
      true,
    );
    assert.equal(
      verifySignedCheckpoint(
        pqCpEnv.signed_checkpoint,
        registry,
        'operator:cnsa2-prod',
        new Date().toISOString(),
        { securityPolicy: 'cnsa2_strict' },
      ),
      true,
      'standalone stateset-verify must agree with Rust on mldsa87-sha384 checkpoint',
    );
    assert.equal(
      verifySignedCheckpoint(
        hybCpEnv.signed_checkpoint,
        registry,
        'operator:cnsa2-prod',
        new Date().toISOString(),
        { securityPolicy: 'cnsa2_strict' },
      ),
      true,
      'standalone stateset-verify must agree with Rust on ed25519+mldsa87-sha384 checkpoint',
    );

    const revokedRegistry = structuredClone(registry);
    revokedRegistry.keys['cnsa2-pq-k1'].revoked = true;
    assert.equal(
      await KernelAudit.verifySignedCheckpointPqc(
        JSON.stringify(pqCpEnv.signed_checkpoint),
        JSON.stringify(revokedRegistry),
        'operator:cnsa2-prod',
        'cnsa2_strict',
      ),
      false,
      'revoked checkpoint key must fail closed',
    );

    // 7. Dual-family PQ hard finality (VES_PQ_FINALITY_SHA384_V1: ML-DSA-87 + SLH-DSA-SHA2-128s)
    const finalityVector = JSON.parse(
      readFileSync(
        join(repoRoot, 'bindings', 'test-vectors', 'pq-finality-dual-family-v1.json'),
        'utf8',
      ),
    );
    const finalityOk = verifyPqFinalityCheckpointOffline(
      finalityVector.checkpoint,
      finalityVector.policy,
    );
    assert.equal(finalityOk.finalized, true, finalityOk.errors.join('; '));
    assert.equal(finalityOk.checkpoint_sha384, finalityVector.expected_checkpoint_sha384);
    assert.deepEqual(finalityOk.verified_families, ['hash-based', 'module-lattice']);

    const latticeOnlyCp = structuredClone(finalityVector.checkpoint);
    latticeOnlyCp.attestations = [finalityVector.checkpoint.attestations[0]];
    const latticeOnlyCheck = verifyPqFinalityCheckpointOffline(
      latticeOnlyCp,
      finalityVector.policy,
    );
    assert.equal(
      latticeOnlyCheck.finalized,
      false,
      'lattice-only PQ finality quorum must fail closed when dual-family diversity is required',
    );

    // 7b. Durable PQ finality anchoring in SQLite via KernelAudit
    const anchoredRes = JSON.parse(
      await audit.anchorPqFinalityCheckpoint(
        JSON.stringify(finalityVector.checkpoint),
        JSON.stringify(finalityVector.policy),
        finalityVector.expected_checkpoint_sha384,
        true,
      ),
    );
    assert.equal(anchoredRes.anchored, true);
    assert.equal(anchoredRes.idempotent_replay, false);
    const anchoredList = JSON.parse(await audit.listPqFinalityCheckpoints(10));
    assert.equal(anchoredList.finalized_epoch, 1);
    assert.equal(anchoredList.finalized_sequence, 100);

    // 8. CNSA 2.0 Level 5 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM confidential payload vector + roundtrip
    const kemVector = JSON.parse(
      readFileSync(
        join(repoRoot, 'bindings', 'test-vectors', 'cnsa2-mlkem1024-payload-v1.json'),
        'utf8',
      ),
    );
    const kemDecrypted = JSON.parse(
      vesCnsa2DecryptPayload(
        JSON.stringify(kemVector.payload_encrypted),
        Buffer.from(kemVector.expected_payload_aad_hex, 'hex'),
        kemVector.recipient.kid,
        { algorithm: 'mlkem1024', pqSeed: Buffer.from(kemVector.recipient.pq_seed_hex, 'hex') },
        Buffer.from(kemVector.expected_payload_plain_hash_hex, 'hex'),
      ),
    );
    assert.deepEqual(kemDecrypted, kemVector.plaintext_payload);
    const liveKemKp = vesAgileGenerateRecipientKeypair(31, 'mlkem1024');
    const liveEnc = vesCnsa2EncryptPayload(
      JSON.stringify({ order_id: checkout.orderId, currency: 'USD', profile: 'cnsa-2.0' }),
      {
        vesVersion: 1,
        tenantId: kemVector.aad_params.tenant_id,
        storeId: kemVector.aad_params.store_id,
        eventId: kemVector.aad_params.event_id,
        sourceAgentId: kemVector.aad_params.source_agent_id,
        agentKeyId: 1,
        entityType: 'order',
        entityId: checkout.orderId,
        eventType: 'order.created',
        createdAt: '2026-12-17T00:00:00Z',
        payloadPlainHash: Buffer.alloc(32, 0),
      },
      [{ kid: 31, algorithm: 'mlkem1024', pqPublicKey: liveKemKp.pqPublicKey }],
    );
    const liveEnv = JSON.parse(liveEnc.payloadEncryptedJson);
    assert.equal(liveEnv.profile, 'cnsa-2.0');
    assert.equal(liveEnv.hpke.kem, 'mlkem1024');
    assert.equal(liveEnv.hpke.kdf, 'HKDF-SHA384');

    // 9. Live CNSA 2.0 strict CBOM score
    const cbom = buildCryptoInventory({ rootDir: repoRoot, cnsa2Strict: true });
    assert.equal(cbom.summary.score, 100);
    assert.equal(cbom.summary.grade, 'A+');
    assert.equal(cbom.summary.openCnsa2Gaps, 0);

    const summary = {
      ok: true,
      profile: 'cnsa-2.0',
      orderId: checkout.orderId,
      stateProofs: {
        purePqValid: purePqVerify.valid,
        hybridValid: hybridVerify.valid,
        legacyTruncatedRejected: !legacyStrictCheck.valid,
        merkleRootSha384: purePqVerify.actual_root,
      },
      goldenPqQuorum: {
        valid: nativeQuorum.valid && cliQuorum.valid,
        validSigners: nativeQuorum.valid_signers,
      },
      signedCheckpoints: {
        mldsa87Sha384Valid: true,
        hybridSha384Valid: true,
        revokedKeyRejected: true,
      },
      pqHardFinality: {
        finalized: finalityOk.finalized,
        anchoredEpoch: anchoredList.finalized_epoch,
        anchoredSequence: anchoredList.finalized_sequence,
        verifiedFamilies: finalityOk.verified_families,
        verifiedWitnesses: finalityOk.verified_witnesses,
        latticeOnlyRejected: !latticeOnlyCheck.finalized,
        checkpointSha384: finalityOk.checkpoint_sha384,
      },
      mlKem1024Confidentiality: {
        goldenVectorVerified: true,
        liveOrderEncrypted: true,
        kem: liveEnv.hpke.kem,
        kdf: liveEnv.hpke.kdf,
        aead: liveEnv.hpke.aead,
      },
      cbom: {
        score: cbom.summary.score,
        grade: cbom.summary.grade,
        cnsa2Complete: `${cbom.summary.cnsa2Complete}/${cbom.summary.totalSurfaces}`,
      },
    };

    if (selfTest) {
      console.log(JSON.stringify(summary, null, 2));
    } else {
      console.log('StateSet iCommerce — CNSA 2.0 Strict Mode End-to-End Walkthrough');
      console.log(`  Order completed:              ${summary.orderId}`);
      console.log(`  mldsa87-sha384 state proof:   PASS (root=${summary.stateProofs.merkleRootSha384.slice(0, 24)}…)`);
      console.log('  ed25519+mldsa87-sha384 proof: PASS');
      console.log('  Legacy truncated mldsa87:     REJECTED under cnsa2_strict (fail closed)');
      console.log(`  Golden 2-of-3 PQ quorum:      PASS (${summary.goldenPqQuorum.validSigners.join(', ')})`);
      console.log('  PQ & hybrid audit checkpoint: PASS (revoked key rejected)');
      console.log(`  Dual-family PQ hard finality: PASS (${summary.pqHardFinality.verifiedFamilies.join(' + ')}; anchored epoch #${summary.pqHardFinality.anchoredEpoch}; lattice-only rejected)`);
      console.log(`  ML-KEM-1024 confidentiality:  PASS (${summary.mlKem1024Confidentiality.kem} + ${summary.mlKem1024Confidentiality.kdf} + ${summary.mlKem1024Confidentiality.aead})`);
      console.log(`  Live CBOM (strict):           ${summary.cbom.score}/100 (${summary.cbom.grade}, ${summary.cbom.cnsa2Complete} complete)`);
    }
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
