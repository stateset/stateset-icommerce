import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import {
  computeStateProofLeafSha384,
  computeStateProofMerkleRootSha384,
  runVerifyCli,
  verifyStateProofOffline,
} from '../../bin/stateset-verify.js';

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
});
