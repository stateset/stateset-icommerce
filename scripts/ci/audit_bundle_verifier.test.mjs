import test from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import {
  parseCheckpointKeyRegistry,
  runVectorFile,
  verifyAuditBundle,
  verifySignedCheckpoint,
} from './audit_bundle_verifier.mjs';
import { readFileSync } from 'node:fs';

test('independent JS verifier reproduces every audit-bundle vector', () => {
  const checked = runVectorFile(
    join(process.cwd(), 'bindings/test-vectors/audit-bundle-v1.json'),
  );
  assert.equal(checked, 13);
});

test('portable checkpoint key registry loads and verifies', () => {
  const doc = JSON.parse(
    readFileSync(join(process.cwd(), 'bindings/test-vectors/audit-bundle-v1.json'), 'utf8'),
  );
  const valid = doc.signed_checkpoint.cases.find((c) => c.id === 'valid');
  const registry = parseCheckpointKeyRegistry({ version: '1.0', keys: valid.registry });
  assert.equal(
    verifySignedCheckpoint(
      valid.signed_checkpoint,
      registry,
      valid.required_signer,
      valid.verify_at,
    ),
    true,
  );
  assert.throws(
    () => parseCheckpointKeyRegistry({ version: '9.9', keys: valid.registry }),
    /unsupported checkpoint key registry/,
  );
});

test('unsupported bundle versions error instead of verifying', () => {
  assert.throws(
    () => verifyAuditBundle({
      contract_version: '9.9',
      algorithm: 'sha256-jcs-v1',
      entries: [],
      checkpoint: {},
    }),
    /unsupported audit bundle/,
  );
});
