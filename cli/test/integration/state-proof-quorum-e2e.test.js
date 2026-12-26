import { describe, it, after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import { handleOpsRoutes } from '../../src/server/routes/ops.js';
import {
  runVerifyCli,
  verifySignedStateProofOffline,
  verifyStateProofOffline,
} from '../../bin/stateset-verify.js';

function startOpsNode({ serverName, signerId, signingKeyHex, federation }) {
  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString('utf8');
    const handled = await handleOpsRoutes(req, res, url.pathname, req.method, url, {
      allowApply: false,
      meta: { serverName, version: '2.9.0' },
      federation,
      stateProofSignerId: signerId,
      stateProofSigningKeyHex: signingKeyHex,
      commerce: {
        orders: {
          list: async () => [
            { id: 'ord-101', currency: 'USD', totalAmount: '1250.00' },
            { id: 'ord-102', currency: 'EUR', totalAmount: '490.50' },
          ],
        },
        inventory: {
          list: async () => [
            { sku: 'JACKET-BLK-M', onHand: 18 },
            { sku: 'CAP-NVY-OS', onHand: 64 },
          ],
        },
      },
      safeCommerceList: async (fn) => (await fn()) || [],
      requireAuth: () => ({ principal: { id: 'op-e2e', name: signerId, role: 'operator' } }),
      readJsonBody: async () => (raw ? JSON.parse(raw) : {}),
      sendJson: (response, status, payload) => {
        response.writeHead(status, { 'content-type': 'application/json' });
        response.end(JSON.stringify(payload));
      },
    });
    if (!handled) {
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'Not found' }));
    }
  });

  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({ server, url: `http://127.0.0.1:${port}` });
    });
  });
}

describe('Live multi-node HTTP state-proof, Ed25519 signing, and M-of-N quorum E2E', () => {
  const cleanups = [];
  after(async () => {
    for (const fn of cleanups) await fn();
  });

  it('exports, signs, cosigns across two live HTTP nodes, verifies via HTTP and offline stateset-verify CLI', async () => {
    const cfoNode = await startOpsNode({
      serverName: 'store:cfo-hq',
      signerId: 'cfo@corp.example',
      signingKeyHex: '11'.repeat(32),
      federation: { orgId: 'org:corp-hq', orgName: 'Corp HQ', securityProfile: 'cnsa-2.0' },
    });
    const auditorNode = await startOpsNode({
      serverName: 'store:external-auditor',
      signerId: 'auditor@big4.example',
      signingKeyHex: '22'.repeat(32),
      federation: { orgId: 'org:big4-audit', orgName: 'Big4 Audit', securityProfile: 'cnsa-2.0' },
    });
    cleanups.push(
      () => new Promise((r) => { cfoNode.server.closeAllConnections?.(); cfoNode.server.close(r); }),
      () => new Promise((r) => { auditorNode.server.closeAllConnections?.(); auditorNode.server.close(r); }),
    );

    // 1. Unified fleet summary over live HTTP
    const fleetRes = await fetch(`${cfoNode.url}/api/ops/fleet/summary`);
    assert.equal(fleetRes.status, 200);
    const fleet = await fleetRes.json();
    assert.equal(fleet.write_mode, 'preview');
    assert.equal(fleet.b2b_federation.org_id, 'org:corp-hq');
    assert.equal(fleet.autonomous_swarm.playbooks.length, 4);

    // 2. Unsigned state proof export + offline verification
    const proofRes = await fetch(`${cfoNode.url}/api/ops/state-proof`);
    assert.equal(proofRes.status, 200);
    const proof = await proofRes.json();
    const proofCheck = verifyStateProofOffline(proof);
    assert.equal(proofCheck.valid, true, `unexpected errors: ${proofCheck.errors.join(', ')}`);

    // 3. Signed state proof export (?sign=true) + offline Ed25519 verification
    const signedRes = await fetch(`${cfoNode.url}/api/ops/state-proof?sign=true`);
    assert.equal(signedRes.status, 200);
    const signedBundle = await signedRes.json();
    const signedCheck = verifySignedStateProofOffline(
      signedBundle.signed_state_proof,
      signedBundle.public_key_hex,
    );
    assert.equal(signedCheck.valid, true, `unexpected errors: ${signedCheck.errors.join(', ')}`);

    // 4. Multi-node 2-of-2 quorum cosigning: CFO node -> Auditor node
    const cfoCosignRes = await fetch(`${cfoNode.url}/api/ops/state-proof/cosign`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ proof, threshold: 2 }),
    });
    assert.equal(cfoCosignRes.status, 200);
    const cfoCosign = await cfoCosignRes.json();

    const audCosignRes = await fetch(`${auditorNode.url}/api/ops/state-proof/cosign`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ quorum_state_proof: cfoCosign.quorum_state_proof }),
    });
    assert.equal(audCosignRes.status, 200);
    const audCosign = await audCosignRes.json();
    assert.equal(audCosign.quorum_state_proof.signatures.length, 2);

    const trustedKeys = {
      'cfo@corp.example': cfoCosign.public_key_hex,
      'auditor@big4.example': audCosign.public_key_hex,
    };

    // 5. Verify 2-of-2 quorum via live HTTP POST /api/ops/state-proof/verify-quorum
    const verifyHttpRes = await fetch(`${auditorNode.url}/api/ops/state-proof/verify-quorum`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        quorum_state_proof: audCosign.quorum_state_proof,
        trusted_keys: trustedKeys,
        required_threshold: 2,
      }),
    });
    assert.equal(verifyHttpRes.status, 200);
    const verifyHttp = await verifyHttpRes.json();
    assert.equal(verifyHttp.valid, true);
    assert.deepEqual(verifyHttp.valid_signers, ['cfo@corp.example', 'auditor@big4.example']);

    // 6. Verify the exact same live-produced quorum bundle offline via stateset-verify CLI
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-quorum-e2e-'));
    try {
      const qFile = path.join(tmpDir, 'live-quorum.json');
      fs.writeFileSync(qFile, JSON.stringify(audCosign.quorum_state_proof, null, 2));
      const pubkeysArg = Object.entries(trustedKeys)
        .map(([id, hex]) => `${id}=${hex}`)
        .join(',');
      const cliRes = runVerifyCli([
        '--verify-quorum-state-proof',
        qFile,
        '--pubkeys',
        pubkeysArg,
        '--threshold',
        '2',
        '--json',
      ]);
      assert.equal(cliRes.exitCode, 0, cliRes.stderr || cliRes.stdout);
      const cliParsed = JSON.parse(cliRes.stdout);
      assert.equal(cliParsed.valid, true);
      assert.equal(cliParsed.actual_root, proof.merkle_root_sha384);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
