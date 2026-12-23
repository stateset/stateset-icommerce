/**
 * Asymmetric & Post-Quantum (CNSA 2.0) publisher key management, signing,
 * verification, and Key Revocation List (KRL) for WASM connectors.
 *
 * Publishers sign attestations with private keys; operators verify using only
 * public keys stored in `<connectorHome>/publisher-keys.json` (zero shared
 * secrets required in verifiers or worker isolates).
 */
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import path from 'node:path';
import {
  createHash,
  createPrivateKey,
  createPublicKey,
  generateKeyPairSync,
  sign as cryptoSign,
  verify as cryptoVerify,
} from 'node:crypto';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);

export const PUBLISHER_KEY_REGISTRY_SCHEMA_VERSION = 'wasm-publisher-keys/v1';
export const PUBLISHER_KEYS_FILE = 'publisher-keys.json';
export const ASYMMETRIC_CONNECTOR_ALGORITHMS = new Set([
  'ed25519',
  'mldsa65',
  'ed25519+mldsa65',
  'mldsa87',
  'ed25519+mldsa87',
  'slh-dsa-sha2-128s',
  'ed25519+slh-dsa-sha2-128s',
]);
export const PQ_CONNECTOR_ALGORITHMS = new Set([
  'mldsa65',
  'ed25519+mldsa65',
  'mldsa87',
  'ed25519+mldsa87',
  'slh-dsa-sha2-128s',
  'ed25519+slh-dsa-sha2-128s',
]);

const ATTESTATION_DOMAIN_PREFIX = 'wasm-connector-attestation/v1\n';

let cachedEmbedded = null;
function loadEmbeddedCrypto() {
  if (cachedEmbedded) return cachedEmbedded;
  const mod = require('@stateset/embedded');
  if (
    typeof mod.vesAgileGenerateSigningKeypair !== 'function' ||
    typeof mod.vesAgileSignSha384Digest !== 'function' ||
    typeof mod.vesAgileVerifySha384Digest !== 'function'
  ) {
    throw new Error('Installed @stateset/embedded binding does not expose crypto-agile PQ APIs.');
  }
  cachedEmbedded = mod;
  return cachedEmbedded;
}

export function isAsymmetricConnectorAlgorithm(algorithm) {
  return ASYMMETRIC_CONNECTOR_ALGORITHMS.has(String(algorithm || '').trim());
}

export function isPqConnectorAlgorithm(algorithm) {
  return PQ_CONNECTOR_ALGORITHMS.has(String(algorithm || '').trim());
}

function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

function sha384Buffer(text) {
  return createHash('sha384')
    .update(ATTESTATION_DOMAIN_PREFIX + text, 'utf8')
    .digest();
}

function publicKeyFingerprint(algorithm, publicKey) {
  const material =
    algorithm === 'ed25519'
      ? typeof publicKey === 'string'
        ? publicKey.trim()
        : String(publicKey?.publicKeyPem || publicKey?.ed25519PublicKey || '')
      : `${publicKey?.ed25519PublicKey || ''}|${publicKey?.pqPublicKey || ''}`;
  return sha256Hex(Buffer.from(`${algorithm}:${material}`, 'utf8'));
}

/**
 * Generate a publisher signing keypair (`ed25519` or CNSA 2.0 PQ/hybrid).
 */
export function generatePublisherKeypair({ algorithm = 'ed25519', keyId = null } = {}) {
  const algo = String(algorithm).trim();
  if (!ASYMMETRIC_CONNECTOR_ALGORITHMS.has(algo)) {
    throw new Error(
      `Unsupported publisher key algorithm "${algo}". Supported: ${[...ASYMMETRIC_CONNECTOR_ALGORITHMS].join(', ')}.`,
    );
  }

  if (algo === 'ed25519') {
    const { publicKey, privateKey } = generateKeyPairSync('ed25519');
    const publicKeyPem = publicKey.export({ type: 'spki', format: 'pem' }).toString();
    const privateKeyPem = privateKey.export({ type: 'pkcs8', format: 'pem' }).toString();
    const fingerprint = publicKeyFingerprint(algo, publicKeyPem);
    return {
      algorithm: algo,
      keyId: keyId || `pub-ed25519-${fingerprint.slice(0, 12)}`,
      fingerprint,
      publicKey: { publicKeyPem },
      privateKey: { privateKeyPem },
    };
  }

  const embedded = loadEmbeddedCrypto();
  const kp = embedded.vesAgileGenerateSigningKeypair(algo);
  const publicKey = {
    ...(kp.ed25519PublicKey
      ? { ed25519PublicKey: Buffer.from(kp.ed25519PublicKey).toString('base64') }
      : {}),
    pqPublicKey: Buffer.from(kp.pqPublicKey).toString('base64'),
  };
  const privateKey = {
    ...(kp.ed25519PrivateKey
      ? { ed25519PrivateKey: Buffer.from(kp.ed25519PrivateKey).toString('base64') }
      : {}),
    pqSeed: Buffer.from(kp.pqSeed).toString('base64'),
  };
  const fingerprint = publicKeyFingerprint(algo, publicKey);
  return {
    algorithm: algo,
    keyId: keyId || `pub-${algo.replace(/[^a-z0-9]/g, '-')}-${fingerprint.slice(0, 12)}`,
    fingerprint,
    publicKey,
    privateKey,
  };
}

/**
 * Sign canonical attestation payload text with an asymmetric or PQ/hybrid private key.
 */
export function signAttestationAsymmetric({ payloadText, algorithm, privateKey }) {
  const algo = String(algorithm || '').trim();
  if (!ASYMMETRIC_CONNECTOR_ALGORITHMS.has(algo)) {
    throw new Error(`Unsupported asymmetric attestation algorithm: ${algo}`);
  }
  if (!privateKey) {
    throw new Error(`Private key is required to sign ${algo} connector attestation.`);
  }

  if (algo === 'ed25519') {
    const pem = typeof privateKey === 'string' ? privateKey : privateKey.privateKeyPem;
    const keyObj = createPrivateKey(pem);
    if (keyObj.asymmetricKeyType !== 'ed25519') {
      throw new Error('Expected an Ed25519 private key.');
    }
    const sig = cryptoSign(
      null,
      Buffer.from(ATTESTATION_DOMAIN_PREFIX + payloadText, 'utf8'),
      keyObj,
    ).toString('base64');
    return {
      algorithm: algo,
      digestAlgorithm: 'sha256',
      signature: sig,
    };
  }

  const embedded = loadEmbeddedCrypto();
  const digest384 = sha384Buffer(payloadText);
  const edPriv = privateKey.ed25519PrivateKey
    ? Buffer.from(privateKey.ed25519PrivateKey, 'base64')
    : null;
  const pqSeed = privateKey.pqSeed ? Buffer.from(privateKey.pqSeed, 'base64') : null;
  if (!pqSeed) {
    throw new Error(`pqSeed is required to sign ${algo} connector attestation.`);
  }
  const bundle = embedded.vesAgileSignSha384Digest(algo, digest384, edPriv, pqSeed);
  const pqSigB64 = Buffer.from(bundle.pqSignature).toString('base64');
  const edSigB64 = bundle.ed25519Signature
    ? Buffer.from(bundle.ed25519Signature).toString('base64')
    : null;
  return {
    algorithm: algo,
    digestAlgorithm: 'sha384',
    payloadSha384: digest384.toString('hex'),
    signature: edSigB64 || pqSigB64,
    ...(edSigB64 ? { ed25519Signature: edSigB64 } : {}),
    pqSignature: pqSigB64,
  };
}

/**
 * Verify an asymmetric or PQ/hybrid attestation signature using ONLY a public key.
 */
export function verifyAttestationAsymmetric({ payloadText, attestation, publicKey }) {
  const algo = String(attestation?.algorithm || '').trim();
  if (!ASYMMETRIC_CONNECTOR_ALGORITHMS.has(algo) || !publicKey) {
    return false;
  }

  try {
    if (algo === 'ed25519') {
      const pem = typeof publicKey === 'string' ? publicKey : publicKey.publicKeyPem;
      if (!pem || !attestation.signature) return false;
      const keyObj = createPublicKey(pem);
      if (keyObj.asymmetricKeyType !== 'ed25519') return false;
      return cryptoVerify(
        null,
        Buffer.from(ATTESTATION_DOMAIN_PREFIX + payloadText, 'utf8'),
        keyObj,
        Buffer.from(String(attestation.signature), 'base64'),
      );
    }

    const embedded = loadEmbeddedCrypto();
    const digest384 = sha384Buffer(payloadText);
    if (attestation.payloadSha384 && attestation.payloadSha384 !== digest384.toString('hex')) {
      return false;
    }
    const edSig = attestation.ed25519Signature
      ? Buffer.from(String(attestation.ed25519Signature), 'base64')
      : null;
    const pqSig = attestation.pqSignature
      ? Buffer.from(String(attestation.pqSignature), 'base64')
      : null;
    const edPub = publicKey.ed25519PublicKey
      ? Buffer.from(String(publicKey.ed25519PublicKey), 'base64')
      : null;
    const pqPub = publicKey.pqPublicKey
      ? Buffer.from(String(publicKey.pqPublicKey), 'base64')
      : null;
    if (!pqSig || !pqPub) return false;
    return Boolean(
      embedded.vesAgileVerifySha384Digest(algo, digest384, edSig, pqSig, edPub, pqPub),
    );
  } catch {
    return false;
  }
}

function registryPath(connectorHome) {
  return path.join(connectorHome, PUBLISHER_KEYS_FILE);
}

export function loadPublisherKeyRegistrySync(connectorHome) {
  if (!connectorHome) {
    return { schemaVersion: PUBLISHER_KEY_REGISTRY_SCHEMA_VERSION, keys: [] };
  }
  const filePath = registryPath(connectorHome);
  if (!fs.existsSync(filePath)) {
    return { schemaVersion: PUBLISHER_KEY_REGISTRY_SCHEMA_VERSION, keys: [] };
  }
  const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
  return {
    schemaVersion: PUBLISHER_KEY_REGISTRY_SCHEMA_VERSION,
    updatedAt: parsed.updatedAt || null,
    keys: Array.isArray(parsed.keys) ? parsed.keys : [],
  };
}

async function savePublisherKeyRegistry(connectorHome, registry) {
  await fsp.mkdir(connectorHome, { recursive: true });
  const payload = {
    schemaVersion: PUBLISHER_KEY_REGISTRY_SCHEMA_VERSION,
    updatedAt: new Date().toISOString(),
    keys: registry.keys,
  };
  const target = registryPath(connectorHome);
  const tmp = `${target}.${process.pid}.tmp`;
  await fsp.writeFile(tmp, JSON.stringify(payload, null, 2) + '\n', { mode: 0o600 });
  await fsp.rename(tmp, target);
}

/**
 * Register a trusted publisher public key in `<connectorHome>/publisher-keys.json`.
 */
export async function registerTrustedPublisherKey({
  connectorHome,
  keyId,
  publisher,
  algorithm = 'ed25519',
  publicKey,
  metadata = {},
} = {}) {
  const algo = String(algorithm).trim();
  if (!ASYMMETRIC_CONNECTOR_ALGORITHMS.has(algo)) {
    throw new Error(`Unsupported publisher key algorithm: ${algo}`);
  }
  if (!keyId || typeof keyId !== 'string' || !/^[A-Za-z0-9._:-]{2,128}$/.test(keyId)) {
    throw new Error('Invalid publisher keyId');
  }
  if (!publisher || typeof publisher !== 'string' || !publisher.trim()) {
    throw new Error('Publisher identity is required');
  }
  if (!publicKey) {
    throw new Error('Public key material is required');
  }

  const registry = loadPublisherKeyRegistrySync(connectorHome);
  const existing = registry.keys.find((k) => k.keyId === keyId);
  if (existing && existing.status === 'revoked') {
    throw new Error(`Publisher key "${keyId}" is revoked and cannot be re-registered.`);
  }
  const fingerprint = publicKeyFingerprint(algo, publicKey);
  const entry = {
    keyId,
    publisher: publisher.trim(),
    algorithm: algo,
    publicKey,
    fingerprint,
    status: 'active',
    registeredAt: existing?.registeredAt || new Date().toISOString(),
    revokedAt: null,
    revocationReason: null,
    revokedBy: null,
    metadata,
  };
  const idx = registry.keys.findIndex((k) => k.keyId === keyId);
  if (idx >= 0) {
    registry.keys[idx] = entry;
  } else {
    registry.keys.push(entry);
  }
  await savePublisherKeyRegistry(connectorHome, registry);
  return { success: true, key: entry };
}

/**
 * Permanently revoke a publisher key in the Key Revocation List (KRL).
 */
export async function revokePublisherKey({
  connectorHome,
  keyId,
  reason = 'revoked_by_operator',
  revokedBy = 'operator',
} = {}) {
  const registry = loadPublisherKeyRegistrySync(connectorHome);
  const idx = registry.keys.findIndex((k) => k.keyId === keyId);
  if (idx < 0) {
    throw new Error(`Publisher key "${keyId}" was not found in the trust registry.`);
  }
  registry.keys[idx] = {
    ...registry.keys[idx],
    status: 'revoked',
    revokedAt: new Date().toISOString(),
    revocationReason: String(reason),
    revokedBy: String(revokedBy),
  };
  await savePublisherKeyRegistry(connectorHome, registry);
  return { success: true, key: registry.keys[idx] };
}

/**
 * List publisher keys in `<connectorHome>/publisher-keys.json`.
 */
export async function listTrustedPublisherKeys({ connectorHome, includeRevoked = true } = {}) {
  const registry = loadPublisherKeyRegistrySync(connectorHome);
  const keys = includeRevoked ? registry.keys : registry.keys.filter((k) => k.status === 'active');
  return { success: true, keys };
}
