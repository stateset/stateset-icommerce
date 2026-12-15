/**
 * HTTP Security & DoS Hardening primitives for `stateset-mcp-http`.
 *
 * Pure, zero-dependency guards:
 *   - Standard security headers (`Cache-Control: no-store`, `Pragma: no-cache`,
 *     `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`).
 *   - Bounded-memory sliding-window rate limiter returning 429 + Retry-After
 *     with JSON-RPC error `-32029`.
 *   - Request body-size guard returning 413 Payload Too Large with JSON-RPC
 *     error `-32013` before oversized bodies reach the MCP SDK.
 *   - OAuth 2.0 scope attenuation helper (`poppy:read` vs `poppy:write`).
 */

export const HTTP_SECURITY_HEADERS = Object.freeze({
  'X-Content-Type-Options': 'nosniff',
  'X-Frame-Options': 'DENY',
  'Cache-Control': 'no-store',
  Pragma: 'no-cache',
});

export const DEFAULT_MAX_BODY_BYTES = 1024 * 1024; // 1 MiB
export const DEFAULT_RATE_LIMIT_RPM = 600;
const MAX_TRACKED_CLIENTS = 10_000;

/**
 * Return true iff a verified OAuth access token's scopes grant write access.
 * Fails closed: missing or read-only scopes attenuate the request to preview-only.
 *
 * @param {string[]|null|undefined} scopes
 * @returns {boolean}
 */
export function oauthTokenAllowsWrite(scopes) {
  if (!Array.isArray(scopes)) return false;
  return scopes.includes('poppy:write') || scopes.includes('mcp:write') || scopes.includes('write');
}

/**
 * Parse a non-negative integer CLI option, rejecting garbage strings like "100abc".
 *
 * @param {string|number|undefined} raw
 * @param {number} defaultValue
 * @param {string} flagName
 * @returns {number}
 */
export function parseNonNegativeIntOption(raw, defaultValue, flagName) {
  if (raw === undefined || raw === null || raw === '') return defaultValue;
  const text = String(raw).trim();
  if (!/^\d+$/.test(text)) {
    throw new Error(`${flagName} must be a non-negative integer (got "${raw}")`);
  }
  const value = Number.parseInt(text, 10);
  if (!Number.isSafeInteger(value) || value < 0) {
    throw new Error(`${flagName} must be a valid non-negative integer`);
  }
  return value;
}

/**
 * Create a bounded-memory sliding-window rate limiter for `/mcp`.
 * When `maxRequestsPerMinute === 0`, rate limiting is disabled (`null` guard).
 *
 * @param {{ maxRequestsPerMinute?: number, windowMs?: number, now?: () => number }} [opts]
 */
export function createRateLimiter({
  maxRequestsPerMinute = DEFAULT_RATE_LIMIT_RPM,
  windowMs = 60_000,
  now = () => Date.now(),
} = {}) {
  if (!maxRequestsPerMinute || maxRequestsPerMinute <= 0) return null;

  /** @type {Map<string, number[]>} */
  const buckets = new Map();

  function check(clientKey) {
    const ts = now();
    const cutoff = ts - windowMs;
    let stamps = buckets.get(clientKey);
    if (stamps) {
      let firstValid = 0;
      while (firstValid < stamps.length && stamps[firstValid] <= cutoff) {
        firstValid += 1;
      }
      if (firstValid > 0) stamps = stamps.slice(firstValid);
    } else {
      stamps = [];
    }

    if (stamps.length >= maxRequestsPerMinute) {
      buckets.set(clientKey, stamps);
      const oldest = stamps[0];
      const retryAfterSeconds = Math.max(1, Math.ceil((oldest + windowMs - ts) / 1000));
      return {
        allowed: false,
        limit: maxRequestsPerMinute,
        remaining: 0,
        retryAfterSeconds,
      };
    }

    stamps.push(ts);
    buckets.set(clientKey, stamps);

    // Prevent unbounded memory growth under randomized client keys / IP floods.
    if (buckets.size > MAX_TRACKED_CLIENTS) {
      for (const [key, list] of buckets) {
        if (list.length === 0 || list[list.length - 1] <= cutoff) {
          buckets.delete(key);
        }
        if (buckets.size <= MAX_TRACKED_CLIENTS) break;
      }
      if (buckets.size > MAX_TRACKED_CLIENTS) {
        const oldestKey = buckets.keys().next().value;
        if (oldestKey !== undefined) buckets.delete(oldestKey);
      }
    }

    return {
      allowed: true,
      limit: maxRequestsPerMinute,
      remaining: Math.max(0, maxRequestsPerMinute - stamps.length),
      retryAfterSeconds: 0,
    };
  }

  function guard(clientKey, res) {
    const verdict = check(clientKey);
    res.setHeader?.('X-RateLimit-Limit', String(verdict.limit));
    res.setHeader?.('X-RateLimit-Remaining', String(verdict.remaining));
    if (verdict.allowed) return true;
    res.writeHead(429, {
      'Content-Type': 'application/json',
      'Retry-After': String(verdict.retryAfterSeconds),
      ...HTTP_SECURITY_HEADERS,
    });
    res.end(
      JSON.stringify({
        jsonrpc: '2.0',
        id: null,
        error: {
          code: -32029,
          message: `Rate limit exceeded (${verdict.limit} requests/min). Retry after ${verdict.retryAfterSeconds}s.`,
        },
      }),
    );
    return false;
  }

  return { check, guard };
}

/**
 * Reject requests whose declared `Content-Length` exceeds `maxBytes`.
 * When `maxBytes === 0`, body size limiting is disabled.
 *
 * @param {number} maxBytes
 */
export function createContentLengthGuard(maxBytes = DEFAULT_MAX_BODY_BYTES) {
  if (!maxBytes || maxBytes <= 0) return () => true;

  return function checkContentLength(req, res) {
    const raw = req.headers?.['content-length'];
    if (raw === undefined) return true;
    const len = Number(raw);
    if (!Number.isFinite(len) || len < 0) {
      res.writeHead(400, { 'Content-Type': 'application/json', ...HTTP_SECURITY_HEADERS });
      res.end(
        JSON.stringify({
          jsonrpc: '2.0',
          id: null,
          error: { code: -32600, message: 'Invalid Content-Length header' },
        }),
      );
      return false;
    }
    if (len > maxBytes) {
      res.writeHead(413, { 'Content-Type': 'application/json', ...HTTP_SECURITY_HEADERS });
      res.end(
        JSON.stringify({
          jsonrpc: '2.0',
          id: null,
          error: {
            code: -32013,
            message: `Request body too large (${len} bytes exceeds limit of ${maxBytes} bytes)`,
          },
        }),
      );
      return false;
    }
    return true;
  };
}
