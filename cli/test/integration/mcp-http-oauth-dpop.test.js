import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { computePkceS256Challenge } from '../../src/connectors/oauth-broker.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MCP_HTTP_BIN = path.resolve(__dirname, '../../bin/stateset-mcp-http.js');

function b64u(input) {
  return Buffer.from(input)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}

function makeEdDpop(privateKey, publicJwk, method, url) {
  const header = b64u(JSON.stringify({ typ: 'dpop+jwt', alg: 'EdDSA', jwk: publicJwk }));
  const payload = b64u(
    JSON.stringify({
      jti: `jti-${randomBytes(8).toString('hex')}`,
      htm: method,
      htu: url,
      iat: Math.floor(Date.now() / 1000),
    }),
  );
  const sig = sign(null, Buffer.from(`${header}.${payload}`, 'utf8'), privateKey);
  return `${header}.${payload}.${b64u(sig)}`;
}

describe('stateset-mcp-http embedded OAuth 2.0 PKCE + DPoP authorization (Instinct & Muse)', () => {
  it('completes RFC 9728 discovery, browser consent, PKCE+DPoP token exchange, MCP tool call, stolen-token refusal, and revocation', async () => {
    const port = 49350 + Math.floor(Math.random() * 200);
    const origin = `http://127.0.0.1:${port}`;
    const operatorKey = `op_mcp_${randomBytes(16).toString('hex')}`;

    const proc = spawn(
      process.execPath,
      [
        MCP_HTTP_BIN,
        '--host',
        '127.0.0.1',
        '--port',
        String(port),
        '--no-seed',
        '--store-name',
        'Instinct OAuth MCP Store',
        '--api-key',
        operatorKey,
        '--enable-oauth',
        '--require-dpop',
      ],
      { stdio: ['ignore', 'pipe', 'pipe'] },
    );

    let stderrBuf = '';
    proc.stderr?.on('data', (chunk) => {
      stderrBuf += chunk.toString('utf8');
    });

    try {
      let ready = false;
      for (let i = 0; i < 150; i += 1) {
        try {
          const r = await fetch(`${origin}/health`);
          if (r.ok) {
            ready = true;
            break;
          }
        } catch {
          // retry
        }
        await new Promise((r) => setTimeout(r, 100));
      }
      assert.equal(ready, true, `stateset-mcp-http should start cleanly; stderr=${stderrBuf}`);

      // 1. Unauthenticated /mcp returns 401 with RFC 9728 resource_metadata challenge
      const unauth = await fetch(`${origin}/mcp`, { method: 'POST', body: '{}' });
      assert.equal(unauth.status, 401);
      assert.match(unauth.headers.get('www-authenticate') || '', /resource_metadata=/);

      // 2. Discover Poppy v1.0 + RFC 9728 + RFC 8414 + JWKS
      const poppy = await fetch(`${origin}/.well-known/poppy.json`).then((r) => r.json());
      assert.equal(poppy.auth.issuer, origin);
      const pr = await fetch(`${origin}/.well-known/oauth-protected-resource`).then((r) =>
        r.json(),
      );
      assert.equal(pr.resource, `${origin}/mcp`);
      const asMeta = await fetch(`${origin}/.well-known/oauth-authorization-server`).then((r) =>
        r.json(),
      );
      assert.equal(asMeta.authorization_endpoint, `${origin}/oauth/authorize`);
      const jwks = await fetch(`${origin}/.well-known/jwks.json`).then((r) => r.json());
      assert.equal(jwks.keys.length, 1);

      // 3. Complete browser consent flow -> 302 ?code=
      const verifier = randomBytes(32).toString('hex');
      const challenge = computePkceS256Challenge(verifier);
      const authQuery = new URLSearchParams({
        response_type: 'code',
        client_id: 'instinct-agent',
        redirect_uri: 'https://app.instinct.com/oauth/callback',
        code_challenge: challenge,
        code_challenge_method: 'S256',
        scope: 'poppy:read',
        state: 'instinct-77',
      });
      const consentHtml = await fetch(`${origin}/oauth/authorize?${authQuery}`).then((r) =>
        r.text(),
      );
      const csrf = /name="csrf_token" value="([^"]+)"/.exec(consentHtml)?.[1];
      assert.ok(csrf);

      const approve = await fetch(`${origin}/oauth/authorize`, {
        method: 'POST',
        redirect: 'manual',
        headers: { 'content-type': 'application/x-www-form-urlencoded' },
        body: new URLSearchParams({
          csrf_token: csrf,
          decision: 'approve',
          operator_key: operatorKey,
        }),
      });
      assert.equal(approve.status, 302);
      const loc = new URL(approve.headers.get('location'));
      assert.equal(loc.searchParams.get('state'), 'instinct-77');
      const code = loc.searchParams.get('code');
      assert.ok(code);

      // 4. Exchange code + PKCE + EdDSA DPoP at /oauth/token
      const agentKp = generateKeyPairSync('ed25519');
      const agentJwk = agentKp.publicKey.export({ format: 'jwk' });
      const tokenRes = await fetch(`${origin}/oauth/token`, {
        method: 'POST',
        headers: {
          'content-type': 'application/x-www-form-urlencoded',
          dpop: makeEdDpop(agentKp.privateKey, agentJwk, 'POST', `${origin}/oauth/token`),
        },
        body: new URLSearchParams({
          grant_type: 'authorization_code',
          code,
          client_id: 'instinct-agent',
          redirect_uri: 'https://app.instinct.com/oauth/callback',
          code_verifier: verifier,
        }),
      });
      assert.equal(tokenRes.headers.get('cache-control'), 'no-store');
      assert.equal(tokenRes.headers.get('x-content-type-options'), 'nosniff');
      const tokenBody = await tokenRes.json();
      assert.equal(tokenBody.token_type, 'DPoP');

      // 5. Call POST /mcp with DPoP-bound OAuth JWT -> 200
      const mcpReqBody = JSON.stringify({
        jsonrpc: '2.0',
        id: 1,
        method: 'tools/list',
        params: {
          _meta: {
            'io.modelcontextprotocol/protocolVersion': '2026-07-28',
            'io.modelcontextprotocol/clientInfo': { name: 'instinct-agent', version: '1.0' },
            'io.modelcontextprotocol/clientCapabilities': {},
          },
        },
      });
      const mcpOk = await fetch(`${origin}/mcp`, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${tokenBody.access_token}`,
          dpop: makeEdDpop(agentKp.privateKey, agentJwk, 'POST', `${origin}/mcp`),
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          'mcp-protocol-version': '2026-07-28',
          'mcp-method': 'tools/list',
        },
        body: mcpReqBody,
      });
      assert.equal(mcpOk.status, 200);
      assert.equal(mcpOk.headers.get('x-content-type-options'), 'nosniff');
      assert.match(await mcpOk.text(), /list_products/);

      // 5b. Read-only OAuth token (`poppy:read`) is attenuated to preview-only on a write-enabled server
      const writeAttemptBody = JSON.stringify({
        jsonrpc: '2.0',
        id: 2,
        method: 'tools/call',
        params: {
          name: 'create_customer',
          arguments: { email: 'readonly-probe@example.com', firstName: 'Read', lastName: 'Only' },
          _meta: {
            'io.modelcontextprotocol/protocolVersion': '2026-07-28',
            'io.modelcontextprotocol/clientInfo': { name: 'instinct-agent', version: '1.0' },
            'io.modelcontextprotocol/clientCapabilities': {},
          },
        },
      });
      const writeAttempt = await fetch(`${origin}/mcp`, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${tokenBody.access_token}`,
          dpop: makeEdDpop(agentKp.privateKey, agentJwk, 'POST', `${origin}/mcp`),
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          'mcp-protocol-version': '2026-07-28',
          'mcp-method': 'tools/call',
          'mcp-name': 'create_customer',
        },
        body: writeAttemptBody,
      });
      assert.equal(writeAttempt.status, 200);
      const writeText = await writeAttempt.text();
      assert.match(writeText, /"preview":\s*true|requires --apply/i);

      // 5c. Oversized /mcp body (>1 MiB default) rejected with 413 Payload Too Large
      const oversized = await fetch(`${origin}/mcp`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
        },
        body: 'x'.repeat(1024 * 1024 + 128),
      });
      assert.equal(oversized.status, 413);

      // 6. Stolen-token replay with another key -> 401
      const attackerKp = generateKeyPairSync('ed25519');
      const stolen = await fetch(`${origin}/mcp`, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${tokenBody.access_token}`,
          dpop: makeEdDpop(
            attackerKp.privateKey,
            attackerKp.publicKey.export({ format: 'jwk' }),
            'POST',
            `${origin}/mcp`,
          ),
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          'mcp-protocol-version': '2026-07-28',
          'mcp-method': 'tools/list',
        },
        body: mcpReqBody,
      });
      assert.equal(stolen.status, 401);

      // 7. Revoke token -> subsequent /mcp rejected with 401
      await fetch(`${origin}/oauth/revoke`, {
        method: 'POST',
        headers: { 'content-type': 'application/x-www-form-urlencoded' },
        body: new URLSearchParams({ token: tokenBody.access_token }),
      });
      const postRevoke = await fetch(`${origin}/mcp`, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${tokenBody.access_token}`,
          dpop: makeEdDpop(agentKp.privateKey, agentJwk, 'POST', `${origin}/mcp`),
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          'mcp-protocol-version': '2026-07-28',
          'mcp-method': 'tools/list',
        },
        body: mcpReqBody,
      });
      assert.equal(postRevoke.status, 401);
    } finally {
      proc.kill('SIGTERM');
    }
  });
});
