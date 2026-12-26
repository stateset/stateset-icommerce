import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import {
  computeStateProofLeafSha384,
  computeStateProofMerkleRootSha384,
  runVerifyCli,
  signStateProofQuorumEd25519,
  verifyQuorumStateProofOffline,
  verifyQuorumStateProofWithPolicy,
  verifySignedStateProofOffline,
  verifySignedStateProofWithPolicy,
  verifyStateProofOffline,
} from '../../bin/stateset-verify.js';
import { handleOpsRoutes } from '../../src/server/routes/ops.js';
import { auditTools } from '../../src/tools/audit.js';

// The shared vectors are found from this file, so the suite also passes from
// `cli/`, where `npm test` and CI run it.
const REPO_ROOT = path.resolve(import.meta.dirname, '../../..');

function makeValidProof() {
  const leaves = [
    {
      domain: 'gl_trial_balance',
      record_count: 4,
      summary: { total_debits: '250.00', total_credits: '250.00' },
    },
    {
      domain: 'inventory_on_hand',
      record_count: 2,
      summary: { on_hand_by_sku: { 'SKU-1': '40', 'SKU-2': '12' } },
    },
    {
      domain: 'orders_ledger',
      record_count: 3,
      summary: { totals_by_currency: { USD: '250.00' } },
    },
  ].map((leaf) => ({
    ...leaf,
    checksum_sha384: computeStateProofLeafSha384(leaf.domain, leaf.record_count, leaf.summary),
  }));

  return {
    schema_version: 'stateset.state_proof.v1',
    hash_algorithm: 'sha384-jcs-v1',
    store_id: 'store:prod',
    generated_at: new Date().toISOString(),
    audit_chain_head: 'a'.repeat(96),
    audit_chain_entries: 10,
    audit_chain_valid: true,
    leaves,
    merkle_root_sha384: computeStateProofMerkleRootSha384(leaves),
  };
}

describe('stateset-verify --verify-state-proof (offline CNSA 2.0 SHA-384 Merkle verifier)', () => {
  it('verifies a valid state proof offline via API and CLI and rejects tampered or unbalanced proofs', () => {
    const proof = makeValidProof();
    const ok = verifyStateProofOffline(proof);
    assert.equal(ok.valid, true);
    assert.equal(ok.actual_root.length, 96);

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-state-proof-'));
    try {
      const validFile = path.join(tmpDir, 'valid-proof.json');
      fs.writeFileSync(validFile, JSON.stringify(proof, null, 2));

      const cliOk = runVerifyCli(['--verify-state-proof', validFile, '--json']);
      assert.equal(cliOk.exitCode, 0);
      assert.equal(JSON.parse(cliOk.stdout).valid, true);

      // Tamper with inventory quantity
      const tampered = structuredClone(proof);
      tampered.leaves[1].summary.on_hand_by_sku['SKU-1'] = '9999';
      const tamperedFile = path.join(tmpDir, 'tampered-proof.json');
      fs.writeFileSync(tamperedFile, JSON.stringify(tampered, null, 2));

      const cliTampered = runVerifyCli(['--verify-state-proof', tamperedFile, '--json']);
      assert.equal(cliTampered.exitCode, 1);
      const tamperedReport = JSON.parse(cliTampered.stdout);
      assert.equal(tamperedReport.valid, false);
      assert.ok(tamperedReport.errors.some((e) => e.includes('checksum mismatch')));

      // Unbalanced GL even with recomputed hashes must fail closed
      const unbalanced = structuredClone(proof);
      unbalanced.leaves[0].summary = { total_debits: '250.00', total_credits: '200.00' };
      unbalanced.leaves[0].checksum_sha384 = computeStateProofLeafSha384(
        'gl_trial_balance',
        4,
        unbalanced.leaves[0].summary,
      );
      unbalanced.merkle_root_sha384 = computeStateProofMerkleRootSha384(unbalanced.leaves);
      const unbalancedCheck = verifyStateProofOffline(unbalanced);
      assert.equal(unbalancedCheck.valid, false);
      assert.ok(unbalancedCheck.errors.some((e) => e.includes('out of balance')));
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('exports a live offline-verifiable SHA-384 state proof via GET /api/ops/state-proof', async () => {
    const responses = [];
    const ctx = {
      meta: { serverName: 'store:flagship-nyc' },
      commerce: {
        orders: {
          list: async () => [
            { id: 'ord-1', currency: 'USD', totalAmount: '120.00' },
            { id: 'ord-2', currency: 'USD', totalAmount: '80.50' },
          ],
        },
        inventory: {
          list: async () => [{ sku: 'TEE-BLK-M', onHand: 42 }],
        },
      },
      safeCommerceList: async (fn) => (await fn()) || [],
      requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
      sendJson: (_res, status, payload) => responses.push({ status, payload }),
    };

    const handled = await handleOpsRoutes(
      {},
      {},
      '/api/ops/state-proof',
      'GET',
      new URL('http://localhost/api/ops/state-proof'),
      ctx,
    );
    assert.equal(handled, true);
    assert.equal(responses[0].status, 200);
    const proof = responses[0].payload;
    assert.equal(proof.schema_version, 'stateset.state_proof.v1');
    assert.equal(proof.hash_algorithm, 'sha384-jcs-v1');
    assert.equal(proof.leaves.length, 4);
    const check = verifyStateProofOffline(proof);
    assert.equal(check.valid, true, `unexpected errors: ${check.errors.join(', ')}`);
  });

  it('verifies the shared cross-language Rust/Node golden conformance vector', () => {
    const vectorPath = path.resolve(REPO_ROOT, 'bindings/test-vectors/state-proof-cnsa2-v1.json');
    const cliRes = runVerifyCli(['--verify-state-proof', vectorPath, '--json']);
    assert.equal(cliRes.exitCode, 0, cliRes.stderr || cliRes.stdout);
    const parsed = JSON.parse(cliRes.stdout);
    assert.equal(parsed.valid, true);
    assert.equal(parsed.actual_root.length, 96);
  });

  it('returns unified CNSA 2.0, VES sync, federation, and swarm posture via GET /api/ops/fleet/summary', async () => {
    const responses = [];
    const ctx = {
      allowApply: false,
      meta: { serverName: 'store:fleet-hq', version: '2.9.0' },
      federation: { orgId: 'org:hq', orgName: 'HQ Inc.', securityProfile: 'cnsa-2.0' },
      requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
      sendJson: (_res, status, payload) => responses.push({ status, payload }),
    };
    const handled = await handleOpsRoutes(
      {},
      {},
      '/api/ops/fleet/summary',
      'GET',
      new URL('http://localhost/api/ops/fleet/summary'),
      ctx,
    );
    assert.equal(handled, true);
    assert.equal(responses[0].status, 200);
    assert.equal(responses[0].payload.write_mode, 'preview');
    assert.equal(responses[0].payload.b2b_federation.org_id, 'org:hq');
    assert.equal(responses[0].payload.autonomous_swarm.playbooks.length, 4);
  });

  it('verifies the shared Rust/Node Ed25519 SignedStateProof vector offline and rejects wrong key or tamper', () => {
    const vectorPath = path.resolve(
      REPO_ROOT,
      'bindings/test-vectors/signed-state-proof-ed25519-v1.json',
    );
    const vector = JSON.parse(fs.readFileSync(vectorPath, 'utf8'));
    const ok = verifySignedStateProofOffline(vector.signed_state_proof, vector.public_key_hex);
    assert.equal(ok.valid, true, `unexpected errors: ${ok.errors.join(', ')}`);
    assert.equal(ok.signer_id, 'operator:conformance-node-1');

    // Wrong public key must fail
    const badKey = '00'.repeat(32);
    const badKeyRes = verifySignedStateProofOffline(vector.signed_state_proof, badKey);
    assert.equal(badKeyRes.valid, false);
    assert.ok(badKeyRes.errors.some((e) => e.includes('signature verification failed')));

    // CLI --verify-signed-state-proof --pubkey
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-signed-proof-'));
    try {
      const signedFile = path.join(tmpDir, 'signed-proof.json');
      fs.writeFileSync(signedFile, JSON.stringify(vector.signed_state_proof, null, 2));

      const cliOk = runVerifyCli([
        '--verify-signed-state-proof',
        signedFile,
        '--pubkey',
        vector.public_key_hex,
        '--json',
      ]);
      assert.equal(cliOk.exitCode, 0, cliOk.stderr || cliOk.stdout);
      assert.equal(JSON.parse(cliOk.stdout).valid, true);

      // Tampered signer_id must fail
      const tampered = structuredClone(vector.signed_state_proof);
      tampered.signer_id = 'operator:evil-node';
      const tamperedFile = path.join(tmpDir, 'tampered-signed.json');
      fs.writeFileSync(tamperedFile, JSON.stringify(tampered, null, 2));
      const cliBad = runVerifyCli([
        '--verify-signed-state-proof',
        tamperedFile,
        '--pubkey',
        vector.public_key_hex,
        '--json',
      ]);
      assert.equal(cliBad.exitCode, 1);
      assert.equal(JSON.parse(cliBad.stdout).valid, false);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('exports an Ed25519-signed state proof via GET /api/ops/state-proof?sign=true and fails closed without a key', async () => {
    const makeCtx = (extra = {}) => ({
      meta: { serverName: 'store:signed-hq' },
      commerce: {
        orders: { list: async () => [{ id: 'ord-1', currency: 'USD', totalAmount: '75.00' }] },
        inventory: { list: async () => [{ sku: 'MUG-1', onHand: 10 }] },
      },
      safeCommerceList: async (fn) => (await fn()) || [],
      requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
      ...extra,
    });

    // Fail closed when no signing seed is configured
    const unconfigured = [];
    await handleOpsRoutes(
      {},
      {},
      '/api/ops/state-proof',
      'GET',
      new URL('http://localhost/api/ops/state-proof?sign=true'),
      makeCtx({ sendJson: (_res, status, payload) => unconfigured.push({ status, payload }) }),
    );
    assert.equal(unconfigured[0].status, 400);
    assert.match(unconfigured[0].payload.error, /STATESET_STATE_PROOF_SIGNING_KEY_HEX/);

    // Signed export verifies cleanly offline
    const signedRes = [];
    await handleOpsRoutes(
      {},
      {},
      '/api/ops/state-proof',
      'GET',
      new URL('http://localhost/api/ops/state-proof?sign=true'),
      makeCtx({
        stateProofSigningKeyHex: '42'.repeat(32),
        stateProofSignerId: 'operator:signed-hq',
        sendJson: (_res, status, payload) => signedRes.push({ status, payload }),
      }),
    );
    assert.equal(signedRes[0].status, 200);
    const { public_key_hex, signed_state_proof } = signedRes[0].payload;
    assert.equal(public_key_hex.length, 64);
    const check = verifySignedStateProofOffline(signed_state_proof, public_key_hex);
    assert.equal(check.valid, true, `unexpected errors: ${check.errors.join(', ')}`);
    assert.equal(check.signer_id, 'operator:signed-hq');
  });

  it('verifies M-of-N Ed25519 quorum state proofs offline via API and CLI and rejects duplicates or insufficient signers', () => {
    const proof = makeValidProof();
    const { public_keys, quorum_state_proof } = signStateProofQuorumEd25519(proof, 2, [
      { signer_id: 'cfo@corp', signing_key_seed_hex: '11'.repeat(32) },
      { signer_id: 'auditor@big4', signing_key_seed_hex: '22'.repeat(32) },
    ]);

    const ok = verifyQuorumStateProofOffline(quorum_state_proof, public_keys, 2);
    assert.equal(ok.valid, true, `unexpected errors: ${ok.errors.join(', ')}`);
    assert.deepEqual(ok.valid_signers, ['cfo@corp', 'auditor@big4']);

    // Requiring 3-of-3 fails
    const short = verifyQuorumStateProofOffline(quorum_state_proof, public_keys, 3);
    assert.equal(short.valid, false);
    assert.ok(short.errors.some((e) => e.includes('quorum not met')));

    // Duplicate signer attack fails
    const dup = structuredClone(quorum_state_proof);
    dup.signatures[1] = structuredClone(dup.signatures[0]);
    const dupCheck = verifyQuorumStateProofOffline(dup, public_keys, 2);
    assert.equal(dupCheck.valid, false);
    assert.ok(dupCheck.errors.some((e) => e.includes('duplicate signer')));

    // CLI --verify-quorum-state-proof --pubkeys --threshold
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-quorum-proof-'));
    try {
      const qFile = path.join(tmpDir, 'quorum.json');
      fs.writeFileSync(qFile, JSON.stringify(quorum_state_proof, null, 2));
      const pubkeysArg = Object.entries(public_keys)
        .map(([id, hex]) => `${id}=${hex}`)
        .join(',');
      const cliOk = runVerifyCli([
        '--verify-quorum-state-proof',
        qFile,
        '--pubkeys',
        pubkeysArg,
        '--threshold',
        '2',
        '--json',
      ]);
      assert.equal(cliOk.exitCode, 0, cliOk.stderr || cliOk.stdout);
      assert.equal(JSON.parse(cliOk.stdout).valid, true);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('supports multi-operator M-of-N cosigning and verification via POST /api/ops/state-proof/cosign and /verify-quorum', async () => {
    const proof = makeValidProof();

    const postOps = async (pathname, body, extraCtx = {}) => {
      const responses = [];
      const handled = await handleOpsRoutes(
        {},
        {},
        pathname,
        'POST',
        new URL(`http://localhost${pathname}`),
        {
          meta: { serverName: 'store:treasury' },
          requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
          readJsonBody: async () => body,
          sendJson: (_res, status, payload) => responses.push({ status, payload }),
          ...extraCtx,
        },
      );
      assert.equal(handled, true);
      return responses[0];
    };

    // 1. Refuse to cosign a tampered proof (400)
    const tampered = structuredClone(proof);
    tampered.leaves[0].summary.total_debits = '999.00';
    const badProofRes = await postOps(
      '/api/ops/state-proof/cosign',
      { proof: tampered, threshold: 2 },
      { stateProofSigningKeyHex: '11'.repeat(32), stateProofSignerId: 'cfo@corp' },
    );
    assert.equal(badProofRes.status, 400);
    assert.match(badProofRes.payload.error, /invalid state proof/i);

    // 2. CFO cosigns (1/2)
    const cfoRes = await postOps(
      '/api/ops/state-proof/cosign',
      { proof, threshold: 2 },
      { stateProofSigningKeyHex: '11'.repeat(32), stateProofSignerId: 'cfo@corp' },
    );
    assert.equal(cfoRes.status, 200);
    assert.equal(cfoRes.payload.quorum_state_proof.signatures.length, 1);

    // 3. Duplicate CFO cosign is rejected with 409 Conflict
    const dupRes = await postOps(
      '/api/ops/state-proof/cosign',
      { quorum_state_proof: cfoRes.payload.quorum_state_proof },
      { stateProofSigningKeyHex: '11'.repeat(32), stateProofSignerId: 'cfo@corp' },
    );
    assert.equal(dupRes.status, 409);

    // 4. Auditor cosigns (2/2)
    const audRes = await postOps(
      '/api/ops/state-proof/cosign',
      { quorum_state_proof: cfoRes.payload.quorum_state_proof },
      { stateProofSigningKeyHex: '22'.repeat(32), stateProofSignerId: 'auditor@big4' },
    );
    assert.equal(audRes.status, 200);
    assert.equal(audRes.payload.quorum_state_proof.signatures.length, 2);

    // 5. Verify 2-of-2 quorum via POST /api/ops/state-proof/verify-quorum -> 200 OK
    const trustedKeys = {
      'cfo@corp': cfoRes.payload.public_key_hex,
      'auditor@big4': audRes.payload.public_key_hex,
    };
    const verifyOk = await postOps('/api/ops/state-proof/verify-quorum', {
      quorum_state_proof: audRes.payload.quorum_state_proof,
      trusted_keys: trustedKeys,
      required_threshold: 2,
    });
    assert.equal(verifyOk.status, 200);
    assert.equal(verifyOk.payload.valid, true);
    assert.deepEqual(verifyOk.payload.valid_signers, ['cfo@corp', 'auditor@big4']);

    // 6. Requiring 3-of-3 returns 422 Unprocessable Entity
    const verifyShort = await postOps('/api/ops/state-proof/verify-quorum', {
      quorum_state_proof: audRes.payload.quorum_state_proof,
      trusted_keys: trustedKeys,
      required_threshold: 3,
    });
    assert.equal(verifyShort.status, 422);
    assert.equal(verifyShort.payload.valid, false);
  });

  it('verifies the shared cross-language Rust/Node 2-of-3 quorum conformance vector', () => {
    const vectorPath = path.resolve(
      REPO_ROOT,
      'bindings/test-vectors/quorum-state-proof-ed25519-v1.json',
    );
    const vector = JSON.parse(fs.readFileSync(vectorPath, 'utf8'));
    const check = verifyQuorumStateProofOffline(
      vector.quorum_state_proof,
      vector.trusted_keys,
      vector.required_threshold,
    );
    assert.equal(check.valid, true, `unexpected errors: ${check.errors.join(', ')}`);
    assert.deepEqual(check.valid_signers, ['cfo@stateset.example', 'auditor@stateset.example']);
  });

  it('exports and verifies unsigned, signed, and quorum state proofs via audit MCP tools', async () => {
    const exportTool = auditTools.find((t) => t.name === 'audit_export_state_proof');
    const verifyTool = auditTools.find((t) => t.name === 'audit_verify_state_proof');
    assert.ok(exportTool, 'audit_export_state_proof tool must exist');
    assert.ok(verifyTool, 'audit_verify_state_proof tool must exist');

    const exported = await exportTool.handler({
      commerce: {
        orders: { list: async () => [{ id: 'ord-1', currency: 'USD', totalAmount: '199.95' }] },
        inventory: { list: async () => [{ sku: 'SKU-MCP', onHand: 12 }] },
      },
      params: { storeId: 'store:mcp-agent' },
    });
    assert.equal(exported.success, true);
    assert.equal(exported.proof.store_id, 'store:mcp-agent');

    const verifiedUnsigned = await verifyTool.handler({
      params: { proof: exported.proof },
    });
    assert.equal(verifiedUnsigned.success, true);
    assert.equal(verifiedUnsigned.mode, 'unsigned');

    const quorumVector = JSON.parse(
      fs.readFileSync(
        path.resolve(REPO_ROOT, 'bindings/test-vectors/quorum-state-proof-ed25519-v1.json'),
        'utf8',
      ),
    );
    const verifiedQuorum = await verifyTool.handler({
      params: {
        quorumProof: quorumVector.quorum_state_proof,
        trustedKeys: quorumVector.trusted_keys,
        requiredThreshold: quorumVector.required_threshold,
      },
    });
    assert.equal(verifiedQuorum.success, true);
    assert.equal(verifiedQuorum.mode, 'quorum');
  });

  it('verifies the golden CNSA 2.0 pure ML-DSA-87 SHA-384 2-of-3 quorum vector under cnsa2_strict via API, CLI, and MCP', async () => {
    const pqVectorPath = path.resolve(
      REPO_ROOT,
      'bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json',
    );
    const pqVector = JSON.parse(fs.readFileSync(pqVectorPath, 'utf8'));
    const edVectorPath = path.resolve(
      REPO_ROOT,
      'bindings/test-vectors/quorum-state-proof-ed25519-v1.json',
    );
    const edVector = JSON.parse(fs.readFileSync(edVectorPath, 'utf8'));

    // 1. Direct API: pure PQ 2-of-3 quorum passes under cnsa2_strict
    const strictOk = verifyQuorumStateProofWithPolicy(
      pqVector.quorum_state_proof,
      pqVector.trusted_pqc_keys,
      pqVector.required_threshold,
      'cnsa2_strict',
    );
    assert.equal(strictOk.valid, true, `unexpected errors: ${strictOk.errors.join('; ')}`);
    assert.deepEqual(strictOk.valid_signers, ['cfo@stateset.example', 'auditor@stateset.example']);

    // 2. Direct API: classical Ed25519 quorum is rejected under post_quantum_required & cnsa2_strict
    const edRejectedPq = verifyQuorumStateProofWithPolicy(
      edVector.quorum_state_proof,
      edVector.trusted_keys,
      edVector.required_threshold,
      'post_quantum_required',
    );
    assert.equal(edRejectedPq.valid, false);
    const edRejectedStrict = verifyQuorumStateProofWithPolicy(
      edVector.quorum_state_proof,
      edVector.trusted_keys,
      edVector.required_threshold,
      'cnsa2_strict',
    );
    assert.equal(edRejectedStrict.valid, false);

    // 3. Single-signer mldsa87-sha384 proof extracted from golden vector passes under cnsa2_strict
    const cfoSig = pqVector.quorum_state_proof.signatures[0];
    const singlePqProof = {
      proof: pqVector.quorum_state_proof.proof,
      signer_id: cfoSig.signer_id,
      signature_algorithm: cfoSig.signature_algorithm,
      signature_hex: cfoSig.signature_hex,
      signed_at: cfoSig.signed_at,
    };
    const cfoKey = pqVector.trusted_pqc_keys[cfoSig.signer_id];
    const singleOk = verifySignedStateProofWithPolicy(singlePqProof, cfoKey, 'cnsa2_strict');
    assert.equal(singleOk.valid, true, `unexpected errors: ${singleOk.errors.join('; ')}`);

    // Tampered single-signer ML-DSA-87 signature must fail
    const badSigProof = {
      ...singlePqProof,
      signature_hex: `${singlePqProof.signature_hex.startsWith('00') ? 'ff' : '00'}${singlePqProof.signature_hex.slice(2)}`,
    };
    const singleBad = verifySignedStateProofWithPolicy(badSigProof, cfoKey, 'cnsa2_strict');
    assert.equal(singleBad.valid, false);

    // 4. CLI --verify-quorum-state-proof + --trusted-pqc-keys + --security-policy cnsa2_strict
    const cliPq = runVerifyCli([
      '--verify-quorum-state-proof',
      pqVectorPath,
      '--trusted-pqc-keys',
      pqVectorPath,
      '--threshold',
      '2',
      '--security-policy',
      'cnsa2_strict',
      '--json',
    ]);
    assert.equal(cliPq.exitCode, 0, cliPq.stderr || cliPq.stdout);
    const cliPqJson = JSON.parse(cliPq.stdout);
    assert.equal(cliPqJson.valid, true);
    assert.deepEqual(cliPqJson.valid_signers, ['cfo@stateset.example', 'auditor@stateset.example']);

    // CLI rejects classical Ed25519 quorum under --security-policy cnsa2_strict
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-cnsa2-cli-'));
    try {
      const edQFile = path.join(tmpDir, 'ed-quorum.json');
      fs.writeFileSync(edQFile, JSON.stringify(edVector.quorum_state_proof));
      const edPubsArg = Object.entries(edVector.trusted_keys)
        .map(([id, hex]) => `${id}=${hex}`)
        .join(',');
      const cliEdStrict = runVerifyCli([
        '--verify-quorum-state-proof',
        edQFile,
        '--pubkeys',
        edPubsArg,
        '--threshold',
        '2',
        '--security-policy',
        'cnsa2_strict',
        '--json',
      ]);
      assert.equal(cliEdStrict.exitCode, 1);
      assert.equal(JSON.parse(cliEdStrict.stdout).valid, false);

      // CLI --verify-signed-state-proof with raw 5184-char ML-DSA-87 --pubkey under cnsa2_strict
      const singleFile = path.join(tmpDir, 'single-mldsa87.json');
      fs.writeFileSync(singleFile, JSON.stringify(singlePqProof));
      const cliSingle = runVerifyCli([
        '--verify-signed-state-proof',
        singleFile,
        '--pubkey',
        cfoKey.public_key_hex,
        '--security-policy',
        'cnsa2_strict',
        '--json',
      ]);
      assert.equal(cliSingle.exitCode, 0, cliSingle.stderr || cliSingle.stdout);
      assert.equal(JSON.parse(cliSingle.stdout).valid, true);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }

    // 5. MCP tool audit_verify_state_proof with trustedPqcKeys + securityPolicy: cnsa2_strict
    const verifyTool = auditTools.find((t) => t.name === 'audit_verify_state_proof');
    const mcpPqOk = await verifyTool.handler({
      params: {
        quorumProof: pqVector.quorum_state_proof,
        trustedPqcKeys: pqVector.trusted_pqc_keys,
        requiredThreshold: 2,
        securityPolicy: 'cnsa2_strict',
      },
    });
    assert.equal(mcpPqOk.success, true);
    assert.equal(mcpPqOk.securityPolicy, 'cnsa2_strict');

    const mcpEdRejected = await verifyTool.handler({
      params: {
        quorumProof: edVector.quorum_state_proof,
        trustedKeys: edVector.trusted_keys,
        requiredThreshold: 2,
        securityPolicy: 'cnsa2_strict',
      },
    });
    assert.equal(mcpEdRejected.success, false);

    const mcpSingleOk = await verifyTool.handler({
      params: {
        signedProof: singlePqProof,
        trustedKey: cfoKey,
        securityPolicy: 'cnsa2_strict',
      },
    });
    assert.equal(mcpSingleOk.success, true);
  });
});
