import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { generateKeyPairSync, sign } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { createMuseConnector } from '../../src/connectors/muse.js';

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
      jti: `jti-${Date.now()}-${Math.random().toString(16).slice(2)}`,
      htm: method,
      htu: url,
      iat: Math.floor(Date.now() / 1000),
    }),
  );
  const sig = sign(null, Buffer.from(`${header}.${payload}`, 'utf8'), privateKey);
  return `${header}.${payload}.${b64u(sig)}`;
}

describe('Poppy v1.0 discovery across Meta Muse connector & Instinct Streamable HTTP MCP', () => {
  it('serves /.well-known/poppy.json, RFC 9728 OAuth metadata, and enforces DPoP on stateset-muse', async () => {
    const toolkit = createEmbeddedAgentToolkit({ dbPath: ':memory:' });
    const apiKey = 'muse_test_key_0123456789abcdef';
    const srv = createServer();
    await new Promise((resolve) => srv.listen(0, '127.0.0.1', resolve));
    const { port } = srv.address();
    const origin = `http://127.0.0.1:${port}`;

    const connector = createMuseConnector({
      toolkit,
      apiKeys: [apiKey],
      publicUrl: origin,
      storeName: 'StateSet Coffee Roasters',
      mcpUrl: 'https://mcp.coffee.example/mcp',
      oauthIssuer: 'https://auth.coffee.example',
      requireDpop: true,
    });
    srv.on('request', connector.handler);

    try {
      const poppy = await fetch(`${origin}/.well-known/poppy.json`).then((r) => r.json());
      assert.equal(poppy.protocol_version, '1.0');
      assert.equal(poppy.organization.name, 'StateSet Coffee Roasters');
      assert.equal(poppy.auth.issuer, 'https://auth.coffee.example');
      assert.equal(poppy.apis.length, 2);
      assert.equal(poppy.apis[0].type, 'openapi');
      assert.equal(poppy.apis[1].type, 'mcp');
      assert.equal(poppy.apis[1].url, 'https://mcp.coffee.example/mcp');

      const oauthMeta = await fetch(`${origin}/.well-known/oauth-protected-resource`).then((r) =>
        r.json(),
      );
      assert.deepEqual(oauthMeta.authorization_servers, ['https://auth.coffee.example']);

      // Missing DPoP rejected with 401 when requireDpop is true
      const noDpop = await fetch(`${origin}/v1/tools/list_products`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${apiKey}`,
          'content-type': 'application/json',
        },
        body: '{}',
      });
      assert.equal(noDpop.status, 401);

      // Valid EdDSA DPoP + Poppy-Session succeeds
      const kp = generateKeyPairSync('ed25519');
      const dpop = makeEdDpop(
        kp.privateKey,
        kp.publicKey.export({ format: 'jwk' }),
        'POST',
        `${origin}/v1/tools/list_products`,
      );
      const okRes = await fetch(`${origin}/v1/tools/list_products`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${apiKey}`,
          'content-type': 'application/json',
          'poppy-session': 'poppy-sess-muse-123456',
          dpop,
        },
        body: '{}',
      });
      assert.equal(okRes.status, 200);
    } finally {
      await new Promise((resolve) => srv.close(resolve));
      connector.close();
      toolkit.close();
    }
  });

  it('serves /.well-known/poppy.json and RFC 9728 metadata from stateset-mcp-http for Instinct & Muse', async () => {
    const port = 49290;
    const child = spawn(
      process.execPath,
      [
        MCP_HTTP_BIN,
        '--host',
        '127.0.0.1',
        '--port',
        String(port),
        '--no-seed',
        '--store-name',
        'Instinct Storefront',
        '--oauth-issuer',
        'https://auth.instinct-store.example',
      ],
      { stdio: ['ignore', 'pipe', 'pipe'] },
    );

    const origin = `http://127.0.0.1:${port}`;
    try {
      let ready = false;
      for (let i = 0; i < 60; i += 1) {
        try {
          const r = await fetch(`${origin}/health`);
          if (r.ok) {
            ready = true;
            break;
          }
        } catch {
          // retry until listening
        }
        await new Promise((r) => setTimeout(r, 100));
      }
      assert.equal(ready, true, 'stateset-mcp-http should boot cleanly');

      const poppy = await fetch(`${origin}/.well-known/poppy.json`).then((r) => r.json());
      assert.equal(poppy.protocol_version, '1.0');
      assert.equal(poppy.organization.name, 'Instinct Storefront');
      assert.equal(poppy.apis[0].type, 'mcp');
      assert.equal(poppy.apis[0].url, `${origin}/mcp`);

      const oauthMeta = await fetch(`${origin}/.well-known/oauth-protected-resource`).then((r) =>
        r.json(),
      );
      assert.equal(oauthMeta.resource, `${origin}/mcp`);
      assert.deepEqual(oauthMeta.authorization_servers, ['https://auth.instinct-store.example']);
    } finally {
      child.kill('SIGTERM');
    }
  });
});
