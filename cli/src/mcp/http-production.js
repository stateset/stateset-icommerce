/**
 * Production runtime primitives for `stateset-mcp-http`:
 *  - External OAuth 2.1 / JWT Bearer verification (HS256, RS256, EdDSA)
 *  - Trusted-proxy client IP extraction (right-to-left X-Forwarded-For walk)
 *  - W3C Trace Context (`traceparent`) + `X-Request-Id` correlation
 *  - Bounded Prometheus `/metrics` registry (0.0.4 text format, label-escaped)
 *  - In-flight concurrency backpressure gate
 *  - Structured JSON access logging (never logs raw credentials)
 */
import { createHmac, createPublicKey, randomBytes, timingSafeEqual, verify } from 'node:crypto';

const TRACEPARENT_RE = /^00-([0-9a-f]{32})-([0-9a-f]{16})-([0-9a-f]{2})$/;
const REQUEST_ID_RE = /^[A-Za-z0-9._:-]{1,128}$/;
const KNOWN_ROUTES = new Set([
  '/mcp',
  '/health',
  '/live',
  '/ready',
  '/metrics',
  '/.well-known/poppy.json',
  '/.well-known/oauth-protected-resource',
  '/.well-known/oauth-authorization-server',
  '/.well-known/jwks.json',
  '/oauth/authorize',
  '/oauth/token',
  '/oauth/revoke',
]);
const ALLOWED_METHODS = new Set(['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS']);
const DURATION_BUCKETS = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2.5, 5];

function base64UrlDecode(str) {
  if (typeof str !== 'string' || !/^[A-Za-z0-9_-]+$/.test(str)) {
    throw new Error('Malformed base64url segment');
  }
  const pad = str.length % 4 === 0 ? '' : '='.repeat(4 - (str.length % 4));
  return Buffer.from(str.replace(/-/g, '+').replace(/_/g, '/') + pad, 'base64');
}

function escapePromLabel(value) {
  return String(value ?? '')
    .slice(0, 128)
    .replace(/\\/g, '\\\\')
    .replace(/"/g, '\\"')
    .replace(/\n/g, '\\n')
    .replace(/\r/g, '\\r');
}

function normalizeIp(ip) {
  const s = String(ip ?? '')
    .trim()
    .toLowerCase();
  if (s.startsWith('::ffff:')) return s.slice(7);
  return s;
}

/**
 * Resolve client IP without trusting spoofed leftmost X-Forwarded-For hops.
 */
export function resolveClientIp(req, trustedProxies = []) {
  const peer = normalizeIp(req?.socket?.remoteAddress || 'unknown');
  if (!trustedProxies || trustedProxies.length === 0) {
    return peer;
  }
  const trusted = new Set(trustedProxies.map(normalizeIp).filter(Boolean));
  if (!trusted.has(peer)) {
    return peer;
  }
  const xff = req?.headers?.['x-forwarded-for'];
  const rawList = Array.isArray(xff) ? xff.join(',') : String(xff || '');
  if (!rawList.trim()) {
    return peer;
  }
  const hops = rawList.split(',').map(normalizeIp).filter(Boolean);
  for (let i = hops.length - 1; i >= 0; i--) {
    if (!trusted.has(hops[i])) {
      return hops[i];
    }
  }
  return hops[0] || peer;
}

/**
 * Extract or generate W3C traceparent and X-Request-Id correlation context.
 */
export function extractTraceContext(req) {
  const rawReqId =
    typeof req?.headers?.['x-request-id'] === 'string' ? req.headers['x-request-id'].trim() : '';
  const requestId = REQUEST_ID_RE.test(rawReqId)
    ? rawReqId
    : `mcp_${randomBytes(12).toString('hex')}`;

  const rawTp =
    typeof req?.headers?.traceparent === 'string'
      ? req.headers.traceparent.trim().toLowerCase()
      : '';
  const match = TRACEPARENT_RE.exec(rawTp);
  const traceId = match && !/^0+$/.test(match[1]) ? match[1] : randomBytes(16).toString('hex');
  const parentSpanId = match && !/^0+$/.test(match[2]) ? match[2] : null;
  const flags = match ? match[3] : '01';
  const spanId = randomBytes(8).toString('hex');
  const traceparent = `00-${traceId}-${spanId}-${flags}`;

  return { requestId, traceId, spanId, parentSpanId, traceparent };
}

/**
 * Verify an external OAuth 2.1 / JWT Bearer token using operator-configured
 * symmetric secret (HS256) or asymmetric public key (RS256 / EdDSA).
 *
 * Strictly enforces algorithm separation (prevents alg=none and HS/RS confusion),
 * exp/nbf checks, issuer, audience, and binds principal identity from verified claims.
 */
export function verifyExternalJwtBearer(
  token,
  {
    jwtSecret = null,
    jwtPublicKey = null,
    issuer = null,
    audience = null,
    nowSec = null,
    clockSkewSec = 30,
  } = {},
) {
  if (typeof token !== 'string' || !token.trim()) {
    return { valid: false, reason: 'missing_token' };
  }
  const parts = token.trim().split('.');
  if (parts.length !== 3) {
    return { valid: false, reason: 'malformed_jwt' };
  }
  let header;
  let payload;
  let signature;
  try {
    header = JSON.parse(base64UrlDecode(parts[0]).toString('utf8'));
    payload = JSON.parse(base64UrlDecode(parts[1]).toString('utf8'));
    signature = base64UrlDecode(parts[2]);
  } catch {
    return { valid: false, reason: 'malformed_jwt' };
  }
  if (!header || typeof header !== 'object' || !payload || typeof payload !== 'object') {
    return { valid: false, reason: 'malformed_jwt' };
  }
  const alg = String(header.alg || '');
  const signingInput = Buffer.from(`${parts[0]}.${parts[1]}`, 'utf8');

  let sigOk = false;
  if (alg === 'HS256') {
    if (!jwtSecret || typeof jwtSecret !== 'string' || jwtSecret.length < 16) {
      return { valid: false, reason: 'unsupported_alg' };
    }
    const expected = createHmac('sha256', jwtSecret).update(signingInput).digest();
    sigOk = signature.length === expected.length && timingSafeEqual(signature, expected);
  } else if (alg === 'RS256' || alg === 'EdDSA') {
    if (!jwtPublicKey) {
      return { valid: false, reason: 'unsupported_alg' };
    }
    try {
      const pub = createPublicKey(jwtPublicKey);
      if (alg === 'EdDSA' && pub.asymmetricKeyType !== 'ed25519') {
        return { valid: false, reason: 'key_type_mismatch' };
      }
      if (alg === 'RS256' && pub.asymmetricKeyType !== 'rsa') {
        return { valid: false, reason: 'key_type_mismatch' };
      }
      sigOk = verify(alg === 'EdDSA' ? null : 'sha256', signingInput, pub, signature);
    } catch {
      sigOk = false;
    }
  } else {
    return { valid: false, reason: 'unsupported_alg' };
  }

  if (!sigOk) {
    return { valid: false, reason: 'invalid_signature' };
  }

  const now = nowSec ?? Math.floor(Date.now() / 1000);
  if (typeof payload.exp !== 'number' || !Number.isFinite(payload.exp)) {
    return { valid: false, reason: 'missing_exp' };
  }
  if (payload.exp + clockSkewSec < now) {
    return { valid: false, reason: 'token_expired' };
  }
  if (payload.nbf !== undefined) {
    if (typeof payload.nbf !== 'number' || payload.nbf - clockSkewSec > now) {
      return { valid: false, reason: 'token_not_yet_valid' };
    }
  }
  if (issuer && payload.iss !== issuer) {
    return { valid: false, reason: 'issuer_mismatch' };
  }
  if (audience) {
    const audList = Array.isArray(payload.aud) ? payload.aud : [payload.aud];
    if (!audList.includes(audience)) {
      return { valid: false, reason: 'audience_mismatch' };
    }
  }
  const subject = typeof payload.sub === 'string' && payload.sub.trim() ? payload.sub.trim() : null;
  if (!subject) {
    return { valid: false, reason: 'missing_subject' };
  }

  const scopes = Array.isArray(payload.scp)
    ? payload.scp.map(String)
    : typeof payload.scope === 'string'
      ? payload.scope.split(/\s+/).filter(Boolean)
      : [];

  return {
    valid: true,
    subject,
    tenantId: typeof payload.tenant_id === 'string' ? payload.tenant_id : null,
    scopes,
    claims: payload,
  };
}

/**
 * Bounded concurrency backpressure gate.
 */
export function createConcurrencyGate(maxInflight = 128) {
  let inflight = 0;
  return {
    get inflight() {
      return inflight;
    },
    get limit() {
      return maxInflight;
    },
    acquire() {
      if (maxInflight > 0 && inflight >= maxInflight) {
        return false;
      }
      inflight += 1;
      return true;
    },
    release() {
      if (inflight > 0) inflight -= 1;
    },
  };
}

/**
 * Bounded Prometheus text-format metrics collector for `stateset-mcp-http`.
 */
export function createMcpHttpMetrics() {
  const requests = new Map(); // `${method}|${route}|${status}` -> count
  const authFailures = new Map(); // reason -> count
  const bucketCounts = new Array(DURATION_BUCKETS.length).fill(0);
  let durationCount = 0;
  let durationSum = 0;
  let rateLimited = 0;
  let backpressureRejected = 0;
  let inflight = 0;

  return {
    incInflight() {
      inflight += 1;
    },
    decInflight() {
      if (inflight > 0) inflight -= 1;
    },
    recordRequest({ method, route, status, durationSec }) {
      const m = ALLOWED_METHODS.has(String(method || '').toUpperCase())
        ? String(method).toUpperCase()
        : 'OTHER';
      const r = KNOWN_ROUTES.has(route) ? route : '__other__';
      const s = Number.isInteger(status) ? String(status) : '500';
      const key = `${m}|${r}|${s}`;
      requests.set(key, (requests.get(key) || 0) + 1);

      if (Number.isFinite(durationSec) && durationSec >= 0) {
        durationCount += 1;
        durationSum += durationSec;
        for (let i = 0; i < DURATION_BUCKETS.length; i++) {
          if (durationSec <= DURATION_BUCKETS[i]) {
            bucketCounts[i] += 1;
          }
        }
      }
    },
    recordAuthFailure(reason = 'unauthorized') {
      const safe = String(reason || 'unauthorized').slice(0, 64);
      if (authFailures.size < 64 || authFailures.has(safe)) {
        authFailures.set(safe, (authFailures.get(safe) || 0) + 1);
      }
    },
    recordRateLimited() {
      rateLimited += 1;
    },
    recordBackpressureRejected() {
      backpressureRejected += 1;
    },
    renderPrometheus() {
      const lines = [
        '# HELP stateset_mcp_http_requests_total Total HTTP requests served by stateset-mcp-http.',
        '# TYPE stateset_mcp_http_requests_total counter',
      ];
      for (const [key, count] of [...requests.entries()].sort()) {
        const [method, route, status] = key.split('|');
        lines.push(
          `stateset_mcp_http_requests_total{method="${escapePromLabel(method)}",route="${escapePromLabel(route)}",status="${escapePromLabel(status)}"} ${count}`,
        );
      }

      lines.push(
        '# HELP stateset_mcp_http_request_duration_seconds Request latency histogram in seconds.',
        '# TYPE stateset_mcp_http_request_duration_seconds histogram',
      );
      for (let i = 0; i < DURATION_BUCKETS.length; i++) {
        lines.push(
          `stateset_mcp_http_request_duration_seconds_bucket{le="${DURATION_BUCKETS[i]}"} ${bucketCounts[i]}`,
        );
      }
      lines.push(
        `stateset_mcp_http_request_duration_seconds_bucket{le="+Inf"} ${durationCount}`,
        `stateset_mcp_http_request_duration_seconds_sum ${durationSum.toFixed(6)}`,
        `stateset_mcp_http_request_duration_seconds_count ${durationCount}`,
        '# HELP stateset_mcp_http_inflight_requests Currently in-flight HTTP requests.',
        '# TYPE stateset_mcp_http_inflight_requests gauge',
        `stateset_mcp_http_inflight_requests ${inflight}`,
        '# HELP stateset_mcp_http_rate_limited_total Total requests rejected with HTTP 429.',
        '# TYPE stateset_mcp_http_rate_limited_total counter',
        `stateset_mcp_http_rate_limited_total ${rateLimited}`,
        '# HELP stateset_mcp_http_backpressure_rejected_total Total requests rejected with HTTP 503 backpressure.',
        '# TYPE stateset_mcp_http_backpressure_rejected_total counter',
        `stateset_mcp_http_backpressure_rejected_total ${backpressureRejected}`,
        '# HELP stateset_mcp_http_auth_failures_total Total authentication failures by reason.',
        '# TYPE stateset_mcp_http_auth_failures_total counter',
      );
      for (const [reason, count] of [...authFailures.entries()].sort()) {
        lines.push(
          `stateset_mcp_http_auth_failures_total{reason="${escapePromLabel(reason)}"} ${count}`,
        );
      }
      return lines.join('\n') + '\n';
    },
  };
}

export function formatStructuredAccessLog({
  requestId,
  traceId,
  spanId,
  method,
  path,
  status,
  durationMs,
  principal = 'anonymous',
}) {
  return JSON.stringify({
    timestamp: new Date().toISOString(),
    level: status >= 500 ? 'error' : status >= 400 ? 'warn' : 'info',
    component: 'stateset-mcp-http',
    requestId,
    traceId,
    spanId,
    method,
    path,
    status,
    durationMs: Number(durationMs.toFixed(2)),
    principal,
  });
}
