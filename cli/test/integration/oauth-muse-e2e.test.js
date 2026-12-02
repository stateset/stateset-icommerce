import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { createMuseConnector } from '../../src/connectors/muse.js';
import { computePkceS256Challenge, createOAuthBroker } from '../../src/connectors/oauth-broker.js';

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

describe('End-to-end OAuth 2.0 PKCE + DPoP account linking on Meta Muse connector', () => {
  it('completes discovery, PKCE + DPoP token exchange, scoped tool execution, stolen-token refusal, and revocation over HTTP', async () => {
    const toolkit = createEmbeddedAgentToolkit({ dbPath: ':memory:' });
    const srv = createServer();
    await new Promise((resolve) => srv.listen(0, '127.0.0.1', resolve));
    const { port } = srv.address();
    const origin = `http://127.0.0.1:${port}`;

    const oauthBroker = createOAuthBroker({
      issuer: origin,
      audience: origin,
      allowApply: false,
      clients: [
        {
          clientId: 'meta-muse',
          redirectUris: ['https://muse.ai/oauth/callback'],
          allowedScopes: ['poppy:read'],
        },
      ],
    });

    const connector = createMuseConnector({
      toolkit,
      apiKeys: ['fallback_operator_key_0123456789'],
      publicUrl: origin,
      storeName: 'StateSet OAuth Demo Store',
      oauthBroker,
      requireDpop: true,
    });
    srv.on('request', connector.handler);

    try {
      // 1. Discover RFC 8414, RFC 9728, JWKS, and Poppy v1.0
      const asMeta = await fetch(`${origin}/.well-known/oauth-authorization-server`).then((r) =>
        r.json(),
      );
      assert.equal(asMeta.token_endpoint, `${origin}/oauth/token`);
      const jwks = await fetch(`${origin}/.well-known/jwks.json`).then((r) => r.json());
      assert.equal(jwks.keys.length, 1);
      const poppy = await fetch(`${origin}/.well-known/poppy.json`).then((r) => r.json());
      assert.equal(poppy.auth.issuer, origin);

      // 2. Complete real browser consent flow: GET /oauth/authorize -> POST /oauth/authorize -> 302 ?code=
      const verifier = randomBytes(32).toString('hex');
      const challenge = computePkceS256Challenge(verifier);
      const authQuery = new URLSearchParams({
        response_type: 'code',
        client_id: 'meta-muse',
        redirect_uri: 'https://muse.ai/oauth/callback',
        code_challenge: challenge,
        code_challenge_method: 'S256',
        scope: 'poppy:read',
        state: 'state-xyz-99',
      });

      // 2a. Deny decision redirects with error=access_denied
      const denyFormRes = await fetch(`${origin}/oauth/authorize?${authQuery}`);
      assert.equal(denyFormRes.status, 200);
      assert.equal(denyFormRes.headers.get('x-frame-options'), 'DENY');
      const denyHtml = await denyFormRes.text();
      const denyCsrf = /name="csrf_token" value="([^"]+)"/.exec(denyHtml)?.[1];
      assert.ok(denyCsrf, 'expected single-use CSRF token in consent HTML');
      const denyPost = await fetch(`${origin}/oauth/authorize`, {
        method: 'POST',
        redirect: 'manual',
        headers: { 'content-type': 'application/x-www-form-urlencoded' },
        body: new URLSearchParams({ csrf_token: denyCsrf, decision: 'deny' }),
      });
      assert.equal(denyPost.status, 302);
      const denyLoc = new URL(denyPost.headers.get('location'));
      assert.equal(denyLoc.searchParams.get('error'), 'access_denied');
      assert.equal(denyLoc.searchParams.get('state'), 'state-xyz-99');

      // 2b. Approve decision with operator key redirects 302 with single-use PKCE auth code
      const formRes = await fetch(`${origin}/oauth/authorize?${authQuery}`);
      const formHtml = await formRes.text();
      const csrf = /name="csrf_token" value="([^"]+)"/.exec(formHtml)?.[1];
      assert.ok(csrf);
      const approvePost = await fetch(`${origin}/oauth/authorize`, {
        method: 'POST',
        redirect: 'manual',
        headers: { 'content-type': 'application/x-www-form-urlencoded' },
        body: new URLSearchParams({
          csrf_token: csrf,
          decision: 'approve',
          operator_key: 'fallback_operator_key_0123456789',
        }),
      });
      assert.equal(approvePost.status, 302);
      const approveLoc = new URL(approvePost.headers.get('location'));
      assert.equal(approveLoc.searchParams.get('state'), 'state-xyz-99');
      const code = approveLoc.searchParams.get('code');
      assert.ok(code, 'expected authorization code in 302 redirect');

      const agentKey = generateKeyPairSync('ed25519');
      const agentJwk = agentKey.publicKey.export({ format: 'jwk' });
      const tokenUrl = `${origin}/oauth/token`;
      const tokenDpop = makeEdDpop(agentKey.privateKey, agentJwk, 'POST', tokenUrl);

      const tokenRes = await fetch(tokenUrl, {
        method: 'POST',
        headers: {
          'content-type': 'application/x-www-form-urlencoded',
          dpop: tokenDpop,
        },
        body: new URLSearchParams({
          grant_type: 'authorization_code',
          code,
          client_id: 'meta-muse',
          redirect_uri: 'https://muse.ai/oauth/callback',
          code_verifier: verifier,
        }),
      });
      assert.equal(tokenRes.status, 200);
      const tokenBody = await tokenRes.json();
      assert.equal(tokenBody.token_type, 'DPoP');
      const accessToken = tokenBody.access_token;

      // 3. Call read tool with DPoP-bound OAuth token -> 200
      const readUrl = `${origin}/v1/tools/list_products`;
      const readRes = await fetch(readUrl, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${accessToken}`,
          dpop: makeEdDpop(agentKey.privateKey, agentJwk, 'POST', readUrl),
          'content-type': 'application/json',
        },
        body: '{}',
      });
      assert.equal(readRes.status, 200);

      // 4. Stolen-token attack (different Ed25519 key tries to replay accessToken) -> 401
      const attackerKey = generateKeyPairSync('ed25519');
      const stolenRes = await fetch(readUrl, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${accessToken}`,
          dpop: makeEdDpop(
            attackerKey.privateKey,
            attackerKey.publicKey.export({ format: 'jwk' }),
            'POST',
            readUrl,
          ),
          'content-type': 'application/json',
        },
        body: '{}',
      });
      assert.equal(stolenRes.status, 401);

      // 5. Read-only OAuth token calling write tool -> 403 insufficient scope
      const writeUrl = `${origin}/v1/tools/create_product`;
      const writeRes = await fetch(writeUrl, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${accessToken}`,
          dpop: makeEdDpop(agentKey.privateKey, agentJwk, 'POST', writeUrl),
          'content-type': 'application/json',
        },
        body: JSON.stringify({ name: 'Muse Coffee' }),
      });
      assert.equal(writeRes.status, 403);

      // 6. Revoke token -> subsequent call rejected with 401
      const revRes = await fetch(`${origin}/oauth/revoke`, {
        method: 'POST',
        headers: { 'content-type': 'application/x-www-form-urlencoded' },
        body: new URLSearchParams({ token: accessToken }),
      });
      assert.equal(revRes.status, 200);

      const postRevoke = await fetch(readUrl, {
        method: 'POST',
        headers: {
          authorization: `DPoP ${accessToken}`,
          dpop: makeEdDpop(agentKey.privateKey, agentJwk, 'POST', readUrl),
          'content-type': 'application/json',
        },
        body: '{}',
      });
      assert.equal(postRevoke.status, 401);
    } finally {
      await new Promise((resolve) => srv.close(resolve));
      connector.close();
      toolkit.close();
    }
  });
});
