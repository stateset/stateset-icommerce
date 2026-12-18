/**
 * CNSA 2.0 Post-Quantum State Proof & Quorum Offline Verifier (Server-Side)
 *
 * Implements bit-for-bit identical verification to `stateset-crypto` and `stateset-verify`:
 * - Unsigned `VerifiableStateProof` (`stateset.state_proof.v1`, `sha384-jcs-v1`, GL trial balance check)
 * - Classical Ed25519 single-signer and M-of-N quorum state proofs via `node:crypto`
 * - Post-quantum `mldsa87-sha384` / `ed25519+mldsa87-sha384` (full 48-byte SHA-384) and legacy
 *   `mldsa87` / `ed25519+mldsa87` verification via native `@stateset/embedded` or `@stateset/embedded-wasm`
 * - Explicit `StateProofSecurityPolicy` enforcement (`legacy_compatible`, `post_quantum_required`, `cnsa2_strict`)
 */

import { createHash, createPublicKey, verify as cryptoVerify } from 'node:crypto';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import type {
  Cnsa2PayloadVerificationOutput,
  GovernancePqcPosture,
  PqFinalityVerificationOutput,
  PqcVerifierEngine,
  SignedCheckpointVerificationOutput,
  StateProofSecurityPolicy,
  StateProofVerificationOutput,
  VerifyCnsa2PayloadInput,
  VerifyPqFinalityInput,
  VerifySignedCheckpointInput,
  VerifyStateProofInput,
} from '@/lib/governance-types';

const STATE_PROOF_SCHEMA_VERSION = 'stateset.state_proof.v1';
const STATE_PROOF_HASH_ALGORITHM = 'sha384-jcs-v1';
const STATE_PROOF_LEAF_SEP = Buffer.from('stateset.state_proof.leaf.v1:', 'utf8');
const STATE_PROOF_NODE_SEP = Buffer.from('stateset.state_proof.node.v1:', 'utf8');
const STATE_PROOF_ATTEST_SEP = Buffer.from('stateset.state_proof.attest.v1:', 'utf8');

type UnknownRecord = Record<string, unknown>;

interface TaggedTrustedKey {
  algorithm: 'ed25519' | 'mldsa87' | 'ed25519+mldsa87';
  public_key_hex?: string;
  ed25519_public_key_hex?: string;
  mldsa87_public_key_hex?: string;
}

interface NativePqcModule {
  KernelAudit?: {
    verifySignedCheckpointPqc?: (
      signedCheckpointJson: string,
      registryJson: string,
      requiredSigner: string,
      policy: string,
      verifyAt?: string | null,
    ) => Promise<boolean>;
  };
  vesAgileVerifyEventSignature?: (
    algorithm: string,
    hash: Buffer,
    edSig: Buffer | null,
    pqSig: Buffer,
    edPk: Buffer | null,
    pqPk: Buffer,
  ) => boolean;
  vesAgileVerifySha384Digest?: (
    algorithm: string,
    digest: Buffer,
    edSig: Buffer | null,
    pqSig: Buffer,
    edPk: Buffer | null,
    pqPk: Buffer,
  ) => boolean;
  vesCnsa2DecryptPayload?: (
    payloadEncryptedJson: string,
    aad: Buffer,
    recipientKid: number,
    recipientKey: { algorithm: string; pqSeed: Buffer },
    expectedPlainHash: Buffer,
  ) => string;
}

interface WasmPqcModule {
  decryptPayloadCnsa2?: (
    payloadEncryptedJson: string,
    aadHex: string,
    recipientKid: number,
    pqSeedHex: string,
    expectedPlainHashHex: string,
  ) => string;
  verifySignedStateProofWithPolicy?: (
    signedJson: string,
    trustedKeyJson: string,
    policy: string,
  ) => {
    valid: boolean;
    expected_root: string;
    actual_root: string;
    errors: string[];
  };
  verifyQuorumStateProofWithPolicy?: (
    quorumJson: string,
    trustedKeysJson: string,
    requiredThreshold: number,
    policy: string,
  ) => {
    valid: boolean;
    threshold: number;
    valid_signers: string[];
    expected_root: string;
    actual_root: string;
    errors: string[];
  };
  verifyPqFinalityCheckpoint?: (
    checkpointJson: string,
    policyJson: string,
  ) => {
    finalized: boolean;
    checkpoint_sha384: string;
    epoch: number;
    start_sequence: number;
    end_sequence: number;
    quorum_threshold: number;
    require_dual_family: boolean;
    verified_witnesses: string[];
    verified_families: Array<'module-lattice' | 'hash-based'>;
    errors: string[];
  };
}

let cachedNativePqc: NativePqcModule | null | undefined;
let cachedWasmPqc: WasmPqcModule | null | undefined;

function getRuntimeRequire(): NodeRequire {
  return createRequire(path.join(process.cwd(), 'package.json'));
}

function getNativePqc(): NativePqcModule | null {
  if (cachedNativePqc !== undefined) return cachedNativePqc;
  try {
    const req = getRuntimeRequire();
    const pkgName = ['@stateset', 'embedded'].join('/');
    const mod = req(pkgName) as NativePqcModule;
    if (typeof mod?.vesAgileVerifyEventSignature === 'function') {
      cachedNativePqc = mod;
      return cachedNativePqc;
    }
  } catch {
    // Native binding is optional.
  }
  cachedNativePqc = null;
  return null;
}

function getWasmPqc(): WasmPqcModule | null {
  if (cachedWasmPqc !== undefined) return cachedWasmPqc;
  const req = getRuntimeRequire();
  const candidates: string[] = [
    ['@stateset', 'embedded-wasm'].join('/'),
    path.resolve(process.cwd(), 'bindings', 'wasm', 'pkg-node', 'stateset_embedded_wasm.js'),
    path.resolve(process.cwd(), '..', 'bindings', 'wasm', 'pkg-node', 'stateset_embedded_wasm.js'),
  ];
  for (const candidate of candidates) {
    try {
      if (candidate.startsWith(path.sep) && !existsSync(candidate)) continue;
      const mod = req(candidate) as WasmPqcModule;
      if (typeof mod?.verifyQuorumStateProofWithPolicy === 'function') {
        cachedWasmPqc = mod;
        return cachedWasmPqc;
      }
    } catch {
      // Try next candidate.
    }
  }
  cachedWasmPqc = null;
  return null;
}

export function detectVerifierEngine(): PqcVerifierEngine {
  const native = getNativePqc();
  if (native && typeof native.vesAgileVerifySha384Digest === 'function') {
    return 'native';
  }
  if (getWasmPqc()) {
    return 'wasm';
  }
  return 'classical-only';
}

export function isCnsa2StrictEnvEnabled(): boolean {
  const profile = (process.env.STATESET_SECURITY_PROFILE ?? '').trim().toLowerCase();
  const strictFlag = (process.env.STATESET_KERNEL_CNSA2_STRICT ?? '').trim().toLowerCase();
  const globalStrict = (process.env.STATESET_CNSA2_STRICT ?? '').trim().toLowerCase();
  return (
    profile === 'cnsa-2.0' ||
    profile === 'cnsa2' ||
    profile === 'cnsa2_strict' ||
    strictFlag === '1' ||
    strictFlag === 'true' ||
    globalStrict === '1' ||
    globalStrict === 'true'
  );
}

export function getGovernancePqcPosture(): GovernancePqcPosture {
  const strictMode = isCnsa2StrictEnvEnabled();
  const verifierEngine = detectVerifierEngine();
  return {
    strictMode,
    defaultPolicy: strictMode ? 'cnsa2_strict' : 'legacy_compatible',
    verifierEngine,
    postQuantumAvailable: verifierEngine !== 'classical-only',
    hashAlgorithm: 'sha384-jcs-v1',
    signatureSuites: strictMode
      ? ['mldsa87-sha384', 'ed25519+mldsa87-sha384']
      : ['mldsa87-sha384', 'ed25519+mldsa87-sha384', 'ed25519'],
    kemSuite: 'ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM',
  };
}

export function parseSecurityPolicy(raw?: string): StateProofSecurityPolicy | null {
  if (!raw) return 'legacy_compatible';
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

export function policyAllowsSignatureAlgorithm(
  policy: StateProofSecurityPolicy,
  algorithm: string,
): boolean {
  if (policy === 'legacy_compatible') {
    return (
      algorithm === 'ed25519' ||
      algorithm === 'mldsa87' ||
      algorithm === 'ed25519+mldsa87' ||
      algorithm === 'mldsa87-sha384' ||
      algorithm === 'ed25519+mldsa87-sha384'
    );
  }
  if (policy === 'post_quantum_required') {
    return (
      algorithm === 'mldsa87' ||
      algorithm === 'ed25519+mldsa87' ||
      algorithm === 'mldsa87-sha384' ||
      algorithm === 'ed25519+mldsa87-sha384'
    );
  }
  return algorithm === 'mldsa87-sha384' || algorithm === 'ed25519+mldsa87-sha384';
}

export function canonicalJson(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(canonicalJson).join(',')}]`;
  }
  if (value !== null && typeof value === 'object') {
    const obj = value as UnknownRecord;
    return `{${Object.keys(obj)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(obj[key])}`)
      .join(',')}}`;
  }
  const encoded = JSON.stringify(value);
  if (encoded === undefined) {
    throw new Error('Value has no canonical JSON representation');
  }
  return encoded;
}

export function computeStateProofLeafSha384(
  domain: string,
  recordCount: number,
  summary: unknown,
): string {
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

export function computeStateProofMerkleRootSha384(
  leaves: Array<{ domain: string; checksum_sha384: string }>,
): string {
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
    const next: Buffer[] = [];
    for (let i = 0; i < level.length; i += 2) {
      const left = level[i];
      const right = level[i + 1] ?? left;
      next.push(createHash('sha384').update(STATE_PROOF_NODE_SEP).update(left).update(right).digest());
    }
    level = next;
  }
  return level[0].toString('hex');
}

function normalizeDecimalForCompare(raw: unknown): string | null {
  if (typeof raw !== 'string' || !/^-?\d+(?:\.\d+)?$/.test(raw.trim())) return null;
  const s = raw.trim();
  const neg = s.startsWith('-');
  const [intPartRaw, fracRaw = ''] = (neg ? s.slice(1) : s).split('.');
  const intPart = intPartRaw.replace(/^0+(?=\d)/, '');
  const fracPart = fracRaw.replace(/0+$/, '');
  const normalized = fracPart ? `${intPart}.${fracPart}` : intPart;
  return normalized === '0' ? '0' : `${neg ? '-' : ''}${normalized}`;
}

function verifyUnsignedStateProof(proof: UnknownRecord): {
  valid: boolean;
  expectedRoot: string;
  actualRoot: string;
  errors: string[];
} {
  const errors: string[] = [];
  if (proof.schema_version !== STATE_PROOF_SCHEMA_VERSION) {
    errors.push(
      `unsupported schema_version: expected ${STATE_PROOF_SCHEMA_VERSION}, got ${String(proof.schema_version)}`,
    );
  }
  if (proof.hash_algorithm !== STATE_PROOF_HASH_ALGORITHM) {
    errors.push(
      `unsupported hash_algorithm: expected ${STATE_PROOF_HASH_ALGORITHM}, got ${String(proof.hash_algorithm)}`,
    );
  }
  if (proof.audit_chain_valid === false) {
    errors.push('embedded kernel audit chain reports invalid=true');
  }

  const leaves = Array.isArray(proof.leaves) ? (proof.leaves as UnknownRecord[]) : [];
  if (leaves.length === 0) {
    errors.push('state proof contains no domain leaves');
  }

  let prevDomain: string | null = null;
  for (const leaf of leaves) {
    const domain = typeof leaf?.domain === 'string' ? leaf.domain : '';
    const recordCount = typeof leaf?.record_count === 'number' ? leaf.record_count : -1;
    const checksum = typeof leaf?.checksum_sha384 === 'string' ? leaf.checksum_sha384 : '';
    if (!domain) {
      errors.push('leaf missing domain name');
      continue;
    }
    if (prevDomain !== null && domain <= prevDomain) {
      errors.push(`leaves not strictly sorted by domain (${prevDomain} >= ${domain})`);
    }
    prevDomain = domain;

    const recomputed = computeStateProofLeafSha384(domain, recordCount, leaf.summary);
    if (recomputed !== checksum) {
      errors.push(`leaf ${domain} SHA-384 checksum mismatch`);
    }

    if (domain === 'gl_trial_balance' && leaf.summary && typeof leaf.summary === 'object') {
      const summary = leaf.summary as UnknownRecord;
      const debits = normalizeDecimalForCompare(summary.total_debits);
      const credits = normalizeDecimalForCompare(summary.total_credits);
      if (debits === null || credits === null) {
        errors.push('gl_trial_balance leaf missing valid decimal total_debits/total_credits');
      } else if (debits !== credits) {
        errors.push(
          `general ledger trial balance out of balance: debits (${String(summary.total_debits)}) != credits (${String(summary.total_credits)})`,
        );
      }
    }
  }

  const expectedRoot = typeof proof.merkle_root_sha384 === 'string' ? proof.merkle_root_sha384 : '';
  let actualRoot = '';
  try {
    actualRoot = computeStateProofMerkleRootSha384(
      leaves.map((leaf) => ({
        domain: String(leaf?.domain ?? ''),
        checksum_sha384: String(leaf?.checksum_sha384 ?? ''),
      })),
    );
    if (actualRoot !== expectedRoot) {
      errors.push(`merkle_root_sha384 mismatch: expected ${expectedRoot}, computed ${actualRoot}`);
    }
  } catch (err) {
    errors.push(err instanceof Error ? err.message : String(err));
  }

  return {
    valid: errors.length === 0,
    expectedRoot,
    actualRoot,
    errors,
  };
}

function stateProofSigningBytes(proof: UnknownRecord, signerId: string, signedAt: string): Buffer {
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

function verifyEd25519Attestation(
  proof: UnknownRecord,
  signerId: string,
  signedAt: string,
  signatureHex: string,
  publicKeyHex: string,
): boolean {
  if (!/^[0-9a-f]{64}$/i.test(publicKeyHex) || !/^[0-9a-f]{128}$/i.test(signatureHex)) {
    return false;
  }
  try {
    const msg = stateProofSigningBytes(proof, signerId, signedAt);
    const der = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(publicKeyHex, 'hex'),
    ]);
    return cryptoVerify(
      null,
      msg,
      createPublicKey({ key: der, format: 'der', type: 'spki' }),
      Buffer.from(signatureHex, 'hex'),
    );
  } catch {
    return false;
  }
}

function normalizeTrustedKey(entry: unknown): TaggedTrustedKey | null {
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
  const obj = entry as UnknownRecord;
  if (obj.algorithm === 'ed25519' && typeof obj.public_key_hex === 'string') {
    return { algorithm: 'ed25519', public_key_hex: obj.public_key_hex };
  }
  if (
    (obj.algorithm === 'mldsa87' || obj.algorithm === 'mldsa87-sha384') &&
    typeof obj.public_key_hex === 'string'
  ) {
    return { algorithm: 'mldsa87', public_key_hex: obj.public_key_hex };
  }
  if (
    (obj.algorithm === 'ed25519+mldsa87' || obj.algorithm === 'ed25519+mldsa87-sha384') &&
    typeof obj.ed25519_public_key_hex === 'string' &&
    typeof obj.mldsa87_public_key_hex === 'string'
  ) {
    return {
      algorithm: 'ed25519+mldsa87',
      ed25519_public_key_hex: obj.ed25519_public_key_hex,
      mldsa87_public_key_hex: obj.mldsa87_public_key_hex,
    };
  }
  return null;
}

function isEvenHex(str: unknown): str is string {
  return typeof str === 'string' && str.length > 0 && str.length % 2 === 0 && /^[0-9a-f]+$/i.test(str);
}

function verifyPqcAttestationNative(
  native: NativePqcModule,
  proof: UnknownRecord,
  signerId: string,
  signedAt: string,
  algorithm: string,
  sigHex: string,
  key: TaggedTrustedKey,
): boolean | null {
  const sha384 = createHash('sha384').update(stateProofSigningBytes(proof, signerId, signedAt)).digest();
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
      !/^[0-9a-f]{64}$/i.test(key.ed25519_public_key_hex ?? '') ||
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
        Buffer.from(key.ed25519_public_key_hex!, 'hex'),
        Buffer.from(key.mldsa87_public_key_hex, 'hex'),
      ),
    );
  }
  if (typeof native.vesAgileVerifyEventSignature !== 'function') return null;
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
      !/^[0-9a-f]{64}$/i.test(key.ed25519_public_key_hex ?? '') ||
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
        Buffer.from(key.ed25519_public_key_hex!, 'hex'),
        Buffer.from(key.mldsa87_public_key_hex, 'hex'),
      ),
    );
  }
  return false;
}

function parseOptionalJsonOrHex(raw?: string): unknown {
  if (!raw || !raw.trim()) return null;
  const trimmed = raw.trim();
  if (/^[0-9a-f]+$/i.test(trimmed)) return trimmed;
  return JSON.parse(trimmed);
}

/**
 * Verify an unsigned, single-signer, or M-of-N quorum CNSA 2.0 state proof offline
 * under an explicit `StateProofSecurityPolicy`.
 */
export function verifyStateProofOfflineAdmin(
  input: VerifyStateProofInput,
): StateProofVerificationOutput {
  const verifierEngine = detectVerifierEngine();
  const parsedPolicy = parseSecurityPolicy(input.securityPolicy);
  if (!parsedPolicy) {
    return {
      mode: 'unsigned',
      valid: false,
      securityPolicy: 'legacy_compatible',
      verifierEngine,
      storeId: null,
      hashAlgorithm: null,
      expectedRoot: '',
      actualRoot: '',
      signerId: null,
      threshold: null,
      validSigners: [],
      errors: [
        `Unsupported security policy '${String(input.securityPolicy)}' (expected legacy_compatible, post_quantum_required, or cnsa2_strict)`,
      ],
    };
  }

  let parsedDoc: UnknownRecord;
  try {
    const candidate = JSON.parse(input.documentJson);
    if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
      throw new Error('Document must be a JSON object');
    }
    parsedDoc = candidate as UnknownRecord;
  } catch (err) {
    return {
      mode: 'unsigned',
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      storeId: null,
      hashAlgorithm: null,
      expectedRoot: '',
      actualRoot: '',
      signerId: null,
      threshold: null,
      validSigners: [],
      errors: [err instanceof Error ? `Invalid proof JSON: ${err.message}` : 'Invalid proof JSON'],
    };
  }

  let parsedTrustedKeys: unknown = null;
  try {
    parsedTrustedKeys = parseOptionalJsonOrHex(input.trustedKeysJson);
  } catch (err) {
    return {
      mode: 'unsigned',
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      storeId: null,
      hashAlgorithm: null,
      expectedRoot: '',
      actualRoot: '',
      signerId: null,
      threshold: null,
      validSigners: [],
      errors: [
        err instanceof Error
          ? `Invalid trusted keys JSON: ${err.message}`
          : 'Invalid trusted keys JSON',
      ],
    };
  }

  // 1. Quorum proof (raw QuorumSignedStateProof or wrapper { quorum_state_proof, trusted_pqc_keys | trusted_keys })
  const quorumCandidate =
    parsedDoc.quorum_state_proof && typeof parsedDoc.quorum_state_proof === 'object'
      ? (parsedDoc.quorum_state_proof as UnknownRecord)
      : Array.isArray(parsedDoc.signatures) && parsedDoc.proof
        ? parsedDoc
        : null;

  if (quorumCandidate && quorumCandidate.proof && typeof quorumCandidate.proof === 'object') {
    const proof = quorumCandidate.proof as UnknownRecord;
    const storeId = typeof proof.store_id === 'string' ? proof.store_id : null;
    const hashAlgorithm = typeof proof.hash_algorithm === 'string' ? proof.hash_algorithm : null;
    const rawKeyMap =
      (parsedTrustedKeys && typeof parsedTrustedKeys === 'object'
        ? (parsedTrustedKeys as UnknownRecord)
        : null) ??
      (parsedDoc.trusted_pqc_keys && typeof parsedDoc.trusted_pqc_keys === 'object'
        ? (parsedDoc.trusted_pqc_keys as UnknownRecord)
        : null) ??
      (parsedDoc.trusted_keys && typeof parsedDoc.trusted_keys === 'object'
        ? (parsedDoc.trusted_keys as UnknownRecord)
        : null) ??
      {};

    const unwrappedKeys =
      rawKeyMap.trusted_pqc_keys && typeof rawKeyMap.trusted_pqc_keys === 'object'
        ? (rawKeyMap.trusted_pqc_keys as UnknownRecord)
        : rawKeyMap;

    const normalizedMap: Record<string, TaggedTrustedKey> = {};
    for (const [signerId, rawKey] of Object.entries(unwrappedKeys)) {
      const normalized = normalizeTrustedKey(rawKey);
      if (normalized) normalizedMap[signerId] = normalized;
    }

    const requiredThreshold =
      typeof input.requiredThreshold === 'number' && Number.isInteger(input.requiredThreshold)
        ? input.requiredThreshold
        : typeof parsedDoc.required_threshold === 'number'
          ? parsedDoc.required_threshold
          : typeof quorumCandidate.threshold === 'number'
            ? quorumCandidate.threshold
            : 2;

    const wasm = getWasmPqc();
    if (wasm && typeof wasm.verifyQuorumStateProofWithPolicy === 'function') {
      try {
        const res = wasm.verifyQuorumStateProofWithPolicy(
          JSON.stringify(quorumCandidate),
          JSON.stringify(normalizedMap),
          requiredThreshold,
          parsedPolicy,
        );
        return {
          mode: 'quorum',
          valid: res.valid === true,
          securityPolicy: parsedPolicy,
          verifierEngine: 'wasm',
          storeId,
          hashAlgorithm,
          expectedRoot: res.expected_root ?? '',
          actualRoot: res.actual_root ?? '',
          signerId: null,
          threshold: res.threshold ?? requiredThreshold,
          validSigners: Array.isArray(res.valid_signers) ? res.valid_signers : [],
          errors: Array.isArray(res.errors) ? res.errors : [],
        };
      } catch (err) {
        const base = verifyUnsignedStateProof(proof);
        return {
          mode: 'quorum',
          valid: false,
          securityPolicy: parsedPolicy,
          verifierEngine: 'wasm',
          storeId,
          hashAlgorithm,
          expectedRoot: base.expectedRoot,
          actualRoot: base.actualRoot,
          signerId: null,
          threshold: requiredThreshold,
          validSigners: [],
          errors: [...base.errors, err instanceof Error ? err.message : String(err)],
        };
      }
    }

    // Fallback: native PQC + node:crypto Ed25519
    const base = verifyUnsignedStateProof(proof);
    const errors = [...base.errors];
    const validSigners: string[] = [];
    const seen = new Set<string>();
    const sigs = Array.isArray(quorumCandidate.signatures)
      ? (quorumCandidate.signatures as UnknownRecord[])
      : [];
    const native = getNativePqc();

    if (requiredThreshold < 1) {
      errors.push('requiredThreshold must be a positive integer');
    }
    if ((typeof quorumCandidate.threshold === 'number' ? quorumCandidate.threshold : 0) < requiredThreshold) {
      errors.push(
        `proof threshold ${String(quorumCandidate.threshold ?? 0)} is below required threshold ${requiredThreshold}`,
      );
    }

    for (const entry of sigs) {
      const signerId = typeof entry?.signer_id === 'string' ? entry.signer_id : '';
      const algorithm = typeof entry?.signature_algorithm === 'string' ? entry.signature_algorithm : '';
      const signatureHex = typeof entry?.signature_hex === 'string' ? entry.signature_hex : '';
      const signedAt = typeof entry?.signed_at === 'string' ? entry.signed_at : '';
      if (!signerId.trim()) {
        errors.push('quorum signature entry missing signer_id');
        continue;
      }
      if (seen.has(signerId)) {
        errors.push(`duplicate signer attestation for ${signerId}`);
        continue;
      }
      seen.add(signerId);
      if (!policyAllowsSignatureAlgorithm(parsedPolicy, algorithm)) {
        errors.push(
          `signer ${signerId} uses algorithm '${algorithm}' which violates security policy ${parsedPolicy}`,
        );
        continue;
      }
      const key = normalizedMap[signerId];
      if (!key) continue;

      if (algorithm === 'ed25519') {
        if (key.algorithm === 'ed25519' && key.public_key_hex) {
          if (verifyEd25519Attestation(proof, signerId, signedAt, signatureHex, key.public_key_hex)) {
            validSigners.push(signerId);
          } else {
            errors.push(`ed25519 signature verification failed for signer ${signerId}`);
          }
        } else {
          errors.push(`trusted key for ${signerId} is not an Ed25519 key`);
        }
        continue;
      }

      if (!native) {
        errors.push(
          `post-quantum verification for signer ${signerId} (${algorithm}) requires @stateset/embedded or @stateset/embedded-wasm`,
        );
        continue;
      }
      const ok = verifyPqcAttestationNative(native, proof, signerId, signedAt, algorithm, signatureHex, key);
      if (ok === true) {
        validSigners.push(signerId);
      } else {
        errors.push(`${algorithm} signature verification failed for signer ${signerId}`);
      }
    }

    if (validSigners.length < requiredThreshold) {
      errors.push(
        `quorum not met: ${validSigners.length} valid trusted signer(s) < required threshold ${requiredThreshold}`,
      );
    }

    return {
      mode: 'quorum',
      valid: errors.length === 0,
      securityPolicy: parsedPolicy,
      verifierEngine,
      storeId,
      hashAlgorithm,
      expectedRoot: base.expectedRoot,
      actualRoot: base.actualRoot,
      signerId: null,
      threshold: requiredThreshold,
      validSigners,
      errors,
    };
  }

  // 2. Single-signer SignedStateProof (raw or wrapper { signed_state_proof, public_key_hex })
  const signedCandidate =
    parsedDoc.signed_state_proof && typeof parsedDoc.signed_state_proof === 'object'
      ? (parsedDoc.signed_state_proof as UnknownRecord)
      : typeof parsedDoc.signature_algorithm === 'string' && parsedDoc.proof
        ? parsedDoc
        : null;

  if (signedCandidate && signedCandidate.proof && typeof signedCandidate.proof === 'object') {
    const proof = signedCandidate.proof as UnknownRecord;
    const storeId = typeof proof.store_id === 'string' ? proof.store_id : null;
    const hashAlgorithm = typeof proof.hash_algorithm === 'string' ? proof.hash_algorithm : null;
    const signerId = typeof signedCandidate.signer_id === 'string' ? signedCandidate.signer_id : null;
    const algorithm =
      typeof signedCandidate.signature_algorithm === 'string'
        ? signedCandidate.signature_algorithm
        : '';
    const signatureHex =
      typeof signedCandidate.signature_hex === 'string' ? signedCandidate.signature_hex : '';
    const signedAt = typeof signedCandidate.signed_at === 'string' ? signedCandidate.signed_at : '';

    const rawKeyCandidate =
      parsedTrustedKeys ??
      (typeof parsedDoc.ed25519_public_key_hex === 'string' &&
      typeof parsedDoc.mldsa87_public_key_hex === 'string'
        ? {
            algorithm: 'ed25519+mldsa87',
            ed25519_public_key_hex: parsedDoc.ed25519_public_key_hex,
            mldsa87_public_key_hex: parsedDoc.mldsa87_public_key_hex,
          }
        : parsedDoc.public_key_hex);
    const normalizedKey = normalizeTrustedKey(rawKeyCandidate);
    const base = verifyUnsignedStateProof(proof);

    if (!policyAllowsSignatureAlgorithm(parsedPolicy, algorithm)) {
      return {
        mode: 'signed',
        valid: false,
        securityPolicy: parsedPolicy,
        verifierEngine,
        storeId,
        hashAlgorithm,
        expectedRoot: base.expectedRoot,
        actualRoot: base.actualRoot,
        signerId,
        threshold: null,
        validSigners: [],
        errors: [
          ...base.errors,
          `signature algorithm '${algorithm}' violates security policy ${parsedPolicy}`,
        ],
      };
    }

    if (!normalizedKey) {
      return {
        mode: 'signed',
        valid: false,
        securityPolicy: parsedPolicy,
        verifierEngine,
        storeId,
        hashAlgorithm,
        expectedRoot: base.expectedRoot,
        actualRoot: base.actualRoot,
        signerId,
        threshold: null,
        validSigners: [],
        errors: [...base.errors, 'provide a trusted verifying key (hex or QuorumTrustedKey JSON)'],
      };
    }

    if (algorithm === 'ed25519') {
      const errors = [...base.errors];
      if (normalizedKey.algorithm !== 'ed25519' || !normalizedKey.public_key_hex) {
        errors.push(`trusted key algorithm '${normalizedKey.algorithm}' does not match ed25519`);
      } else if (
        !signerId ||
        !signedAt ||
        !verifyEd25519Attestation(proof, signerId, signedAt, signatureHex, normalizedKey.public_key_hex)
      ) {
        errors.push('ed25519 state proof signature verification failed');
      }
      return {
        mode: 'signed',
        valid: errors.length === 0,
        securityPolicy: parsedPolicy,
        verifierEngine,
        storeId,
        hashAlgorithm,
        expectedRoot: base.expectedRoot,
        actualRoot: base.actualRoot,
        signerId,
        threshold: null,
        validSigners: errors.length === 0 && signerId ? [signerId] : [],
        errors,
      };
    }

    const wasm = getWasmPqc();
    if (wasm && typeof wasm.verifySignedStateProofWithPolicy === 'function') {
      try {
        const res = wasm.verifySignedStateProofWithPolicy(
          JSON.stringify(signedCandidate),
          JSON.stringify(normalizedKey),
          parsedPolicy,
        );
        return {
          mode: 'signed',
          valid: res.valid === true,
          securityPolicy: parsedPolicy,
          verifierEngine: 'wasm',
          storeId,
          hashAlgorithm,
          expectedRoot: res.expected_root ?? base.expectedRoot,
          actualRoot: res.actual_root ?? base.actualRoot,
          signerId,
          threshold: null,
          validSigners: res.valid === true && signerId ? [signerId] : [],
          errors: Array.isArray(res.errors) ? res.errors : [],
        };
      } catch (err) {
        return {
          mode: 'signed',
          valid: false,
          securityPolicy: parsedPolicy,
          verifierEngine: 'wasm',
          storeId,
          hashAlgorithm,
          expectedRoot: base.expectedRoot,
          actualRoot: base.actualRoot,
          signerId,
          threshold: null,
          validSigners: [],
          errors: [...base.errors, err instanceof Error ? err.message : String(err)],
        };
      }
    }

    const errors = [...base.errors];
    const native = getNativePqc();
    if (!native) {
      errors.push(
        `post-quantum verification for '${algorithm}' requires @stateset/embedded or @stateset/embedded-wasm`,
      );
    } else if (
      !signerId ||
      verifyPqcAttestationNative(native, proof, signerId, signedAt, algorithm, signatureHex, normalizedKey) !== true
    ) {
      errors.push(`${algorithm} state proof signature verification failed`);
    }
    return {
      mode: 'signed',
      valid: errors.length === 0,
      securityPolicy: parsedPolicy,
      verifierEngine,
      storeId,
      hashAlgorithm,
      expectedRoot: base.expectedRoot,
      actualRoot: base.actualRoot,
      signerId,
      threshold: null,
      validSigners: errors.length === 0 && signerId ? [signerId] : [],
      errors,
    };
  }

  // 3. Unsigned VerifiableStateProof
  const base = verifyUnsignedStateProof(parsedDoc);
  return {
    mode: 'unsigned',
    valid: base.valid,
    securityPolicy: parsedPolicy,
    verifierEngine,
    storeId: typeof parsedDoc.store_id === 'string' ? parsedDoc.store_id : null,
    hashAlgorithm: typeof parsedDoc.hash_algorithm === 'string' ? parsedDoc.hash_algorithm : null,
    expectedRoot: base.expectedRoot,
    actualRoot: base.actualRoot,
    signerId: null,
    threshold: null,
    validSigners: [],
    errors: base.errors,
  };
}

function checkpointHashIsValid(checkpoint: UnknownRecord): boolean {
  const alg = checkpoint.algorithm;
  if (alg !== 'sha256-jcs-v1' && alg !== 'sha384-jcs-v1') return false;
  const digestAlg = alg === 'sha384-jcs-v1' ? 'sha384' : 'sha256';
  const expected = createHash(digestAlg)
    .update(
      canonicalJson({
        contract_version: checkpoint.contract_version,
        algorithm: checkpoint.algorithm,
        entries: checkpoint.entries,
        head_hash: checkpoint.head_hash,
        generated_at: checkpoint.generated_at,
      }),
    )
    .digest('hex');
  return checkpoint.checkpoint_hash === expected;
}

/**
 * Verify a post-quantum (`mldsa87-sha384`, `ed25519+mldsa87-sha384`), legacy PQC,
 * or classical Ed25519 signed kernel audit checkpoint offline against a
 * `PqcCheckpointKeyRegistry` under an explicit `StateProofSecurityPolicy`.
 */
export async function verifySignedCheckpointOfflineAdmin(
  input: VerifySignedCheckpointInput,
): Promise<SignedCheckpointVerificationOutput> {
  const verifierEngine = detectVerifierEngine();
  const parsedPolicy = parseSecurityPolicy(input.securityPolicy);
  if (!parsedPolicy) {
    return {
      valid: false,
      securityPolicy: 'legacy_compatible',
      verifierEngine,
      algorithm: null,
      signerId: null,
      keyId: null,
      checkpointHash: null,
      entries: null,
      error: `Unsupported security policy '${String(input.securityPolicy)}'`,
    };
  }

  let parsedSignedDoc: UnknownRecord;
  try {
    const candidate = JSON.parse(input.signedCheckpointJson);
    if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
      throw new Error('Signed checkpoint must be a JSON object');
    }
    parsedSignedDoc = candidate as UnknownRecord;
  } catch (err) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm: null,
      signerId: null,
      keyId: null,
      checkpointHash: null,
      entries: null,
      error:
        err instanceof Error
          ? `Invalid signed checkpoint JSON: ${err.message}`
          : 'Invalid signed checkpoint JSON',
    };
  }

  const signed =
    parsedSignedDoc.signed_checkpoint && typeof parsedSignedDoc.signed_checkpoint === 'object'
      ? (parsedSignedDoc.signed_checkpoint as UnknownRecord)
      : parsedSignedDoc;

  const checkpoint =
    signed.checkpoint && typeof signed.checkpoint === 'object'
      ? (signed.checkpoint as UnknownRecord)
      : null;
  const algorithm = typeof signed.algorithm === 'string' ? signed.algorithm : null;
  const signerId = typeof signed.signer_id === 'string' ? signed.signer_id : null;
  const keyId = typeof signed.key_id === 'string' ? signed.key_id : null;
  const checkpointHash =
    checkpoint && typeof checkpoint.checkpoint_hash === 'string'
      ? checkpoint.checkpoint_hash
      : null;
  const entries =
    checkpoint && typeof checkpoint.entries === 'number' ? checkpoint.entries : null;

  let parsedRegistry: UnknownRecord;
  try {
    const candidate = JSON.parse(input.registryJson);
    if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
      throw new Error('Key registry must be a JSON object');
    }
    parsedRegistry = candidate as UnknownRecord;
  } catch (err) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error:
        err instanceof Error ? `Invalid key registry JSON: ${err.message}` : 'Invalid key registry JSON',
    };
  }

  if (!algorithm || !policyAllowsSignatureAlgorithm(parsedPolicy, algorithm)) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error: `Checkpoint signature algorithm '${String(algorithm)}' violates security policy ${parsedPolicy}`,
    };
  }

  const requiredSigner = input.requiredSigner.trim();
  if (!requiredSigner || signerId !== requiredSigner) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error: `Signer mismatch: expected '${requiredSigner}', got '${String(signerId)}'`,
    };
  }

  const native = getNativePqc();
  if (
    native?.KernelAudit &&
    typeof native.KernelAudit.verifySignedCheckpointPqc === 'function' &&
    typeof parsedRegistry.version === 'string'
  ) {
    try {
      const ok = await native.KernelAudit.verifySignedCheckpointPqc(
        JSON.stringify(signed),
        JSON.stringify(parsedRegistry),
        requiredSigner,
        parsedPolicy,
        input.verifyAt?.trim() || null,
      );
      return {
        valid: ok === true,
        securityPolicy: parsedPolicy,
        verifierEngine: 'native',
        algorithm,
        signerId,
        keyId,
        checkpointHash,
        entries,
        ...(ok ? {} : { error: 'Signed checkpoint failed PQC verification, validity window, or revocation check' }),
      };
    } catch (err) {
      return {
        valid: false,
        securityPolicy: parsedPolicy,
        verifierEngine: 'native',
        algorithm,
        signerId,
        keyId,
        checkpointHash,
        entries,
        error: err instanceof Error ? err.message : 'Native PQC checkpoint verification failed',
      };
    }
  }

  // Fallback JS/native-primitive verifier (handles both v1/v2 registries and legacy flat maps)
  const keysMap =
    parsedRegistry.keys && typeof parsedRegistry.keys === 'object'
      ? (parsedRegistry.keys as UnknownRecord)
      : parsedRegistry;
  const key = keyId ? (keysMap[keyId] as UnknownRecord | undefined) : undefined;
  if (!key || !checkpoint) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error: !checkpoint ? 'Missing checkpoint object' : `Unknown key_id '${String(keyId)}' in registry`,
    };
  }

  const now = Date.parse(input.verifyAt?.trim() || new Date().toISOString());
  const generated = Date.parse(String(checkpoint.generated_at ?? ''));
  const validFrom = Date.parse(String(key.valid_from ?? ''));
  const validUntil = Date.parse(String(key.valid_until ?? ''));
  if (
    key.revoked === true ||
    key.signer_id !== signerId ||
    Number.isNaN(now) ||
    Number.isNaN(generated) ||
    Number.isNaN(validFrom) ||
    Number.isNaN(validUntil) ||
    generated > now ||
    generated < validFrom ||
    generated > validUntil ||
    now > validUntil ||
    !checkpointHashIsValid(checkpoint)
  ) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error:
        key.revoked === true
          ? `Key '${keyId}' is revoked`
          : 'Checkpoint hash invalid or outside key validity window',
    };
  }

  const edPubHex = (key.ed25519_public_key_hex ?? key.public_key_hex) as string | undefined;
  const pqPubHex = (key.mldsa87_public_key_hex ?? key.pq_public_key_hex) as string | undefined;

  if (algorithm === 'ed25519') {
    const edSig = (signed.ed25519_signature ?? signed.signature) as string | undefined;
    if (!/^[0-9a-f]{128}$/i.test(edSig ?? '') || !/^[0-9a-f]{64}$/i.test(edPubHex ?? '')) {
      return {
        valid: false,
        securityPolicy: parsedPolicy,
        verifierEngine,
        algorithm,
        signerId,
        keyId,
        checkpointHash,
        entries,
        error: 'Invalid Ed25519 key or signature format',
      };
    }
    const digest = createHash('sha256').update(canonicalJson(checkpoint)).digest();
    const der = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(edPubHex!, 'hex'),
    ]);
    let ok = false;
    try {
      ok = cryptoVerify(
        null,
        digest,
        createPublicKey({ key: der, format: 'der', type: 'spki' }),
        Buffer.from(edSig!, 'hex'),
      );
    } catch {
      ok = false;
    }
    return {
      valid: ok,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      ...(ok ? {} : { error: 'Ed25519 checkpoint signature verification failed' }),
    };
  }

  if (!native) {
    return {
      valid: false,
      securityPolicy: parsedPolicy,
      verifierEngine,
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      error: `Post-quantum checkpoint verification for '${algorithm}' requires native @stateset/embedded`,
    };
  }

  if (algorithm === 'mldsa87-sha384' || algorithm === 'ed25519+mldsa87-sha384') {
    if (typeof native.vesAgileVerifySha384Digest !== 'function') {
      return {
        valid: false,
        securityPolicy: parsedPolicy,
        verifierEngine,
        algorithm,
        signerId,
        keyId,
        checkpointHash,
        entries,
        error: `Installed @stateset/embedded does not expose vesAgileVerifySha384Digest for '${algorithm}'`,
      };
    }
    const digest = createHash('sha384').update(canonicalJson(checkpoint)).digest();
    const sigRaw = (signed.pq_signature ?? signed.signature) as string | undefined;
    if (algorithm === 'mldsa87-sha384') {
      const ok =
        isEvenHex(sigRaw) &&
        isEvenHex(pqPubHex) &&
        Boolean(
          native.vesAgileVerifySha384Digest(
            'mldsa87',
            digest,
            null,
            Buffer.from(sigRaw, 'hex'),
            null,
            Buffer.from(pqPubHex, 'hex'),
          ),
        );
      return {
        valid: ok,
        securityPolicy: parsedPolicy,
        verifierEngine: 'native',
        algorithm,
        signerId,
        keyId,
        checkpointHash,
        entries,
        ...(ok ? {} : { error: 'ML-DSA-87 SHA-384 checkpoint signature verification failed' }),
      };
    }
    const edSigHex =
      (signed.ed25519_signature as string | undefined) ??
      (isEvenHex(signed.signature) && signed.signature.length > 128
        ? signed.signature.slice(0, 128)
        : undefined);
    const pqSigHex =
      (signed.pq_signature as string | undefined) ??
      (isEvenHex(signed.signature) && signed.signature.length > 128
        ? signed.signature.slice(128)
        : undefined);
    const ok =
      /^[0-9a-f]{128}$/i.test(edSigHex ?? '') &&
      isEvenHex(pqSigHex) &&
      /^[0-9a-f]{64}$/i.test(edPubHex ?? '') &&
      isEvenHex(pqPubHex) &&
      Boolean(
        native.vesAgileVerifySha384Digest(
          'ed25519+mldsa87',
          digest,
          Buffer.from(edSigHex!, 'hex'),
          Buffer.from(pqSigHex, 'hex'),
          Buffer.from(edPubHex!, 'hex'),
          Buffer.from(pqPubHex, 'hex'),
        ),
      );
    return {
      valid: ok,
      securityPolicy: parsedPolicy,
      verifierEngine: 'native',
      algorithm,
      signerId,
      keyId,
      checkpointHash,
      entries,
      ...(ok ? {} : { error: 'Hybrid Ed25519+ML-DSA-87 SHA-384 checkpoint signature verification failed' }),
    };
  }

  return {
    valid: false,
    securityPolicy: parsedPolicy,
    verifierEngine,
    algorithm,
    signerId,
    keyId,
    checkpointHash,
    entries,
    error: `Unsupported checkpoint signature algorithm '${algorithm}'`,
  };
}

const PQ_FINALITY_DOMAIN = Buffer.from('VES_PQ_FINALITY_SHA384_V1', 'utf8');

function encodePqFinalityString(s: string): Buffer {
  const bytes = Buffer.from(s, 'utf8');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(bytes.length >>> 0, 0);
  return Buffer.concat([len, bytes]);
}

const U64_ZERO = BigInt(0);
const U64_MAX = BigInt('0xffffffffffffffff');

function parsePqFinalityU64(value: unknown, label: string): bigint {
  if (typeof value === 'bigint') {
    if (value < U64_ZERO || value > U64_MAX) {
      throw new Error(`${label} out of u64 range`);
    }
    return value;
  }
  if (typeof value === 'number' && Number.isInteger(value) && value >= 0) {
    return BigInt(value);
  }
  throw new Error(`${label} must be a non-negative integer`);
}

function encodePqFinalityU64BE(value: bigint): Buffer {
  const buf = Buffer.alloc(8);
  buf.writeBigUInt64BE(value, 0);
  return buf;
}

function parsePqFinalityHex(value: unknown, label: string): Buffer {
  if (Buffer.isBuffer(value)) return value;
  if (value instanceof Uint8Array) return Buffer.from(value);
  if (typeof value === 'string') {
    const hex = value.startsWith('0x') || value.startsWith('0X') ? value.slice(2) : value;
    if (hex.length === 0 || hex.length % 2 !== 0 || !/^[0-9a-f]+$/i.test(hex)) {
      throw new Error(`${label} must be valid non-empty hex`);
    }
    return Buffer.from(hex, 'hex');
  }
  throw new Error(`${label} must be a hex string`);
}

function normalizePqFinalityWitnessSpec(raw: unknown): {
  canonicalType: 'ml-dsa87' | 'slh-dsa-sha2-128s';
  agileAlgorithm: 'mldsa87' | 'slh-dsa-sha2-128s';
  family: 'module-lattice' | 'hash-based';
} | null {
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

export function computePqFinalityDigestSha384Admin(checkpoint: UnknownRecord): Buffer {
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
  let prevBuf: Buffer | null = null;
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

export function verifyPqFinalityOfflineAdmin(
  input: VerifyPqFinalityInput,
): PqFinalityVerificationOutput {
  const verifierEngine = detectVerifierEngine();
  const baseFail = (errors: string[]): PqFinalityVerificationOutput => ({
    finalized: false,
    verifierEngine,
    checkpointSha384: '',
    epoch: null,
    startSequence: null,
    endSequence: null,
    quorumThreshold: 0,
    requireDualFamily: true,
    verifiedWitnesses: [],
    verifiedFamilies: [],
    rejectedAttestations: [],
    errors,
  });

  let doc: UnknownRecord;
  try {
    const parsed = JSON.parse(input.checkpointJson) as unknown;
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      return baseFail(['Checkpoint JSON must be an object']);
    }
    doc = parsed as UnknownRecord;
  } catch (err) {
    return baseFail([
      `Invalid checkpoint JSON: ${err instanceof Error ? err.message : String(err)}`,
    ]);
  }

  const checkpointRaw =
    doc.checkpoint && typeof doc.checkpoint === 'object' && !Array.isArray(doc.checkpoint)
      ? (doc.checkpoint as UnknownRecord)
      : doc;

  let policyRaw: UnknownRecord | null = null;
  if (input.policyJson?.trim()) {
    try {
      const parsedPolicy = JSON.parse(input.policyJson) as unknown;
      if (!parsedPolicy || typeof parsedPolicy !== 'object' || Array.isArray(parsedPolicy)) {
        return baseFail(['Policy JSON must be an object']);
      }
      const pObj = parsedPolicy as UnknownRecord;
      policyRaw =
        pObj.policy && typeof pObj.policy === 'object' && !Array.isArray(pObj.policy)
          ? (pObj.policy as UnknownRecord)
          : pObj;
    } catch (err) {
      return baseFail([
        `Invalid policy JSON: ${err instanceof Error ? err.message : String(err)}`,
      ]);
    }
  } else if (doc.policy && typeof doc.policy === 'object' && !Array.isArray(doc.policy)) {
    policyRaw = doc.policy as UnknownRecord;
  }

  if (!policyRaw) {
    return baseFail([
      'PQ finality policy is required (provide policyJson or paste an envelope containing "policy")',
    ]);
  }

  let checkpointSha384Buf: Buffer;
  let epochNum: number;
  let startSeq: bigint;
  let endSeq: bigint;
  try {
    checkpointSha384Buf = computePqFinalityDigestSha384Admin(checkpointRaw);
    epochNum = Number(parsePqFinalityU64(checkpointRaw.epoch, 'epoch'));
    startSeq = parsePqFinalityU64(
      checkpointRaw.start_sequence ?? checkpointRaw.startSequence,
      'start_sequence',
    );
    endSeq = parsePqFinalityU64(
      checkpointRaw.end_sequence ?? checkpointRaw.endSequence,
      'end_sequence',
    );
  } catch (err) {
    return baseFail([err instanceof Error ? err.message : String(err)]);
  }

  const checkpointSha384 = checkpointSha384Buf.toString('hex');
  const quorumThreshold = Number(policyRaw.quorum_threshold ?? policyRaw.quorumThreshold ?? 0);
  const requireDualFamily = Boolean(
    policyRaw.require_dual_family ?? policyRaw.requireDualFamily ?? true,
  );
  const strictDual = input.enforceStrictDualFamily ?? isCnsa2StrictEnvEnabled();
  const witnesses =
    policyRaw.witnesses && typeof policyRaw.witnesses === 'object' && !Array.isArray(policyRaw.witnesses)
      ? (policyRaw.witnesses as UnknownRecord)
      : {};

  const errors: string[] = [];
  const rejectedAttestations: string[] = [];

  if (!Number.isInteger(quorumThreshold) || quorumThreshold < 1) {
    errors.push('Policy quorum_threshold must be a positive integer');
  }
  if (startSeq > endSeq) {
    errors.push(`Checkpoint start_sequence (${startSeq}) exceeds end_sequence (${endSeq})`);
  }
  if (strictDual && !requireDualFamily) {
    errors.push('CNSA 2.0 strict mode requires policy.require_dual_family = true');
  }
  if (
    typeof doc.expected_checkpoint_sha384 === 'string' &&
    doc.expected_checkpoint_sha384.toLowerCase() !== checkpointSha384.toLowerCase()
  ) {
    errors.push(
      `expected_checkpoint_sha384 mismatch: expected ${doc.expected_checkpoint_sha384}, got ${checkpointSha384}`,
    );
  }

  const attestations = Array.isArray(checkpointRaw.attestations) ? checkpointRaw.attestations : [];
  const hasLmsWitness =
    Object.values(witnesses).some(
      (w) =>
        typeof (w as UnknownRecord)?.type === 'string' &&
        String((w as UnknownRecord).type).trim().toLowerCase() === 'lms-sha256',
    ) ||
    attestations.some((a) => {
      const sig = (a as UnknownRecord)?.signature as UnknownRecord | undefined;
      return typeof sig?.type === 'string' && sig.type.trim().toLowerCase() === 'lms-sha256';
    });

  const native = getNativePqc();
  const wasm = getWasmPqc();
  if (
    wasm &&
    typeof wasm.verifyPqFinalityCheckpoint === 'function' &&
    (hasLmsWitness || !native || typeof native.vesAgileVerifyEventSignature !== 'function')
  ) {
    try {
      const wasmRes = wasm.verifyPqFinalityCheckpoint(
        JSON.stringify(checkpointRaw),
        JSON.stringify(policyRaw),
      );
      const mergedErrors = [
        ...errors,
        ...(Array.isArray(wasmRes.errors) ? wasmRes.errors : []),
      ];
      return {
        finalized: Boolean(wasmRes.finalized) && errors.length === 0,
        verifierEngine: 'wasm',
        checkpointSha384: String(wasmRes.checkpoint_sha384 || checkpointSha384),
        epoch: epochNum,
        startSequence: Number(startSeq),
        endSequence: Number(endSeq),
        quorumThreshold: Number(wasmRes.quorum_threshold ?? quorumThreshold),
        requireDualFamily: Boolean(wasmRes.require_dual_family ?? requireDualFamily),
        verifiedWitnesses: Array.isArray(wasmRes.verified_witnesses)
          ? wasmRes.verified_witnesses
          : [],
        verifiedFamilies: Array.isArray(wasmRes.verified_families)
          ? wasmRes.verified_families
          : [],
        rejectedAttestations,
        errors: mergedErrors,
      };
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
      return {
        finalized: false,
        verifierEngine: 'wasm',
        checkpointSha384,
        epoch: epochNum,
        startSequence: Number(startSeq),
        endSequence: Number(endSeq),
        quorumThreshold,
        requireDualFamily,
        verifiedWitnesses: [],
        verifiedFamilies: [],
        rejectedAttestations,
        errors,
      };
    }
  }

  if (!native || typeof native.vesAgileVerifyEventSignature !== 'function') {
    errors.push(
      'Dual-family PQ finality verification requires @stateset/embedded or @stateset/embedded-wasm',
    );
    return {
      finalized: false,
      verifierEngine,
      checkpointSha384,
      epoch: epochNum,
      startSequence: Number(startSeq),
      endSequence: Number(endSeq),
      quorumThreshold,
      requireDualFamily,
      verifiedWitnesses: [],
      verifiedFamilies: [],
      rejectedAttestations,
      errors,
    };
  }

  const digest32 = createHash('sha256')
    .update(PQ_FINALITY_DOMAIN)
    .update(checkpointSha384Buf)
    .digest();
  const verifiedWitnesses = new Set<string>();
  const verifiedFamilies = new Set<'module-lattice' | 'hash-based'>();

  for (const rawAtt of attestations) {
    const att = rawAtt as UnknownRecord;
    const witnessId = att?.witness_id ?? att?.witnessId;
    if (typeof witnessId !== 'string' || !witnessId.trim()) {
      rejectedAttestations.push('Attestation missing witness_id');
      continue;
    }
    if (!Object.prototype.hasOwnProperty.call(witnesses, witnessId)) {
      rejectedAttestations.push(`Unknown witness_id "${witnessId}"`);
      continue;
    }
    const pubEntry = witnesses[witnessId] as UnknownRecord;
    const sigObj = att?.signature as UnknownRecord | undefined;
    const pubSpec = normalizePqFinalityWitnessSpec(pubEntry?.type);
    const sigSpec = normalizePqFinalityWitnessSpec(sigObj?.type);
    if (!pubSpec || !sigSpec) {
      rejectedAttestations.push(
        `Unsupported witness algorithm for "${witnessId}" (policy=${String(pubEntry?.type)}, sig=${String(sigObj?.type)})`,
      );
      continue;
    }
    if (pubSpec.canonicalType !== sigSpec.canonicalType) {
      rejectedAttestations.push(
        `Witness "${witnessId}" algorithm mismatch (policy=${pubSpec.canonicalType}, sig=${sigSpec.canonicalType})`,
      );
      continue;
    }
    try {
      const pubKeyBytes = parsePqFinalityHex(
        pubEntry.public_key ?? pubEntry.publicKey,
        `${witnessId}.public_key`,
      );
      const sigBytes = parsePqFinalityHex(sigObj?.signature, `${witnessId}.signature`);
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
        rejectedAttestations.push(`Invalid ${pubSpec.canonicalType} signature from "${witnessId}"`);
      }
    } catch (err) {
      rejectedAttestations.push(
        `Witness "${witnessId}" verification error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  const sortedWitnesses = [...verifiedWitnesses].sort();
  const sortedFamilies = [...verifiedFamilies].sort() as Array<'module-lattice' | 'hash-based'>;

  const meetsQuorum = quorumThreshold >= 1 && verifiedWitnesses.size >= quorumThreshold;
  const meetsDiversity =
    !requireDualFamily ||
    (verifiedFamilies.has('module-lattice') && verifiedFamilies.has('hash-based'));

  if (!meetsQuorum && quorumThreshold >= 1) {
    errors.push(
      `Insufficient valid PQ finality witnesses: got ${verifiedWitnesses.size}, required ${quorumThreshold}`,
    );
  }
  if (!meetsDiversity) {
    errors.push(
      `Dual-family PQ finality requirement not met: observed [${sortedFamilies.join(', ') || 'none'}], required both module-lattice and hash-based`,
    );
  }

  return {
    finalized: errors.length === 0 && meetsQuorum && meetsDiversity,
    verifierEngine: 'native',
    checkpointSha384,
    epoch: epochNum,
    startSequence: Number(startSeq),
    endSequence: Number(endSeq),
    quorumThreshold,
    requireDualFamily,
    verifiedWitnesses: sortedWitnesses,
    verifiedFamilies: sortedFamilies,
    rejectedAttestations,
    errors,
  };
}

function encodeU32BE(n: number): Buffer {
  const buf = Buffer.alloc(4);
  buf.writeUInt32BE(n >>> 0, 0);
  return buf;
}

function encodeLenPrefixedUtf8(str: string): Buffer {
  const bytes = Buffer.from(str, 'utf8');
  return Buffer.concat([encodeU32BE(bytes.length), bytes]);
}

function uuidTo16Bytes(value: unknown, label: string): Buffer {
  const clean = typeof value === 'string' ? value.replace(/-/g, '') : '';
  if (!/^[0-9a-fA-F]{32}$/.test(clean)) {
    throw new Error(`Invalid UUID for ${label}: ${String(value)}`);
  }
  return Buffer.from(clean, 'hex');
}

export function computeVesPayloadAadHexAdmin(
  aadParams: UnknownRecord,
  plainHashHex: string,
): string {
  const plainHash = Buffer.from(plainHashHex.replace(/^0x/i, ''), 'hex');
  if (plainHash.length !== 32) {
    throw new Error(`payload_plain_hash must be 32 bytes, got ${plainHash.length}`);
  }
  const h = createHash('sha256');
  h.update(Buffer.from('VES_PAYLOAD_AAD_V1', 'ascii'));
  h.update(encodeU32BE(Number(aadParams.ves_version ?? aadParams.vesVersion ?? 1)));
  h.update(uuidTo16Bytes(aadParams.tenant_id ?? aadParams.tenantId, 'tenant_id'));
  h.update(uuidTo16Bytes(aadParams.store_id ?? aadParams.storeId, 'store_id'));
  h.update(uuidTo16Bytes(aadParams.event_id ?? aadParams.eventId, 'event_id'));
  h.update(uuidTo16Bytes(aadParams.source_agent_id ?? aadParams.sourceAgentId, 'source_agent_id'));
  h.update(encodeU32BE(Number(aadParams.agent_key_id ?? aadParams.agentKeyId ?? 1)));
  h.update(encodeLenPrefixedUtf8(String(aadParams.entity_type ?? aadParams.entityType ?? '')));
  h.update(encodeLenPrefixedUtf8(String(aadParams.entity_id ?? aadParams.entityId ?? '')));
  h.update(encodeLenPrefixedUtf8(String(aadParams.event_type ?? aadParams.eventType ?? '')));
  h.update(encodeLenPrefixedUtf8(String(aadParams.created_at ?? aadParams.createdAt ?? '')));
  h.update(plainHash);
  return h.digest('hex');
}

/**
 * Offline CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM`
 * payload envelope inspector and verifier for Admin `/governance`.
 *
 * Enforces strict CNSA 2.0 invariants, validates 1568-byte ML-KEM-1024 ciphertexts,
 * rejects classical X25519 shares and KDF downgrades, recomputes `VES_PAYLOAD_AAD_V1`,
 * and cryptographically decrypts + compares canonical plaintext via native/WASM when
 * a 64-byte recipient seed is available.
 */
export function verifyCnsa2PayloadOfflineAdmin(
  input: VerifyCnsa2PayloadInput,
): Cnsa2PayloadVerificationOutput {
  const errors: string[] = [];
  let doc: UnknownRecord;
  try {
    const parsed = JSON.parse(input.documentJson) as unknown;
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('Input must be a JSON object');
    }
    doc = parsed as UnknownRecord;
  } catch (err) {
    return {
      valid: false,
      profile: null,
      kem: null,
      kdf: null,
      aead: null,
      recipientCount: 0,
      decrypted: false,
      verifierEngine: 'structural',
      aadHex: null,
      errors: [err instanceof Error ? err.message : 'Invalid JSON input'],
    };
  }

  const envelope =
    doc.payload_encrypted && typeof doc.payload_encrypted === 'object'
      ? (doc.payload_encrypted as UnknownRecord)
      : doc;
  const hpke =
    envelope.hpke && typeof envelope.hpke === 'object' ? (envelope.hpke as UnknownRecord) : {};
  const recipients = Array.isArray(envelope.recipients)
    ? (envelope.recipients as UnknownRecord[])
    : [];

  if (envelope.enc_version !== 4) {
    errors.push(`CNSA 2.0 payload requires enc_version=4, got ${String(envelope.enc_version)}`);
  }
  if (envelope.profile !== 'cnsa-2.0') {
    errors.push(`CNSA 2.0 payload requires profile="cnsa-2.0", got ${String(envelope.profile)}`);
  }
  if (envelope.aead !== 'AES-256-GCM') {
    errors.push(`CNSA 2.0 payload requires aead="AES-256-GCM", got ${String(envelope.aead)}`);
  }
  if (hpke.mode !== 'pqc-cnsa2') {
    errors.push(`CNSA 2.0 payload requires hpke.mode="pqc-cnsa2", got ${String(hpke.mode)}`);
  }
  if (hpke.kem !== 'mlkem1024') {
    errors.push(`CNSA 2.0 payload requires hpke.kem="mlkem1024", got ${String(hpke.kem)}`);
  }
  if (hpke.kdf !== 'HKDF-SHA384') {
    errors.push(`CNSA 2.0 payload requires hpke.kdf="HKDF-SHA384", got ${String(hpke.kdf)}`);
  }
  if (hpke.aead !== 'AES-256-GCM') {
    errors.push(`CNSA 2.0 payload requires hpke.aead="AES-256-GCM", got ${String(hpke.aead)}`);
  }
  if (recipients.length === 0) {
    errors.push('CNSA 2.0 payload envelope must have at least one ML-KEM-1024 recipient');
  }

  for (let idx = 0; idx < recipients.length; idx += 1) {
    const r = recipients[idx];
    if (r?.wrap_alg !== 'mlkem1024+hkdf-sha384') {
      errors.push(
        `recipient[${idx}] wrap_alg must be "mlkem1024+hkdf-sha384", got ${String(r?.wrap_alg)}`,
      );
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

  let computedAadHex: string | null = null;
  const plainHashHex =
    typeof doc.expected_payload_plain_hash_hex === 'string'
      ? doc.expected_payload_plain_hash_hex
      : typeof doc.payload_plain_hash_hex === 'string'
        ? doc.payload_plain_hash_hex
        : null;
  if (doc.aad_params && typeof doc.aad_params === 'object' && plainHashHex) {
    try {
      computedAadHex = computeVesPayloadAadHexAdmin(
        doc.aad_params as UnknownRecord,
        plainHashHex,
      );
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

  const recipientMeta =
    doc.recipient && typeof doc.recipient === 'object' ? (doc.recipient as UnknownRecord) : {};
  const effectiveSeed =
    input.seedHex?.trim() ||
    (typeof recipientMeta.pq_seed_hex === 'string' ? recipientMeta.pq_seed_hex : null);
  const firstRecipient = recipients[0];
  const rawKid =
    input.recipientKid ??
    recipientMeta.kid ??
    firstRecipient?.recipient_kid ??
    firstRecipient?.kid ??
    null;
  const effectiveKid = typeof rawKid === 'number' && Number.isInteger(rawKid) ? rawKid : null;

  let decrypted = false;
  let verifierEngine: 'native' | 'wasm' | 'structural' = 'structural';

  if (
    effectiveSeed &&
    computedAadHex &&
    plainHashHex &&
    effectiveKid !== null &&
    errors.length === 0
  ) {
    const native = getNativePqc();
    const wasm = getWasmPqc();
    try {
      let plainObj: unknown = null;
      if (native && typeof native.vesCnsa2DecryptPayload === 'function') {
        const plainStr = native.vesCnsa2DecryptPayload(
          JSON.stringify(envelope),
          Buffer.from(computedAadHex.replace(/^0x/i, ''), 'hex'),
          effectiveKid,
          {
            algorithm: 'mlkem1024',
            pqSeed: Buffer.from(effectiveSeed.replace(/^0x/i, ''), 'hex'),
          },
          Buffer.from(plainHashHex.replace(/^0x/i, ''), 'hex'),
        );
        plainObj = JSON.parse(plainStr);
        verifierEngine = 'native';
      } else if (wasm && typeof wasm.decryptPayloadCnsa2 === 'function') {
        const plainStr = wasm.decryptPayloadCnsa2(
          JSON.stringify(envelope),
          computedAadHex,
          effectiveKid,
          effectiveSeed,
          plainHashHex,
        );
        plainObj = JSON.parse(plainStr);
        verifierEngine = 'wasm';
      } else {
        errors.push(
          'Cryptographic ML-KEM-1024 decryption requires @stateset/embedded or @stateset/embedded-wasm',
        );
      }

      if (plainObj !== null) {
        decrypted = true;
        if (doc.plaintext_payload !== undefined) {
          if (canonicalJson(plainObj) !== canonicalJson(doc.plaintext_payload)) {
            decrypted = false;
            errors.push('Decrypted plaintext does not match expected plaintext_payload');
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
    profile: typeof envelope.profile === 'string' ? envelope.profile : null,
    kem: typeof hpke.kem === 'string' ? hpke.kem : null,
    kdf: typeof hpke.kdf === 'string' ? hpke.kdf : null,
    aead:
      typeof hpke.aead === 'string'
        ? hpke.aead
        : typeof envelope.aead === 'string'
          ? envelope.aead
          : null,
    recipientCount: recipients.length,
    decrypted,
    verifierEngine,
    aadHex: computedAadHex,
    errors,
  };
}
