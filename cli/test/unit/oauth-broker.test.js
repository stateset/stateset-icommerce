import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { computePkceS256Challenge, createOAuthBroker } from '../../src/connectors/oauth-broker.js';
import { computeJwkThumbprint } from '../../src/connectors/poppy.js';

function b64u(input) {
  return Buffer.from(input)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}

function makeEdDpop(privateKey, publicJwk, method, url, iat) {
  const header = b64u(JSON.stringify({ typ: 'dpop+jwt', alg: 'EdDSA', jwk: publicJwk }));
  const payload = b64u(
    JSON.stringify({ jti: `jti-${randomBytes(8).toString('hex')}`, htm: method, htu: url, iat }),
  );
  const sig = sign(null, Buffer.from(`${header}.${payload}`, 'utf8'), privateKey);
  return `${header}.${payload}.${b64u(sig)}`;
}

describe('Embedded OAuth 2.0 PKCE + DPoP Token Broker (Meta Muse & Instinct)', () => {
  it('completes full PKCE S256 + DPoP sender-constrained token issuance, verification, and revocation', () => {
    const issuer = 'https://commerce.example.com';
    const broker = createOAuthBroker({
      issuer,
      allowApply: true,
      clients: [
        {
          clientId: 'meta-muse',
          redirectUris: ['https://muse.ai/oauth/callback'],
          allowedScopes: ['poppy:read', 'poppy:write'],
        },
      ],
    });

    const meta = broker.getServerMetadata();
    assert.equal(meta.issuer, issuer);
    assert.deepEqual(meta.code_challenge_methods_supported, ['S256']);
    assert.equal(broker.getJwks().keys[0].alg, 'EdDSA');

    const verifier = randomBytes(32).toString('hex');
    const challenge = computePkceS256Challenge(verifier);
    const nowMs = 1_796_200_000_000;
    const nowSec = Math.floor(nowMs / 1000);

    const { code } = broker.issueAuthorizationCode({
      clientId: 'meta-muse',
      redirectUri: 'https://muse.ai/oauth/callback',
      codeChallenge: challenge,
      scope: 'poppy:read poppy:write',
      subject: 'muse-store',
      nowMs,
    });

    const kp = generateKeyPairSync('ed25519');
    const jwk = kp.publicKey.export({ format: 'jwk' });
    const dpop = makeEdDpop(kp.privateKey, jwk, 'POST', `${issuer}/oauth/token`, nowSec);

    const exchanged = broker.exchangeAuthorizationCode({
      code,
      clientId: 'meta-muse',
      redirectUri: 'https://muse.ai/oauth/callback',
      codeVerifier: verifier,
      dpopHeader: dpop,
      nowMs,
    });
    assert.equal(exchanged.ok, true);
    assert.equal(exchanged.tokenResponse.token_type, 'DPoP');

    const token = exchanged.tokenResponse.access_token;
    const jkt = computeJwkThumbprint(jwk);

    // Valid with matching DPoP thumbprint
    const ok = broker.verifyAccessToken(token, {
      requiredScope: 'poppy:write',
      dpopThumbprint: jkt,
      nowSeconds: nowSec,
    });
    assert.equal(ok.valid, true);
    assert.equal(ok.subject, 'muse-store');
    assert.equal(ok.dpopBound, true);

    // Rejected without matching DPoP thumbprint (stolen token defense!)
    const stolen = broker.verifyAccessToken(token, {
      requiredScope: 'poppy:read',
      dpopThumbprint: 'wrong-jkt',
      nowSeconds: nowSec,
    });
    assert.equal(stolen.valid, false);
    assert.equal(stolen.reason, 'dpop_binding_mismatch');

    // Replay of authorization code must fail
    const replay = broker.exchangeAuthorizationCode({
      code,
      clientId: 'meta-muse',
      redirectUri: 'https://muse.ai/oauth/callback',
      codeVerifier: verifier,
      nowMs,
    });
    assert.equal(replay.ok, false);

    // Revocation immediately invalidates the access token
    broker.revokeToken(token);
    const afterRevoke = broker.verifyAccessToken(token, {
      dpopThumbprint: jkt,
      nowSeconds: nowSec,
    });
    assert.equal(afterRevoke.valid, false);
    assert.equal(afterRevoke.reason, 'token_revoked');
  });

  it('rejects wrong PKCE verifier and blocks poppy:write when allowApply is false', () => {
    const broker = createOAuthBroker({
      issuer: 'https://commerce.example.com',
      allowApply: false,
      clients: [
        {
          clientId: 'instinct-agent',
          redirectUris: ['https://app.instinct.com/oauth/callback'],
          allowedScopes: ['poppy:read', 'poppy:write'],
        },
      ],
    });

    const verifier = randomBytes(32).toString('hex');
    const challenge = computePkceS256Challenge(verifier);

    assert.throws(
      () =>
        broker.issueAuthorizationCode({
          clientId: 'instinct-agent',
          redirectUri: 'https://app.instinct.com/oauth/callback',
          codeChallenge: challenge,
          scope: 'poppy:write',
        }),
      /governed apply mode/,
    );

    const { code } = broker.issueAuthorizationCode({
      clientId: 'instinct-agent',
      redirectUri: 'https://app.instinct.com/oauth/callback',
      codeChallenge: challenge,
      scope: 'poppy:read',
    });

    const bad = broker.exchangeAuthorizationCode({
      code,
      clientId: 'instinct-agent',
      redirectUri: 'https://app.instinct.com/oauth/callback',
      codeVerifier: randomBytes(32).toString('hex'),
    });
    assert.equal(bad.ok, false);
    assert.equal(bad.error, 'invalid_grant');
  });
});
