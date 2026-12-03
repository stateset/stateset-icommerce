/**
 * Personal Agent Protocol (Poppy v1.0) discovery manifest, RFC 9728 OAuth
 * Protected Resource metadata, and RFC 9449 DPoP proof verification.
 *
 * Enables personal AI agents (such as Meta Muse and Instinct) to discover a
 * StateSet iCommerce store's structured OpenAPI / Streamable HTTP MCP channels,
 * scoped permissions, and Trust Kernel guarantees via:
 *   - GET /.well-known/poppy.json
 *   - GET /.well-known/oauth-protected-resource
 */

import { createHash, createPublicKey, randomUUID, verify as cryptoVerify } from 'node:crypto';
import { createRequire } from 'node:module';

let cachedNativePqc;
function getNativePqc() {
  if (cachedNativePqc !== undefined) return cachedNativePqc;
  try {
    const req = createRequire(import.meta.url);
    const mod = req('@stateset/embedded');
    if (
      typeof mod.vesAgileGenerateSigningKeypair === 'function' &&
      typeof mod.vesAgileSignEventHash === 'function' &&
      typeof mod.vesAgileVerifyEventSignature === 'function'
    ) {
      cachedNativePqc = mod;
      return cachedNativePqc;
    }
  } catch {
    // Native binding optional for classical-only consumers
  }
  cachedNativePqc = null;
  return null;
}

const PQ_JWS_TO_VES = {
  'ML-DSA-87': 'mldsa87',
  'EdDSA+ML-DSA-87': 'ed25519+mldsa87',
};

export const POPPY_PROTOCOL_VERSION = '1.0';

function base64UrlDecode(str) {
  if (typeof str !== 'string' || !/^[A-Za-z0-9_-]+$/.test(str)) {
    throw new Error('Invalid base64url segment');
  }
  const pad = str.length % 4 === 0 ? '' : '='.repeat(4 - (str.length % 4));
  return Buffer.from(str.replace(/-/g, '+').replace(/_/g, '/') + pad, 'base64');
}

function base64UrlEncode(buf) {
  return Buffer.from(buf)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}

function normalizeOrigin(rawUrl) {
  const url = new URL(rawUrl);
  const loopback = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && loopback)) {
    throw new Error('publicUrl must use https:// (http:// is allowed only for loopback)');
  }
  return url;
}

/**
 * Compute RFC 7638 JWK SHA-256 thumbprint (`jkt`) for EC (P-256) or OKP (Ed25519) keys.
 */
export function computeJwkThumbprint(jwk) {
  if (!jwk || typeof jwk !== 'object') {
    throw new Error('Missing JWK');
  }
  let canonical;
  if (jwk.kty === 'EC' && jwk.crv && jwk.x && jwk.y) {
    canonical = JSON.stringify({ crv: jwk.crv, kty: jwk.kty, x: jwk.x, y: jwk.y });
  } else if (jwk.kty === 'OKP' && jwk.crv && jwk.x) {
    canonical = JSON.stringify({ crv: jwk.crv, kty: jwk.kty, x: jwk.x });
  } else if (jwk.kty === 'AKP' && jwk.alg && jwk.pub) {
    // draft-ietf-jose-pqc Algorithm Key Pair (AKP) canonical RFC 7638 members
    const members = jwk.ed25519_x
      ? { alg: jwk.alg, ed25519_x: jwk.ed25519_x, kty: jwk.kty, pub: jwk.pub }
      : { alg: jwk.alg, kty: jwk.kty, pub: jwk.pub };
    canonical = JSON.stringify(members);
  } else if (jwk.kty === 'RSA' && jwk.e && jwk.n) {
    canonical = JSON.stringify({ e: jwk.e, kty: jwk.kty, n: jwk.n });
  } else {
    throw new Error(`Unsupported JWK key type: ${jwk.kty}`);
  }
  return base64UrlEncode(createHash('sha256').update(canonical, 'utf8').digest());
}

/**
 * Build a Personal Agent Protocol (Poppy v1.0) discovery manifest served at
 * `GET /.well-known/poppy.json`.
 */
export function buildPoppyManifest({
  publicUrl,
  organizationName = 'StateSet iCommerce Store',
  logoUri = null,
  openApiPath = null,
  mcpPath = null,
  mcpUrl = null,
  oauthIssuer = null,
  allowApply = false,
  webUrl = null,
  supportedRails = ['stripe_link', 'x402'],
} = {}) {
  const base = normalizeOrigin(publicUrl);
  const apis = [];

  if (openApiPath) {
    apis.push({
      id: 'stateset-openapi',
      type: 'openapi',
      url: new URL(openApiPath, base.origin).toString(),
      auth: oauthIssuer ? 'oauth2' : 'bearer',
      read_only: !allowApply,
    });
  }

  if (mcpUrl || mcpPath) {
    const resolvedMcp = mcpUrl
      ? normalizeOrigin(mcpUrl).toString()
      : new URL(mcpPath, base.origin).toString();
    apis.push({
      id: 'stateset-mcp',
      type: 'mcp',
      transport: 'streamable-http',
      protocol_revision: '2026-07-28',
      url: resolvedMcp,
      auth: oauthIssuer ? 'oauth2' : 'bearer',
      read_only: !allowApply,
    });
  }

  const scopes = allowApply ? ['poppy:read', 'poppy:write'] : ['poppy:read'];
  const scopeHints = {
    'poppy:read':
      'Browse products, check live inventory stock, view orders, and preview write operations.',
    ...(allowApply
      ? {
          'poppy:write':
            'Submit governed commerce mutations under operator-owned Trust Kernel policies, hard budgets, and Idempotency-Key enforcement.',
        }
      : {}),
  };

  return {
    protocol_version: POPPY_PROTOCOL_VERSION,
    organization: {
      name: organizationName,
      domain: base.hostname,
      ...(logoUri ? { logo_uri: logoUri } : {}),
    },
    auth: {
      signed_out_supported: true,
      dpop_supported: true,
      methods: oauthIssuer ? ['oauth2', 'bearer'] : ['bearer'],
      ...(oauthIssuer ? { issuer: normalizeOrigin(oauthIssuer).origin } : {}),
      scopes,
      scope_hints: scopeHints,
    },
    ...(webUrl
      ? {
          web: {
            storefront_url: normalizeOrigin(webUrl).toString(),
            structured_data: 'schema.org/Product',
          },
        }
      : {}),
    apis,
    extensions: {
      stateset_trust_kernel: {
        writes_preview_by_default: true,
        writes_enabled: allowApply,
        money_precision: 'decimal-128',
        audit_contract: 'sha256-jcs-v1',
        idempotency_required_for_writes: true,
        payment_rails: supportedRails,
      },
    },
  };
}

/**
 * Build RFC 9728 OAuth 2.0 Protected Resource Metadata served at
 * `GET /.well-known/oauth-protected-resource`.
 */
export function buildOAuthProtectedResourceMetadata({
  publicUrl,
  oauthIssuer,
  allowApply = false,
  resourcePath = '/',
} = {}) {
  const base = normalizeOrigin(publicUrl);
  const issuer = normalizeOrigin(oauthIssuer);
  return {
    resource: new URL(resourcePath, base.origin).toString(),
    authorization_servers: [issuer.origin],
    scopes_supported: allowApply ? ['poppy:read', 'poppy:write'] : ['poppy:read'],
    bearer_methods_supported: ['header'],
    dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
  };
}

/**
 * Parse and validate an optional `Poppy-Session` header (pseudonymous session
 * token supplied by a personal agent). Rejects control characters or oversized values.
 */
export function parsePoppySessionHeader(headerValue) {
  if (headerValue === undefined || headerValue === null || headerValue === '') {
    return { present: false, valid: true, sessionId: null };
  }
  if (typeof headerValue !== 'string' || !/^[A-Za-z0-9_.:-]{8,256}$/.test(headerValue)) {
    return { present: true, valid: false, sessionId: null, reason: 'invalid_poppy_session_format' };
  }
  return { present: true, valid: true, sessionId: headerValue };
}

/**
 * Generate a post-quantum (`ML-DSA-87`, the CNSA 2.0 choice, or hybrid `EdDSA+ML-DSA-87`)
 * RFC 9449 DPoP proof JWT using the native `@stateset/embedded` FIPS 204 engine.
 */
export function createPqDpopProof({
  method,
  url,
  alg = 'ML-DSA-87',
  keypair = null,
  jti = randomUUID(),
  iat = Math.floor(Date.now() / 1000),
} = {}) {
  const vesAlg = PQ_JWS_TO_VES[alg];
  if (!vesAlg) {
    throw new Error(
      `Unsupported PQ DPoP algorithm: ${alg} (expected ML-DSA-87 or EdDSA+ML-DSA-87)`,
    );
  }
  const native = getNativePqc();
  if (!native) {
    throw new Error('PQ DPoP signing requires native @stateset/embedded PQC support');
  }
  const kp = keypair ?? native.vesAgileGenerateSigningKeypair(vesAlg);
  const jwk = {
    kty: 'AKP',
    alg,
    pub: base64UrlEncode(kp.pqPublicKey),
    ...(kp.ed25519PublicKey ? { ed25519_x: base64UrlEncode(kp.ed25519PublicKey) } : {}),
  };
  const headerB64 = base64UrlEncode(JSON.stringify({ typ: 'dpop+jwt', alg, jwk }));
  const payloadB64 = base64UrlEncode(
    JSON.stringify({
      jti,
      htm: String(method || 'POST').toUpperCase(),
      htu: url,
      iat,
    }),
  );
  const digest = createHash('sha256').update(`${headerB64}.${payloadB64}`, 'utf8').digest();
  const sigBundle = native.vesAgileSignEventHash(
    vesAlg,
    digest,
    kp.ed25519PrivateKey ?? null,
    kp.pqSeed,
  );
  const rawSig = sigBundle.ed25519Signature
    ? Buffer.concat([sigBundle.ed25519Signature, sigBundle.pqSignature])
    : sigBundle.pqSignature;
  return {
    proof: `${headerB64}.${payloadB64}.${base64UrlEncode(rawSig)}`,
    jwk,
    jkt: computeJwkThumbprint(jwk),
    keypair: kp,
  };
}

/**
 * Cryptographically verify an RFC 9449 DPoP proof JWT (`DPoP` request header)
 * using CNSA 2.0 `ML-DSA-87`, hybrid `EdDSA+ML-DSA-87`, or classical `ES256`/`EdDSA`.
 */
export function verifyDpopProof(
  dpopHeader,
  {
    method,
    url,
    nowSeconds = Math.floor(Date.now() / 1000),
    maxAgeSeconds = 300,
    requirePq = false,
  } = {},
) {
  if (typeof dpopHeader !== 'string' || dpopHeader.trim() === '') {
    return { valid: false, reason: 'missing_dpop_header' };
  }
  const parts = dpopHeader.trim().split('.');
  if (parts.length !== 3) {
    return { valid: false, reason: 'malformed_dpop_jwt' };
  }

  let header;
  let payload;
  let signature;
  try {
    header = JSON.parse(base64UrlDecode(parts[0]).toString('utf8'));
    payload = JSON.parse(base64UrlDecode(parts[1]).toString('utf8'));
    signature = base64UrlDecode(parts[2]);
  } catch {
    return { valid: false, reason: 'invalid_dpop_encoding' };
  }

  if (header?.typ !== 'dpop+jwt') {
    return { valid: false, reason: 'invalid_dpop_typ' };
  }
  const allowedAlgs = requirePq
    ? ['ML-DSA-87', 'EdDSA+ML-DSA-87']
    : ['ML-DSA-87', 'EdDSA+ML-DSA-87', 'ES256', 'EdDSA'];
  if (!allowedAlgs.includes(header?.alg)) {
    return { valid: false, reason: 'unsupported_dpop_alg' };
  }
  if (!header?.jwk || header.jwk.d !== undefined || header.jwk.priv !== undefined) {
    return { valid: false, reason: 'invalid_dpop_jwk' };
  }

  if (typeof payload?.jti !== 'string' || payload.jti.length < 8) {
    return { valid: false, reason: 'invalid_dpop_jti' };
  }
  if (typeof payload?.iat !== 'number' || Math.abs(nowSeconds - payload.iat) > maxAgeSeconds) {
    return { valid: false, reason: 'dpop_iat_out_of_window' };
  }
  if (method && String(payload?.htm || '').toUpperCase() !== String(method).toUpperCase()) {
    return { valid: false, reason: 'dpop_htm_mismatch' };
  }

  if (url) {
    try {
      const expected = new URL(url);
      const actual = new URL(payload?.htu || '');
      const normExpected = `${expected.origin}${expected.pathname}`;
      const normActual = `${actual.origin}${actual.pathname}`;
      if (normExpected !== normActual) {
        return { valid: false, reason: 'dpop_htu_mismatch' };
      }
    } catch {
      return { valid: false, reason: 'invalid_dpop_htu' };
    }
  }

  try {
    const signingInput = Buffer.from(`${parts[0]}.${parts[1]}`, 'utf8');
    let verified = false;
    if (PQ_JWS_TO_VES[header.alg]) {
      const native = getNativePqc();
      if (!native || header.jwk.kty !== 'AKP' || header.jwk.alg !== header.alg || !header.jwk.pub) {
        return { valid: false, reason: 'pq_dpop_unavailable_or_invalid_jwk' };
      }
      const vesAlg = PQ_JWS_TO_VES[header.alg];
      const digest = createHash('sha256').update(signingInput).digest();
      const pqPub = base64UrlDecode(header.jwk.pub);
      if (header.alg === 'EdDSA+ML-DSA-87') {
        if (!header.jwk.ed25519_x || signature.length <= 64) {
          return { valid: false, reason: 'invalid_hybrid_dpop_material' };
        }
        const edPub = base64UrlDecode(header.jwk.ed25519_x);
        const edSig = signature.subarray(0, 64);
        const pqSig = signature.subarray(64);
        verified = native.vesAgileVerifyEventSignature(vesAlg, digest, edSig, pqSig, edPub, pqPub);
      } else {
        verified = native.vesAgileVerifyEventSignature(
          vesAlg,
          digest,
          null,
          signature,
          null,
          pqPub,
        );
      }
    } else {
      const publicKey = createPublicKey({ key: header.jwk, format: 'jwk' });
      verified =
        header.alg === 'EdDSA'
          ? cryptoVerify(null, signingInput, publicKey, signature)
          : cryptoVerify(
              'sha256',
              signingInput,
              { key: publicKey, dsaEncoding: 'ieee-p1363' },
              signature,
            );
    }

    if (!verified) {
      return { valid: false, reason: 'dpop_signature_invalid' };
    }
    return {
      valid: true,
      jkt: computeJwkThumbprint(header.jwk),
      jti: payload.jti,
      iat: payload.iat,
      alg: header.alg,
      postQuantum: Boolean(PQ_JWS_TO_VES[header.alg]),
    };
  } catch {
    return { valid: false, reason: 'dpop_verification_error' };
  }
}
