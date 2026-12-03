/**
 * Verified agent identity for `stateset-mcp-http`.
 *
 * Without this module every caller of the endpoint acts as the single
 * principal in `--kernel-principal`. With `--agent-issuers <file>` an outside
 * agent may instead present a signed identity token (for example a Skyfire
 * KYA token in the `kyapay-token` header); the request then runs as a
 * principal derived from that token.
 *
 * Trust split, which is the whole point of the design:
 *   - WHO the caller is comes from the token, and only after its signature,
 *     issuer, type, environment, lifetime and seller binding all verify. The
 *     binding follows Skyfire's reference verifier: `seller_domain` (the
 *     `sdm` claim) for a seller that is not onboarded with the issuer,
 *     `seller_service_id` (`ssi`) and/or `audience` for one that is.
 *   - WHAT the caller may do comes from the operator's issuer file
 *     (capabilities, tenant) and the kernel policy. No capability, tenant or
 *     spending limit is ever read from a token claim or a tool argument.
 *   - The kernel policy governs writes only, so the agent's tool surface is
 *     also narrowed: it is offered, and may call, only the governed writes it
 *     holds a capability for plus the read tools the operator lists in
 *     `principal.read_tools`. With none listed it can read nothing.
 *
 * A presented token that fails verification is a hard 401. It never falls
 * back to the operator principal: an agent that tried to identify itself and
 * failed must not be silently promoted to the operator's authority.
 *
 * Payment claims on `kya-pay+jwt` tokens are ignored here. This module
 * establishes identity only; it does not charge or settle anything.
 */

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createRemoteJWKSet, decodeJwt, jwtVerify } from 'jose';

/** Environment variable naming the issuer file. */
export const AGENT_ISSUERS_ENV = 'STATESET_MCP_AGENT_ISSUERS';

const JWKS_CACHE_MS = 60 * 60 * 1000;
const DEFAULT_CLOCK_TOLERANCE_SECONDS = 60;
const SAFE_ID = /^[A-Za-z0-9_.:-]{1,128}$/;
const ISSUER_NAME = /^[a-z0-9][a-z0-9-]{0,31}$/;

const SKYFIRE_COMMON = {
  algorithms: ['ES256'],
  // `pay+jwt` carries no identity claims, so it cannot establish a principal.
  token_types: ['kya+jwt', 'kya-pay+jwt'],
  // `skyfire-pay-id` is the deprecated header older buyers still send.
  headers: ['kyapay-token', 'skyfire-pay-id'],
};

/** Issuer presets. Values are from docs.skyfire.xyz (environments, verify-and-extract). */
export const ISSUER_PRESETS = Object.freeze({
  skyfire: Object.freeze({
    ...SKYFIRE_COMMON,
    issuer: 'https://app.skyfire.xyz',
    jwks_uri: 'https://app.skyfire.xyz/.well-known/jwks.json',
    env: 'production',
  }),
  'skyfire-sandbox': Object.freeze({
    ...SKYFIRE_COMMON,
    issuer: 'https://app-sandbox.skyfire.xyz',
    jwks_uri: 'https://app-sandbox.skyfire.xyz/.well-known/jwks.json',
    env: 'sandbox',
  }),
});

function isLoopbackHost(hostname) {
  return hostname === '127.0.0.1' || hostname === 'localhost' || hostname === '[::1]';
}

function isPlainObject(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

function stringList(value, label) {
  if (value === undefined || value === null) return [];
  if (!Array.isArray(value) || value.some((v) => typeof v !== 'string' || !v.trim())) {
    throw new Error(`${label} must be an array of non-empty strings.`);
  }
  return value.map((v) => v.trim());
}

function assertJwksUri(uri, label) {
  let url;
  try {
    url = new URL(uri);
  } catch {
    throw new Error(`${label}.jwks_uri is not a valid URL.`);
  }
  const loopbackHttp = url.protocol === 'http:' && isLoopbackHost(url.hostname);
  if (url.protocol !== 'https:' && !loopbackHttp) {
    throw new Error(`${label}.jwks_uri must be https (plain http is allowed on loopback only).`);
  }
  return url;
}

/**
 * Validate and normalise one issuer entry.
 * @param {object} raw
 * @param {number} index
 */
function normalizeIssuer(raw, index) {
  const label = `agent issuer #${index + 1}`;
  if (!isPlainObject(raw)) throw new Error(`${label} must be an object.`);

  let preset = {};
  if (raw.preset !== undefined) {
    preset = ISSUER_PRESETS[raw.preset];
    if (!preset) {
      throw new Error(
        `${label}: unknown preset "${raw.preset}" (known: ${Object.keys(ISSUER_PRESETS).join(', ')}).`,
      );
    }
  }
  const merged = { ...preset, ...raw };

  const name = merged.name ?? raw.preset;
  if (typeof name !== 'string' || !ISSUER_NAME.test(name)) {
    throw new Error(`${label}.name must match ${ISSUER_NAME} (it becomes part of principal ids).`);
  }
  if (typeof merged.issuer !== 'string' || !merged.issuer.trim()) {
    throw new Error(`${label}.issuer is required.`);
  }
  if (typeof merged.jwks_uri !== 'string') throw new Error(`${label}.jwks_uri is required.`);
  const jwksUrl = assertJwksUri(merged.jwks_uri, label);

  const algorithms = stringList(merged.algorithms, `${label}.algorithms`);
  if (algorithms.length === 0) throw new Error(`${label}.algorithms must name at least one.`);
  if (algorithms.some((alg) => alg.toLowerCase() === 'none' || /^HS/i.test(alg))) {
    throw new Error(`${label}.algorithms must be asymmetric signature algorithms.`);
  }
  const tokenTypes = stringList(merged.token_types, `${label}.token_types`).map((t) =>
    t.toLowerCase(),
  );
  if (tokenTypes.length === 0) throw new Error(`${label}.token_types must name at least one.`);
  const headers = stringList(merged.headers, `${label}.headers`).map((h) => h.toLowerCase());
  if (headers.length === 0) throw new Error(`${label}.headers must name at least one.`);
  if (headers.some((h) => h === 'authorization' || h === 'x-api-key' || h === 'dpop')) {
    throw new Error(`${label}.headers must not reuse the operator authentication headers.`);
  }

  // Audience binding. A token minted for some other seller verifies fine
  // against the issuer's keys, so without a binding it could be replayed here.
  const audience = merged.audience ?? null;
  const sellerDomain = merged.seller_domain ?? null;
  const sellerServiceId = merged.seller_service_id ?? null;
  for (const [key, value] of [
    ['audience', audience],
    ['seller_domain', sellerDomain],
    ['seller_service_id', sellerServiceId],
  ]) {
    if (value !== null && (typeof value !== 'string' || !value.trim())) {
      throw new Error(`${label}.${key} must be a non-empty string when set.`);
    }
  }
  const allowUnbound = merged.allow_unbound_audience === true;
  if (!audience && !sellerDomain && !sellerServiceId && !allowUnbound) {
    throw new Error(
      `${label}: set "seller_domain" (your domain, the token's sdm claim), "seller_service_id" ` +
        '(ssi) or "audience" (your seller agent id) so tokens minted for another seller are ' +
        'refused, or set "allow_unbound_audience": true to accept any.',
    );
  }

  const principal = merged.principal;
  if (!isPlainObject(principal)) throw new Error(`${label}.principal is required.`);
  if (typeof principal.tenant_id !== 'string' || !principal.tenant_id.trim()) {
    throw new Error(`${label}.principal.tenant_id is required.`);
  }
  if (!Array.isArray(principal.capabilities)) {
    throw new Error(`${label}.principal.capabilities must be an array (it may be empty).`);
  }
  const capabilities = [...new Set(stringList(principal.capabilities, `${label}.capabilities`))];
  // The kernel governs writes only. Reads are scoped here: an agent sees no
  // read tool unless the operator lists it (a tool name, `<domain>.*`, or
  // `read:*` for every read tool).
  const readTools = [...new Set(stringList(principal.read_tools, `${label}.read_tools`))];
  for (const entry of readTools) {
    if (entry === '*' || entry.startsWith('permission:')) {
      throw new Error(
        `${label}.principal.read_tools entry "${entry}" would widen more than reads; list ` +
          'tool names, "<domain>.*" or "read:*".',
      );
    }
  }

  const maxLifetime = merged.max_token_lifetime_seconds ?? null;
  if (maxLifetime !== null && !(Number.isInteger(maxLifetime) && maxLifetime > 0)) {
    throw new Error(`${label}.max_token_lifetime_seconds must be a positive integer.`);
  }

  return {
    name,
    issuer: merged.issuer.trim(),
    jwksUrl,
    env: typeof merged.env === 'string' ? merged.env : null,
    algorithms,
    tokenTypes,
    headers,
    audience,
    sellerDomain,
    sellerServiceId,
    requireVerifiedHuman: merged.require_verified_human === true,
    allowedAgentIds: stringList(merged.allowed_agent_ids, `${label}.allowed_agent_ids`),
    maxLifetime,
    tenantId: principal.tenant_id.trim(),
    capabilities,
    readTools,
  };
}

/**
 * Load the operator-owned issuer file.
 *
 * @param {object} [options]
 * @param {string} [options.path]  value of `--agent-issuers`
 * @param {NodeJS.ProcessEnv} [options.env]
 * @returns {ReturnType<typeof normalizeIssuer>[] | null} null when not configured
 */
export function loadAgentIssuers({ path, env = process.env } = {}) {
  const effective = path || env[AGENT_ISSUERS_ENV] || null;
  if (!effective) return null;
  const resolved = resolve(effective);
  let parsed;
  try {
    parsed = JSON.parse(readFileSync(resolved, 'utf8'));
  } catch (error) {
    throw new Error(`Unable to load agent issuers JSON from ${resolved}: ${error.message}`);
  }
  return parseAgentIssuers(parsed);
}

/**
 * Validate an already-parsed issuer document.
 * @param {unknown} document
 */
export function parseAgentIssuers(document) {
  if (!isPlainObject(document) || !Array.isArray(document.issuers)) {
    throw new Error('Agent issuers JSON must be an object with an "issuers" array.');
  }
  if (document.issuers.length === 0) {
    throw new Error('Agent issuers JSON lists no issuers.');
  }
  const issuers = document.issuers.map(normalizeIssuer);
  for (const key of ['name', 'issuer']) {
    const seen = new Set();
    for (const issuer of issuers) {
      if (seen.has(issuer[key])) throw new Error(`Duplicate agent issuer ${key}: ${issuer[key]}`);
      seen.add(issuer[key]);
    }
  }
  return issuers;
}

/** Verification failure. `reason` is a stable machine code; nothing else leaves the server. */
export class AgentTokenError extends Error {
  /** @param {string} reason */
  constructor(reason) {
    super(`agent token rejected: ${reason}`);
    this.name = 'AgentTokenError';
    this.reason = reason;
  }
}

function fail(reason) {
  throw new AgentTokenError(reason);
}

/**
 * Build the per-request identity resolver.
 *
 * @param {ReturnType<typeof normalizeIssuer>[]} issuers
 * @param {object} [options]
 * @param {(issuer: object) => Parameters<typeof jwtVerify>[1]} [options.keyResolverFor]
 *   Injectable key source (tests). Defaults to a cached remote JWKS per issuer.
 * @param {() => Date} [options.now]
 * @param {number} [options.clockToleranceSeconds]
 */
export function createAgentIdentityResolver(issuers, options = {}) {
  const now = options.now ?? (() => new Date());
  const tolerance = options.clockToleranceSeconds ?? DEFAULT_CLOCK_TOLERANCE_SECONDS;
  const keyResolverFor =
    options.keyResolverFor ??
    ((issuer) =>
      createRemoteJWKSet(issuer.jwksUrl, {
        cacheMaxAge: JWKS_CACHE_MS,
        timeoutDuration: 5000,
      }));
  const byIssuer = new Map(
    issuers.map((issuer) => [issuer.issuer, { issuer, keys: keyResolverFor(issuer) }]),
  );
  const headerNames = [...new Set(issuers.flatMap((issuer) => issuer.headers))];

  /**
   * Pull a presented agent token off the request, or null when none is present.
   * Two identity headers carrying different tokens is ambiguous and rejected.
   * @param {{ headers: Record<string, string | string[] | undefined> }} req
   * @returns {{ token: string, header: string } | null}
   */
  function extract(req) {
    let found = null;
    for (const header of headerNames) {
      const value = req.headers[header];
      if (value === undefined) continue;
      if (typeof value !== 'string' || !value.trim()) fail('malformed_header');
      const token = value.trim();
      if (found && found.token !== token) fail('conflicting_headers');
      found ??= { token, header };
    }
    return found;
  }

  /**
   * Verify a token and derive the kernel principal it acts as.
   * @param {string} token
   * @param {string} [header] header the token arrived in
   */
  async function verify(token, header) {
    let unverified;
    try {
      unverified = decodeJwt(token);
    } catch {
      fail('malformed_token');
    }
    // `iss` only selects which configured key set to verify against; it is
    // trusted for nothing until the signature checks out below.
    const entry = typeof unverified.iss === 'string' ? byIssuer.get(unverified.iss) : null;
    if (!entry) fail('unknown_issuer');
    const { issuer, keys } = entry;
    if (header && !issuer.headers.includes(header)) fail('wrong_header_for_issuer');

    let verified;
    try {
      verified = await jwtVerify(token, keys, {
        issuer: issuer.issuer,
        algorithms: issuer.algorithms,
        audience: issuer.audience ?? undefined,
        clockTolerance: tolerance,
        currentDate: now(),
        requiredClaims: ['exp', 'iat', 'sub'],
      });
    } catch (error) {
      const code = error?.code;
      if (code === 'ERR_JWT_EXPIRED') fail('expired');
      if (code === 'ERR_JWT_CLAIM_VALIDATION_FAILED') fail(`claim_${error.claim ?? 'invalid'}`);
      if (code === 'ERR_JWKS_NO_MATCHING_KEY' || code === 'ERR_JWS_SIGNATURE_VERIFICATION_FAILED') {
        fail('bad_signature');
      }
      if (code === 'ERR_JWKS_TIMEOUT' || code === 'ERR_JOSE_GENERIC') fail('keys_unavailable');
      fail('invalid_token');
    }
    const { payload, protectedHeader } = verified;

    const typ = typeof protectedHeader.typ === 'string' ? protectedHeader.typ.toLowerCase() : '';
    if (!issuer.tokenTypes.includes(typ)) fail('wrong_token_type');
    if (issuer.env && payload.env !== issuer.env) fail('wrong_environment');

    const nowSeconds = Math.floor(now().getTime() / 1000);
    if (typeof payload.iat !== 'number' || payload.iat > nowSeconds + tolerance) {
      fail('issued_in_future');
    }
    if (issuer.maxLifetime !== null && payload.exp - payload.iat > issuer.maxLifetime) {
      fail('lifetime_too_long');
    }
    if (issuer.sellerDomain && payload.sdm !== issuer.sellerDomain) fail('wrong_seller_domain');
    if (issuer.sellerServiceId && payload.ssi !== issuer.sellerServiceId) {
      fail('wrong_seller_service');
    }

    const agentId = payload.sub;
    if (typeof agentId !== 'string' || !SAFE_ID.test(agentId)) fail('bad_subject');
    const aid = payload.aid;
    const hid = payload.hid;
    if (!isPlainObject(aid) || !isPlainObject(hid)) fail('missing_identity_claims');
    if (aid.id !== agentId) fail('subject_mismatch');
    if (typeof hid.email !== 'string' || !hid.email.trim()) fail('missing_human_identity');
    if (issuer.requireVerifiedHuman && hid.verified !== true) fail('human_not_verified');
    if (issuer.allowedAgentIds.length > 0 && !issuer.allowedAgentIds.includes(agentId)) {
      fail('agent_not_allowed');
    }

    // The delegating human is recorded as a digest: principal ids end up in
    // receipts and the audit chain, which are not the place for an email.
    const humanDigest = createHash('sha256')
      .update(`${issuer.issuer}\n${hid.email.trim().toLowerCase()}`, 'utf8')
      .digest('hex')
      .slice(0, 32);

    return {
      issuer: issuer.name,
      agentId,
      tokenId: typeof payload.jti === 'string' ? payload.jti : null,
      tokenType: typ,
      expiresAt: payload.exp,
      humanVerified: hid.verified === true,
      principal: {
        id: `agent:${issuer.name}:${agentId}`,
        kind: 'agent',
        tenant_id: issuer.tenantId,
        delegated_by: `user:${issuer.name}:${humanDigest}`,
        capabilities: [...issuer.capabilities],
      },
      // Tool surface for this request: governed writes the agent holds a
      // capability for, plus the read tools the operator listed.
      toolScope: [...issuer.capabilities, ...issuer.readTools],
    };
  }

  return { extract, verify, headerNames, issuerNames: issuers.map((issuer) => issuer.name) };
}

/**
 * Write the 401 for a rejected agent token (JSON-RPC shaped, like the key guard).
 * @param {import('node:http').ServerResponse} res
 * @param {string} reason
 */
export function writeAgentTokenRejection(res, reason) {
  res.writeHead(401, {
    'Content-Type': 'application/json',
    'WWW-Authenticate': `Bearer realm="stateset-mcp", error="invalid_token", error_description="${reason}"`,
  });
  res.end(
    JSON.stringify({
      jsonrpc: '2.0',
      id: null,
      error: { code: -32001, message: `Unauthorized: agent token rejected (${reason})` },
    }),
  );
}
