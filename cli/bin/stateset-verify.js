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
 * Exit codes:
 *   0  Valid bundle (and valid checkpoint pin / Ed25519 signature if provided)
 *   1  Invalid / tampered bundle, mismatched checkpoint pin, or bad signature
 *   2  Usage, IO, or JSON parse error
 */

import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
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

const SUPPORTED_CHECKPOINT_SIG_ALGS = new Set(['ed25519', 'mldsa87', 'ed25519+mldsa87']);

function isEvenHex(str) {
  return (
    typeof str === 'string' && str.length > 0 && str.length % 2 === 0 && /^[0-9a-f]+$/i.test(str)
  );
}

export function verifySignedCheckpoint(signed, registryDoc, requiredSigner, verifyAt) {
  const registry = registryDoc?.keys ?? registryDoc;
  if (!signed || !registry || typeof registry !== 'object') return false;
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

  const digest = checkpointSigningHash(signed.checkpoint);

  if (signed.algorithm === 'ed25519') {
    if (
      !/^[0-9a-f]{128}$/.test(signed.signature ?? '') ||
      !/^[0-9a-f]{64}$/.test(key.public_key_hex ?? '')
    ) {
      return false;
    }
    const der = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(key.public_key_hex, 'hex'),
    ]);
    try {
      return verify(
        null,
        digest,
        createPublicKey({ key: der, format: 'der', type: 'spki' }),
        Buffer.from(signed.signature, 'hex'),
      );
    } catch {
      return false;
    }
  }

  const native = getNativePqc();
  if (!native) return false;

  if (signed.algorithm === 'mldsa87') {
    const sigHex = signed.pq_signature ?? signed.signature;
    if (!isEvenHex(sigHex) || !isEvenHex(key.pq_public_key_hex)) return false;
    try {
      return Boolean(
        native.vesAgileVerifyEventSignature(
          'mldsa87',
          digest,
          null,
          Buffer.from(sigHex, 'hex'),
          null,
          Buffer.from(key.pq_public_key_hex, 'hex'),
        ),
      );
    } catch {
      return false;
    }
  }

  // Hybrid ed25519+mldsa87: both signatures must verify
  if (!/^[0-9a-f]{64}$/i.test(key.public_key_hex ?? '') || !isEvenHex(key.pq_public_key_hex)) {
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
        Buffer.from(key.public_key_hex, 'hex'),
        Buffer.from(key.pq_public_key_hex, 'hex'),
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
        'crates/stateset-crypto/src/pq_finality.rs + stateset-verify.js + verify_audit_bundle.py',
    },
  ];

  // CNSA 2.0 admits ML-KEM-1024, ML-DSA-87, LMS/XMSS, AES-256 and SHA-384/512
  // only. NSA's December 2026 advisory (PP-26-4956) lists EdDSA and curves
  // other than P-384/P-521 among the algorithms to replace, so a surface that
  // still enables or defaults to them is not complete, whatever it prefers.
  const GAP_PENALTY = 2;
  const knownGaps = [
    [
      'Event & Receipt Signatures',
      syncConfigJs?.includes('securityProfile: SECURITY_PROFILE_HYBRID'),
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
      syncConfigJs?.includes('securityProfile: SECURITY_PROFILE_HYBRID') ||
        !syncOutboxJs?.includes('cnsa2: true'),
      syncOutboxJs?.includes('cnsa2: true')
        ? 'CLI sync defaults to the hybrid profile, which wraps payload keys with X25519 + ML-KEM and HKDF-SHA256; the ML-KEM-1024 + HKDF-SHA384 wrap is opt-in via cnsa-2.0'
        : 'CLI cannot encrypt under cnsa-2.0',
    ],
    [
      'Transport Security',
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
      hasX402MlDsa87 && x402Rs.includes('Ed25519'),
      'Ed25519 and Ed25519 hybrids are accepted unless the caller checks is_cnsa2_compliant',
    ],
    [
      'Trust Kernel Authority',
      hasEconomicPq && hasKernelPq && economicRs.includes('Ed25519'),
      'Ed25519 and Ed25519 hybrids are accepted unless CNSA 2.0 verification is requested',
    ],
    [
      'Embedded OAuth 2.0',
      hasPqOauth && oauthBrokerJs.includes('requirePqDpop = false'),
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

function usage() {
  return [
    'Usage: stateset-verify <bundle.json | -> [options]',
    '       stateset-verify --crypto-inventory [--json | --markdown] [--root <dir>]',
    '',
    'Offline verifier for StateSet iCommerce Trust Kernel audit bundles',
    '(sha256-jcs-v1 & CNSA 2.0 sha384-jcs-v1; Ed25519 / ML-DSA-87 / hybrid checkpoints)',
    'and NSA / CNSA 2.0 Cryptographic Bill of Materials (CBOM) readiness grader.',
    '',
    'Options:',
    '  --json                         Emit machine-readable JSON verdict or CBOM',
    '  --markdown                     Emit Markdown table (with --crypto-inventory)',
    '  --crypto-inventory             Emit NSA / CNSA 2.0 Cryptographic Inventory (CBOM)',
    '  --root <dir>                   Workspace root to inspect (with --crypto-inventory)',
    '  --checkpoint <file.json>       Cross-check against an externally pinned checkpoint',
    '  --signed-checkpoint <file>     Verify an Ed25519 or ML-DSA-87 signed checkpoint envelope',
    '  --registry <keys.json>         Checkpoint signer key registry (with --signed-checkpoint)',
    '  --signer <signer-id>           Required signer identity (with --signed-checkpoint)',
    '  --at <iso-timestamp>           Verification timestamp (default: now)',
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
  let rootDir = null;
  let checkpointPath = null;
  let signedCheckpointPath = null;
  let registryPath = null;
  let requiredSigner = null;
  let verifyAt = null;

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
    } else if (!arg.startsWith('-') || arg === '-') {
      bundlePath = arg;
    } else {
      return { exitCode: 2, stdout: '', stderr: `Unknown option: ${arg}\n${usage()}\n` };
    }
  }

  if (cryptoInventory) {
    const inventory = buildCryptoInventory({ rootDir });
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

  const report = {
    valid: true,
    bundle: null,
    checkpointPin: null,
    signedCheckpoint: null,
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
      const sigOk = verifySignedCheckpoint(signed, registry, requiredSigner, verifyAt);
      const pinOk = bundle ? verifyCheckpointPin(bundle, signed.checkpoint) : { valid: true };
      report.signedCheckpoint = {
        valid: sigOk && pinOk.valid,
        signatureValid: sigOk,
        checkpointPin: bundle ? pinOk : null,
      };
      if (!report.signedCheckpoint.valid) report.valid = false;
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
    const summary = report.bundle
      ? `VALID audit bundle (${report.bundle.entries} entries, head=${report.bundle.head_hash ?? 'empty'})`
      : 'VALID signed checkpoint';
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
  return { exitCode: 1, stdout: '', stderr: `FAIL: ${reasons.join('; ')}\n` };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const result = runVerifyCli(process.argv.slice(2));
  if (result.stdout) process.stdout.write(result.stdout);
  if (result.stderr) process.stderr.write(result.stderr);
  process.exit(result.exitCode);
}
