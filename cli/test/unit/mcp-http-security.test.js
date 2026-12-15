import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  HTTP_SECURITY_HEADERS,
  createContentLengthGuard,
  createRateLimiter,
  oauthTokenAllowsWrite,
  parseNonNegativeIntOption,
} from '../../src/mcp/http-security.js';

function makeMockRes() {
  const headers = {};
  let status = null;
  let body = '';
  return {
    headers,
    get status() {
      return status;
    },
    get body() {
      return body;
    },
    setHeader(k, v) {
      headers[k.toLowerCase()] = v;
    },
    writeHead(code, hdrs = {}) {
      status = code;
      for (const [k, v] of Object.entries(hdrs)) headers[k.toLowerCase()] = v;
    },
    end(chunk = '') {
      body += chunk;
    },
  };
}

describe('mcp http security hardening', () => {
  it('enforces OAuth scope attenuation (fail-closed for read-only tokens)', () => {
    assert.equal(oauthTokenAllowsWrite(['poppy:read']), false);
    assert.equal(oauthTokenAllowsWrite([]), false);
    assert.equal(oauthTokenAllowsWrite(null), false);
    assert.equal(oauthTokenAllowsWrite(['poppy:read', 'poppy:write']), true);
    assert.equal(oauthTokenAllowsWrite(['mcp:write']), true);
  });

  it('rejects oversized Content-Length with 413 Payload Too Large and security headers', () => {
    const guard = createContentLengthGuard(1024);
    const okRes = makeMockRes();
    assert.equal(guard({ headers: { 'content-length': '512' } }, okRes), true);

    const bigRes = makeMockRes();
    assert.equal(guard({ headers: { 'content-length': '2048' } }, bigRes), false);
    assert.equal(bigRes.status, 413);
    assert.equal(bigRes.headers['x-content-type-options'], HTTP_SECURITY_HEADERS['X-Content-Type-Options']);
    assert.equal(bigRes.headers['cache-control'], 'no-store');
    assert.equal(JSON.parse(bigRes.body).error.code, -32013);
  });

  it('enforces sliding-window per-client rate limiting with 429 + Retry-After', () => {
    let now = 1_000_000;
    const limiter = createRateLimiter({ maxRequestsPerMinute: 2, windowMs: 60_000, now: () => now });

    const r1 = makeMockRes();
    assert.equal(limiter.guard('client-a', r1), true);
    assert.equal(r1.headers['x-ratelimit-remaining'], '1');

    const r2 = makeMockRes();
    assert.equal(limiter.guard('client-a', r2), true);
    assert.equal(r2.headers['x-ratelimit-remaining'], '0');

    // 3rd request within window is blocked with 429 + Retry-After
    const r3 = makeMockRes();
    assert.equal(limiter.guard('client-a', r3), false);
    assert.equal(r3.status, 429);
    assert.ok(Number(r3.headers['retry-after']) >= 1);
    assert.equal(JSON.parse(r3.body).error.code, -32029);

    // Separate client is unaffected
    const other = makeMockRes();
    assert.equal(limiter.guard('client-b', other), true);

    // After window elapses, client-a is allowed again
    now += 61_000;
    const r4 = makeMockRes();
    assert.equal(limiter.guard('client-a', r4), true);
  });

  it('parses non-negative integer CLI options strictly', () => {
    assert.equal(parseNonNegativeIntOption(undefined, 600, '--rate-limit-rpm'), 600);
    assert.equal(parseNonNegativeIntOption('0', 600, '--rate-limit-rpm'), 0);
    assert.equal(parseNonNegativeIntOption('120', 600, '--rate-limit-rpm'), 120);
    assert.throws(() => parseNonNegativeIntOption('120abc', 600, '--rate-limit-rpm'));
    assert.throws(() => parseNonNegativeIntOption('-5', 600, '--rate-limit-rpm'));
  });
});
