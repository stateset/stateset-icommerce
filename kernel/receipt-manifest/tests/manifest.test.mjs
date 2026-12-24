import assert from 'node:assert/strict';
import { createHash, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { canonicalJson } from '../../../bindings/node/canonical-json.mjs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const fixture = JSON.parse(read('../v1.fixture.json'));
const issuer = read('./issuer.pub');

function digest(payload) {
  const unsigned = { ...payload, signatures: [] };
  return createHash('sha256').update(canonicalJson(unsigned), 'utf8').digest();
}

function checkSignature(payload) {
  assert.equal(payload.signatures.length, 1);
  const { signer_id, key_id, algorithm, signature } = payload.signatures[0];
  assert.deepEqual([signer_id, key_id, algorithm], ['pilot-issuer', 'pilot-key', 'ed25519']);
  assert.match(signature, /^[0-9a-f]{128}$/);
  assert.ok(verify(null, digest(payload), issuer, Buffer.from(signature, 'hex')));
}

test('existing receipt keeps its 1.0 digest and signature', () => {
  assert.equal(fixture.receipt.contract_version, '1.0');
  assert.equal(digest(fixture.receipt).toString('hex'), fixture.receipt_digest);
  checkSignature(fixture.receipt);
});

test('Node reproduces both manifest digests and verifies each signature', () => {
  assert.equal(fixture.history.length, 2);
  let previous = null;
  for (const [i, { manifest, digest: expected }] of fixture.history.entries()) {
    assert.equal(manifest.manifest_version, 'stateset.fulfillment-manifest.v1');
    assert.equal(manifest.action.receipt_signing_digest, fixture.receipt_digest);
    assert.equal(manifest.previous_digest, previous);
    assert.equal(manifest.revision, i + 1);
    checkSignature(manifest);
    previous = digest(manifest).toString('hex');
    assert.equal(previous, expected);
  }
});

test('changing signed scope or evidence invalidates the signature', () => {
  const first = structuredClone(fixture.history[0].manifest);
  first.scope.tenant_id = 'other';
  assert.throws(() => checkSignature(first), assert.AssertionError);
  const second = structuredClone(fixture.history[1].manifest);
  second.evidence.reverse();
  assert.throws(() => checkSignature(second), assert.AssertionError);
});
