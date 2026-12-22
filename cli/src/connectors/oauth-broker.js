/**
 * Embedded Zero-Dependency OAuth 2.0 (PKCE S256 + RFC 9449 DPoP + Ed25519 JWT)
 * Token Broker for Meta Muse (`muse.ai/platform`) and Instinct personal-agent
 * account linking.
 *
 * Uses only Node.js built-in `node:crypto` — no external IAM provider required.
 * Implements:
 *   - RFC 8414 Authorization Server Metadata (`/.well-known/oauth-authorization-server`)
 *   - JWKS public key discovery (`/.well-known/jwks.json`)
 *   - Authorization Code grant with mandatory PKCE S256 (RFC 7636)
 *   - Sender-constrained DPoP access tokens (`cnf.jkt`, RFC 9449)
 *   - Token revocation (`/oauth/revoke`, RFC 7009)
 */

import {
  createHash,
  generateKeyPairSync,
  randomBytes,
  randomUUID,
  sign as cryptoSign,
  timingSafeEqual,
  verify as cryptoVerify,
} from 'node:crypto';
import { createRequire } from 'node:module';
import { verifyDpopProof } from './poppy.js';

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
    // Optional native PQC engine
  }
  cachedNativePqc = null;
  return null;
}

const PQ_SIGNING_ALGS = {
  'ML-DSA-87': 'mldsa87',
  'EdDSA+ML-DSA-87': 'ed25519+mldsa87',
};

function b64uEncode(buf) {
  return Buffer.from(buf)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}

function b64uDecode(str) {
  if (typeof str !== 'string' || !/^[A-Za-z0-9_-]+$/.test(str)) {
    throw new Error('Invalid base64url segment');
  }
  const pad = str.length % 4 === 0 ? '' : '='.repeat(4 - (str.length % 4));
  return Buffer.from(str.replace(/-/g, '+').replace(/_/g, '/') + pad, 'base64');
}

function escapeHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function renderOAuthConsentHtml({
  storeName,
  clientId,
  scopes,
  redirectUri,
  csrfToken,
  allowApply,
  actionPath = '/oauth/authorize',
}) {
  const scopeItems = scopes
    .map(
      (s) =>
        `<li><code>${escapeHtml(s)}</code> — ${
          s === 'poppy:write'
            ? 'Submit governed writes under operator Trust Kernel policies and budgets'
            : 'Read catalog, inventory stock, orders, and preview proposed changes'
        }</li>`,
    )
    .join('');
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Authorize ${escapeHtml(clientId)} — ${escapeHtml(storeName)}</title>
<style>
  body{margin:0;background:#070b12;color:#eef4ff;font-family:system-ui,-apple-system,sans-serif;display:grid;place-items:center;min-height:100vh;padding:1.5rem}
  .card{max-width:520px;width:100%;background:#0d1420;border:1px solid rgba(56,189,248,.35);border-radius:14px;padding:1.6rem}
  h1{margin:0 0 .4rem;font-size:1.3rem} p,li{color:#93a4be;font-size:.92rem;line-height:1.5}
  code{color:#6ee7b7;font-family:ui-monospace,monospace}
  label{display:block;margin:1rem 0 .4rem;font-size:.84rem;color:#cbd5e1}
  input[type=password]{width:100%;box-sizing:border-box;padding:.6rem .75rem;border-radius:8px;border:1px solid rgba(148,163,184,.28);background:#070b12;color:#f8fafc;font-family:ui-monospace,monospace}
  .actions{display:flex;gap:.75rem;margin-top:1.1rem}
  button{flex:1;padding:.65rem 1rem;border-radius:9px;border:0;font-weight:700;cursor:pointer}
  .approve{background:linear-gradient(135deg,#0ea5e9,#10b981);color:#04131c}
  .deny{background:#1e293b;color:#fda4af}
</style></head><body><div class="card">
<h1>Authorize Personal Agent Access</h1>
<p><strong>${escapeHtml(clientId)}</strong> requests access to <strong>${escapeHtml(storeName)}</strong> (redirect: <code>${escapeHtml(redirectUri)}</code>).</p>
<ul>${scopeItems}</ul>
<p>Writes mode: <code>${allowApply ? 'governed-apply' : 'preview-only'}</code> · PKCE S256 &amp; RFC 9449 DPoP supported.</p>
<form method="POST" action="${escapeHtml(actionPath)}">
  <input type="hidden" name="csrf_token" value="${escapeHtml(csrfToken)}" />
  <label for="operator_key">Store Operator API Key (never shared with the agent)</label>
  <input id="operator_key" name="operator_key" type="password" autocomplete="off" required />
  <div class="actions">
    <button class="approve" type="submit" name="decision" value="approve">Approve</button>
    <button class="deny" type="submit" name="decision" value="deny" formnovalidate>Deny</button>
  </div>
</form></div></body></html>`;
}

export function computePkceS256Challenge(codeVerifier) {
  if (typeof codeVerifier !== 'string' || codeVerifier.length < 43 || codeVerifier.length > 128) {
    throw new Error('PKCE code_verifier must be 43–128 characters');
  }
  return b64uEncode(createHash('sha256').update(codeVerifier, 'utf8').digest());
}

export function createOAuthBroker({
  issuer,
  audience = issuer,
  clients = [],
  accessTokenTtlSeconds = 3600,
  authCodeTtlSeconds = 300,
  allowApply = false,
  cnsa2Strict = process.env.STATESET_CNSA2_STRICT === '1',
  signingAlg = cnsa2Strict ? 'ML-DSA-87' : 'EdDSA',
  requirePqDpop = cnsa2Strict,
} = {}) {
  const strictCnsa2 = Boolean(cnsa2Strict);
  if (strictCnsa2 && signingAlg !== 'ML-DSA-87') {
    throw new Error(
      `CNSA 2.0 strict mode requires OAuth signingAlg 'ML-DSA-87' (got '${signingAlg}')`,
    );
  }
  const effectiveRequirePqDpop = strictCnsa2 ? true : Boolean(requirePqDpop);
  const issuerOrigin = new URL(issuer).origin;
  const audienceOrigin = new URL(audience).origin;
  const kid = `stateset-oauth-${randomBytes(6).toString('hex')}`;

  const pqVesAlg = PQ_SIGNING_ALGS[signingAlg] ?? null;
  let publicKey = null;
  let privateKey = null;
  let pqKeypair = null;
  let publicJwk;

  if (pqVesAlg) {
    const native = getNativePqc();
    if (!native) {
      throw new Error(`OAuth signingAlg '${signingAlg}' requires native @stateset/embedded PQC`);
    }
    pqKeypair = native.vesAgileGenerateSigningKeypair(pqVesAlg);
    publicJwk = {
      kty: 'AKP',
      kid,
      use: 'sig',
      alg: signingAlg,
      pub: b64uEncode(pqKeypair.pqPublicKey),
      ...(pqKeypair.ed25519PublicKey ? { ed25519_x: b64uEncode(pqKeypair.ed25519PublicKey) } : {}),
    };
  } else if (signingAlg === 'EdDSA') {
    ({ publicKey, privateKey } = generateKeyPairSync('ed25519'));
    publicJwk = {
      ...publicKey.export({ format: 'jwk' }),
      kid,
      use: 'sig',
      alg: 'EdDSA',
    };
  } else {
    throw new Error(
      `Unsupported OAuth signingAlg '${signingAlg}' (expected EdDSA, ML-DSA-87, or EdDSA+ML-DSA-87)`,
    );
  }

  const clientMap = new Map();
  for (const c of clients) {
    if (!c || typeof c.clientId !== 'string' || !c.clientId) {
      throw new Error('OAuth client must have a non-empty clientId');
    }
    const redirectUris = Array.isArray(c.redirectUris) ? c.redirectUris : [];
    if (redirectUris.length === 0) {
      throw new Error(`OAuth client '${c.clientId}' requires at least one redirectUri`);
    }
    clientMap.set(c.clientId, {
      clientId: c.clientId,
      redirectUris: new Set(redirectUris),
      allowedScopes: new Set(
        c.allowedScopes || (allowApply ? ['poppy:read', 'poppy:write'] : ['poppy:read']),
      ),
    });
  }

  const codes = new Map();
  const revokedJtis = new Set();
  const pendingConsents = new Map();

  function validateAuthorizeRequest({
    responseType,
    clientId,
    redirectUri,
    codeChallenge,
    codeChallengeMethod,
    scope = 'poppy:read',
    state = '',
  }) {
    const client = clientMap.get(clientId);
    if (!client)
      return { ok: false, error: 'invalid_client', description: 'Unknown OAuth client_id' };
    if (!client.redirectUris.has(redirectUri)) {
      return {
        ok: false,
        error: 'invalid_request',
        description: 'Redirect URI not registered for client',
      };
    }
    if (responseType !== 'code') {
      return {
        ok: false,
        error: 'unsupported_response_type',
        description: 'Only response_type=code is supported',
        redirectUri,
        state,
      };
    }
    if (
      codeChallengeMethod !== 'S256' ||
      typeof codeChallenge !== 'string' ||
      codeChallenge.length < 32
    ) {
      return {
        ok: false,
        error: 'invalid_request',
        description: 'PKCE S256 code_challenge is required',
        redirectUri,
        state,
      };
    }
    const requestedScopes = String(scope || 'poppy:read')
      .split(/\s+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (requestedScopes.length === 0) {
      return {
        ok: false,
        error: 'invalid_scope',
        description: 'At least one scope is required',
        redirectUri,
        state,
      };
    }
    for (const s of requestedScopes) {
      if (!client.allowedScopes.has(s) || (s === 'poppy:write' && !allowApply)) {
        return {
          ok: false,
          error: 'invalid_scope',
          description: `Scope '${s}' is not permitted`,
          redirectUri,
          state,
        };
      }
    }
    return {
      ok: true,
      clientId,
      redirectUri,
      codeChallenge,
      scopes: requestedScopes,
      state: typeof state === 'string' ? state : '',
    };
  }

  const MAX_PENDING_CONSENTS = 1024;

  function pruneExpiredConsents(nowMs = Date.now()) {
    for (const [k, rec] of pendingConsents.entries()) {
      if (!rec || nowMs > rec.expiresAtMs) {
        pendingConsents.delete(k);
      }
    }
    while (pendingConsents.size >= MAX_PENDING_CONSENTS) {
      const oldestKey = pendingConsents.keys().next().value;
      if (oldestKey === undefined) break;
      pendingConsents.delete(oldestKey);
    }
  }

  function createConsentChallenge(validated, nowMs = Date.now()) {
    pruneExpiredConsents(nowMs);
    const csrfToken = b64uEncode(randomBytes(24));
    pendingConsents.set(csrfToken, {
      ...validated,
      expiresAtMs: nowMs + authCodeTtlSeconds * 1000,
    });
    return csrfToken;
  }

  function consumeConsentChallenge(csrfToken, nowMs = Date.now()) {
    const record = pendingConsents.get(csrfToken);
    pendingConsents.delete(csrfToken);
    if (!record || nowMs > record.expiresAtMs) return null;
    return record;
  }

  function getServerMetadata() {
    const scopes = allowApply ? ['poppy:read', 'poppy:write'] : ['poppy:read'];
    return {
      issuer: issuerOrigin,
      authorization_endpoint: `${issuerOrigin}/oauth/authorize`,
      token_endpoint: `${issuerOrigin}/oauth/token`,
      revocation_endpoint: `${issuerOrigin}/oauth/revoke`,
      jwks_uri: `${issuerOrigin}/.well-known/jwks.json`,
      response_types_supported: ['code'],
      grant_types_supported: ['authorization_code'],
      code_challenge_methods_supported: ['S256'],
      token_endpoint_auth_methods_supported: ['none'],
      access_token_signing_alg: signingAlg,
      cnsa2_strict: strictCnsa2,
      dpop_signing_alg_values_supported: strictCnsa2
        ? ['ML-DSA-87']
        : effectiveRequirePqDpop
          ? ['ML-DSA-87', 'EdDSA+ML-DSA-87']
          : ['ML-DSA-87', 'EdDSA+ML-DSA-87', 'ES256', 'EdDSA'],
      scopes_supported: scopes,
    };
  }

  function getJwks() {
    return { keys: [publicJwk] };
  }

  function signJwt(payload) {
    const header = b64uEncode(JSON.stringify({ typ: 'at+jwt', alg: signingAlg, kid }));
    const body = b64uEncode(JSON.stringify(payload));
    const signingInput = Buffer.from(`${header}.${body}`, 'utf8');
    if (pqVesAlg) {
      const native = getNativePqc();
      const digest = createHash('sha256').update(signingInput).digest();
      const sigBundle = native.vesAgileSignEventHash(
        pqVesAlg,
        digest,
        pqKeypair.ed25519PrivateKey ?? null,
        pqKeypair.pqSeed,
      );
      const rawSig = sigBundle.ed25519Signature
        ? Buffer.concat([sigBundle.ed25519Signature, sigBundle.pqSignature])
        : sigBundle.pqSignature;
      return `${header}.${body}.${b64uEncode(rawSig)}`;
    }
    const sig = cryptoSign(null, signingInput, privateKey);
    return `${header}.${body}.${b64uEncode(sig)}`;
  }

  function verifyJwtSignature(headerObj, signingInput, sigBytes) {
    if (headerObj?.alg !== signingAlg || headerObj?.kid !== kid) {
      return false;
    }
    if (pqVesAlg) {
      const native = getNativePqc();
      const digest = createHash('sha256').update(signingInput).digest();
      if (signingAlg === 'EdDSA+ML-DSA-87') {
        if (sigBytes.length <= 64) return false;
        return native.vesAgileVerifyEventSignature(
          pqVesAlg,
          digest,
          sigBytes.subarray(0, 64),
          sigBytes.subarray(64),
          pqKeypair.ed25519PublicKey,
          pqKeypair.pqPublicKey,
        );
      }
      return native.vesAgileVerifyEventSignature(
        pqVesAlg,
        digest,
        null,
        sigBytes,
        null,
        pqKeypair.pqPublicKey,
      );
    }
    return cryptoVerify(null, signingInput, publicKey, sigBytes);
  }

  /**
   * Issue a single-use PKCE-bound authorization code after operator consent.
   */
  function issueAuthorizationCode({
    clientId,
    redirectUri,
    codeChallenge,
    codeChallengeMethod = 'S256',
    scope = 'poppy:read',
    subject = 'muse-store',
    nowMs = Date.now(),
  }) {
    const client = clientMap.get(clientId);
    if (!client) throw new Error('Unknown OAuth client_id');
    if (!client.redirectUris.has(redirectUri)) throw new Error('Redirect URI not allowed');
    if (codeChallengeMethod !== 'S256') throw new Error('Only PKCE S256 is supported');
    if (typeof codeChallenge !== 'string' || codeChallenge.length < 32) {
      throw new Error('Valid PKCE code_challenge is required');
    }

    const requestedScopes = String(scope)
      .split(/\s+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (requestedScopes.length === 0) throw new Error('At least one OAuth scope is required');
    for (const s of requestedScopes) {
      if (!client.allowedScopes.has(s)) {
        throw new Error(`Scope '${s}' is not permitted for client '${clientId}'`);
      }
      if (s === 'poppy:write' && !allowApply) {
        throw new Error('poppy:write scope requires governed apply mode');
      }
    }

    const code = b64uEncode(randomBytes(32));
    codes.set(code, {
      clientId,
      redirectUri,
      codeChallenge,
      scopes: requestedScopes,
      subject,
      expiresAtMs: nowMs + authCodeTtlSeconds * 1000,
    });
    return { code, expiresIn: authCodeTtlSeconds, scope: requestedScopes.join(' ') };
  }

  /**
   * Exchange a single-use authorization code + PKCE `code_verifier` (+ optional
   * RFC 9449 DPoP proof JWT) for a signed Ed25519 access token.
   */
  function exchangeAuthorizationCode({
    code,
    clientId,
    redirectUri,
    codeVerifier,
    dpopHeader = null,
    tokenUrl = `${issuerOrigin}/oauth/token`,
    nowMs = Date.now(),
  }) {
    const record = codes.get(code);
    // Single-use: consume immediately even on failure to prevent replay
    codes.delete(code);

    if (!record)
      return {
        ok: false,
        error: 'invalid_grant',
        description: 'Unknown or reused authorization code',
      };
    if (nowMs > record.expiresAtMs) {
      return { ok: false, error: 'invalid_grant', description: 'Authorization code expired' };
    }
    if (record.clientId !== clientId || record.redirectUri !== redirectUri) {
      return { ok: false, error: 'invalid_grant', description: 'Client or redirect_uri mismatch' };
    }

    let computedChallenge;
    try {
      computedChallenge = computePkceS256Challenge(codeVerifier);
    } catch (err) {
      return { ok: false, error: 'invalid_grant', description: err.message };
    }

    const expectedBuf = Buffer.from(record.codeChallenge, 'utf8');
    const actualBuf = Buffer.from(computedChallenge, 'utf8');
    if (expectedBuf.length !== actualBuf.length || !timingSafeEqual(expectedBuf, actualBuf)) {
      return {
        ok: false,
        error: 'invalid_grant',
        description: 'PKCE code_verifier verification failed',
      };
    }

    let cnf = null;
    if (dpopHeader) {
      const dpop = verifyDpopProof(dpopHeader, {
        method: 'POST',
        url: tokenUrl,
        nowSeconds: Math.floor(nowMs / 1000),
        requirePq: effectiveRequirePqDpop,
      });
      if (!dpop.valid) {
        return {
          ok: false,
          error: 'invalid_dpop_proof',
          description: `DPoP rejected (${dpop.reason})`,
        };
      }
      cnf = { jkt: dpop.jkt };
    } else if (effectiveRequirePqDpop) {
      return {
        ok: false,
        error: 'invalid_dpop_proof',
        description: 'Post-quantum DPoP proof (ML-DSA-87 or EdDSA+ML-DSA-87) is required',
      };
    }

    const nowSec = Math.floor(nowMs / 1000);
    const jti = randomUUID();
    const accessToken = signJwt({
      iss: issuerOrigin,
      sub: record.subject,
      aud: audienceOrigin,
      client_id: record.clientId,
      scope: record.scopes.join(' '),
      iat: nowSec,
      exp: nowSec + accessTokenTtlSeconds,
      jti,
      ...(cnf ? { cnf } : {}),
    });

    return {
      ok: true,
      tokenResponse: {
        access_token: accessToken,
        token_type: cnf ? 'DPoP' : 'Bearer',
        expires_in: accessTokenTtlSeconds,
        scope: record.scopes.join(' '),
      },
    };
  }

  function verifyAccessToken(
    token,
    {
      requiredScope = null,
      dpopThumbprint = null,
      nowSeconds = Math.floor(Date.now() / 1000),
    } = {},
  ) {
    if (typeof token !== 'string') return { valid: false, reason: 'missing_token' };
    const parts = token.split('.');
    if (parts.length !== 3) return { valid: false, reason: 'malformed_jwt' };

    let header;
    let payload;
    let sig;
    try {
      header = JSON.parse(b64uDecode(parts[0]).toString('utf8'));
      payload = JSON.parse(b64uDecode(parts[1]).toString('utf8'));
      sig = b64uDecode(parts[2]);
    } catch {
      return { valid: false, reason: 'invalid_jwt_encoding' };
    }

    if (header?.alg !== signingAlg || header?.kid !== kid) {
      return { valid: false, reason: 'unknown_signing_key' };
    }

    const verified = verifyJwtSignature(
      header,
      Buffer.from(`${parts[0]}.${parts[1]}`, 'utf8'),
      sig,
    );
    if (!verified) return { valid: false, reason: 'invalid_signature' };
    if (payload.iss !== issuerOrigin || payload.aud !== audienceOrigin) {
      return { valid: false, reason: 'issuer_or_audience_mismatch' };
    }
    if (typeof payload.exp !== 'number' || nowSeconds >= payload.exp) {
      return { valid: false, reason: 'token_expired' };
    }
    if (revokedJtis.has(payload.jti)) {
      return { valid: false, reason: 'token_revoked' };
    }
    if (payload.cnf?.jkt) {
      if (!dpopThumbprint || dpopThumbprint !== payload.cnf.jkt) {
        return { valid: false, reason: 'dpop_binding_mismatch' };
      }
    }

    const scopes = String(payload.scope || '')
      .split(/\s+/)
      .filter(Boolean);
    if (requiredScope && !scopes.includes(requiredScope)) {
      return { valid: false, reason: 'insufficient_scope' };
    }

    return {
      valid: true,
      subject: payload.sub,
      clientId: payload.client_id,
      scopes,
      jti: payload.jti,
      dpopBound: Boolean(payload.cnf?.jkt),
    };
  }

  function revokeToken(token) {
    if (typeof token !== 'string') return { revoked: false, jti: null };
    const parts = token.split('.');
    if (parts.length !== 3) return { revoked: false, jti: null };
    try {
      const header = JSON.parse(b64uDecode(parts[0]).toString('utf8'));
      const payload = JSON.parse(b64uDecode(parts[1]).toString('utf8'));
      const sig = b64uDecode(parts[2]);
      if (header?.alg !== signingAlg || header?.kid !== kid) return { revoked: false, jti: null };
      const ok = verifyJwtSignature(header, Buffer.from(`${parts[0]}.${parts[1]}`, 'utf8'), sig);
      if (ok && typeof payload?.jti === 'string') {
        revokedJtis.add(payload.jti);
        return { revoked: true, jti: payload.jti };
      }
    } catch {
      // RFC 7009: invalid token still returns 200 without leaking reason
    }
    return { revoked: false, jti: null };
  }

  return {
    issuer: issuerOrigin,
    getServerMetadata,
    getJwks,
    validateAuthorizeRequest,
    createConsentChallenge,
    consumeConsentChallenge,
    issueAuthorizationCode,
    exchangeAuthorizationCode,
    verifyAccessToken,
    revokeToken,
  };
}
