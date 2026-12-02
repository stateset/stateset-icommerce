#!/usr/bin/env node
/**
 * Independent JavaScript verifier for trust-kernel audit bundles.
 *
 * This is deliberately a second implementation of docs/src/trust-kernel.md:
 * it shares no Rust code and uses only node:crypto. Its job is to prove an
 * outside implementer can reproduce every verdict from the frozen vectors
 * before an external codebase takes the same step in its own CI.
 */
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export function canonicalJson(value) {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(',')}]`;
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`)
      .join(',')}}`;
  }
  const encoded = JSON.stringify(value);
  if (encoded === undefined) throw new Error('value has no canonical JSON form');
  return encoded;
}

function sha256Hex(value) {
  return createHash('sha256').update(canonicalJson(value)).digest('hex');
}

function receiptAuditHash(previousHash, requestHash, receipt) {
  return sha256Hex({
    algorithm: 'sha256-jcs-v1',
    previous_audit_hash: previousHash,
    request_hash: requestHash,
    receipt,
  });
}

export function checkpointHashIsValid(checkpoint) {
  return checkpoint.checkpoint_hash === sha256Hex({
    contract_version: checkpoint.contract_version,
    algorithm: checkpoint.algorithm,
    entries: checkpoint.entries,
    head_hash: checkpoint.head_hash,
    generated_at: checkpoint.generated_at,
  });
}

export function verifyAuditBundle(bundle) {
  if (bundle.contract_version !== '1.0' || bundle.algorithm !== 'sha256-jcs-v1') {
    throw new Error(
      `unsupported audit bundle contract ${bundle.contract_version} / algorithm ${bundle.algorithm}`,
    );
  }
  let previous = null;
  let lastSequence = null;
  let entries = 0;
  for (const entry of bundle.entries) {
    entries += 1;
    const computed = receiptAuditHash(previous, entry.request_hash, entry.receipt);
    if (
      (lastSequence !== null && entry.sequence <= lastSequence) ||
      entry.previous_audit_hash !== previous ||
      entry.audit_hash !== computed
    ) {
      return { valid: false, entries, head_hash: previous, first_invalid_sequence: entry.sequence };
    }
    lastSequence = entry.sequence;
    previous = entry.audit_hash;
  }
  const checkpoint = bundle.checkpoint;
  if (
    checkpoint.contract_version !== bundle.contract_version ||
    checkpoint.algorithm !== bundle.algorithm ||
    !checkpointHashIsValid(checkpoint) ||
    checkpoint.entries !== entries ||
    checkpoint.head_hash !== previous
  ) {
    return {
      valid: false,
      entries,
      head_hash: previous,
      first_invalid_sequence: lastSequence ?? 0,
    };
  }
  return { valid: true, entries, head_hash: previous, first_invalid_sequence: null };
}

export function checkpointSigningHash(checkpoint) {
  return createHash('sha256').update(canonicalJson(checkpoint)).digest();
}

export function parseCheckpointKeyRegistry(doc) {
  if (doc.version !== '1.0') {
    throw new Error(`unsupported checkpoint key registry version ${doc.version}`);
  }
  for (const [keyId, record] of Object.entries(doc.keys ?? {})) {
    if (!keyId.trim() || !record.signer_id?.trim()) {
      throw new Error('checkpoint key registry contains a blank key or signer id');
    }
    if (Date.parse(record.valid_from) > Date.parse(record.valid_until)) {
      throw new Error(`checkpoint key ${keyId} has an inverted validity window`);
    }
    if (!/^[0-9a-f]{64}$/.test(record.public_key_hex ?? '')) {
      throw new Error(`checkpoint key ${keyId} public_key_hex must decode to 32 bytes`);
    }
    const der = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(record.public_key_hex, 'hex'),
    ]);
    createPublicKey({ key: der, format: 'der', type: 'spki' });
  }
  return doc.keys;
}

export function verifySignedCheckpoint(signed, registry, requiredSigner, verifyAt) {
  const now = Date.parse(verifyAt);
  const generated = Date.parse(signed.checkpoint.generated_at);
  if (
    signed.algorithm !== 'ed25519' ||
    !requiredSigner?.trim() ||
    signed.signer_id !== requiredSigner ||
    generated > now
  ) return false;
  const key = registry[signed.key_id];
  if (!key) return false;
  if (
    key.revoked ||
    key.signer_id !== signed.signer_id ||
    generated < Date.parse(key.valid_from) ||
    generated > Date.parse(key.valid_until) ||
    now > Date.parse(key.valid_until) ||
    !checkpointHashIsValid(signed.checkpoint) ||
    !/^[0-9a-f]{128}$/.test(signed.signature) ||
    !/^[0-9a-f]{64}$/.test(key.public_key_hex)
  ) return false;
  const der = Buffer.concat([
    Buffer.from('302a300506032b6570032100', 'hex'),
    Buffer.from(key.public_key_hex, 'hex'),
  ]);
  try {
    return verify(
      null,
      checkpointSigningHash(signed.checkpoint),
      createPublicKey({ key: der, format: 'der', type: 'spki' }),
      Buffer.from(signed.signature, 'hex'),
    );
  } catch {
    return false;
  }
}

export function runVectorFile(path) {
  const doc = JSON.parse(readFileSync(path, 'utf8'));
  let checked = 0;
  for (const testCase of doc.cases) {
    checked += 1;
    if (testCase.expected === 'error') {
      let threw = false;
      try { verifyAuditBundle(testCase.bundle); } catch { threw = true; }
      if (!threw) throw new Error(`${testCase.id}: expected an error`);
      continue;
    }
    const result = verifyAuditBundle(testCase.bundle);
    if (result.valid !== (testCase.expected === 'valid')) {
      throw new Error(`${testCase.id}: expected ${testCase.expected}, got ${JSON.stringify(result)}`);
    }
    if (testCase.first_invalid_sequence !== undefined &&
        result.first_invalid_sequence !== testCase.first_invalid_sequence) {
      throw new Error(`${testCase.id}: wrong first_invalid_sequence`);
    }
  }
  if (doc.signed_checkpoint) {
    const valid = doc.signed_checkpoint.cases.find((c) => c.id === 'valid');
    const hash = checkpointSigningHash(valid.signed_checkpoint.checkpoint).toString('hex');
    if (hash !== doc.signed_checkpoint.signing_hash_hex) {
      throw new Error('signed checkpoint signing hash mismatch');
    }
    for (const testCase of doc.signed_checkpoint.cases) {
      checked += 1;
      const verified = verifySignedCheckpoint(
        testCase.signed_checkpoint,
        testCase.registry,
        testCase.required_signer,
        testCase.verify_at,
      );
      if (verified !== (testCase.expected === 'valid')) {
        throw new Error(`${testCase.id}: expected ${testCase.expected}`);
      }
    }
  }
  return checked;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
  const path = process.argv[2] ?? join(root, 'bindings/test-vectors/audit-bundle-v1.json');
  try {
    console.log(`audit bundle vectors: PASS (${runVectorFile(path)} cases, independent JS verifier)`);
  } catch (error) {
    console.error(`audit bundle vectors: FAIL\n${error.stack ?? error}`);
    process.exit(1);
  }
}
