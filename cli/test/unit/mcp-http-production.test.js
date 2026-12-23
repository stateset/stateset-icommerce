import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createHmac, generateKeyPairSync, sign } from 'node:crypto';
import { spawn } from 'node:child_process';
import path from 'node:path';

import {
  verifyExternalJwtBearer,
  resolveClientIp,
  extractTraceContext,
  createMcpHttpMetrics,
  createConcurrencyGate,
  formatStructuredAccessLog,
} from '../../src/mcp/http-production.js';

function b64url(obj) {
  return Buffer.from(typeof obj === 'string' ? obj : JSON.stringify(obj), 'utf8').toString(
    'base64url',
  );
}

function signHs256(payload, secret) {
  const header = b64url({ alg: 'HS256', typ: 'JWT' });
  const body = b64url(payload);
  const sig = createHmac('sha256', secret).update(`${header}.${body}`).digest('base64url');
  return `${header}.${body}.${sig}`;
}

function signEdDsa(payload, privateKey) {
  const header = b64url({ alg: 'EdDSA', typ: 'JWT' });
  const body = b64url(payload);
  const sig = sign(null, Buffer.from(`${header}.${body}`, 'utf8'), privateKey).toString(
    'base64url',
  );
  return `${header}.${body}.${sig}`;
}

describe('Initiative #9: Production MCP HTTP (JWT, Trusted Proxies, Traceparent, Metrics, Probes)', () => {
  it('verifies HS256 and EdDSA JWTs, enforces exp/iss/aud, and blocks alg=none or confusion attacks', () => {
    const now = Math.floor(Date.now() / 1000);
    const secret = 'operator-jwt-secret-key-0123456789';
    const token = signHs256(
      {
        sub: 'agent:buyer-1',
        tenant_id: 'tenant:acme',
        iss: 'https://auth.stateset.example',
        aud: 'https://mcp.stateset.example/mcp',
        scope: 'mcp:read poppy:write',
        exp: now + 300,
      },
      secret,
    );
    const ok = verifyExternalJwtBearer(token, {
      jwtSecret: secret,
      issuer: 'https://auth.stateset.example',
      audience: 'https://mcp.stateset.example/mcp',
      nowSec: now,
    });
    assert.equal(ok.valid, true);
    assert.equal(ok.subject, 'agent:buyer-1');
    assert.equal(ok.tenantId, 'tenant:acme');
    assert.deepEqual(ok.scopes, ['mcp:read', 'poppy:write']);

    // Expired token rejected
    const expired = verifyExternalJwtBearer(token, { jwtSecret: secret, nowSec: now + 400 });
    assert.equal(expired.valid, false);
    assert.equal(expired.reason, 'token_expired');

    // alg=none rejected
    const algNone = `${b64url({ alg: 'none' })}.${b64url({ sub: 'evil', exp: now + 300 })}.`;
    assert.equal(verifyExternalJwtBearer(algNone, { jwtSecret: secret, nowSec: now }).valid, false);

    // EdDSA asymmetric verification
    const { publicKey, privateKey } = generateKeyPairSync('ed25519');
    const pubPem = publicKey.export({ type: 'spki', format: 'pem' }).toString();
    const edToken = signEdDsa({ sub: 'agent:ed', scope: 'mcp:read', exp: now + 300 }, privateKey);
    const edOk = verifyExternalJwtBearer(edToken, { jwtPublicKey: pubPem, nowSec: now });
    assert.equal(edOk.valid, true);
    assert.equal(edOk.subject, 'agent:ed');

    // HS256 confusion with public PEM rejected
    const confused = signHs256({ sub: 'evil', exp: now + 300 }, pubPem);
    assert.equal(
      verifyExternalJwtBearer(confused, { jwtPublicKey: pubPem, nowSec: now }).valid,
      false,
    );
  });

  it('extracts client IP safely right-to-left only when immediate peer is a trusted proxy', () => {
    // Untrusted peer cannot spoof X-Forwarded-For
    const spoofed = resolveClientIp(
      {
        socket: { remoteAddress: '203.0.113.5' },
        headers: { 'x-forwarded-for': '1.2.3.4, 5.6.7.8' },
      },
      ['10.0.0.1'],
    );
    assert.equal(spoofed, '203.0.113.5');

    // Trusted proxy chain skips trusted proxy hops from right to left
    const trusted = resolveClientIp(
      {
        socket: { remoteAddress: '::ffff:10.0.0.2' },
        headers: { 'x-forwarded-for': '9.9.9.9, 198.51.100.42, 10.0.0.1' },
      },
      ['10.0.0.1', '10.0.0.2'],
    );
    assert.equal(trusted, '198.51.100.42');
  });

  it('propagates valid W3C traceparent, generates fallback trace/request IDs, and renders Prometheus metrics', () => {
    const incoming = '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01';
    const ctx = extractTraceContext({
      headers: { traceparent: incoming, 'x-request-id': 'req_abc-123' },
    });
    assert.equal(ctx.requestId, 'req_abc-123');
    assert.equal(ctx.traceId, '4bf92f3577b34da6a3ce929d0e0e4736');
    assert.equal(ctx.parentSpanId, '00f067aa0ba902b7');
    assert.match(ctx.traceparent, /^00-4bf92f3577b34da6a3ce929d0e0e4736-[0-9a-f]{16}-01$/);

    const metrics = createMcpHttpMetrics();
    metrics.incInflight();
    metrics.recordRequest({ method: 'POST', route: '/mcp', status: 200, durationSec: 0.042 });
    metrics.recordRequest({
      method: 'GET',
      route: '/evil/\n"inject',
      status: 404,
      durationSec: 0.002,
    });
    metrics.recordAuthFailure('jwt_token_expired');
    metrics.recordRateLimited();
    metrics.recordBackpressureRejected();
    metrics.decInflight();

    const text = metrics.renderPrometheus();
    assert.match(
      text,
      /stateset_mcp_http_requests_total\{method="POST",route="\/mcp",status="200"\} 1/,
    );
    assert.match(text, /route="__other__"/);
    assert.match(text, /stateset_mcp_http_auth_failures_total\{reason="jwt_token_expired"\} 1/);
    assert.match(text, /stateset_mcp_http_rate_limited_total 1/);
    assert.match(text, /stateset_mcp_http_backpressure_rejected_total 1/);

    const gate = createConcurrencyGate(1);
    assert.equal(gate.acquire(), true);
    assert.equal(gate.acquire(), false);
    gate.release();
    assert.equal(gate.acquire(), true);

    const log = JSON.parse(
      formatStructuredAccessLog({
        requestId: ctx.requestId,
        traceId: ctx.traceId,
        spanId: ctx.spanId,
        method: 'POST',
        path: '/mcp',
        status: 200,
        durationMs: 12.345,
        principal: 'jwt:agent:1',
      }),
    );
    assert.equal(log.principal, 'jwt:agent:1');
    assert.equal(log.durationMs, 12.35);
  });

  it('serves /live, /ready, authenticated /metrics, X-Request-Id/traceparent, and JWT auth end-to-end', async () => {
    const bin = path.resolve(import.meta.dirname, '../../bin/stateset-mcp-http.js');
    const jwtSecret = 'integration-jwt-secret-0123456789';
    const child = spawn(
      process.execPath,
      [
        bin,
        '--port',
        '0',
        '--no-seed',
        '--jwt-secret',
        jwtSecret,
        '--jwt-issuer',
        'https://idp.stateset.example',
      ],
      { stdio: ['ignore', 'pipe', 'pipe'] },
    );

    try {
      const baseUrl = await new Promise((resolve, reject) => {
        let stderr = '';
        const timer = setTimeout(
          () => reject(new Error(`Server boot timed out: ${stderr}`)),
          60_000,
        );
        child.stderr.on('data', (chunk) => {
          stderr += chunk.toString('utf8');
          const m = stderr.match(/on (http:\/\/\S+)\/mcp /);
          if (m) {
            clearTimeout(timer);
            resolve(m[1]);
          }
        });
        child.once('exit', (code) => {
          clearTimeout(timer);
          reject(new Error(`Exited early (${code}): ${stderr}`));
        });
      });

      const live = await fetch(`${baseUrl}/live`);
      assert.equal(live.status, 200);
      assert.ok(live.headers.get('x-request-id'));
      assert.match(live.headers.get('traceparent') || '', /^00-[0-9a-f]{32}-[0-9a-f]{16}-01$/);

      const ready = await fetch(`${baseUrl}/ready`);
      assert.equal(ready.status, 200);
      assert.equal((await ready.json()).status, 'ready');

      // /metrics requires auth when JWT auth is enabled
      const unauthMetrics = await fetch(`${baseUrl}/metrics`);
      assert.equal(unauthMetrics.status, 401);

      const now = Math.floor(Date.now() / 1000);
      const jwt = signHs256(
        {
          sub: 'agent:metrics-reader',
          iss: 'https://idp.stateset.example',
          scope: 'mcp:read',
          exp: now + 300,
        },
        jwtSecret,
      );
      const authedMetrics = await fetch(`${baseUrl}/metrics`, {
        headers: { Authorization: `Bearer ${jwt}` },
      });
      assert.equal(authedMetrics.status, 200);
      const prom = await authedMetrics.text();
      assert.match(prom, /stateset_mcp_http_requests_total/);
    } finally {
      child.kill('SIGTERM');
      await new Promise((resolve) => child.once('exit', resolve));
    }
  });
});
