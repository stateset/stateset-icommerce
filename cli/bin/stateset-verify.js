#!/usr/bin/env node
/**
 * stateset-verify — Standalone zero-dependency offline verifier for
 * StateSet iCommerce Trust Kernel audit bundles and signed checkpoints.
 *
 * Uses ONLY Node.js built-ins (`node:crypto`, `node:fs`, `node:url`) — zero
 * Rust/native bindings and zero third-party npm packages — so third-party
 * auditors, compliance pipelines, and air-gapped environments can verify
 * exported `KernelAudit` bundles independently.
 *
 * With `--proofs <dir> --proof-verifier <module>` it also re-checks every
 * receipt that an NSR proof approved (`approval_id: nsr-proof:sha256:…`)
 * against the proof filed for it. The verifier is the one opt-in dependency:
 * an NSR proof checker the auditor chooses, never this tool's own judgement.
 *
 * Exit codes:
 *   0  Valid bundle (and valid checkpoint pin / Ed25519 signature if provided)
 *   1  Invalid / tampered bundle, mismatched checkpoint pin, bad signature,
 *      or a proof approval that does not hold
 *   2  Usage, IO, or JSON parse error, or an unusable proof verifier
 */

import { createHash, createPrivateKey, createPublicKey, sign, verify } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, isAbsolute, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

let cachedNativePqc;
function getNativePqc() {
  if (cachedNativePqc !== undefined) return cachedNativePqc;
  try {
    const req = createRequire(import.meta.url);
    const mod = req('@stateset/embedded');
    if (typeof mod.vesAgileVerifyEventSignature === 'function') {
      cachedNativePqc = mod;
      return cachedNativePqc;
    }
  } catch {
    // Native binding is optional; classical sha256/sha384 + Ed25519 remain zero-dependency.
  }
  cachedNativePqc = null;
  return null;
}

let cachedWasmPqc;
function getWasmPqc() {
  if (cachedWasmPqc !== undefined) return cachedWasmPqc;
  const req = createRequire(import.meta.url);
  for (const specifier of [
    '@stateset/embedded-wasm',
    '../../bindings/wasm/pkg-node/stateset_embedded_wasm.js',
  ]) {
    try {
      const mod = req(specifier);
      if (typeof mod.verifyQuorumStateProofWithPolicy === 'function') {
        cachedWasmPqc = mod;
        return cachedWasmPqc;
      }
    } catch {
      // WASM PQC verifier is optional; native binding or classical Ed25519 can be used instead.
    }
  }
  cachedWasmPqc = null;
  return null;
}

export const STATE_PROOF_SECURITY_POLICIES = Object.freeze([
  'legacy_compatible',
  'post_quantum_required',
  'cnsa2_strict',
]);

export function parseSecurityPolicy(raw = 'legacy_compatible') {
  if (typeof raw !== 'string') return null;
  switch (raw.trim().toLowerCase()) {
    case 'legacy':
    case 'legacy_compatible':
    case 'legacy-compatible':
      return 'legacy_compatible';
    case 'pq':
    case 'pqc':
    case 'post_quantum_required':
    case 'post-quantum-required':
      return 'post_quantum_required';
    case 'cnsa2':
    case 'cnsa-2.0':
    case 'cnsa2_strict':
    case 'cnsa2-strict':
      return 'cnsa2_strict';
    default:
      return null;
  }
}

export function policyAllowsSignatureAlgorithm(policy, algorithm) {
  const normalized = parseSecurityPolicy(policy);
  if (!normalized || typeof algorithm !== 'string') return false;
  if (normalized === 'legacy_compatible') {
    return (
      algorithm === 'ed25519' ||
      algorithm === 'mldsa87' ||
      algorithm === 'ed25519+mldsa87' ||
      algorithm === 'mldsa87-sha384' ||
      algorithm === 'ed25519+mldsa87-sha384'
    );
  }
  if (normalized === 'post_quantum_required') {
    return (
      algorithm === 'mldsa87' ||
      algorithm === 'ed25519+mldsa87' ||
      algorithm === 'mldsa87-sha384' ||
      algorithm === 'ed25519+mldsa87-sha384'
    );
  }
  return algorithm === 'mldsa87-sha384' || algorithm === 'ed25519+mldsa87-sha384';
}

const SUPPORTED_HASH_ALGORITHMS = new Set(['sha256-jcs-v1', 'sha384-jcs-v1']);

function digestAlgFor(algorithm) {
  return algorithm === 'sha384-jcs-v1' ? 'sha384' : 'sha256';
}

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

function hashHex(value, algorithm = 'sha256-jcs-v1') {
  return createHash(digestAlgFor(algorithm)).update(canonicalJson(value)).digest('hex');
}

function receiptAuditHash(previousHash, requestHash, receipt, algorithm = 'sha256-jcs-v1') {
  return hashHex(
    {
      algorithm,
      previous_audit_hash: previousHash,
      request_hash: requestHash,
      receipt,
    },
    algorithm,
  );
}

const STATE_PROOF_SCHEMA_VERSION = 'stateset.state_proof.v1';
const STATE_PROOF_HASH_ALGORITHM = 'sha384-jcs-v1';
const STATE_PROOF_LEAF_SEP = Buffer.from('stateset.state_proof.leaf.v1:', 'utf8');
const STATE_PROOF_NODE_SEP = Buffer.from('stateset.state_proof.node.v1:', 'utf8');
const STATE_PROOF_ATTEST_SEP = Buffer.from('stateset.state_proof.attest.v1:', 'utf8');

export function computeStateProofLeafSha384(domain, recordCount, summary) {
  const canonical = canonicalJson({
    domain,
    record_count: recordCount,
    summary,
  });
  return createHash('sha384')
    .update(STATE_PROOF_LEAF_SEP)
    .update(Buffer.from(canonical, 'utf8'))
    .digest('hex');
}

export function computeStateProofMerkleRootSha384(leaves) {
  if (!Array.isArray(leaves) || leaves.length === 0) {
    return createHash('sha384')
      .update(STATE_PROOF_NODE_SEP)
      .update(Buffer.from('empty', 'utf8'))
      .digest('hex');
  }
  let level = leaves.map((leaf) => {
    if (typeof leaf.checksum_sha384 !== 'string' || !/^[0-9a-f]{96}$/i.test(leaf.checksum_sha384)) {
      throw new Error(`leaf ${leaf.domain} checksum must be 96-char hex SHA-384`);
    }
    return Buffer.from(leaf.checksum_sha384, 'hex');
  });
  while (level.length > 1) {
    const next = [];
    for (let i = 0; i < level.length; i += 2) {
      const left = level[i];
      const right = level[i + 1] ?? left;
      next.push(
        createHash('sha384').update(STATE_PROOF_NODE_SEP).update(left).update(right).digest(),
      );
    }
    level = next;
  }
  return level[0].toString('hex');
}

function normalizeDecimalForCompare(raw) {
  if (typeof raw !== 'string' || !/^-?\d+(?:\.\d+)?$/.test(raw.trim())) return null;
  const s = raw.trim();
  const neg = s.startsWith('-');
  const [intPartRaw, fracRaw = ''] = (neg ? s.slice(1) : s).split('.');
  const intPart = intPartRaw.replace(/^0+(?=\d)/, '');
  const fracPart = fracRaw.replace(/0+$/, '');
  const normalized = fracPart ? `${intPart}.${fracPart}` : intPart;
  return normalized === '0' ? '0' : `${neg ? '-' : ''}${normalized}`;
}

/**
 * Offline verifier for CNSA 2.0 (`sha384-jcs-v1`) store state proof bundles
 * exported by `SqliteDatabase::export_verifiable_state_proof` or
 * `PostgresDatabase::export_verifiable_state_proof_async`.
 */
export function verifyStateProofOffline(proof) {
  const errors = [];
  if (!proof || typeof proof !== 'object') {
    return { valid: false, expected_root: '', actual_root: '', errors: ['Invalid proof object'] };
  }
  if (proof.schema_version !== STATE_PROOF_SCHEMA_VERSION) {
    errors.push(
      `unsupported schema_version: expected ${STATE_PROOF_SCHEMA_VERSION}, got ${proof.schema_version}`,
    );
  }
  if (proof.hash_algorithm !== STATE_PROOF_HASH_ALGORITHM) {
    errors.push(
      `unsupported hash_algorithm: expected ${STATE_PROOF_HASH_ALGORITHM}, got ${proof.hash_algorithm}`,
    );
  }
  if (proof.audit_chain_valid !== true) {
    errors.push('kernel audit chain reported invalid');
  }

  const leaves = Array.isArray(proof.leaves) ? proof.leaves : [];
  for (let i = 1; i < leaves.length; i++) {
    if (leaves[i - 1].domain >= leaves[i].domain) {
      errors.push(
        `leaves must be strictly sorted by domain (${leaves[i - 1].domain} >= ${leaves[i].domain})`,
      );
    }
  }

  for (const leaf of leaves) {
    const recomputed = computeStateProofLeafSha384(leaf.domain, leaf.record_count, leaf.summary);
    if (recomputed !== leaf.checksum_sha384) {
      errors.push(
        `leaf ${leaf.domain} checksum mismatch: expected ${recomputed}, got ${leaf.checksum_sha384}`,
      );
    }
    if (leaf.domain === 'gl_trial_balance') {
      const debits = normalizeDecimalForCompare(leaf.summary?.total_debits);
      const credits = normalizeDecimalForCompare(leaf.summary?.total_credits);
      if (debits === null || credits === null) {
        errors.push('gl_trial_balance leaf missing valid decimal total_debits/total_credits');
      } else if (debits !== credits) {
        errors.push(`gl_trial_balance out of balance: debits ${debits} != credits ${credits}`);
      }
    }
  }

  let actualRoot = '';
  try {
    actualRoot = computeStateProofMerkleRootSha384(leaves);
  } catch (err) {
    errors.push(`merkle root computation failed: ${err.message}`);
  }
  if (actualRoot !== proof.merkle_root_sha384) {
    errors.push(`merkle root mismatch: expected ${proof.merkle_root_sha384}, got ${actualRoot}`);
  }

  return {
    valid: errors.length === 0,
    expected_root: proof.merkle_root_sha384 || '',
    actual_root: actualRoot,
    errors,
  };
}

/**
 * Compute canonical domain-separated bytes signed by an operator/node Ed25519 key
 * for a `SignedStateProof` envelope (byte-identical to Rust `state_proof_signing_bytes`).
 */
export function stateProofSigningBytes(proof, signerId, signedAt) {
  const canonical = canonicalJson({
    schema_version: proof.schema_version,
    hash_algorithm: proof.hash_algorithm,
    store_id: proof.store_id ?? null,
    merkle_root_sha384: proof.merkle_root_sha384,
    audit_chain_head: proof.audit_chain_head ?? null,
    audit_chain_entries: proof.audit_chain_entries,
    signer_id: signerId,
    signed_at: signedAt,
  });
  return Buffer.concat([STATE_PROOF_ATTEST_SEP, Buffer.from(canonical, 'utf8')]);
}

/**
 * Full 48-byte CNSA 2.0 SHA-384 attestation digest over the canonical state proof signing bytes
 * (byte-identical to Rust `state_proof_sha384_digest`).
 */
export function stateProofSha384Digest(proof, signerId, signedAt) {
  return createHash('sha384')
    .update(stateProofSigningBytes(proof, signerId, signedAt))
    .digest();
}

/**
 * Sign a CNSA 2.0 `VerifiableStateProof` with a raw 32-byte Ed25519 seed (64-char hex),
 * producing a `SignedStateProof` envelope byte-identical to Rust `sign_state_proof_ed25519_at`.
 */
export function signStateProofEd25519(
  proof,
  signerId,
  signingKeySeedHex,
  signedAt = new Date().toISOString(),
) {
  if (typeof signingKeySeedHex !== 'string' || !/^[0-9a-f]{64}$/i.test(signingKeySeedHex)) {
    throw new Error('signingKeySeedHex must be a 64-char hex 32-byte Ed25519 seed');
  }
  const seed = Buffer.from(signingKeySeedHex, 'hex');
  const pkcs8 = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), seed]);
  const privKey = createPrivateKey({ key: pkcs8, format: 'der', type: 'pkcs8' });
  const pubKeyDer = createPublicKey(privKey).export({ format: 'der', type: 'spki' });
  const publicKeyHex = pubKeyDer.subarray(pubKeyDer.length - 32).toString('hex');
  const msg = stateProofSigningBytes(proof, signerId, signedAt);
  const signatureHex = sign(null, msg, privKey).toString('hex');
  return {
    public_key_hex: publicKeyHex,
    signed_state_proof: {
      proof,
      signer_id: signerId,
      signature_algorithm: 'ed25519',
      signature_hex: signatureHex,
      signed_at: signedAt,
    },
  };
}

/**
 * Offline verifier for an Ed25519-attested `SignedStateProof` envelope.
 * Verifies both the underlying CNSA 2.0 SHA-384 Merkle state proof and the Ed25519 signature.
 */
export function verifySignedStateProofOffline(signed, publicKeyHex) {
  if (!signed || typeof signed !== 'object' || !signed.proof) {
    return {
      valid: false,
      expected_root: '',
      actual_root: '',
      errors: ['Invalid signed state proof object'],
    };
  }
  const report = verifyStateProofOffline(signed.proof);
  const errors = [...report.errors];

  if (signed.signature_algorithm !== 'ed25519') {
    errors.push(
      `unsupported signature_algorithm: expected ed25519, got ${signed.signature_algorithm}`,
    );
  } else if (typeof publicKeyHex !== 'string' || !/^[0-9a-f]{64}$/i.test(publicKeyHex)) {
    errors.push('publicKeyHex must be 64-char hex Ed25519 verifying key');
  } else if (
    typeof signed.signature_hex !== 'string' ||
    !/^[0-9a-f]{128}$/i.test(signed.signature_hex)
  ) {
    errors.push('signature_hex must be 128-char hex Ed25519 signature');
  } else if (typeof signed.signer_id !== 'string' || !signed.signer_id.trim()) {
    errors.push('signed state proof missing signer_id');
  } else if (typeof signed.signed_at !== 'string' || !signed.signed_at.trim()) {
    errors.push('signed state proof missing signed_at');
  } else {
    try {
      const msg = stateProofSigningBytes(signed.proof, signed.signer_id, signed.signed_at);
      const der = Buffer.concat([
        Buffer.from('302a300506032b6570032100', 'hex'),
        Buffer.from(publicKeyHex, 'hex'),
      ]);
      const ok = verify(
        null,
        msg,
        createPublicKey({ key: der, format: 'der', type: 'spki' }),
        Buffer.from(signed.signature_hex, 'hex'),
      );
      if (!ok) {
        errors.push('ed25519 state proof signature verification failed');
      }
    } catch (err) {
      errors.push(
        `ed25519 verification error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  return {
    valid: errors.length === 0,
    expected_root: report.expected_root,
    actual_root: report.actual_root,
    signer_id: signed.signer_id || null,
    errors,
  };
}

/**
 * Sign a CNSA 2.0 `VerifiableStateProof` with multiple Ed25519 signers for M-of-N quorum attestation.
 * `signers` is an array of `{ signer_id, signing_key_seed_hex }`.
 */
export function signStateProofQuorumEd25519(
  proof,
  threshold,
  signers,
  signedAt = new Date().toISOString(),
) {
  if (!Number.isInteger(threshold) || threshold < 1) {
    throw new Error('quorum threshold must be a positive integer');
  }
  if (!Array.isArray(signers) || signers.length < threshold) {
    throw new Error(
      `quorum threshold ${threshold} exceeds provided signers (${signers?.length ?? 0})`,
    );
  }
  const seen = new Set();
  const publicKeys = {};
  const signatures = [];
  for (const s of signers) {
    if (!s?.signer_id || !String(s.signer_id).trim()) {
      throw new Error('signer_id must not be empty');
    }
    if (seen.has(s.signer_id)) {
      throw new Error(`duplicate signer_id in quorum signing: ${s.signer_id}`);
    }
    seen.add(s.signer_id);
    const { public_key_hex, signed_state_proof } = signStateProofEd25519(
      proof,
      s.signer_id,
      s.signing_key_seed_hex,
      signedAt,
    );
    publicKeys[s.signer_id] = public_key_hex;
    signatures.push({
      signer_id: s.signer_id,
      signature_algorithm: 'ed25519',
      signature_hex: signed_state_proof.signature_hex,
      signed_at: signed_state_proof.signed_at,
    });
  }
  return {
    public_keys: publicKeys,
    quorum_state_proof: {
      proof,
      threshold,
      signatures,
    },
  };
}

/**
 * Offline verifier for an M-of-N Ed25519 `QuorumSignedStateProof` envelope.
 * `trustedKeys` is a plain object mapping `signer_id -> 64-char hex Ed25519 public key`.
 */
export function verifyQuorumStateProofOffline(quorum, trustedKeys, requiredThreshold) {
  if (!quorum || typeof quorum !== 'object' || !quorum.proof) {
    return {
      valid: false,
      threshold: requiredThreshold ?? 0,
      valid_signers: [],
      expected_root: '',
      actual_root: '',
      errors: ['Invalid quorum state proof object'],
    };
  }
  const base = verifyStateProofOffline(quorum.proof);
  const errors = [...base.errors];
  const validSigners = [];
  const seenSigners = new Set();

  if (!Number.isInteger(requiredThreshold) || requiredThreshold < 1) {
    errors.push('requiredThreshold must be a positive integer');
  }
  if ((quorum.threshold ?? 0) < requiredThreshold) {
    errors.push(
      `proof threshold ${quorum.threshold ?? 0} is below required threshold ${requiredThreshold}`,
    );
  }

  const sigs = Array.isArray(quorum.signatures) ? quorum.signatures : [];
  for (const entry of sigs) {
    if (!entry || typeof entry.signer_id !== 'string' || !entry.signer_id.trim()) {
      errors.push('quorum signature entry missing signer_id');
      continue;
    }
    if (seenSigners.has(entry.signer_id)) {
      errors.push(`duplicate signer attestation for ${entry.signer_id}`);
      continue;
    }
    seenSigners.add(entry.signer_id);
    if (entry.signature_algorithm !== 'ed25519') {
      errors.push(
        `signer ${entry.signer_id} uses unsupported signature_algorithm ${entry.signature_algorithm}`,
      );
      continue;
    }
    const pubKeyHex = trustedKeys?.[entry.signer_id];
    if (!pubKeyHex) {
      continue;
    }
    if (typeof pubKeyHex !== 'string' || !/^[0-9a-f]{64}$/i.test(pubKeyHex)) {
      errors.push(`trusted key for ${entry.signer_id} must be 64-char hex`);
      continue;
    }
    if (typeof entry.signature_hex !== 'string' || !/^[0-9a-f]{128}$/i.test(entry.signature_hex)) {
      errors.push(`signer ${entry.signer_id} has invalid signature_hex`);
      continue;
    }
    try {
      const msg = stateProofSigningBytes(quorum.proof, entry.signer_id, entry.signed_at);
      const der = Buffer.concat([
        Buffer.from('302a300506032b6570032100', 'hex'),
        Buffer.from(pubKeyHex, 'hex'),
      ]);
      const ok = verify(
        null,
        msg,
        createPublicKey({ key: der, format: 'der', type: 'spki' }),
        Buffer.from(entry.signature_hex, 'hex'),
      );
      if (ok) {
        validSigners.push(entry.signer_id);
      } else {
        errors.push(`ed25519 signature verification failed for signer ${entry.signer_id}`);
      }
    } catch (err) {
      errors.push(
        `ed25519 verification error for signer ${entry.signer_id}: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  if (validSigners.length < requiredThreshold) {
    errors.push(
      `quorum not met: ${validSigners.length} valid trusted signer(s) < required threshold ${requiredThreshold}`,
    );
  }

  return {
    valid: errors.length === 0,
    threshold: requiredThreshold,
    valid_signers: validSigners,
    expected_root: base.expected_root,
    actual_root: base.actual_root,
    errors,
  };
}

function normalizeTrustedKey(entry) {
  if (typeof entry === 'string') {
    const trimmed = entry.trim();
    if (/^[0-9a-f]{64}$/i.test(trimmed)) {
      return { algorithm: 'ed25519', public_key_hex: trimmed };
    }
    if (/^[0-9a-f]{5184}$/i.test(trimmed)) {
      return { algorithm: 'mldsa87', public_key_hex: trimmed };
    }
    return null;
  }
  if (!entry || typeof entry !== 'object') return null;
  if (entry.algorithm === 'ed25519' && typeof entry.public_key_hex === 'string') {
    return { algorithm: 'ed25519', public_key_hex: entry.public_key_hex };
  }
  if (
    (entry.algorithm === 'mldsa87' || entry.algorithm === 'mldsa87-sha384') &&
    typeof entry.public_key_hex === 'string'
  ) {
    return { algorithm: 'mldsa87', public_key_hex: entry.public_key_hex };
  }
  if (
    (entry.algorithm === 'ed25519+mldsa87' || entry.algorithm === 'ed25519+mldsa87-sha384') &&
    typeof entry.ed25519_public_key_hex === 'string' &&
    typeof entry.mldsa87_public_key_hex === 'string'
  ) {
    return {
      algorithm: 'ed25519+mldsa87',
      ed25519_public_key_hex: entry.ed25519_public_key_hex,
      mldsa87_public_key_hex: entry.mldsa87_public_key_hex,
    };
  }
  return null;
}

function verifyPqcAttestationNative(native, proof, signerId, signedAt, algorithm, sigHex, key) {
  const sha384 = stateProofSha384Digest(proof, signerId, signedAt);
  if (algorithm === 'mldsa87-sha384') {
    if (key.algorithm !== 'mldsa87' || !isEvenHex(sigHex) || !isEvenHex(key.public_key_hex)) {
      return false;
    }
    if (typeof native.vesAgileVerifySha384Digest !== 'function') return null;
    return Boolean(
      native.vesAgileVerifySha384Digest(
        'mldsa87',
        sha384,
        null,
        Buffer.from(sigHex, 'hex'),
        null,
        Buffer.from(key.public_key_hex, 'hex'),
      ),
    );
  }
  if (algorithm === 'ed25519+mldsa87-sha384') {
    if (
      key.algorithm !== 'ed25519+mldsa87' ||
      !isEvenHex(sigHex) ||
      sigHex.length <= 128 ||
      !/^[0-9a-f]{64}$/i.test(key.ed25519_public_key_hex) ||
      !isEvenHex(key.mldsa87_public_key_hex)
    ) {
      return false;
    }
    if (typeof native.vesAgileVerifySha384Digest !== 'function') return null;
    return Boolean(
      native.vesAgileVerifySha384Digest(
        'ed25519+mldsa87',
        sha384,
        Buffer.from(sigHex.slice(0, 128), 'hex'),
        Buffer.from(sigHex.slice(128), 'hex'),
        Buffer.from(key.ed25519_public_key_hex, 'hex'),
        Buffer.from(key.mldsa87_public_key_hex, 'hex'),
      ),
    );
  }
  const digest32 = sha384.subarray(0, 32);
  if (algorithm === 'mldsa87') {
    if (key.algorithm !== 'mldsa87' || !isEvenHex(sigHex) || !isEvenHex(key.public_key_hex)) {
      return false;
    }
    return Boolean(
      native.vesAgileVerifyEventSignature(
        'mldsa87',
        digest32,
        null,
        Buffer.from(sigHex, 'hex'),
        null,
        Buffer.from(key.public_key_hex, 'hex'),
      ),
    );
  }
  if (algorithm === 'ed25519+mldsa87') {
    if (
      key.algorithm !== 'ed25519+mldsa87' ||
      !isEvenHex(sigHex) ||
      sigHex.length <= 128 ||
      !/^[0-9a-f]{64}$/i.test(key.ed25519_public_key_hex) ||
      !isEvenHex(key.mldsa87_public_key_hex)
    ) {
      return false;
    }
    return Boolean(
      native.vesAgileVerifyEventSignature(
        'ed25519+mldsa87',
        digest32,
        Buffer.from(sigHex.slice(0, 128), 'hex'),
        Buffer.from(sigHex.slice(128), 'hex'),
        Buffer.from(key.ed25519_public_key_hex, 'hex'),
        Buffer.from(key.mldsa87_public_key_hex, 'hex'),
      ),
    );
  }
  return false;
}

/**
 * Policy-aware offline verifier for a `SignedStateProof` (`ed25519`, `mldsa87`,
 * `mldsa87-sha384`, `ed25519+mldsa87`, or `ed25519+mldsa87-sha384`).
 *
 * `trustedKey` may be a tagged `QuorumTrustedKey` object or a hex public key string
 * (64-char Ed25519 or 5184-char ML-DSA-87).
 */
export function verifySignedStateProofWithPolicy(signed, trustedKey, policy = 'legacy_compatible') {
  const normalizedPolicy = parseSecurityPolicy(policy);
  if (!normalizedPolicy) {
    return {
      valid: false,
      expected_root: '',
      actual_root: '',
      signer_id: signed?.signer_id || null,
      errors: [
        `unsupported security policy '${policy}' (expected legacy_compatible, post_quantum_required, or cnsa2_strict)`,
      ],
    };
  }
  if (!signed || typeof signed !== 'object' || !signed.proof) {
    return {
      valid: false,
      expected_root: '',
      actual_root: '',
      signer_id: null,
      errors: ['Invalid signed state proof object'],
    };
  }

  const normalizedKey = normalizeTrustedKey(trustedKey);
  if (!normalizedKey) {
    const base = verifyStateProofOffline(signed.proof);
    return {
      valid: false,
      expected_root: base.expected_root,
      actual_root: base.actual_root,
      signer_id: signed.signer_id || null,
      errors: [...base.errors, 'invalid trusted verifying key'],
    };
  }

  if (!policyAllowsSignatureAlgorithm(normalizedPolicy, signed.signature_algorithm)) {
    const base = verifyStateProofOffline(signed.proof);
    return {
      valid: false,
      expected_root: base.expected_root,
      actual_root: base.actual_root,
      signer_id: signed.signer_id || null,
      errors: [
        ...base.errors,
        `signature algorithm '${signed.signature_algorithm}' violates security policy ${normalizedPolicy}`,
      ],
    };
  }

  if (signed.signature_algorithm === 'ed25519') {
    if (normalizedKey.algorithm !== 'ed25519') {
      const base = verifyStateProofOffline(signed.proof);
      return {
        valid: false,
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        signer_id: signed.signer_id || null,
        errors: [
          ...base.errors,
          `trusted key algorithm '${normalizedKey.algorithm}' does not match ed25519 signature`,
        ],
      };
    }
    return verifySignedStateProofOffline(signed, normalizedKey.public_key_hex);
  }

  const wasm = getWasmPqc();
  if (wasm && typeof wasm.verifySignedStateProofWithPolicy === 'function') {
    try {
      const res = wasm.verifySignedStateProofWithPolicy(
        JSON.stringify(signed),
        JSON.stringify(normalizedKey),
        normalizedPolicy,
      );
      return {
        ...res,
        signer_id: signed.signer_id || null,
      };
    } catch (err) {
      const base = verifyStateProofOffline(signed.proof);
      return {
        valid: false,
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        signer_id: signed.signer_id || null,
        errors: [...base.errors, err instanceof Error ? err.message : String(err)],
      };
    }
  }

  const base = verifyStateProofOffline(signed.proof);
  const errors = [...base.errors];
  const native = getNativePqc();
  if (!native) {
    errors.push(
      `post-quantum verification for '${signed.signature_algorithm}' requires @stateset/embedded or @stateset/embedded-wasm`,
    );
  } else {
    const ok = verifyPqcAttestationNative(
      native,
      signed.proof,
      signed.signer_id,
      signed.signed_at,
      signed.signature_algorithm,
      signed.signature_hex,
      normalizedKey,
    );
    if (ok === null) {
      errors.push(
        `installed @stateset/embedded does not expose vesAgileVerifySha384Digest for '${signed.signature_algorithm}'`,
      );
    } else if (!ok) {
      errors.push(`${signed.signature_algorithm} state proof signature verification failed`);
    }
  }
  return {
    valid: errors.length === 0,
    expected_root: base.expected_root,
    actual_root: base.actual_root,
    signer_id: signed.signer_id || null,
    errors,
  };
}

/**
 * Policy-aware algorithm-agile offline verifier for an M-of-N `QuorumSignedStateProof`
 * supporting `ed25519`, `mldsa87`, `mldsa87-sha384`, `ed25519+mldsa87`, and
 * `ed25519+mldsa87-sha384`.
 *
 * `trustedKeys` maps `signer_id -> QuorumTrustedKey | hexString`.
 */
export function verifyQuorumStateProofWithPolicy(
  quorum,
  trustedKeys,
  requiredThreshold,
  policy = 'legacy_compatible',
) {
  const normalizedPolicy = parseSecurityPolicy(policy);
  if (!normalizedPolicy) {
    return {
      valid: false,
      threshold: requiredThreshold ?? 0,
      valid_signers: [],
      expected_root: '',
      actual_root: '',
      errors: [
        `unsupported security policy '${policy}' (expected legacy_compatible, post_quantum_required, or cnsa2_strict)`,
      ],
    };
  }
  if (!quorum || typeof quorum !== 'object' || !quorum.proof) {
    return {
      valid: false,
      threshold: requiredThreshold ?? 0,
      valid_signers: [],
      expected_root: '',
      actual_root: '',
      errors: ['Invalid quorum state proof object'],
    };
  }

  const normalizedMap = {};
  let allEd25519Keys = true;
  for (const [signerId, rawKey] of Object.entries(trustedKeys || {})) {
    const parsed = normalizeTrustedKey(rawKey);
    if (parsed) {
      normalizedMap[signerId] = parsed;
      if (parsed.algorithm !== 'ed25519') allEd25519Keys = false;
    } else {
      allEd25519Keys = false;
    }
  }

  const sigs = Array.isArray(quorum.signatures) ? quorum.signatures : [];
  const allEd25519Sigs = sigs.every((s) => s?.signature_algorithm === 'ed25519');
  if (normalizedPolicy === 'legacy_compatible' && allEd25519Sigs && allEd25519Keys) {
    const flatKeys = Object.fromEntries(
      Object.entries(normalizedMap).map(([id, k]) => [id, k.public_key_hex]),
    );
    return verifyQuorumStateProofOffline(quorum, flatKeys, requiredThreshold);
  }

  const wasm = getWasmPqc();
  if (wasm && typeof wasm.verifyQuorumStateProofWithPolicy === 'function') {
    try {
      return wasm.verifyQuorumStateProofWithPolicy(
        JSON.stringify(quorum),
        JSON.stringify(normalizedMap),
        requiredThreshold,
        normalizedPolicy,
      );
    } catch (err) {
      const base = verifyStateProofOffline(quorum.proof);
      return {
        valid: false,
        threshold: requiredThreshold ?? 0,
        valid_signers: [],
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        errors: [...base.errors, err instanceof Error ? err.message : String(err)],
      };
    }
  }

  const base = verifyStateProofOffline(quorum.proof);
  const errors = [...base.errors];
  const validSigners = [];
  const seenSigners = new Set();

  if (!Number.isInteger(requiredThreshold) || requiredThreshold < 1) {
    errors.push('requiredThreshold must be a positive integer');
  }
  if ((quorum.threshold ?? 0) < requiredThreshold) {
    errors.push(
      `proof threshold ${quorum.threshold ?? 0} is below required threshold ${requiredThreshold}`,
    );
  }

  const native = getNativePqc();
  for (const entry of sigs) {
    if (!entry || typeof entry.signer_id !== 'string' || !entry.signer_id.trim()) {
      errors.push('quorum signature entry missing signer_id');
      continue;
    }
    if (seenSigners.has(entry.signer_id)) {
      errors.push(`duplicate signer attestation for ${entry.signer_id}`);
      continue;
    }
    seenSigners.add(entry.signer_id);
    if (!policyAllowsSignatureAlgorithm(normalizedPolicy, entry.signature_algorithm)) {
      errors.push(
        `signer ${entry.signer_id} uses algorithm '${entry.signature_algorithm}' which violates security policy ${normalizedPolicy}`,
      );
      continue;
    }
    const key = normalizedMap[entry.signer_id];
    if (!key) continue;

    if (entry.signature_algorithm === 'ed25519') {
      if (key.algorithm !== 'ed25519') {
        errors.push(`trusted key for ${entry.signer_id} is not an Ed25519 key`);
        continue;
      }
      const sub = verifySignedStateProofOffline(
        {
          proof: quorum.proof,
          signer_id: entry.signer_id,
          signature_algorithm: entry.signature_algorithm,
          signature_hex: entry.signature_hex,
          signed_at: entry.signed_at,
        },
        key.public_key_hex,
      );
      if (sub.valid) validSigners.push(entry.signer_id);
      else errors.push(...sub.errors);
      continue;
    }

    if (!native) {
      errors.push(
        `post-quantum verification for signer ${entry.signer_id} (${entry.signature_algorithm}) requires @stateset/embedded or @stateset/embedded-wasm`,
      );
      continue;
    }
    const ok = verifyPqcAttestationNative(
      native,
      quorum.proof,
      entry.signer_id,
      entry.signed_at,
      entry.signature_algorithm,
      entry.signature_hex,
      key,
    );
    if (ok === true) {
      validSigners.push(entry.signer_id);
    } else if (ok === null) {
      errors.push(
        `installed @stateset/embedded does not expose vesAgileVerifySha384Digest for '${entry.signature_algorithm}'`,
      );
    } else {
      errors.push(
        `${entry.signature_algorithm} signature verification failed for signer ${entry.signer_id}`,
      );
    }
  }

  if (validSigners.length < requiredThreshold) {
    errors.push(
      `quorum not met: ${validSigners.length} valid trusted signer(s) < required threshold ${requiredThreshold}`,
    );
  }

  return {
    valid: errors.length === 0,
    threshold: requiredThreshold,
    valid_signers: validSigners,
    expected_root: base.expected_root,
    actual_root: base.actual_root,
    errors,
  };
}

const PQ_FINALITY_DOMAIN = Buffer.from('VES_PQ_FINALITY_SHA384_V1', 'utf8');

function encodePqFinalityString(s) {
  const bytes = Buffer.from(s, 'utf8');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(bytes.length >>> 0, 0);
  return Buffer.concat([len, bytes]);
}

function parsePqFinalityU64(value, label) {
  if (typeof value === 'bigint') {
    if (value < 0n || value > 0xffff_ffff_ffff_ffffn) {
      throw new Error(`${label} out of u64 range`);
    }
    return value;
  }
  if (typeof value === 'number' && Number.isInteger(value) && value >= 0) {
    return BigInt(value);
  }
  throw new Error(`${label} must be a non-negative integer`);
}

function encodePqFinalityU64BE(value) {
  const buf = Buffer.alloc(8);
  buf.writeBigUInt64BE(value, 0);
  return buf;
}

function parsePqFinalityHex(value, label) {
  if (Buffer.isBuffer(value)) return value;
  if (value instanceof Uint8Array) return Buffer.from(value);
  if (typeof value === 'string') {
    const hex = value.startsWith('0x') || value.startsWith('0X') ? value.slice(2) : value;
    if (hex.length === 0 || hex.length % 2 !== 0 || !/^[0-9a-f]+$/i.test(hex)) {
      throw new Error(`${label} must be valid non-empty hex`);
    }
    return Buffer.from(hex, 'hex');
  }
  throw new Error(`${label} must be hex string or Buffer`);
}

function normalizePqFinalityWitnessSpec(raw) {
  if (typeof raw !== 'string') return null;
  switch (raw.trim().toLowerCase()) {
    case 'ml-dsa87':
    case 'mldsa87':
      return {
        canonicalType: 'ml-dsa87',
        agileAlgorithm: 'mldsa87',
        family: 'module-lattice',
      };
    case 'slh-dsa-sha2-128s':
    case 'slh_dsa_sha2_128s':
      return {
        canonicalType: 'slh-dsa-sha2-128s',
        agileAlgorithm: 'slh-dsa-sha2-128s',
        family: 'hash-based',
      };
    default:
      return null;
  }
}

/**
 * Compute the domain-separated 48-byte SHA-384 digest of a dual-family
 * `PqFinalityCheckpoint` (`VES_PQ_FINALITY_SHA384_V1`).
 */
export function computePqFinalityDigestSha384(checkpoint) {
  if (!checkpoint || typeof checkpoint !== 'object') {
    throw new Error('Invalid PQ finality checkpoint object');
  }
  const tenantId = checkpoint.tenant_id ?? checkpoint.tenantId;
  const storeId = checkpoint.store_id ?? checkpoint.storeId;
  if (typeof tenantId !== 'string' || typeof storeId !== 'string') {
    throw new Error('PQ finality checkpoint tenant_id and store_id must be strings');
  }
  const epoch = parsePqFinalityU64(checkpoint.epoch, 'epoch');
  const startSeq = parsePqFinalityU64(
    checkpoint.start_sequence ?? checkpoint.startSequence,
    'start_sequence',
  );
  const endSeq = parsePqFinalityU64(
    checkpoint.end_sequence ?? checkpoint.endSequence,
    'end_sequence',
  );
  const merkleRoot = parsePqFinalityHex(
    checkpoint.merkle_root_sha384 ?? checkpoint.merkleRootSha384,
    'merkle_root_sha384',
  );
  if (merkleRoot.length !== 48) {
    throw new Error(`merkle_root_sha384 must be 48 bytes, got ${merkleRoot.length}`);
  }
  const prevRaw = checkpoint.previous_checkpoint_sha384 ?? checkpoint.previousCheckpointSha384;
  let prevBuf = null;
  if (prevRaw !== undefined && prevRaw !== null) {
    prevBuf = parsePqFinalityHex(prevRaw, 'previous_checkpoint_sha384');
    if (prevBuf.length !== 48) {
      throw new Error(`previous_checkpoint_sha384 must be 48 bytes, got ${prevBuf.length}`);
    }
  }

  const hasher = createHash('sha384')
    .update(PQ_FINALITY_DOMAIN)
    .update(encodePqFinalityString(tenantId))
    .update(encodePqFinalityString(storeId))
    .update(encodePqFinalityU64BE(epoch))
    .update(encodePqFinalityU64BE(startSeq))
    .update(encodePqFinalityU64BE(endSeq))
    .update(merkleRoot);
  if (prevBuf) {
    hasher.update(Buffer.from([1])).update(prevBuf);
  } else {
    hasher.update(Buffer.from([0]));
  }
  return hasher.digest();
}

/**
 * Offline verifier for a dual-family PQ hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`).
 * Verifies FIPS 204 `ML-DSA-87` (`module-lattice`) and FIPS 205 `SLH-DSA-SHA2-128s`
 * (`hash-based`) witness attestations against `policy`.
 */
export function verifyPqFinalityCheckpointOffline(checkpoint, policy) {
  const errors = [];
  const rejectedAttestations = [];
  let checkpointSha384;
  try {
    checkpointSha384 = computePqFinalityDigestSha384(checkpoint);
  } catch (err) {
    return {
      finalized: false,
      checkpoint_sha384: '',
      quorum_threshold: 0,
      require_dual_family: true,
      verified_witnesses: [],
      verified_families: [],
      rejected_attestations: [],
      errors: [err instanceof Error ? err.message : String(err)],
    };
  }

  const checkpointHex = checkpointSha384.toString('hex');
  const quorumThreshold = Number(policy?.quorum_threshold ?? policy?.quorumThreshold ?? 0);
  const requireDualFamily = Boolean(
    policy?.require_dual_family ?? policy?.requireDualFamily ?? true,
  );
  const witnesses =
    policy?.witnesses && typeof policy.witnesses === 'object' ? policy.witnesses : {};

  if (!Number.isInteger(quorumThreshold) || quorumThreshold < 1) {
    errors.push('policy quorum_threshold must be a positive integer');
    return {
      finalized: false,
      checkpoint_sha384: checkpointHex,
      quorum_threshold: quorumThreshold,
      require_dual_family: requireDualFamily,
      verified_witnesses: [],
      verified_families: [],
      rejected_attestations: [],
      errors,
    };
  }

  const startSeq = parsePqFinalityU64(
    checkpoint.start_sequence ?? checkpoint.startSequence,
    'start_sequence',
  );
  const endSeq = parsePqFinalityU64(
    checkpoint.end_sequence ?? checkpoint.endSequence,
    'end_sequence',
  );
  if (startSeq > endSeq) {
    errors.push(`checkpoint start_sequence (${startSeq}) exceeds end_sequence (${endSeq})`);
    return {
      finalized: false,
      checkpoint_sha384: checkpointHex,
      quorum_threshold: quorumThreshold,
      require_dual_family: requireDualFamily,
      verified_witnesses: [],
      verified_families: [],
      rejected_attestations: [],
      errors,
    };
  }

  const attestations = Array.isArray(checkpoint.attestations) ? checkpoint.attestations : [];
  const hasLmsWitness =
    Object.values(witnesses).some(
      (w) => typeof w?.type === 'string' && w.type.trim().toLowerCase() === 'lms-sha256',
    ) ||
    attestations.some(
      (a) =>
        typeof a?.signature?.type === 'string' &&
        a.signature.type.trim().toLowerCase() === 'lms-sha256',
    );

  const native = getNativePqc();
  const wasm = getWasmPqc();
  if (
    wasm &&
    typeof wasm.verifyPqFinalityCheckpoint === 'function' &&
    (hasLmsWitness || !native || typeof native.vesAgileVerifyEventSignature !== 'function')
  ) {
    try {
      const wasmRes = wasm.verifyPqFinalityCheckpoint(
        JSON.stringify(checkpoint),
        JSON.stringify(policy),
      );
      return {
        finalized: Boolean(wasmRes.finalized),
        checkpoint_sha384: String(wasmRes.checkpoint_sha384 || checkpointHex),
        quorum_threshold: Number(wasmRes.quorum_threshold ?? quorumThreshold),
        require_dual_family: Boolean(wasmRes.require_dual_family ?? requireDualFamily),
        verified_witnesses: Array.isArray(wasmRes.verified_witnesses)
          ? wasmRes.verified_witnesses
          : [],
        verified_families: Array.isArray(wasmRes.verified_families)
          ? wasmRes.verified_families
          : [],
        rejected_attestations: [],
        errors: Array.isArray(wasmRes.errors) ? wasmRes.errors : [],
      };
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
      return {
        finalized: false,
        checkpoint_sha384: checkpointHex,
        quorum_threshold: quorumThreshold,
        require_dual_family: requireDualFamily,
        verified_witnesses: [],
        verified_families: [],
        rejected_attestations: [],
        errors,
      };
    }
  }

  if (!native || typeof native.vesAgileVerifyEventSignature !== 'function') {
    errors.push(
      'dual-family PQ finality verification requires @stateset/embedded or @stateset/embedded-wasm',
    );
    return {
      finalized: false,
      checkpoint_sha384: checkpointHex,
      quorum_threshold: quorumThreshold,
      require_dual_family: requireDualFamily,
      verified_witnesses: [],
      verified_families: [],
      rejected_attestations: [],
      errors,
    };
  }

  const digest32 = createHash('sha256')
    .update(PQ_FINALITY_DOMAIN)
    .update(checkpointSha384)
    .digest();
  const verifiedWitnesses = new Set();
  const verifiedFamilies = new Set();

  for (const att of attestations) {
    const witnessId = att?.witness_id ?? att?.witnessId;
    if (typeof witnessId !== 'string' || !witnessId.trim()) {
      rejectedAttestations.push('attestation missing witness_id');
      continue;
    }
    if (!Object.prototype.hasOwnProperty.call(witnesses, witnessId)) {
      rejectedAttestations.push(`unknown witness_id "${witnessId}"`);
      continue;
    }
    const pubEntry = witnesses[witnessId];
    const pubSpec = normalizePqFinalityWitnessSpec(pubEntry?.type);
    const sigSpec = normalizePqFinalityWitnessSpec(att?.signature?.type);
    if (!pubSpec || !sigSpec) {
      rejectedAttestations.push(
        `unsupported witness algorithm for "${witnessId}" (policy=${String(pubEntry?.type)}, sig=${String(att?.signature?.type)})`,
      );
      continue;
    }
    if (pubSpec.canonicalType !== sigSpec.canonicalType) {
      rejectedAttestations.push(
        `witness "${witnessId}" algorithm mismatch (policy=${pubSpec.canonicalType}, sig=${sigSpec.canonicalType})`,
      );
      continue;
    }
    try {
      const pubKeyBytes = parsePqFinalityHex(
        pubEntry.public_key ?? pubEntry.publicKey,
        `${witnessId}.public_key`,
      );
      const sigBytes = parsePqFinalityHex(att.signature.signature, `${witnessId}.signature`);
      const ok = Boolean(
        native.vesAgileVerifyEventSignature(
          pubSpec.agileAlgorithm,
          digest32,
          null,
          sigBytes,
          null,
          pubKeyBytes,
        ),
      );
      if (ok) {
        verifiedWitnesses.add(witnessId);
        verifiedFamilies.add(pubSpec.family);
      } else {
        rejectedAttestations.push(`invalid ${pubSpec.canonicalType} signature from "${witnessId}"`);
      }
    } catch (err) {
      rejectedAttestations.push(
        `witness "${witnessId}" verification error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  const meetsQuorum = verifiedWitnesses.size >= quorumThreshold;
  const meetsDiversity =
    !requireDualFamily ||
    (verifiedFamilies.has('module-lattice') && verifiedFamilies.has('hash-based'));

  if (!meetsQuorum) {
    errors.push(
      `insufficient valid PQ finality witnesses: got ${verifiedWitnesses.size}, required ${quorumThreshold}`,
    );
  }
  if (!meetsDiversity) {
    errors.push(
      `dual-family PQ finality requirement not met: observed [${[...verifiedFamilies].sort().join(', ') || 'none'}], required both module-lattice and hash-based`,
    );
  }

  return {
    finalized: meetsQuorum && meetsDiversity,
    checkpoint_sha384: checkpointHex,
    quorum_threshold: quorumThreshold,
    require_dual_family: requireDualFamily,
    verified_witnesses: [...verifiedWitnesses].sort(),
    verified_families: [...verifiedFamilies].sort(),
    rejected_attestations: rejectedAttestations,
    errors,
  };
}

function encodeU32BE(n) {
  const buf = Buffer.alloc(4);
  buf.writeUInt32BE(n >>> 0, 0);
  return buf;
}

function encodeLenPrefixedUtf8(str) {
  const bytes = Buffer.from(String(str), 'utf8');
  return Buffer.concat([encodeU32BE(bytes.length), bytes]);
}

function uuidTo16Bytes(uuid) {
  const clean = String(uuid || '').replace(/-/g, '');
  if (!/^[0-9a-fA-F]{32}$/.test(clean)) {
    throw new Error(`invalid UUID in payload AAD: ${uuid}`);
  }
  return Buffer.from(clean, 'hex');
}

function computeVesPayloadAadHex(aadParams, plainHashHex) {
  const plainHash = Buffer.from(String(plainHashHex).replace(/^0x/i, ''), 'hex');
  if (plainHash.length !== 32) {
    throw new Error('payload_plain_hash must be 32 bytes (64 hex chars)');
  }
  const h = createHash('sha256');
  h.update(Buffer.from('VES_PAYLOAD_AAD_V1', 'ascii'));
  h.update(encodeU32BE(aadParams.ves_version ?? aadParams.vesVersion ?? 1));
  h.update(uuidTo16Bytes(aadParams.tenant_id ?? aadParams.tenantId));
  h.update(uuidTo16Bytes(aadParams.store_id ?? aadParams.storeId));
  h.update(uuidTo16Bytes(aadParams.event_id ?? aadParams.eventId));
  h.update(uuidTo16Bytes(aadParams.source_agent_id ?? aadParams.sourceAgentId));
  h.update(encodeU32BE(aadParams.agent_key_id ?? aadParams.agentKeyId ?? 1));
  h.update(encodeLenPrefixedUtf8(aadParams.entity_type ?? aadParams.entityType ?? ''));
  h.update(encodeLenPrefixedUtf8(aadParams.entity_id ?? aadParams.entityId ?? ''));
  h.update(encodeLenPrefixedUtf8(aadParams.event_type ?? aadParams.eventType ?? ''));
  h.update(encodeLenPrefixedUtf8(aadParams.created_at ?? aadParams.createdAt ?? ''));
  h.update(plainHash);
  return h.digest('hex');
}

/**
 * Offline verifier for CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM`
 * confidential payload envelopes (`payload_encrypted` or shared conformance vector JSON).
 *
 * Enforces strict CNSA 2.0 invariants (refuses HKDF-SHA256, ML-KEM-768, or hybrid X25519
 * shares), validates ML-KEM-1024 ciphertext length (1568 bytes), recomputes AAD if
 * `aad_params` are provided, and cryptographically decrypts + verifies plaintext when
 * a 64-byte ML-KEM-1024 seed is available.
 *
 * @param {object} doc
 * @param {{ seedHex?: string, recipientKid?: number }} [options]
 */
export function verifyCnsa2PayloadOffline(doc, options = {}) {
  const errors = [];
  if (!doc || typeof doc !== 'object') {
    return {
      valid: false,
      profile: null,
      kem: null,
      kdf: null,
      aead: null,
      recipient_count: 0,
      decrypted: false,
      verifier_engine: 'structural',
      aad_hex: null,
      errors: ['input must be a JSON object'],
    };
  }

  const envelope =
    doc.payload_encrypted && typeof doc.payload_encrypted === 'object'
      ? doc.payload_encrypted
      : doc;
  const hpke = envelope.hpke && typeof envelope.hpke === 'object' ? envelope.hpke : {};
  const recipients = Array.isArray(envelope.recipients) ? envelope.recipients : [];

  if (envelope.enc_version !== 4) {
    errors.push(`CNSA 2.0 payload requires enc_version=4, got ${envelope.enc_version}`);
  }
  if (envelope.profile !== 'cnsa-2.0') {
    errors.push(`CNSA 2.0 payload requires profile="cnsa-2.0", got ${envelope.profile}`);
  }
  if (envelope.aead !== 'AES-256-GCM') {
    errors.push(`CNSA 2.0 payload requires aead="AES-256-GCM", got ${envelope.aead}`);
  }
  if (hpke.mode !== 'pqc-cnsa2') {
    errors.push(`CNSA 2.0 payload requires hpke.mode="pqc-cnsa2", got ${hpke.mode}`);
  }
  if (hpke.kem !== 'mlkem1024') {
    errors.push(`CNSA 2.0 payload requires hpke.kem="mlkem1024", got ${hpke.kem}`);
  }
  if (hpke.kdf !== 'HKDF-SHA384') {
    errors.push(`CNSA 2.0 payload requires hpke.kdf="HKDF-SHA384", got ${hpke.kdf}`);
  }
  if (hpke.aead !== 'AES-256-GCM') {
    errors.push(`CNSA 2.0 payload requires hpke.aead="AES-256-GCM", got ${hpke.aead}`);
  }
  if (recipients.length === 0) {
    errors.push('CNSA 2.0 payload envelope must have at least one ML-KEM-1024 recipient');
  }

  for (let idx = 0; idx < recipients.length; idx += 1) {
    const r = recipients[idx];
    if (r?.wrap_alg !== 'mlkem1024+hkdf-sha384') {
      errors.push(`recipient[${idx}] wrap_alg must be "mlkem1024+hkdf-sha384", got ${r?.wrap_alg}`);
    }
    if (r?.ephemeral_x25519_pk || r?.ephemeral_pk_b64u) {
      errors.push(`recipient[${idx}] carries forbidden classical X25519 share under cnsa-2.0`);
    }
    const ctField = r?.mlkem_ct_b64u ?? r?.ml_kem_ct_b64u ?? r?.ml_kem_ct;
    if (typeof ctField !== 'string' || !ctField.length) {
      errors.push(`recipient[${idx}] missing ML-KEM-1024 ciphertext (mlkem_ct_b64u)`);
    } else {
      const ctLen = Buffer.from(ctField, 'base64url').length;
      if (ctLen !== 1568) {
        errors.push(`recipient[${idx}] ML-KEM-1024 ciphertext must be 1568 bytes, got ${ctLen}`);
      }
    }
  }

  let computedAadHex = null;
  const plainHashHex = doc.expected_payload_plain_hash_hex ?? doc.payload_plain_hash_hex ?? null;
  if (doc.aad_params && plainHashHex) {
    try {
      computedAadHex = computeVesPayloadAadHex(doc.aad_params, plainHashHex);
      if (
        typeof doc.expected_payload_aad_hex === 'string' &&
        doc.expected_payload_aad_hex.toLowerCase() !== computedAadHex.toLowerCase()
      ) {
        errors.push(
          `expected_payload_aad_hex mismatch: expected ${doc.expected_payload_aad_hex}, got ${computedAadHex}`,
        );
      }
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
    }
  } else if (typeof doc.expected_payload_aad_hex === 'string') {
    computedAadHex = doc.expected_payload_aad_hex;
  }

  const seedHex = options.seedHex || doc.recipient?.pq_seed_hex || null;
  const kid =
    options.recipientKid ??
    doc.recipient?.kid ??
    recipients[0]?.recipient_kid ??
    recipients[0]?.kid ??
    null;
  let decrypted = false;
  let verifierEngine = 'structural';

  if (seedHex && computedAadHex && plainHashHex && kid !== null && errors.length === 0) {
    const native = getNativePqc();
    const wasm = getWasmPqc();
    try {
      let plainObj = null;
      if (native && typeof native.vesCnsa2DecryptPayload === 'function') {
        const plainStr = native.vesCnsa2DecryptPayload(
          JSON.stringify(envelope),
          Buffer.from(computedAadHex.replace(/^0x/i, ''), 'hex'),
          Number(kid),
          {
            algorithm: 'mlkem1024',
            pqSeed: Buffer.from(String(seedHex).replace(/^0x/i, ''), 'hex'),
          },
          Buffer.from(String(plainHashHex).replace(/^0x/i, ''), 'hex'),
        );
        plainObj = JSON.parse(plainStr);
        verifierEngine = 'native';
      } else if (wasm && typeof wasm.decryptPayloadCnsa2 === 'function') {
        const plainStr = wasm.decryptPayloadCnsa2(
          JSON.stringify(envelope),
          computedAadHex,
          Number(kid),
          String(seedHex),
          String(plainHashHex),
        );
        plainObj = JSON.parse(plainStr);
        verifierEngine = 'wasm';
      } else {
        errors.push(
          'cryptographic ML-KEM-1024 decryption requires @stateset/embedded or @stateset/embedded-wasm',
        );
      }

      if (plainObj !== null) {
        decrypted = true;
        if (doc.plaintext_payload !== undefined) {
          if (canonicalJson(plainObj) !== canonicalJson(doc.plaintext_payload)) {
            decrypted = false;
            errors.push('decrypted plaintext does not match expected plaintext_payload');
          }
        }
      }
    } catch (err) {
      errors.push(
        `ML-KEM-1024 decryption failed: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  return {
    valid: errors.length === 0,
    profile: envelope.profile ?? null,
    kem: hpke.kem ?? null,
    kdf: hpke.kdf ?? null,
    aead: hpke.aead ?? envelope.aead ?? null,
    recipient_count: recipients.length,
    decrypted,
    verifier_engine: verifierEngine,
    aad_hex: computedAadHex,
    errors,
  };
}

export function checkpointHashIsValid(checkpoint) {
  if (!checkpoint || typeof checkpoint !== 'object') return false;
  if (!SUPPORTED_HASH_ALGORITHMS.has(checkpoint.algorithm)) return false;
  return (
    checkpoint.checkpoint_hash ===
    hashHex(
      {
        contract_version: checkpoint.contract_version,
        algorithm: checkpoint.algorithm,
        entries: checkpoint.entries,
        head_hash: checkpoint.head_hash,
        generated_at: checkpoint.generated_at,
      },
      checkpoint.algorithm,
    )
  );
}

export function verifyAuditBundle(bundle) {
  if (!bundle || typeof bundle !== 'object') {
    throw new Error('audit bundle must be a JSON object');
  }
  if (bundle.contract_version !== '1.0' || !SUPPORTED_HASH_ALGORITHMS.has(bundle.algorithm)) {
    throw new Error(
      `unsupported audit bundle contract ${bundle.contract_version} / algorithm ${bundle.algorithm}`,
    );
  }
  if (!Array.isArray(bundle.entries)) {
    throw new Error('audit bundle is missing entries array');
  }

  let previous = null;
  let lastSequence = null;
  let entries = 0;

  for (const entry of bundle.entries) {
    entries += 1;
    const computed = receiptAuditHash(
      previous,
      entry.request_hash,
      entry.receipt,
      bundle.algorithm,
    );
    if (
      (lastSequence !== null && entry.sequence <= lastSequence) ||
      entry.previous_audit_hash !== previous ||
      entry.audit_hash !== computed
    ) {
      return {
        valid: false,
        entries,
        head_hash: previous,
        first_invalid_sequence: entry.sequence,
        reason: 'hash_chain_mismatch',
      };
    }
    lastSequence = entry.sequence;
    previous = entry.audit_hash;
  }

  const checkpoint = bundle.checkpoint;
  if (
    !checkpoint ||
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
      reason: 'checkpoint_mismatch',
    };
  }

  return {
    valid: true,
    entries,
    head_hash: previous,
    checkpoint_hash: checkpoint.checkpoint_hash,
    first_invalid_sequence: null,
    reason: null,
  };
}

/**
 * Cross-check an externally retained checkpoint against a verified bundle.
 * Allows catching history-rewrite / truncation attacks where an attacker
 * regenerates both the chain and bundle checkpoint from scratch.
 */
export function verifyCheckpointPin(bundle, pinnedCheckpoint) {
  if (!checkpointHashIsValid(pinnedCheckpoint)) {
    return { valid: false, reason: 'pinned_checkpoint_corrupt' };
  }
  const targetEntries = pinnedCheckpoint.entries;
  if (targetEntries > bundle.entries.length) {
    return {
      valid: false,
      reason: `bundle_truncated: expected at least ${targetEntries} entries, found ${bundle.entries.length}`,
    };
  }
  const actualHeadAtPin = targetEntries === 0 ? null : bundle.entries[targetEntries - 1].audit_hash;
  if (actualHeadAtPin !== pinnedCheckpoint.head_hash) {
    return {
      valid: false,
      reason: `history_fork_at_entry_${targetEntries}: expected head ${pinnedCheckpoint.head_hash}, got ${actualHeadAtPin}`,
    };
  }
  return { valid: true, reason: null };
}

export function checkpointSigningHash(checkpoint) {
  return createHash('sha256').update(canonicalJson(checkpoint)).digest();
}

export function checkpointSigningHashSha384(checkpoint) {
  return createHash('sha384').update(canonicalJson(checkpoint)).digest();
}

const SUPPORTED_CHECKPOINT_SIG_ALGS = new Set([
  'ed25519',
  'mldsa87',
  'ed25519+mldsa87',
  'mldsa87-sha384',
  'ed25519+mldsa87-sha384',
]);

function isEvenHex(str) {
  return (
    typeof str === 'string' && str.length > 0 && str.length % 2 === 0 && /^[0-9a-f]+$/i.test(str)
  );
}

export function verifySignedCheckpoint(
  signed,
  registryDoc,
  requiredSigner,
  verifyAt,
  options = {},
) {
  const registry = registryDoc?.keys ?? registryDoc;
  if (!signed || !registry || typeof registry !== 'object') return false;
  const securityPolicy = parseSecurityPolicy(options.securityPolicy ?? 'legacy_compatible');
  if (!securityPolicy || !policyAllowsSignatureAlgorithm(securityPolicy, signed.algorithm)) {
    return false;
  }
  const now = Date.parse(verifyAt ?? new Date().toISOString());
  const generated = Date.parse(signed.checkpoint?.generated_at);
  if (
    Number.isNaN(now) ||
    Number.isNaN(generated) ||
    !SUPPORTED_CHECKPOINT_SIG_ALGS.has(signed.algorithm) ||
    !requiredSigner?.trim() ||
    signed.signer_id !== requiredSigner ||
    generated > now
  ) {
    return false;
  }
  const key = registry[signed.key_id];
  if (!key) return false;
  if (
    key.revoked ||
    key.signer_id !== signed.signer_id ||
    generated < Date.parse(key.valid_from) ||
    generated > Date.parse(key.valid_until) ||
    now > Date.parse(key.valid_until) ||
    !checkpointHashIsValid(signed.checkpoint)
  ) {
    return false;
  }

  const edPubHex = key.ed25519_public_key_hex ?? key.public_key_hex;
  const pqPubHex = key.mldsa87_public_key_hex ?? key.pq_public_key_hex;

  if (signed.algorithm === 'ed25519') {
    const edSig = signed.ed25519_signature ?? signed.signature;
    if (!/^[0-9a-f]{128}$/i.test(edSig ?? '') || !/^[0-9a-f]{64}$/i.test(edPubHex ?? '')) {
      return false;
    }
    const digest = checkpointSigningHash(signed.checkpoint);
    const der = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(edPubHex, 'hex'),
    ]);
    try {
      return verify(
        null,
        digest,
        createPublicKey({ key: der, format: 'der', type: 'spki' }),
        Buffer.from(edSig, 'hex'),
      );
    } catch {
      return false;
    }
  }

  const native = getNativePqc();
  if (!native) return false;

  if (signed.algorithm === 'mldsa87-sha384') {
    const sigHex = signed.pq_signature ?? signed.signature;
    if (
      typeof native.vesAgileVerifySha384Digest !== 'function' ||
      !isEvenHex(sigHex) ||
      !isEvenHex(pqPubHex)
    ) {
      return false;
    }
    try {
      const digest = checkpointSigningHashSha384(signed.checkpoint);
      return Boolean(
        native.vesAgileVerifySha384Digest(
          'mldsa87',
          digest,
          null,
          Buffer.from(sigHex, 'hex'),
          null,
          Buffer.from(pqPubHex, 'hex'),
        ),
      );
    } catch {
      return false;
    }
  }

  if (signed.algorithm === 'ed25519+mldsa87-sha384') {
    if (
      typeof native.vesAgileVerifySha384Digest !== 'function' ||
      !/^[0-9a-f]{64}$/i.test(edPubHex ?? '') ||
      !isEvenHex(pqPubHex)
    ) {
      return false;
    }
    let edSigHex = signed.ed25519_signature;
    let pqSigHex = signed.pq_signature;
    if (!edSigHex && !pqSigHex && isEvenHex(signed.signature) && signed.signature.length > 128) {
      edSigHex = signed.signature.slice(0, 128);
      pqSigHex = signed.signature.slice(128);
    }
    if (!/^[0-9a-f]{128}$/i.test(edSigHex ?? '') || !isEvenHex(pqSigHex)) return false;
    try {
      const digest = checkpointSigningHashSha384(signed.checkpoint);
      return Boolean(
        native.vesAgileVerifySha384Digest(
          'ed25519+mldsa87',
          digest,
          Buffer.from(edSigHex, 'hex'),
          Buffer.from(pqSigHex, 'hex'),
          Buffer.from(edPubHex, 'hex'),
          Buffer.from(pqPubHex, 'hex'),
        ),
      );
    } catch {
      return false;
    }
  }

  const digest = checkpointSigningHash(signed.checkpoint);

  if (signed.algorithm === 'mldsa87') {
    const sigHex = signed.pq_signature ?? signed.signature;
    if (!isEvenHex(sigHex) || !isEvenHex(pqPubHex)) return false;
    try {
      return Boolean(
        native.vesAgileVerifyEventSignature(
          'mldsa87',
          digest,
          null,
          Buffer.from(sigHex, 'hex'),
          null,
          Buffer.from(pqPubHex, 'hex'),
        ),
      );
    } catch {
      return false;
    }
  }

  // Hybrid ed25519+mldsa87: both signatures must verify
  if (!/^[0-9a-f]{64}$/i.test(edPubHex ?? '') || !isEvenHex(pqPubHex)) {
    return false;
  }
  let edSigHex = signed.ed25519_signature;
  let pqSigHex = signed.pq_signature;
  if (!edSigHex && !pqSigHex && isEvenHex(signed.signature) && signed.signature.length > 128) {
    edSigHex = signed.signature.slice(0, 128);
    pqSigHex = signed.signature.slice(128);
  }
  if (!/^[0-9a-f]{128}$/i.test(edSigHex ?? '') || !isEvenHex(pqSigHex)) return false;
  try {
    return Boolean(
      native.vesAgileVerifyEventSignature(
        'ed25519+mldsa87',
        digest,
        Buffer.from(edSigHex, 'hex'),
        Buffer.from(pqSigHex, 'hex'),
        Buffer.from(edPubHex, 'hex'),
        Buffer.from(pqPubHex, 'hex'),
      ),
    );
  } catch {
    return false;
  }
}

function readOptionalText(filePath) {
  try {
    return existsSync(filePath) ? readFileSync(filePath, 'utf8') : null;
  } catch {
    return null;
  }
}

function detectWorkspaceRoot(explicitRoot) {
  if (explicitRoot) return resolve(explicitRoot);
  const candidates = [process.cwd(), resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')];
  for (const dir of candidates) {
    if (existsSync(join(dir, 'Cargo.toml')) && existsSync(join(dir, 'crates', 'stateset-crypto'))) {
      return dir;
    }
  }
  return null;
}

function extractCrateVersion(tomlText, name) {
  if (!tomlText) return null;
  const re = new RegExp(`^${name}\\s*=\\s*\\{[^\\n]*version\\s*=\\s*"([^"]+)"`, 'm');
  const match = tomlText.match(re);
  return match ? match[1] : null;
}

function gradeForScore(score) {
  if (score >= 97) return 'A+';
  if (score >= 93) return 'A';
  if (score >= 90) return 'A-';
  if (score >= 87) return 'B+';
  if (score >= 83) return 'B';
  if (score >= 80) return 'B-';
  if (score >= 70) return 'C';
  if (score >= 60) return 'D';
  return 'F';
}

/**
 * Generate an NSA / CNSA 2.0 Cryptographic Bill of Materials (CBOM) and live
 * PQC Readiness Grade inspecting workspace manifests and source code when
 * present (degrading cleanly from a standalone installed `@stateset/cli`).
 */
export function buildCryptoInventory(options = {}) {
  const rootDir = detectWorkspaceRoot(options.rootDir);
  const cliRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
  const rootCargo = rootDir ? readOptionalText(join(rootDir, 'Cargo.toml')) : null;
  const cryptoCargo = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-crypto', 'Cargo.toml'))
    : null;
  const pqcAgileRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-crypto', 'src', 'pqc_agile.rs'))
    : null;
  const lmsRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-crypto', 'src', 'lms.rs'))
    : null;
  const pqFinalityRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-crypto', 'src', 'pq_finality.rs'))
    : null;
  const pqcSignBinRs = rootDir
    ? readOptionalText(
        join(rootDir, 'crates', 'stateset-crypto', 'src', 'bin', 'stateset-pqc-sign.rs'),
      )
    : null;
  const httpTransportRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-sync', 'src', 'http_transport.rs'))
    : null;
  const x402Rs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-core', 'src', 'models', 'x402.rs'))
    : null;
  const economicRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-core', 'src', 'economic.rs'))
    : null;
  const kernelRs = rootDir
    ? readOptionalText(join(rootDir, 'crates', 'stateset-core', 'src', 'kernel.rs'))
    : null;
  const releaseSignYml = rootDir
    ? readOptionalText(join(rootDir, '.github', 'workflows', 'release-sign.yml'))
    : null;
  const pythonVerifier = rootDir
    ? readOptionalText(join(rootDir, 'examples', 'verify-python', 'verify_audit_bundle.py'))
    : null;
  const caddyfile = readOptionalText(join(cliRoot, 'deploy', 'personal-agents', 'Caddyfile'));
  const syncPqcJs = readOptionalText(join(cliRoot, 'src', 'sync', 'pqc.js'));
  const oauthBrokerJs = readOptionalText(join(cliRoot, 'src', 'connectors', 'oauth-broker.js'));
  const poppyJs = readOptionalText(join(cliRoot, 'src', 'connectors', 'poppy.js'));
  const syncConfigJs = readOptionalText(join(cliRoot, 'src', 'sync', 'config.js'));
  const syncCryptoJs = readOptionalText(join(cliRoot, 'src', 'sync', 'crypto.js'));
  const syncOutboxJs = readOptionalText(join(cliRoot, 'src', 'sync', 'outbox.js'));

  const hasAwsLcPqTls = Boolean(
    rootCargo &&
    rootCargo.includes('tls-rustls-aws-lc-rs') &&
    rootCargo.includes('prefer-post-quantum'),
  );
  const hasMlKem1024Tls = Boolean(
    httpTransportRs &&
    httpTransportRs.includes('MLKEM1024') &&
    httpTransportRs.includes('TLS13_AES_256_GCM_SHA384'),
  );
  const hasCaddyPqTls = Boolean(caddyfile && caddyfile.includes('X25519MLKEM768'));
  const hasCnsa2Profile = Boolean(
    (pqcAgileRs && pqcAgileRs.includes('CNSA2_WRAP_SCHEME')) ||
    (syncPqcJs && syncPqcJs.includes("SECURITY_PROFILE_CNSA2 = 'cnsa-2.0'")),
  );
  const hasLevel5Default = Boolean(
    pqcAgileRs && pqcAgileRs.includes('PqcSecurityLevel::default(), PqcSecurityLevel::Level5'),
  );
  const hasEncryptPayloadCnsa2 = Boolean(
    pqcAgileRs &&
    pqcAgileRs.includes('pub fn encrypt_payload_cnsa2') &&
    pqcAgileRs.includes('pub fn compute_sha384_digest'),
  );
  const hasLms = Boolean(lmsRs && lmsRs.includes('pub struct LmsKeypair'));
  const hasPqFinality = Boolean(
    pqFinalityRs &&
    pqFinalityRs.includes('pub struct PqFinalityCheckpoint') &&
    pqFinalityRs.includes('ModuleLattice') &&
    pqFinalityRs.includes('HashBased'),
  );
  const hasX402MlDsa87 = Boolean(x402Rs && x402Rs.includes('MlDsa87'));
  const hasEconomicPq = Boolean(economicRs && economicRs.includes('sign_agile'));
  const hasKernelPq = Boolean(kernelRs && kernelRs.includes('with_trusted_pq_authority_key'));
  const hasReleaseMlDsa87 = Boolean(releaseSignYml && releaseSignYml.includes('stateset-pqc-sign'));
  const hasReleaseLms = Boolean(
    pqcSignBinRs && pqcSignBinRs.includes('sign-lms') && releaseSignYml?.includes('verify-lms'),
  );
  const hasPqOauth = Boolean(
    oauthBrokerJs &&
    oauthBrokerJs.includes("'ML-DSA-87'") &&
    oauthBrokerJs.includes('requirePqDpop') &&
    poppyJs &&
    poppyJs.includes('createPqDpopProof'),
  );
  const hasPythonSha384 = Boolean(pythonVerifier && pythonVerifier.includes('sha384-jcs-v1'));

  const mlKemVersion = extractCrateVersion(cryptoCargo, 'ml-kem') ?? '0.3.2';
  const mlDsaVersion = extractCrateVersion(cryptoCargo, 'ml-dsa') ?? '0.1.1';
  const slhDsaVersion = extractCrateVersion(cryptoCargo, 'slh-dsa') ?? '0.2.0-rc.5';

  const surfaces = [
    {
      surface: 'Event & Receipt Signatures (VES)',
      algorithms: [
        'ML-DSA-87 (FIPS 204, NIST L5, default)',
        'Ed25519+ML-DSA-87',
        'LMS-SHA256 (RFC 8554 / NIST SP 800-208)',
        'SLH-DSA-SHA2-128s (FIPS 205)',
        'ML-DSA-65 / Ed25519 (compat)',
      ],
      defaultProfile: hasLevel5Default
        ? 'Level5 (ML-DSA-87 / cnsa-2.0)'
        : 'hybrid (cnsa-2.0 opt-in)',
      cnsa2Status:
        hasCnsa2Profile && hasLevel5Default && hasLms
          ? 'cnsa-2.0-complete'
          : hasCnsa2Profile
            ? 'ready-opt-in'
            : 'partial-level3',
      points: hasCnsa2Profile && hasLevel5Default && hasLms ? 15 : hasCnsa2Profile ? 12 : 8,
      maxPoints: 15,
      evidence: `stateset-crypto (ml-dsa ${mlDsaVersion}, slh-dsa ${slhDsaVersion}, pure-Rust RFC 8554 LMS)`,
    },
    {
      surface: 'Payload Encryption, SHA-384 Hashing & Key Wrap (VES-ENC)',
      algorithms: [
        'AES-256-GCM + SHA-384',
        'ML-KEM-1024 + HKDF-SHA384 (CNSA 2.0)',
        'X25519+ML-KEM-1024 + HKDF-SHA384',
        'ML-KEM-768 / X25519+ML-KEM-768 (compat)',
      ],
      defaultProfile: hasEncryptPayloadCnsa2
        ? 'AES-256-GCM + ML-KEM-1024 + HKDF-SHA384 + SHA-384'
        : 'AES-256-GCM + hybrid ML-KEM',
      cnsa2Status:
        hasCnsa2Profile && hasEncryptPayloadCnsa2
          ? 'cnsa-2.0-complete'
          : hasCnsa2Profile
            ? 'ready-opt-in'
            : 'partial-level3',
      points: hasCnsa2Profile && hasEncryptPayloadCnsa2 ? 15 : hasCnsa2Profile ? 12 : 8,
      maxPoints: 15,
      evidence: `stateset-crypto (ml-kem ${mlKemVersion}, encrypt_payload_cnsa2, compute_sha384_digest)`,
    },
    {
      surface: 'Transport Security (TLS 1.3 DB / HTTP / Sync / Ingress)',
      algorithms:
        hasAwsLcPqTls && hasMlKem1024Tls
          ? [
              'TLS 1.3 MLKEM1024 (#1) + X25519MLKEM768 (#2)',
              'TLS13_AES_256_GCM_SHA384 (#1)',
              ...(hasCaddyPqTls ? ['Caddy PQ TLS 1.3 ingress (X25519MLKEM768)'] : []),
            ]
          : hasAwsLcPqTls
            ? ['TLS 1.3 X25519MLKEM768 (rustls + aws-lc-rs prefer-post-quantum)']
            : ['TLS 1.3 ECDHE (classical only)'],
      defaultProfile:
        hasAwsLcPqTls && hasMlKem1024Tls
          ? 'cnsa-2.0-mlkem1024-aes256-sha384'
          : hasAwsLcPqTls
            ? 'pq-preferred-hybrid'
            : 'classical',
      cnsa2Status:
        hasAwsLcPqTls && hasMlKem1024Tls && hasCaddyPqTls
          ? 'cnsa-2.0-complete'
          : hasAwsLcPqTls
            ? 'pq-hybrid-enabled'
            : 'classical-gap',
      points: hasAwsLcPqTls && hasMlKem1024Tls && hasCaddyPqTls ? 15 : hasAwsLcPqTls ? 11 : 0,
      maxPoints: 15,
      evidence:
        hasAwsLcPqTls && hasMlKem1024Tls
          ? 'rustls aws-lc-rs MLKEM1024 + TLS13_AES_256_GCM_SHA384 + cli/deploy/personal-agents/Caddyfile'
          : rootCargo
            ? 'Cargo.toml: sqlx tls-rustls-aws-lc-rs'
            : `Node.js ${process.version} OpenSSL ${process.versions.openssl}`,
    },
    {
      surface: 'x402 Payment Intents (Off-Chain Authorization)',
      algorithms: hasX402MlDsa87
        ? ['ML-DSA-87', 'Ed25519+ML-DSA-87', 'ML-DSA-65', 'Ed25519+ML-DSA-65', 'Ed25519']
        : ['ML-DSA-65', 'Ed25519+ML-DSA-65', 'Ed25519'],
      defaultProfile: hasX402MlDsa87 ? 'ML-DSA-87 / Ed25519+ML-DSA-87' : 'Ed25519+ML-DSA-65',
      cnsa2Status: hasX402MlDsa87 ? 'cnsa-2.0-complete' : 'partial-level3',
      points: hasX402MlDsa87 ? 10 : 6,
      maxPoints: 10,
      evidence: 'crates/stateset-core/src/models/x402.rs',
    },
    {
      surface: 'Trust Kernel Authority & Economic Receipts',
      algorithms:
        hasEconomicPq && hasKernelPq
          ? ['ML-DSA-87', 'Ed25519+ML-DSA-87', 'ML-DSA-65', 'Ed25519+ML-DSA-65', 'Ed25519']
          : ['Ed25519 (classical only)'],
      defaultProfile: hasEconomicPq && hasKernelPq ? 'agile-mldsa87-and-hybrid' : 'classical',
      cnsa2Status: hasEconomicPq && hasKernelPq ? 'cnsa-2.0-complete' : 'classical-gap',
      points: hasEconomicPq && hasKernelPq ? 10 : 0,
      maxPoints: 10,
      evidence: 'crates/stateset-core/src/{economic.rs,kernel.rs}',
    },
    {
      surface: 'Release & Supply-Chain Artifact Signing (SP 800-208)',
      algorithms:
        hasReleaseMlDsa87 && hasReleaseLms
          ? [
              'LMS-SHA256 (RFC 8554 / NIST SP 800-208)',
              'ML-DSA-87 over SHA-384',
              'Sigstore cosign OIDC',
            ]
          : hasReleaseMlDsa87
            ? ['ML-DSA-87 over SHA-384', 'Sigstore cosign OIDC']
            : ['Sigstore cosign OIDC/ECDSA (classical only)'],
      defaultProfile:
        hasReleaseMlDsa87 && hasReleaseLms
          ? 'dual-lms-sp800-208-and-mldsa87'
          : hasReleaseMlDsa87
            ? 'dual-cosign-and-mldsa87'
            : 'classical-cosign',
      cnsa2Status:
        hasReleaseMlDsa87 && hasReleaseLms
          ? 'cnsa-2.0-complete'
          : hasReleaseMlDsa87
            ? 'dual-signed-ml-dsa-87'
            : 'classical-gap',
      points: hasReleaseMlDsa87 && hasReleaseLms ? 15 : hasReleaseMlDsa87 ? 11 : 0,
      maxPoints: 15,
      evidence: 'crates/stateset-crypto/src/{lms.rs,bin/stateset-pqc-sign.rs} + release-sign.yml',
    },
    {
      surface: 'Embedded OAuth 2.0 / RFC 9449 DPoP Broker',
      algorithms: hasPqOauth
        ? ['ML-DSA-87 (AKP JWK)', 'EdDSA+ML-DSA-87', 'PKCE S256', 'EdDSA / ES256 (compat)']
        : oauthBrokerJs?.includes('EdDSA')
          ? ['PKCE S256 (SHA-256)', 'Ed25519 (EdDSA) access JWT', 'ES256 / EdDSA DPoP proofs']
          : ['EdDSA / ES256'],
      defaultProfile: hasPqOauth ? 'pq-oauth-mldsa87-and-dpop' : 'classical-oauth-dpop',
      cnsa2Status: hasPqOauth ? 'cnsa-2.0-complete' : 'classical-gap',
      points: hasPqOauth ? 10 : 0,
      maxPoints: 10,
      evidence: 'cli/src/connectors/{oauth-broker.js,poppy.js} (native ML-DSA-87 + requirePqDpop)',
    },
    {
      surface: 'Audit Hash Chains & Dual-Family PQ Hard Finality Quorum',
      algorithms:
        hasPqFinality && hasPythonSha384
          ? [
              'SHA-384 JCS (sha384-jcs-v1) + SHA-256 JCS (compat)',
              'ML-DSA-87 + LMS-SHA256/SLH-DSA t-of-n PQ Hard Finality Quorum',
              'ML-DSA-87 signed audit checkpoints',
            ]
          : ['SHA-256 JCS (sha256-jcs-v1)', 'EVM secp256k1 chain anchoring (adjacent repos)'],
      defaultProfile: hasPqFinality ? 'dual-family-pq-hard-finality' : 'pq-soft-finality',
      cnsa2Status:
        hasPqFinality && hasPythonSha384 ? 'cnsa-2.0-complete' : 'residual-classical-hard-finality',
      points: hasPqFinality && hasPythonSha384 ? 10 : 5,
      maxPoints: 10,
      evidence:
        'crates/stateset-crypto/src/pq_finality.rs + crates/stateset-sync/src/finality.rs + cli/src/sync/crypto.js + stateset-verify.js + verify_audit_bundle.py',
    },
  ];

  // CNSA 2.0 admits ML-KEM-1024, ML-DSA-87, LMS/XMSS, AES-256 and SHA-384/512
  // only. NSA's December 2026 advisory (PP-26-4956) lists EdDSA and curves
  // other than P-384/P-521 among the algorithms to replace, so a surface that
  // still enables or defaults to them is not complete, whatever it prefers.
  const cnsa2Strict = Boolean(options.cnsa2Strict || process.env.STATESET_CNSA2_STRICT === '1');
  const GAP_PENALTY = 2;
  const knownGaps = [
    [
      'Event & Receipt Signatures',
      !cnsa2Strict && syncConfigJs?.includes('securityProfile: SECURITY_PROFILE_HYBRID'),
      'CLI sync defaults to the hybrid profile (Ed25519 + ML-DSA); cnsa-2.0 is opt-in',
    ],
    [
      'Event & Receipt Signatures',
      syncCryptoJs?.includes("createHash('sha256')") &&
        !syncCryptoJs.includes("createHash('sha384')"),
      'VES event, receipt and Merkle hashes are SHA-256, not SHA-384',
    ],
    [
      'Payload Encryption',
      (!cnsa2Strict && syncConfigJs?.includes('securityProfile: SECURITY_PROFILE_HYBRID')) ||
        !syncOutboxJs?.includes('cnsa2: true'),
      syncOutboxJs?.includes('cnsa2: true')
        ? 'CLI sync defaults to the hybrid profile, which wraps payload keys with X25519 + ML-KEM and HKDF-SHA256; the ML-KEM-1024 + HKDF-SHA384 wrap is opt-in via cnsa-2.0'
        : 'CLI cannot encrypt under cnsa-2.0',
    ],
    [
      'Transport Security',
      !(cnsa2Strict && httpTransportRs?.includes('cnsa2_strict_tls_provider')) &&
        httpTransportRs?.includes('kx_group::X25519'),
      'Rust TLS provider keeps X25519MLKEM768, X25519 and ChaCha20-Poly1305 as fallbacks',
    ],
    [
      'Transport Security',
      hasCaddyPqTls && !/mlkem1024/i.test(caddyfile),
      'Caddy ingress offers X25519MLKEM768 and X25519, and no ML-KEM-1024',
    ],
    [
      'x402 Payment Intents',
      !(cnsa2Strict && x402Rs?.includes('STATESET_CNSA2_STRICT')) &&
        hasX402MlDsa87 &&
        x402Rs.includes('Ed25519'),
      'Ed25519 and Ed25519 hybrids are accepted unless the caller checks is_cnsa2_compliant',
    ],
    [
      'Trust Kernel Authority',
      !(cnsa2Strict && economicRs?.includes('STATESET_CNSA2_STRICT')) &&
        hasEconomicPq &&
        hasKernelPq &&
        economicRs.includes('Ed25519'),
      'Ed25519 and Ed25519 hybrids are accepted unless CNSA 2.0 verification is requested',
    ],
    [
      'Embedded OAuth 2.0',
      !cnsa2Strict && hasPqOauth && oauthBrokerJs.includes('requirePqDpop = cnsa2Strict'),
      'ML-DSA-87 DPoP is opt-in (requirePqDpop); EdDSA and ES256 are accepted by default',
    ],
  ];
  for (const s of surfaces) {
    s.gaps = knownGaps.filter(([name, hit]) => hit && s.surface.startsWith(name)).map((g) => g[2]);
    if (s.gaps.length > 0 && s.cnsa2Status === 'cnsa-2.0-complete') {
      s.cnsa2Status = 'cnsa-2.0-available';
      s.points = Math.max(0, s.points - GAP_PENALTY * s.gaps.length);
    }
  }
  const openGaps = surfaces.flatMap((s) => s.gaps);

  const score = surfaces.reduce((acc, s) => acc + s.points, 0);
  const maxScore = surfaces.reduce((acc, s) => acc + s.maxPoints, 0);
  const normalizedScore = maxScore > 0 ? Math.round((score / maxScore) * 100) : 0;

  const summary = {
    score: normalizedScore,
    maxScore: 100,
    grade: gradeForScore(normalizedScore),
    totalSurfaces: surfaces.length,
    cnsa2ReadyOrEnabled: surfaces.filter((s) =>
      [
        'cnsa-2.0-complete',
        'cnsa-2.0-available',
        'ready-opt-in',
        'pq-hybrid-enabled',
        'dual-signed-ml-dsa-87',
      ].includes(s.cnsa2Status),
    ).length,
    cnsa2Complete: surfaces.filter((s) => s.cnsa2Status === 'cnsa-2.0-complete').length,
    cnsa2Strict,
    openCnsa2Gaps: openGaps.length,
    residualClassicalGaps: surfaces.filter((s) =>
      ['classical-gap', 'residual-classical-hard-finality'].includes(s.cnsa2Status),
    ).length,
    preReleaseCrates: slhDsaVersion.includes('-') ? [`slh-dsa@${slhDsaVersion}`] : [],
  };

  return {
    schema: 'stateset-cbom-v1',
    standard: 'NSA CNSA 2.0 (ML-KEM-1024 / ML-DSA-87 / LMS SP 800-208 / AES-256 / SHA-384)',
    generatedAt: new Date().toISOString(),
    workspaceDetected: Boolean(rootDir),
    nodeRuntime: {
      node: process.version,
      openssl: process.versions.openssl,
    },
    summary,
    surfaces,
    claimsBoundary: {
      defensible:
        openGaps.length === 0
          ? 'Full CNSA 2.0 Level 5 stack: MLKEM1024 + AES-256-GCM-SHA384 TLS 1.3, ML-DSA-87 + RFC 8554 LMS-SHA256 signing, dual-family PQ hard finality quorum, ML-DSA-87 OAuth/DPoP, and sha384-jcs-v1 offline verification'
          : 'CNSA 2.0 algorithms (ML-KEM-1024, ML-DSA-87, LMS-SHA256, AES-256-GCM, SHA-384) are implemented and preferred or selectable on every surface. Surfaces marked cnsa-2.0-available still enable or default to algorithms outside CNSA 2.0; see the gaps',
      notClaimed: [
        ...(openGaps.length > 0
          ? ['Exclusive use of CNSA 2.0 algorithms on the surfaces with open gaps']
          : []),
        'External third-party EVM L1/L2 secp256k1 blockchains remain classical until upstream consensus upgrades',
        'FIPS 140-3 CMVP laboratory hardware validation of pure-Rust software modules',
      ],
    },
  };
}

export function formatCryptoInventoryMarkdown(inventory) {
  const lines = [
    '# StateSet iCommerce — Cryptographic Bill of Materials (CBOM)',
    '',
    `- **Standard:** ${inventory.standard}`,
    `- **PQC Readiness Score:** **${inventory.summary.score}/${inventory.summary.maxScore} (${inventory.summary.grade})**`,
    `- **Generated:** ${inventory.generatedAt}`,
    `- **Summary:** ${inventory.summary.cnsa2Complete}/${inventory.summary.totalSurfaces} surfaces CNSA 2.0 complete; ${inventory.summary.cnsa2ReadyOrEnabled}/${inventory.summary.totalSurfaces} ready or available; ${inventory.summary.openCnsa2Gaps} open gap(s); ${inventory.summary.residualClassicalGaps} residual classical surface(s)`,
    '',
    '| Surface | Algorithms | CNSA 2.0 Status | Score | Evidence |',
    '| --- | --- | --- | ---: | --- |',
  ];
  for (const row of inventory.surfaces) {
    lines.push(
      `| ${row.surface} | ${row.algorithms.join(', ')} | \`${row.cnsa2Status}\` | ${row.points}/${row.maxPoints} | ${row.evidence} |`,
    );
  }
  const gapRows = inventory.surfaces.filter((s) => s.gaps?.length > 0);
  if (gapRows.length > 0) {
    lines.push('', '### Open CNSA 2.0 Gaps');
    for (const row of gapRows) {
      for (const gap of row.gaps) lines.push(`- **${row.surface}:** ${gap}`);
    }
  }
  lines.push(
    '',
    '### Claims Boundary',
    `- **Defensible today:** ${inventory.claimsBoundary.defensible}`,
    `- **Explicitly not claimed:** ${inventory.claimsBoundary.notClaimed.join('; ')}`,
  );
  return `${lines.join('\n')}\n`;
}

// ── NSR proof approvals ─────────────────────────────────────────────────────

const PROOF_APPROVAL_PREFIX = 'nsr-proof:';
const PROOF_APPROVAL_ID = /^nsr-proof:sha256:([0-9a-f]{64})$/;

/**
 * A real NSR proof whose goal was moved from PAY-CANARY-1 to PAY-CANARY-2
 * after the fact. Any sound checker rejects it ("goal references an unknown or
 * foreign entity"); checkers built before that check accept it. A verifier
 * that accepts this cannot be trusted with anything else.
 */
const FORGED_PROOF_CANARY = Object.freeze(
  JSON.parse(
    '{"aliases":[{"id":"a78cbb39-ab85-4d73-a057-eaa3adb5bcbd","name":"{\\"types\\":{\\"PAY-CANARY-1\\":\\"string\\",\\"asserted\\":\\"string\\"},\\"version\\":1}","org_id":"default_org"},{"id":"PAY-CANARY-1","name":"PAY-CANARY-1","org_id":"default_org"},{"id":"asserted","name":"asserted","org_id":"default_org"}],"as_of":"2026-12-09T19:52:02.761640312Z","facts":[],"org_id":"default_org","proof":{"confidence":1,"goal":{"negated":false,"predicate":"may_refund","terms":[{"EntityRef":"PAY-CANARY-2"}]},"steps":[{"RuleApplication":{"rule_id":"0df5fa42-0699-4cc7-83f1-9f765204916b","rule_name":"refund_captured_payment","substitution":{"bindings":{"?p_0":{"EntityRef":"PAY-CANARY-1"},"__nsr_rule_instance":{"Constant":"0"}}}}},{"RuleApplication":{"rule_id":"4d2289f8-7e0c-41f5-98d9-9862430c57a0","rule_name":"evidence_d40c7113b2164187b3ca3b71a5b8a4f4_0","substitution":{"bindings":{"__nsr_rule_instance":{"Constant":"1"}}}}}],"substitution":{"bindings":{"?p_0":{"EntityRef":"PAY-CANARY-1"}}}},"rules":[{"body":[],"confidence":1,"description":null,"effect":null,"enabled":true,"head":{"negated":false,"predicate":"payment_captured","terms":[{"EntityRef":"PAY-CANARY-1"}]},"id":"4d2289f8-7e0c-41f5-98d9-9862430c57a0","name":"evidence_d40c7113b2164187b3ca3b71a5b8a4f4_0","org_id":"default_org","priority":0,"test_cases":[]},{"body":[{"negated":false,"predicate":"payment_captured","terms":[{"Variable":"?p"}]}],"confidence":1,"description":null,"effect":null,"enabled":true,"head":{"negated":false,"predicate":"may_refund","terms":[{"Variable":"?p"}]},"id":"0df5fa42-0699-4cc7-83f1-9f765204916b","name":"refund_captured_payment","org_id":"default_org","priority":0,"test_cases":[]}]}',
  ),
);

function proofTermValue(term) {
  if (term === null || typeof term !== 'object' || Array.isArray(term)) return undefined;
  if (Object.keys(term).length !== 1) return undefined;
  if (typeof term.EntityRef === 'string') return term.EntityRef;
  if (typeof term.Constant === 'string') return term.Constant;
  return undefined;
}

/** Whether a proof bundle proves `goal(subject)` and nothing else. */
function proofIsFor(bundle, goal, subject) {
  const proven = bundle?.proof?.goal;
  if (proven === null || typeof proven !== 'object' || proven.predicate !== goal) return false;
  if (proven.negated !== undefined && proven.negated !== false) return false;
  if (!Array.isArray(proven.terms) || proven.terms.length !== 1) return false;
  const binding = bundle.goal_binding;
  if (binding !== undefined && binding !== null) {
    return (
      Array.isArray(binding.args) &&
      binding.args.length === 1 &&
      binding.args[0] === subject &&
      proofTermValue(proven.terms[0]) !== undefined
    );
  }
  return proofTermValue(proven.terms[0]) === subject;
}

/**
 * Load an NSR proof checker: a module exporting `verifyProof(bundle)` (the
 * embedded engine) or `verify(bundleJson)` (the `nsr-proof-core` WASM build for
 * Node). It must reject the forged canary before it is trusted.
 */
export function loadProofVerifier(specifier, cwd = process.cwd()) {
  const target =
    specifier.startsWith('.') || isAbsolute(specifier) ? resolve(cwd, specifier) : specifier;
  const loaded = createRequire(join(cwd, 'stateset-verify.cjs'))(target);
  let verifyProof;
  if (typeof loaded?.verifyProof === 'function') {
    verifyProof = (bundle) => loaded.verifyProof(bundle);
  } else if (typeof loaded?.verify === 'function') {
    verifyProof = (bundle) => JSON.parse(loaded.verify(JSON.stringify(bundle)));
  } else {
    throw new Error(
      `${specifier} is not an NSR proof verifier: it exports neither verifyProof nor verify`,
    );
  }
  let canary;
  try {
    canary = verifyProof(structuredClone(FORGED_PROOF_CANARY));
  } catch {
    canary = { verified: false };
  }
  if (canary?.verified === true) {
    throw new Error(`${specifier} accepted a known forged proof; it is out of date or unsound`);
  }
  return verifyProof;
}

/**
 * Re-check every receipt an NSR proof approved. The proof must be filed under
 * its digest, hash to the approval ID, have been issued for that command,
 * prove the goal it was filed under, and verify.
 */
export function verifyProofApprovals(bundle, { proofsDir, verifyProof }) {
  const failures = [];
  let checked = 0;
  for (const { receipt } of bundle?.entries ?? []) {
    const approvalId = receipt?.economic_context?.approval_id;
    if (receipt?.status !== 'succeeded' || typeof approvalId !== 'string') continue;
    if (!approvalId.startsWith(PROOF_APPROVAL_PREFIX)) continue;
    checked += 1;
    const fail = (reason) =>
      failures.push({ command_id: receipt.command_id, approval_id: approvalId, reason });

    const digest = PROOF_APPROVAL_ID.exec(approvalId)?.[1];
    let record = null;
    if (digest) {
      try {
        record = JSON.parse(readFileSync(join(proofsDir, `${digest}.json`), 'utf8'));
      } catch (error) {
        if (error?.code !== 'ENOENT') throw error;
      }
    }
    if (!record) {
      fail('no proof is on record for this approval');
    } else if (hashHex(record.bundle) !== digest) {
      fail('the proof on record is not the one that was approved');
    } else if (
      record.command?.command_id !== receipt.command_id ||
      record.command?.idempotency_key !== receipt.idempotency_key
    ) {
      fail('the proof was issued for a different command');
    } else if (!proofIsFor(record.bundle, record.goal, record.subject)) {
      fail(`the proof is not for ${record.goal}(${record.subject})`);
    } else {
      const verdict = verifyProof(record.bundle);
      if (verdict?.verified !== true) {
        fail(`the proof did not verify${verdict?.reason ? `: ${verdict.reason}` : ''}`);
      } else if (
        record.bundle.goal_binding !== undefined &&
        record.bundle.goal_binding !== null &&
        verdict.goal_binding_verified !== true
      ) {
        fail('the verifier did not confirm the proof is bound to its goal');
      }
    }
  }
  return { valid: failures.length === 0, checked, verified: checked - failures.length, failures };
}

function usage() {
  return [
    'Usage: stateset-verify <bundle.json | -> [options]',
    '       stateset-verify --crypto-inventory [--json | --markdown] [--cnsa2-strict] [--root <dir>]',
    '',
    'Offline verifier for StateSet iCommerce Trust Kernel audit bundles',
    '(sha256-jcs-v1 & CNSA 2.0 sha384-jcs-v1; Ed25519 / ML-DSA-87 / hybrid checkpoints)',
    'and NSA / CNSA 2.0 Cryptographic Bill of Materials (CBOM) readiness grader.',
    '',
    'Options:',
    '  --json                         Emit machine-readable JSON verdict or CBOM',
    '  --markdown                     Emit Markdown table (with --crypto-inventory)',
    '  --crypto-inventory             Emit NSA / CNSA 2.0 Cryptographic Inventory (CBOM)',
    '  --cnsa2-strict                 Evaluate CBOM under CNSA 2.0 strict mode (STATESET_CNSA2_STRICT=1)',
    '  --verify-state-proof <file>    Verify a CNSA 2.0 SHA-384 store state proof bundle offline',
    '  --verify-signed-state-proof <file> Verify a signed state proof envelope (Ed25519 / ML-DSA-87 / hybrid) offline',
    '  --pubkey <hex>                 Verifying key hex (64-char Ed25519 or 5184-char ML-DSA-87)',
    '  --verify-quorum-state-proof <file> Verify an M-of-N quorum state proof (Ed25519 / ML-DSA-87 / hybrid) offline',
    '  --verify-pq-finality <file>    Verify a dual-family PQ hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1) offline',
    '  --finality-policy <file.json>  PQ finality witness policy JSON (optional if embedded in --verify-pq-finality envelope)',
    '  --verify-cnsa2-payload <file>  Verify a CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM encrypted payload envelope',
    '  --seed-hex <128-hex>           Optional 64-byte ML-KEM-1024 seed hex for cryptographic decryption check',
    '  --pubkeys <id=hex,id=hex>      Comma-separated trusted signer pubkey map (with --verify-quorum-state-proof)',
    '  --trusted-pqc-keys <file.json> JSON map of signer_id -> QuorumTrustedKey (or single QuorumTrustedKey)',
    '  --threshold <M>                Required distinct trusted signers M (with --verify-quorum-state-proof)',
    '  --security-policy <policy>     Signature policy: legacy_compatible (default), post_quantum_required, cnsa2_strict',
    '  --root <dir>                   Workspace root to inspect (with --crypto-inventory)',
    '  --checkpoint <file.json>       Cross-check against an externally pinned checkpoint',
    '  --signed-checkpoint <file>     Verify an Ed25519 or ML-DSA-87 signed checkpoint envelope',
    '  --registry <keys.json>         Checkpoint signer key registry (with --signed-checkpoint)',
    '  --signer <signer-id>           Required signer identity (with --signed-checkpoint)',
    '  --at <iso-timestamp>           Verification timestamp (default: now)',
    '  --proofs <dir>                 Re-check NSR proof approvals against this proof store',
    '  --proof-verifier <module>      NSR proof checker to use (with --proofs)',
    '  -h, --help                     Show this help text',
    '',
    'Exit codes: 0 = valid, 1 = tampered/invalid, 2 = usage/IO/parse error',
  ].join('\n');
}

function readJsonFileOrStdin(target) {
  const raw = target === '-' ? readFileSync(0, 'utf8') : readFileSync(target, 'utf8');
  return JSON.parse(raw);
}

export function runVerifyCli(argv) {
  let bundlePath = null;
  let jsonOut = false;
  let markdownOut = false;
  let cryptoInventory = false;
  let cnsa2Strict = false;
  let verifyStateProofPath = null;
  let verifySignedStateProofPath = null;
  let verifyQuorumStateProofPath = null;
  let verifyPqFinalityPath = null;
  let finalityPolicyPath = null;
  let verifyCnsa2PayloadPath = null;
  let seedHexArg = null;
  let pubkeyHex = null;
  let pubkeysArg = null;
  let trustedPqcKeysPath = null;
  let securityPolicyArg = null;
  let thresholdArg = null;
  let rootDir = null;
  let checkpointPath = null;
  let signedCheckpointPath = null;
  let registryPath = null;
  let requiredSigner = null;
  let verifyAt = null;
  let proofsDir = null;
  let proofVerifierSpecifier = null;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '-h' || arg === '--help') {
      return { exitCode: 0, stdout: `${usage()}\n`, stderr: '' };
    }
    if (arg === '--json') {
      jsonOut = true;
    } else if (arg === '--markdown') {
      markdownOut = true;
    } else if (arg === '--crypto-inventory') {
      cryptoInventory = true;
    } else if (arg === '--cnsa2-strict') {
      cnsa2Strict = true;
    } else if (arg === '--verify-state-proof') {
      verifyStateProofPath = argv[++i];
    } else if (arg === '--verify-signed-state-proof') {
      verifySignedStateProofPath = argv[++i];
    } else if (arg === '--verify-quorum-state-proof') {
      verifyQuorumStateProofPath = argv[++i];
    } else if (arg === '--verify-pq-finality') {
      verifyPqFinalityPath = argv[++i];
    } else if (arg === '--finality-policy') {
      finalityPolicyPath = argv[++i];
    } else if (arg === '--verify-cnsa2-payload') {
      verifyCnsa2PayloadPath = argv[++i];
    } else if (arg === '--seed-hex') {
      seedHexArg = argv[++i];
    } else if (arg === '--pubkey') {
      pubkeyHex = argv[++i];
    } else if (arg === '--pubkeys') {
      pubkeysArg = argv[++i];
    } else if (arg === '--trusted-pqc-keys') {
      trustedPqcKeysPath = argv[++i];
    } else if (arg === '--security-policy') {
      securityPolicyArg = argv[++i];
    } else if (arg === '--threshold') {
      thresholdArg = argv[++i];
    } else if (arg === '--root') {
      rootDir = argv[++i];
    } else if (arg === '--checkpoint') {
      checkpointPath = argv[++i];
    } else if (arg === '--signed-checkpoint') {
      signedCheckpointPath = argv[++i];
    } else if (arg === '--registry') {
      registryPath = argv[++i];
    } else if (arg === '--signer') {
      requiredSigner = argv[++i];
    } else if (arg === '--at') {
      verifyAt = argv[++i];
    } else if (arg === '--proofs') {
      proofsDir = argv[++i];
    } else if (arg === '--proof-verifier') {
      proofVerifierSpecifier = argv[++i];
    } else if (!arg.startsWith('-') || arg === '-') {
      bundlePath = arg;
    } else {
      return { exitCode: 2, stdout: '', stderr: `Unknown option: ${arg}\n${usage()}\n` };
    }
  }

  const effectiveSecurityPolicy =
    securityPolicyArg ?? (cnsa2Strict ? 'cnsa2_strict' : 'legacy_compatible');
  if (!parseSecurityPolicy(effectiveSecurityPolicy)) {
    return {
      exitCode: 2,
      stdout: '',
      stderr: `Invalid --security-policy "${effectiveSecurityPolicy}" (expected legacy_compatible, post_quantum_required, or cnsa2_strict).\n`,
    };
  }

  if (verifyPqFinalityPath) {
    try {
      const doc = readJsonFileOrStdin(verifyPqFinalityPath);
      const checkpoint = doc?.checkpoint ?? doc;
      const policyDoc = finalityPolicyPath ? readJsonFileOrStdin(finalityPolicyPath) : null;
      const policy = policyDoc ? (policyDoc?.policy ?? policyDoc) : doc?.policy;
      if (!policy || typeof policy !== 'object') {
        return {
          exitCode: 2,
          stdout: '',
          stderr:
            '--verify-pq-finality requires --finality-policy <file.json> unless the input envelope includes a "policy" object.\n',
        };
      }
      const result = verifyPqFinalityCheckpointOffline(checkpoint, policy);
      if (
        typeof doc?.expected_checkpoint_sha384 === 'string' &&
        doc.expected_checkpoint_sha384.toLowerCase() !== result.checkpoint_sha384.toLowerCase()
      ) {
        result.finalized = false;
        result.errors.push(
          `expected_checkpoint_sha384 mismatch: expected ${doc.expected_checkpoint_sha384}, got ${result.checkpoint_sha384}`,
        );
      }
      if (jsonOut) {
        return {
          exitCode: result.finalized ? 0 : 1,
          stdout: `${JSON.stringify(result, null, 2)}\n`,
          stderr: '',
        };
      }
      if (result.finalized) {
        return {
          exitCode: 0,
          stdout: `PASS: FINALIZED dual-family PQ checkpoint (${result.verified_witnesses.length}/${result.quorum_threshold} witnesses: ${result.verified_witnesses.join(', ')}; families: ${result.verified_families.join(', ')}; sha384=${result.checkpoint_sha384})\n`,
          stderr: '',
        };
      }
      return {
        exitCode: 1,
        stdout: '',
        stderr: `FAIL: ${result.errors.join('; ')}\n`,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
    }
  }

  if (verifyCnsa2PayloadPath) {
    try {
      const doc = readJsonFileOrStdin(verifyCnsa2PayloadPath);
      const result = verifyCnsa2PayloadOffline(doc, { seedHex: seedHexArg || undefined });
      if (jsonOut) {
        return {
          exitCode: result.valid ? 0 : 1,
          stdout: `${JSON.stringify(result, null, 2)}\n`,
          stderr: '',
        };
      }
      if (result.valid) {
        const mode = result.decrypted
          ? `decrypted via ${result.verifier_engine}`
          : 'envelope verified (structural)';
        return {
          exitCode: 0,
          stdout: `PASS: CNSA 2.0 payload verified (${result.kem} + ${result.kdf} + ${result.aead}; recipients=${result.recipient_count}; ${mode})\n`,
          stderr: '',
        };
      }
      return {
        exitCode: 1,
        stdout: '',
        stderr: `FAIL: ${result.errors.join('; ')}\n`,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
    }
  }

  if (verifyQuorumStateProofPath) {
    if ((!pubkeysArg && !trustedPqcKeysPath) || !thresholdArg) {
      return {
        exitCode: 2,
        stdout: '',
        stderr:
          '--verify-quorum-state-proof requires (--pubkeys <id=hex,...> or --trusted-pqc-keys <file.json>) and --threshold <M>.\n',
      };
    }
    try {
      const quorumDoc = readJsonFileOrStdin(verifyQuorumStateProofPath);
      const quorum = quorumDoc?.quorum_state_proof ?? quorumDoc;
      let trustedKeys = {};
      if (trustedPqcKeysPath) {
        const parsedKeysDoc = readJsonFileOrStdin(trustedPqcKeysPath);
        trustedKeys = parsedKeysDoc?.trusted_pqc_keys ?? parsedKeysDoc;
      } else {
        for (const pair of pubkeysArg
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean)) {
          const eq = pair.indexOf('=');
          if (eq <= 0) {
            return {
              exitCode: 2,
              stdout: '',
              stderr: `Invalid --pubkeys entry "${pair}" (expected id=hex).\n`,
            };
          }
          trustedKeys[pair.slice(0, eq).trim()] = pair.slice(eq + 1).trim();
        }
      }
      const threshold = Number.parseInt(thresholdArg, 10);
      const result = verifyQuorumStateProofWithPolicy(
        quorum,
        trustedKeys,
        threshold,
        effectiveSecurityPolicy,
      );
      if (jsonOut) {
        return {
          exitCode: result.valid ? 0 : 1,
          stdout: `${JSON.stringify(result, null, 2)}\n`,
          stderr: '',
        };
      }
      if (result.valid) {
        return {
          exitCode: 0,
          stdout: `PASS: VALID quorum state proof (${result.valid_signers.length}/${threshold} signers: ${result.valid_signers.join(', ')}, root=${result.actual_root})\n`,
          stderr: '',
        };
      }
      return {
        exitCode: 1,
        stdout: '',
        stderr: `FAIL: ${result.errors.join('; ')}\n`,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
    }
  }

  if (verifySignedStateProofPath) {
    if (!pubkeyHex && !trustedPqcKeysPath) {
      return {
        exitCode: 2,
        stdout: '',
        stderr:
          '--verify-signed-state-proof requires --pubkey <hex> or --trusted-pqc-keys <file.json>.\n',
      };
    }
    try {
      const signedDoc = readJsonFileOrStdin(verifySignedStateProofPath);
      const signed = signedDoc?.signed_state_proof ?? signedDoc;
      const trustedKey = trustedPqcKeysPath ? readJsonFileOrStdin(trustedPqcKeysPath) : pubkeyHex;
      const result = verifySignedStateProofWithPolicy(signed, trustedKey, effectiveSecurityPolicy);
      if (jsonOut) {
        return {
          exitCode: result.valid ? 0 : 1,
          stdout: `${JSON.stringify(result, null, 2)}\n`,
          stderr: '',
        };
      }
      if (result.valid) {
        return {
          exitCode: 0,
          stdout: `PASS: VALID signed state proof (signer=${result.signer_id}, root=${result.actual_root})\n`,
          stderr: '',
        };
      }
      return {
        exitCode: 1,
        stdout: '',
        stderr: `FAIL: ${result.errors.join('; ')}\n`,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
    }
  }

  if (verifyStateProofPath) {
    try {
      const proof = readJsonFileOrStdin(verifyStateProofPath);
      const result = verifyStateProofOffline(proof);
      if (jsonOut) {
        return {
          exitCode: result.valid ? 0 : 1,
          stdout: `${JSON.stringify(result, null, 2)}\n`,
          stderr: '',
        };
      }
      if (result.valid) {
        return {
          exitCode: 0,
          stdout: `PASS: VALID state proof (${proof.leaves?.length ?? 0} leaves, root=${result.actual_root})\n`,
          stderr: '',
        };
      }
      return {
        exitCode: 1,
        stdout: '',
        stderr: `FAIL: ${result.errors.join('; ')}\n`,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
    }
  }

  if (cryptoInventory) {
    const inventory = buildCryptoInventory({ rootDir, cnsa2Strict });
    if (jsonOut) {
      return { exitCode: 0, stdout: `${JSON.stringify(inventory, null, 2)}\n`, stderr: '' };
    }
    if (markdownOut) {
      return { exitCode: 0, stdout: formatCryptoInventoryMarkdown(inventory), stderr: '' };
    }
    const lines = [
      `StateSet iCommerce CBOM (${inventory.standard})`,
      `PQC Readiness Score: ${inventory.summary.score}/${inventory.summary.maxScore} (${inventory.summary.grade})`,
      `CNSA 2.0 Ready/Enabled: ${inventory.summary.cnsa2ReadyOrEnabled}/${inventory.summary.totalSurfaces} surfaces (${inventory.summary.residualClassicalGaps} residual classical)`,
      '',
    ];
    for (const row of inventory.surfaces) {
      lines.push(
        `  [${row.cnsa2Status}] (${row.points}/${row.maxPoints}) ${row.surface} — ${row.algorithms[0]}`,
      );
    }
    return { exitCode: 0, stdout: `${lines.join('\n')}\n`, stderr: '' };
  }

  if (!bundlePath && !signedCheckpointPath) {
    return { exitCode: 2, stdout: '', stderr: `Missing bundle file path.\n${usage()}\n` };
  }

  if (Boolean(proofsDir) !== Boolean(proofVerifierSpecifier)) {
    return {
      exitCode: 2,
      stdout: '',
      stderr: '--proofs and --proof-verifier must be given together.\n',
    };
  }
  if (proofsDir && !bundlePath) {
    return { exitCode: 2, stdout: '', stderr: '--proofs requires a bundle path.\n' };
  }

  const report = {
    valid: true,
    bundle: null,
    checkpointPin: null,
    signedCheckpoint: null,
    proofApprovals: null,
  };

  try {
    let bundle = null;
    if (bundlePath) {
      bundle = readJsonFileOrStdin(bundlePath);
      const bundleResult = verifyAuditBundle(bundle);
      report.bundle = bundleResult;
      if (!bundleResult.valid) report.valid = false;
    }

    if (checkpointPath) {
      if (!bundle) {
        return {
          exitCode: 2,
          stdout: '',
          stderr: '--checkpoint requires a bundle path to cross-check against.\n',
        };
      }
      const pinned = readJsonFileOrStdin(checkpointPath);
      const pinResult = verifyCheckpointPin(bundle, pinned);
      report.checkpointPin = pinResult;
      if (!pinResult.valid) report.valid = false;
    }

    if (signedCheckpointPath) {
      if (!registryPath || !requiredSigner) {
        return {
          exitCode: 2,
          stdout: '',
          stderr: '--signed-checkpoint requires both --registry <keys.json> and --signer <id>.\n',
        };
      }
      const signed = readJsonFileOrStdin(signedCheckpointPath);
      const registry = readJsonFileOrStdin(registryPath);
      const sigOk = verifySignedCheckpoint(signed, registry, requiredSigner, verifyAt, {
        securityPolicy: effectiveSecurityPolicy,
      });
      const pinOk = bundle ? verifyCheckpointPin(bundle, signed.checkpoint) : { valid: true };
      report.signedCheckpoint = {
        valid: sigOk && pinOk.valid,
        signatureValid: sigOk,
        checkpointPin: bundle ? pinOk : null,
      };
      if (!report.signedCheckpoint.valid) report.valid = false;
    }

    if (proofsDir) {
      const verifyProof = loadProofVerifier(proofVerifierSpecifier);
      report.proofApprovals = verifyProofApprovals(bundle, {
        proofsDir: resolve(proofsDir),
        verifyProof,
      });
      if (!report.proofApprovals.valid) report.valid = false;
    }
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (jsonOut) {
      return {
        exitCode: 2,
        stdout: `${JSON.stringify({ valid: false, error: msg }, null, 2)}\n`,
        stderr: '',
      };
    }
    return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
  }

  if (jsonOut) {
    return {
      exitCode: report.valid ? 0 : 1,
      stdout: `${JSON.stringify(report, null, 2)}\n`,
      stderr: '',
    };
  }

  if (report.valid) {
    let summary = report.bundle
      ? `VALID audit bundle (${report.bundle.entries} entries, head=${report.bundle.head_hash ?? 'empty'})`
      : 'VALID signed checkpoint';
    if (report.proofApprovals) {
      summary += `; ${report.proofApprovals.verified} NSR proof approval(s) re-verified`;
    }
    return { exitCode: 0, stdout: `PASS: ${summary}\n`, stderr: '' };
  }

  const reasons = [];
  if (report.bundle && !report.bundle.valid) {
    reasons.push(
      `bundle ${report.bundle.reason} at sequence ${report.bundle.first_invalid_sequence}`,
    );
  }
  if (report.checkpointPin && !report.checkpointPin.valid) {
    reasons.push(`checkpoint pin: ${report.checkpointPin.reason}`);
  }
  if (report.signedCheckpoint && !report.signedCheckpoint.valid) {
    reasons.push(
      report.signedCheckpoint.signatureValid
        ? `signed checkpoint pin: ${report.signedCheckpoint.checkpointPin?.reason}`
        : 'invalid Ed25519 signature or untrusted/expired key',
    );
  }
  for (const failure of report.proofApprovals?.failures ?? []) {
    reasons.push(`proof approval for command ${failure.command_id}: ${failure.reason}`);
  }
  return { exitCode: 1, stdout: '', stderr: `FAIL: ${reasons.join('; ')}\n` };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const result = runVerifyCli(process.argv.slice(2));
  if (result.stdout) process.stdout.write(result.stdout);
  if (result.stderr) process.stderr.write(result.stderr);
  process.exit(result.exitCode);
}
