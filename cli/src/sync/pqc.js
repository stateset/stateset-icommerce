/**
 * PQ profile helpers shared by sync clients and config validation.
 */

export const SECURITY_PROFILE_LEGACY = 'legacy';
export const SECURITY_PROFILE_HYBRID = 'hybrid';
export const SECURITY_PROFILE_PQC_STRICT = 'pqc-strict';
export const SECURITY_PROFILE_CNSA2 = 'cnsa-2.0';

const SECURITY_PROFILES = new Set([
  SECURITY_PROFILE_LEGACY,
  SECURITY_PROFILE_HYBRID,
  SECURITY_PROFILE_PQC_STRICT,
  SECURITY_PROFILE_CNSA2,
]);

export const SIGNATURE_SCHEME_UNSPECIFIED = 0;
export const SIGNATURE_SCHEME_ED25519 = 1;
export const SIGNATURE_SCHEME_ML_DSA_65 = 2;
export const SIGNATURE_SCHEME_ED25519_ML_DSA_65 = 3;
export const SIGNATURE_SCHEME_ML_DSA_87 = 4;
export const SIGNATURE_SCHEME_ED25519_ML_DSA_87 = 5;
export const SIGNATURE_SCHEME_SLH_DSA_SHA2_128S = 6;
export const SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S = 7;

export const KEY_TYPE_SIGNING = 1;
export const KEY_TYPE_ENCRYPTION = 2;

export const KEY_ALGORITHM_UNSPECIFIED = 0;
export const KEY_ALGORITHM_ED25519 = 1;
export const KEY_ALGORITHM_X25519 = 2;
export const KEY_ALGORITHM_ML_DSA_65 = 3;
export const KEY_ALGORITHM_ML_KEM_768 = 4;
export const KEY_ALGORITHM_ED25519_ML_DSA_65 = 5;
export const KEY_ALGORITHM_X25519_ML_KEM_768 = 6;
export const KEY_ALGORITHM_ML_DSA_87 = 7;
export const KEY_ALGORITHM_ML_KEM_1024 = 8;
export const KEY_ALGORITHM_ED25519_ML_DSA_87 = 9;
export const KEY_ALGORITHM_X25519_ML_KEM_1024 = 10;
export const KEY_ALGORITHM_SLH_DSA_SHA2_128S = 11;
export const KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S = 12;

export const KEY_WRAP_SCHEME_UNSPECIFIED = 0;
export const KEY_WRAP_SCHEME_X25519_HKDF_SHA256 = 1;
export const KEY_WRAP_SCHEME_ML_KEM_768 = 2;
export const KEY_WRAP_SCHEME_X25519_ML_KEM_768 = 3;
export const KEY_WRAP_SCHEME_ML_KEM_1024 = 4;
export const KEY_WRAP_SCHEME_X25519_ML_KEM_1024 = 5;

/** Approved hybrid signature schemes (classical + PQ defense-in-depth). */
export const HYBRID_SIGNATURE_SCHEMES = new Set([
  SIGNATURE_SCHEME_ED25519_ML_DSA_65,
  SIGNATURE_SCHEME_ED25519_ML_DSA_87,
  SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S,
]);

/** Approved PQ-only signature schemes. */
export const STRICT_SIGNATURE_SCHEMES = new Set([
  SIGNATURE_SCHEME_ML_DSA_65,
  SIGNATURE_SCHEME_ML_DSA_87,
  SIGNATURE_SCHEME_SLH_DSA_SHA2_128S,
]);

/** Approved hybrid KEM key-wrap schemes. */
export const HYBRID_KEY_WRAP_SCHEMES = new Set([
  KEY_WRAP_SCHEME_X25519_ML_KEM_768,
  KEY_WRAP_SCHEME_X25519_ML_KEM_1024,
]);

/** Approved PQ-only KEM key-wrap schemes. */
export const STRICT_KEY_WRAP_SCHEMES = new Set([
  KEY_WRAP_SCHEME_ML_KEM_768,
  KEY_WRAP_SCHEME_ML_KEM_1024,
]);

/** Approved hybrid signing key algorithms. */
export const HYBRID_SIGNING_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_ED25519_ML_DSA_65,
  KEY_ALGORITHM_ED25519_ML_DSA_87,
  KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S,
]);

/** Approved PQ-only signing key algorithms. */
export const STRICT_SIGNING_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_ML_DSA_65,
  KEY_ALGORITHM_ML_DSA_87,
  KEY_ALGORITHM_SLH_DSA_SHA2_128S,
]);

/** Approved hybrid encryption key algorithms. */
export const HYBRID_ENCRYPTION_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_X25519_ML_KEM_768,
  KEY_ALGORITHM_X25519_ML_KEM_1024,
]);

/** Approved PQ-only encryption key algorithms. */
export const STRICT_ENCRYPTION_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_ML_KEM_768,
  KEY_ALGORITHM_ML_KEM_1024,
]);

/** CNSA 2.0 Level 5 signature schemes (ML-DSA-87 strict or transition hybrid). */
export const CNSA2_SIGNATURE_SCHEMES = new Set([
  SIGNATURE_SCHEME_ML_DSA_87,
  SIGNATURE_SCHEME_ED25519_ML_DSA_87,
]);

/** CNSA 2.0 Level 5 KEM key-wrap schemes (ML-KEM-1024 strict or transition hybrid). */
export const CNSA2_KEY_WRAP_SCHEMES = new Set([
  KEY_WRAP_SCHEME_ML_KEM_1024,
  KEY_WRAP_SCHEME_X25519_ML_KEM_1024,
]);

/** CNSA 2.0 Level 5 signing key algorithms (ML-DSA-87). */
export const CNSA2_SIGNING_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_ML_DSA_87,
  KEY_ALGORITHM_ED25519_ML_DSA_87,
]);

/** CNSA 2.0 Level 5 encryption key algorithms (ML-KEM-1024). */
export const CNSA2_ENCRYPTION_KEY_ALGORITHMS = new Set([
  KEY_ALGORITHM_ML_KEM_1024,
  KEY_ALGORITHM_X25519_ML_KEM_1024,
]);

export function isCnsa2SignatureScheme(scheme) {
  return CNSA2_SIGNATURE_SCHEMES.has(Number(scheme ?? SIGNATURE_SCHEME_UNSPECIFIED));
}

export function isCnsa2KeyWrapScheme(scheme) {
  return CNSA2_KEY_WRAP_SCHEMES.has(Number(scheme ?? KEY_WRAP_SCHEME_UNSPECIFIED));
}

export function isHybridSignatureScheme(scheme) {
  return HYBRID_SIGNATURE_SCHEMES.has(Number(scheme ?? SIGNATURE_SCHEME_UNSPECIFIED));
}

export function isStrictSignatureScheme(scheme) {
  return STRICT_SIGNATURE_SCHEMES.has(Number(scheme ?? SIGNATURE_SCHEME_UNSPECIFIED));
}

export function isPostQuantumSignatureScheme(scheme) {
  return isHybridSignatureScheme(scheme) || isStrictSignatureScheme(scheme);
}

export function isHybridKeyWrapScheme(scheme) {
  return HYBRID_KEY_WRAP_SCHEMES.has(Number(scheme ?? KEY_WRAP_SCHEME_UNSPECIFIED));
}

export function isStrictKeyWrapScheme(scheme) {
  return STRICT_KEY_WRAP_SCHEMES.has(Number(scheme ?? KEY_WRAP_SCHEME_UNSPECIFIED));
}

function hasMaterial(value) {
  if (value === null || value === undefined) {
    return false;
  }
  if (typeof value === 'string') {
    // A bare "0x" is an empty byte string, not material.
    const trimmed = value.trim();
    return trimmed.length > 0 && trimmed.toLowerCase() !== '0x';
  }
  if (value instanceof Uint8Array) {
    return value.length > 0;
  }
  return false;
}

function normalizeSignatureBundle(bundle) {
  if (!bundle) {
    return null;
  }

  return {
    ed25519Signature: bundle.ed25519Signature ?? bundle.ed25519_signature ?? null,
    mlDsa65Signature: bundle.mlDsa65Signature ?? bundle.ml_dsa_65_signature ?? null,
    pqSignature:
      bundle.pqSignature ??
      bundle.pq_signature ??
      bundle.mlDsa87Signature ??
      bundle.ml_dsa_87_signature ??
      bundle.slhDsaSignature ??
      bundle.slh_dsa_signature ??
      null,
  };
}

function hasPqSignatureForScheme(bundle, scheme) {
  if (!bundle) return false;
  if (scheme === SIGNATURE_SCHEME_ML_DSA_65 || scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_65) {
    return hasMaterial(bundle.mlDsa65Signature) || hasMaterial(bundle.pqSignature);
  }
  return hasMaterial(bundle.pqSignature);
}

function normalizePublicKeyBundle(bundle) {
  if (!bundle) {
    return null;
  }

  return {
    ed25519PublicKey: bundle.ed25519PublicKey ?? bundle.ed25519_public_key ?? null,
    mlDsa65PublicKey: bundle.mlDsa65PublicKey ?? bundle.ml_dsa_65_public_key ?? null,
    x25519PublicKey: bundle.x25519PublicKey ?? bundle.x25519_public_key ?? null,
    mlKem768PublicKey: bundle.mlKem768PublicKey ?? bundle.ml_kem_768_public_key ?? null,
    pqSigningPublicKey:
      bundle.pqSigningPublicKey ??
      bundle.pq_signing_public_key ??
      bundle.mlDsa87PublicKey ??
      bundle.ml_dsa_87_public_key ??
      bundle.slhDsaPublicKey ??
      bundle.slh_dsa_public_key ??
      null,
    pqEncryptionPublicKey:
      bundle.pqEncryptionPublicKey ??
      bundle.pq_encryption_public_key ??
      bundle.mlKem1024PublicKey ??
      bundle.ml_kem_1024_public_key ??
      null,
  };
}

function hasPqSigningPublicKeyForAlgorithm(bundle, algorithm) {
  if (!bundle) return false;
  if (algorithm === KEY_ALGORITHM_ML_DSA_65 || algorithm === KEY_ALGORITHM_ED25519_ML_DSA_65) {
    return hasMaterial(bundle.mlDsa65PublicKey) || hasMaterial(bundle.pqSigningPublicKey);
  }
  return hasMaterial(bundle.pqSigningPublicKey);
}

function hasPqEncryptionPublicKeyForAlgorithm(bundle, algorithm) {
  if (!bundle) return false;
  if (algorithm === KEY_ALGORITHM_ML_KEM_768 || algorithm === KEY_ALGORITHM_X25519_ML_KEM_768) {
    return hasMaterial(bundle.mlKem768PublicKey) || hasMaterial(bundle.pqEncryptionPublicKey);
  }
  return hasMaterial(bundle.pqEncryptionPublicKey);
}

function normalizeKeyWrapParams(payloadEncrypted) {
  const params = payloadEncrypted?.keyWrapParams ?? payloadEncrypted?.key_wrap_params;
  if (!params) {
    return null;
  }

  return {
    scheme: Number(params.scheme ?? params.wrapScheme ?? params.wrap_scheme ?? 0),
    kdf: params.kdf ?? null,
    aead: params.aead ?? null,
  };
}

function normalizeRecipientWraps(payloadEncrypted) {
  const wraps = payloadEncrypted?.recipientWraps ?? payloadEncrypted?.recipient_wraps;
  if (!Array.isArray(wraps)) {
    return [];
  }

  return wraps.map((wrap) => ({
    recipientKid: Number(wrap.recipientKid ?? wrap.recipient_kid ?? 0),
    wrapScheme: Number(wrap.wrapScheme ?? wrap.wrap_scheme ?? 0),
    x25519Enc: wrap.x25519Enc ?? wrap.x25519_enc ?? wrap.x25519_enc_b64u ?? null,
    mlKemCiphertext:
      wrap.mlKemCiphertext ??
      wrap.ml_kem_ciphertext ??
      wrap.ml_kem_ciphertext_b64u ??
      wrap.mlkem_ct_b64u ??
      null,
    pqKemCiphertext:
      wrap.pqKemCiphertext ??
      wrap.pq_kem_ciphertext ??
      wrap.pq_kem_ciphertext_b64u ??
      wrap.pq_kem_ct_b64u ??
      null,
    wrapNonce: wrap.wrapNonce ?? wrap.wrap_nonce ?? wrap.wrap_nonce_b64u ?? null,
    wrappedKey:
      wrap.wrappedKey ?? wrap.wrapped_key ?? wrap.wrapped_key_b64u ?? wrap.ct_b64u ?? null,
  }));
}

function hasPqKemCiphertext(wrap) {
  return hasMaterial(wrap?.mlKemCiphertext) || hasMaterial(wrap?.pqKemCiphertext);
}

function inferLegacyWrapScheme(payloadEncrypted) {
  if (Array.isArray(payloadEncrypted?.recipients) && payloadEncrypted.recipients.length > 0) {
    return KEY_WRAP_SCHEME_X25519_HKDF_SHA256;
  }
  return KEY_WRAP_SCHEME_UNSPECIFIED;
}

export function getPayloadWrapScheme(payloadEncrypted) {
  const params = normalizeKeyWrapParams(payloadEncrypted);
  if (params?.scheme) {
    return params.scheme;
  }

  const wraps = normalizeRecipientWraps(payloadEncrypted);
  if (wraps.length > 0) {
    return wraps[0].wrapScheme;
  }

  return inferLegacyWrapScheme(payloadEncrypted);
}

function assertHybridSignatureBundle(event) {
  const bundle = normalizeSignatureBundle(event.agentSignatureBundle);
  const scheme = Number(event.agentSignatureScheme ?? SIGNATURE_SCHEME_UNSPECIFIED);
  if (!HYBRID_SIGNATURE_SCHEMES.has(scheme)) {
    throw new Error(
      'Hybrid profile requires SIGNATURE_SCHEME_ED25519_ML_DSA_65 (or an approved hybrid PQ signature scheme)',
    );
  }
  if (!hasMaterial(bundle?.ed25519Signature) || !hasPqSignatureForScheme(bundle, scheme)) {
    if (scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_65) {
      throw new Error('Hybrid profile requires both Ed25519 and ML-DSA-65 signature components');
    }
    throw new Error('Hybrid profile requires both Ed25519 and post-quantum signature components');
  }
}

function assertStrictSignatureBundle(event) {
  const bundle = normalizeSignatureBundle(event.agentSignatureBundle);
  const scheme = Number(event.agentSignatureScheme ?? SIGNATURE_SCHEME_UNSPECIFIED);
  if (!STRICT_SIGNATURE_SCHEMES.has(scheme)) {
    throw new Error(
      'pqc-strict profile requires SIGNATURE_SCHEME_ML_DSA_65 (or an approved strict PQ signature scheme)',
    );
  }
  if (!hasPqSignatureForScheme(bundle, scheme)) {
    if (scheme === SIGNATURE_SCHEME_ML_DSA_65) {
      throw new Error('pqc-strict profile requires an ML-DSA-65 signature component');
    }
    throw new Error('pqc-strict profile requires a post-quantum signature component');
  }
  if (
    hasMaterial(bundle?.ed25519Signature) ||
    hasMaterial(event.agentSignature ?? event.signature)
  ) {
    throw new Error('pqc-strict profile rejects Ed25519 signature material');
  }
}

function assertHybridEncryptedPayload(payloadEncrypted) {
  const scheme = getPayloadWrapScheme(payloadEncrypted);
  if (!HYBRID_KEY_WRAP_SCHEMES.has(scheme)) {
    throw new Error(
      'Hybrid profile requires X25519+ML-KEM-768 or X25519+ML-KEM-1024 recipient wraps',
    );
  }

  const wraps = normalizeRecipientWraps(payloadEncrypted);
  if (wraps.length === 0) throw new Error('Hybrid profile requires at least one recipient wrap');
  for (const wrap of wraps) {
    if (!HYBRID_KEY_WRAP_SCHEMES.has(wrap.wrapScheme) || wrap.wrapScheme !== scheme) {
      throw new Error(
        'Hybrid profile requires every recipient wrap to match the envelope hybrid KEM scheme',
      );
    }
    if (
      !hasMaterial(wrap.x25519Enc) ||
      !hasPqKemCiphertext(wrap) ||
      !hasMaterial(wrap.wrappedKey)
    ) {
      throw new Error('Hybrid profile requires x25519, ml-kem, and wrapped-key material');
    }
  }
}

function assertStrictEncryptedPayload(payloadEncrypted) {
  const scheme = getPayloadWrapScheme(payloadEncrypted);
  if (!STRICT_KEY_WRAP_SCHEMES.has(scheme)) {
    throw new Error('pqc-strict profile requires ML-KEM-768 or ML-KEM-1024 recipient wraps');
  }

  const wraps = normalizeRecipientWraps(payloadEncrypted);
  if (wraps.length === 0)
    throw new Error('pqc-strict profile requires at least one recipient wrap');
  for (const wrap of wraps) {
    if (!STRICT_KEY_WRAP_SCHEMES.has(wrap.wrapScheme) || wrap.wrapScheme !== scheme) {
      throw new Error(
        'pqc-strict profile requires every recipient wrap to match the envelope strict PQ KEM scheme',
      );
    }
    if (!hasPqKemCiphertext(wrap) || !hasMaterial(wrap.wrappedKey)) {
      throw new Error('pqc-strict profile requires ML-KEM ciphertext and wrapped-key material');
    }
    if (hasMaterial(wrap.x25519Enc)) {
      throw new Error('pqc-strict profile rejects X25519 recipient-wrap material');
    }
  }
}

function assertHybridKeyRegistration(keyRegistration) {
  const keyType = Number(keyRegistration.keyType ?? 0);
  const keyAlgorithm = Number(keyRegistration.keyAlgorithm ?? KEY_ALGORITHM_UNSPECIFIED);
  const bundle = normalizePublicKeyBundle(keyRegistration.publicKeyBundle);

  if (keyType === KEY_TYPE_SIGNING) {
    if (!HYBRID_SIGNING_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'Hybrid profile requires KEY_ALGORITHM_ED25519_ML_DSA_65 (or an approved hybrid PQ signing algorithm)',
      );
    }
    if (
      !hasMaterial(bundle?.ed25519PublicKey) ||
      !hasPqSigningPublicKeyForAlgorithm(bundle, keyAlgorithm)
    ) {
      throw new Error('Hybrid profile requires Ed25519 and post-quantum signing public keys');
    }
    return;
  }

  if (keyType === KEY_TYPE_ENCRYPTION) {
    if (!HYBRID_ENCRYPTION_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'Hybrid profile requires KEY_ALGORITHM_X25519_ML_KEM_768 (or an approved hybrid PQ encryption algorithm)',
      );
    }
    if (
      !hasMaterial(bundle?.x25519PublicKey) ||
      !hasPqEncryptionPublicKeyForAlgorithm(bundle, keyAlgorithm)
    ) {
      throw new Error('Hybrid profile requires X25519 and post-quantum encryption public keys');
    }
    return;
  }

  throw new Error('Hybrid profile requires explicit signing or encryption key registration');
}

function assertStrictKeyRegistration(keyRegistration) {
  const keyType = Number(keyRegistration.keyType ?? 0);
  const keyAlgorithm = Number(keyRegistration.keyAlgorithm ?? KEY_ALGORITHM_UNSPECIFIED);
  const bundle = normalizePublicKeyBundle(keyRegistration.publicKeyBundle);

  if (keyType === KEY_TYPE_SIGNING) {
    if (!STRICT_SIGNING_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'pqc-strict profile requires KEY_ALGORITHM_ML_DSA_65 (or an approved strict PQ signing algorithm)',
      );
    }
    if (!hasPqSigningPublicKeyForAlgorithm(bundle, keyAlgorithm)) {
      throw new Error('pqc-strict profile requires a post-quantum signing public key');
    }
    if (hasMaterial(bundle?.ed25519PublicKey)) {
      throw new Error('pqc-strict profile rejects Ed25519 signing public keys');
    }
    return;
  }

  if (keyType === KEY_TYPE_ENCRYPTION) {
    if (!STRICT_ENCRYPTION_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'pqc-strict profile requires KEY_ALGORITHM_ML_KEM_768 (or an approved strict PQ encryption algorithm)',
      );
    }
    if (!hasPqEncryptionPublicKeyForAlgorithm(bundle, keyAlgorithm)) {
      throw new Error('pqc-strict profile requires a post-quantum encryption public key');
    }
    if (hasMaterial(bundle?.x25519PublicKey)) {
      throw new Error('pqc-strict profile rejects X25519 encryption public keys');
    }
    return;
  }

  throw new Error('pqc-strict profile requires explicit signing or encryption key registration');
}

function assertCnsa2SignatureBundle(event) {
  const bundle = normalizeSignatureBundle(event.agentSignatureBundle);
  const scheme = Number(event.agentSignatureScheme ?? SIGNATURE_SCHEME_UNSPECIFIED);
  if (!CNSA2_SIGNATURE_SCHEMES.has(scheme)) {
    throw new Error(
      'cnsa-2.0 profile requires ML-DSA-87 (SIGNATURE_SCHEME_ML_DSA_87 or SIGNATURE_SCHEME_ED25519_ML_DSA_87)',
    );
  }
  if (!hasPqSignatureForScheme(bundle, scheme)) {
    throw new Error('cnsa-2.0 profile requires an ML-DSA-87 signature component');
  }
  if (scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_87 && !hasMaterial(bundle?.ed25519Signature)) {
    throw new Error(
      'cnsa-2.0 hybrid transition scheme requires both Ed25519 and ML-DSA-87 signature components',
    );
  }
  if (
    scheme === SIGNATURE_SCHEME_ML_DSA_87 &&
    (hasMaterial(bundle?.ed25519Signature) || hasMaterial(event.agentSignature ?? event.signature))
  ) {
    throw new Error('cnsa-2.0 strict ML-DSA-87 scheme rejects Ed25519 signature material');
  }
}

function assertCnsa2EncryptedPayload(payloadEncrypted) {
  const scheme = getPayloadWrapScheme(payloadEncrypted);
  if (!CNSA2_KEY_WRAP_SCHEMES.has(scheme)) {
    throw new Error('cnsa-2.0 profile requires ML-KEM-1024 or X25519+ML-KEM-1024 recipient wraps');
  }

  const wraps = normalizeRecipientWraps(payloadEncrypted);
  if (wraps.length === 0) {
    throw new Error('cnsa-2.0 profile requires at least one recipient wrap');
  }
  for (const wrap of wraps) {
    if (!CNSA2_KEY_WRAP_SCHEMES.has(wrap.wrapScheme) || wrap.wrapScheme !== scheme) {
      throw new Error(
        'cnsa-2.0 profile requires every recipient wrap to match the envelope ML-KEM-1024 scheme',
      );
    }
    if (!hasPqKemCiphertext(wrap) || !hasMaterial(wrap.wrappedKey)) {
      throw new Error('cnsa-2.0 profile requires ML-KEM-1024 ciphertext and wrapped-key material');
    }
    if (scheme === KEY_WRAP_SCHEME_X25519_ML_KEM_1024 && !hasMaterial(wrap.x25519Enc)) {
      throw new Error('cnsa-2.0 hybrid transition scheme requires X25519 and ML-KEM-1024 material');
    }
    if (scheme === KEY_WRAP_SCHEME_ML_KEM_1024 && hasMaterial(wrap.x25519Enc)) {
      throw new Error('cnsa-2.0 strict ML-KEM-1024 scheme rejects X25519 recipient-wrap material');
    }
  }
}

function assertCnsa2KeyRegistration(keyRegistration) {
  const keyType = Number(keyRegistration.keyType ?? 0);
  const keyAlgorithm = Number(keyRegistration.keyAlgorithm ?? KEY_ALGORITHM_UNSPECIFIED);
  const bundle = normalizePublicKeyBundle(keyRegistration.publicKeyBundle);

  if (keyType === KEY_TYPE_SIGNING) {
    if (!CNSA2_SIGNING_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'cnsa-2.0 profile requires KEY_ALGORITHM_ML_DSA_87 or KEY_ALGORITHM_ED25519_ML_DSA_87',
      );
    }
    if (!hasPqSigningPublicKeyForAlgorithm(bundle, keyAlgorithm)) {
      throw new Error('cnsa-2.0 profile requires an ML-DSA-87 signing public key');
    }
    if (
      keyAlgorithm === KEY_ALGORITHM_ED25519_ML_DSA_87 &&
      !hasMaterial(bundle?.ed25519PublicKey)
    ) {
      throw new Error(
        'cnsa-2.0 hybrid transition key requires both Ed25519 and ML-DSA-87 public keys',
      );
    }
    if (keyAlgorithm === KEY_ALGORITHM_ML_DSA_87 && hasMaterial(bundle?.ed25519PublicKey)) {
      throw new Error('cnsa-2.0 strict ML-DSA-87 key rejects Ed25519 signing public keys');
    }
    return;
  }

  if (keyType === KEY_TYPE_ENCRYPTION) {
    if (!CNSA2_ENCRYPTION_KEY_ALGORITHMS.has(keyAlgorithm)) {
      throw new Error(
        'cnsa-2.0 profile requires KEY_ALGORITHM_ML_KEM_1024 or KEY_ALGORITHM_X25519_ML_KEM_1024',
      );
    }
    if (!hasPqEncryptionPublicKeyForAlgorithm(bundle, keyAlgorithm)) {
      throw new Error('cnsa-2.0 profile requires an ML-KEM-1024 encryption public key');
    }
    if (
      keyAlgorithm === KEY_ALGORITHM_X25519_ML_KEM_1024 &&
      !hasMaterial(bundle?.x25519PublicKey)
    ) {
      throw new Error(
        'cnsa-2.0 hybrid transition key requires both X25519 and ML-KEM-1024 public keys',
      );
    }
    if (keyAlgorithm === KEY_ALGORITHM_ML_KEM_1024 && hasMaterial(bundle?.x25519PublicKey)) {
      throw new Error('cnsa-2.0 strict ML-KEM-1024 key rejects X25519 encryption public keys');
    }
    return;
  }

  throw new Error('cnsa-2.0 profile requires explicit signing or encryption key registration');
}

export function resolveSecurityProfile(profile = SECURITY_PROFILE_HYBRID) {
  const normalized = String(profile ?? SECURITY_PROFILE_HYBRID)
    .trim()
    .toLowerCase();
  if (!SECURITY_PROFILES.has(normalized)) {
    throw new Error(
      `Unsupported sync security profile: ${profile}. Expected legacy, hybrid, pqc-strict, or cnsa-2.0`,
    );
  }
  return normalized;
}

export function isSecureSequencerProtocol(protocol) {
  return protocol === 'https:' || protocol === 'grpcs:';
}

export function assertSecureTransportForProfile(
  profile,
  isSecure,
  transportLabel = 'sequencer transport',
  allowInsecureTransport = false,
) {
  const resolvedProfile = resolveSecurityProfile(profile);
  if (isSecure) {
    return;
  }

  if (resolvedProfile === SECURITY_PROFILE_LEGACY && allowInsecureTransport === true) {
    return;
  }

  if (resolvedProfile === SECURITY_PROFILE_LEGACY) {
    throw new Error(
      `${transportLabel} must use TLS unless insecure legacy transport is explicitly allowed`,
    );
  }

  throw new Error(`${transportLabel} must use TLS for ${resolvedProfile} sync profile`);
}

export function assertEventMatchesSecurityProfile(event, profile) {
  const resolvedProfile = resolveSecurityProfile(profile);
  if (resolvedProfile === SECURITY_PROFILE_LEGACY) {
    return;
  }

  if (resolvedProfile === SECURITY_PROFILE_HYBRID) {
    assertHybridSignatureBundle(event);
  } else if (resolvedProfile === SECURITY_PROFILE_CNSA2) {
    assertCnsa2SignatureBundle(event);
  } else {
    assertStrictSignatureBundle(event);
  }

  const payloadKind = Number(event.payloadKind ?? event.payload_kind ?? 0);
  if (payloadKind !== 0 && payloadKind !== 1) {
    throw new Error('Unsupported event payload kind');
  }
  if (payloadKind !== 1) {
    return;
  }

  const payloadEncrypted = event.payloadEncrypted ?? event.payload_encrypted;
  if (!payloadEncrypted) {
    throw new Error(`${resolvedProfile} profile requires payloadEncrypted for encrypted events`);
  }

  if (resolvedProfile === SECURITY_PROFILE_HYBRID) {
    assertHybridEncryptedPayload(payloadEncrypted);
  } else if (resolvedProfile === SECURITY_PROFILE_CNSA2) {
    assertCnsa2EncryptedPayload(payloadEncrypted);
  } else {
    assertStrictEncryptedPayload(payloadEncrypted);
  }
}

export function assertKeyRegistrationMatchesSecurityProfile(keyRegistration, profile) {
  const resolvedProfile = resolveSecurityProfile(profile);
  if (resolvedProfile === SECURITY_PROFILE_LEGACY) {
    return;
  }

  if (resolvedProfile === SECURITY_PROFILE_HYBRID) {
    assertHybridKeyRegistration(keyRegistration);
  } else if (resolvedProfile === SECURITY_PROFILE_CNSA2) {
    assertCnsa2KeyRegistration(keyRegistration);
  } else {
    assertStrictKeyRegistration(keyRegistration);
  }
}

/**
 * Assert that a receipt signature bundle matches the active security profile.
 * @param {Object} receipt - The receipt object with signature fields.
 * @param {string} profile - The security profile ('legacy', 'hybrid', 'pqc-strict', 'cnsa-2.0').
 * @throws {Error} If the receipt signature does not match the profile.
 */
export function assertReceiptMatchesSecurityProfile(receipt, profile) {
  const resolvedProfile = resolveSecurityProfile(profile);
  if (resolvedProfile === SECURITY_PROFILE_LEGACY) {
    return;
  }

  const bundle = normalizeSignatureBundle(receipt.signatureBundle);
  const scheme = Number(receipt.signatureScheme ?? SIGNATURE_SCHEME_UNSPECIFIED);

  if (resolvedProfile === SECURITY_PROFILE_HYBRID) {
    if (!HYBRID_SIGNATURE_SCHEMES.has(scheme)) {
      throw new Error(
        'Hybrid profile requires SIGNATURE_SCHEME_ED25519_ML_DSA_65 (or an approved hybrid PQ signature scheme) for receipts',
      );
    }
    if (!hasMaterial(bundle?.ed25519Signature) || !hasPqSignatureForScheme(bundle, scheme)) {
      throw new Error(
        'Hybrid profile requires both Ed25519 and post-quantum receipt signature components',
      );
    }
  } else if (resolvedProfile === SECURITY_PROFILE_CNSA2) {
    if (!CNSA2_SIGNATURE_SCHEMES.has(scheme)) {
      throw new Error(
        'cnsa-2.0 profile requires ML-DSA-87 (SIGNATURE_SCHEME_ML_DSA_87 or SIGNATURE_SCHEME_ED25519_ML_DSA_87) for receipts',
      );
    }
    if (!hasPqSignatureForScheme(bundle, scheme)) {
      throw new Error('cnsa-2.0 profile requires an ML-DSA-87 receipt signature component');
    }
    if (scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_87 && !hasMaterial(bundle?.ed25519Signature)) {
      throw new Error(
        'cnsa-2.0 hybrid transition receipt requires both Ed25519 and ML-DSA-87 signature components',
      );
    }
    if (scheme === SIGNATURE_SCHEME_ML_DSA_87 && hasMaterial(bundle?.ed25519Signature)) {
      throw new Error('cnsa-2.0 strict ML-DSA-87 receipt rejects Ed25519 signature material');
    }
  } else {
    if (!STRICT_SIGNATURE_SCHEMES.has(scheme)) {
      throw new Error(
        'pqc-strict profile requires SIGNATURE_SCHEME_ML_DSA_65 (or an approved strict PQ signature scheme) for receipts',
      );
    }
    if (!hasPqSignatureForScheme(bundle, scheme)) {
      throw new Error('pqc-strict profile requires a post-quantum receipt signature component');
    }
    if (hasMaterial(bundle?.ed25519Signature)) {
      throw new Error('pqc-strict profile rejects Ed25519 receipt signature material');
    }
  }
}

/**
 * Return the profile label string for metrics recording.
 * @param {string} [profile='hybrid'] - The security profile.
 * @returns {'legacy' | 'hybrid' | 'pqc-strict' | 'cnsa-2.0'}
 */
export function profileMetricLabel(profile) {
  return resolveSecurityProfile(profile);
}
