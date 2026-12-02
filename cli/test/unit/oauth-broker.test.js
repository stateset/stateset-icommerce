import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { computePkceS256Challenge, createOAuthBroker } from '../../src/connectors/oauth-broker.js';
import { computeJwkThumbprint, createPqDpopProof } from '../../src/connectors/poppy.js';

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

  it('issues, verifies, and revokes CNSA 2.0 ML-DSA-87 & hybrid EdDSA+ML-DSA-87 OAuth tokens + DPoP proofs', () => {
    for (const alg of ['ML-DSA-87', 'EdDSA+ML-DSA-87']) {
      const broker = createOAuthBroker({
        issuer: 'https://shop.cnsa2.example',
        clients: [
          {
            clientId: 'muse-cnsa2',
            redirectUris: ['https://muse.ai/oauth/callback'],
            allowedScopes: ['poppy:read', 'poppy:write'],
          },
        ],
        allowApply: true,
        signingAlg: alg,
        requirePqDpop: true,
      });

      const meta = broker.getServerMetadata();
      assert.equal(meta.access_token_signing_alg, alg);
      assert.deepEqual(meta.dpop_signing_alg_values_supported, ['ML-DSA-87', 'EdDSA+ML-DSA-87']);
      const jwks = broker.getJwks();
      assert.equal(jwks.keys[0].kty, 'AKP');
      assert.equal(jwks.keys[0].alg, alg);

      const verifier = randomBytes(32).toString('hex');
      const challenge = computePkceS256Challenge(verifier);
      const { code } = broker.issueAuthorizationCode({
        clientId: 'muse-cnsa2',
        redirectUri: 'https://muse.ai/oauth/callback',
        codeChallenge: challenge,
        scope: 'poppy:read poppy:write',
      });

      // Classical EdDSA DPoP MUST be rejected when requirePqDpop is enabled.
      const { publicKey: edPub, privateKey: edPriv } = generateKeyPairSync('ed25519');
      const classicalDpop = makeEdDpop(
        edPriv,
        edPub.export({ format: 'jwk' }),
        'POST',
        'https://shop.cnsa2.example/oauth/token',
        Math.floor(Date.now() / 1000),
      );
      const rejectedClassical = broker.exchangeAuthorizationCode({
        code,
        clientId: 'muse-cnsa2',
        redirectUri: 'https://muse.ai/oauth/callback',
        codeVerifier: verifier,
        dpopHeader: classicalDpop,
      });
      assert.equal(rejectedClassical.ok, false);
      assert.equal(rejectedClassical.error, 'invalid_dpop_proof');

      // Fresh auth code + CNSA 2.0 PQ DPoP proof succeeds end-to-end.
      const { code: code2 } = broker.issueAuthorizationCode({
        clientId: 'muse-cnsa2',
        redirectUri: 'https://muse.ai/oauth/callback',
        codeChallenge: challenge,
        scope: 'poppy:read poppy:write',
      });
      const pqDpop = createPqDpopProof({
        method: 'POST',
        url: 'https://shop.cnsa2.example/oauth/token',
        alg,
      });
      const exchanged = broker.exchangeAuthorizationCode({
        code: code2,
        clientId: 'muse-cnsa2',
        redirectUri: 'https://muse.ai/oauth/callback',
        codeVerifier: verifier,
        dpopHeader: pqDpop.proof,
      });
      assert.equal(exchanged.ok, true, `exchange failed for ${alg}: ${exchanged.description}`);
      assert.equal(exchanged.tokenResponse.token_type, 'DPoP');

      const token = exchanged.tokenResponse.access_token;
      const verified = broker.verifyAccessToken(token, {
        requiredScope: 'poppy:write',
        dpopThumbprint: pqDpop.jkt,
      });
      assert.equal(verified.valid, true);
      assert.equal(verified.dpopBound, true);

      // Tampering with PQ JWT signature invalidates token.
      const parts = token.split('.');
      const tampered = `${parts[0]}.${parts[1]}.${parts[2].slice(0, -4)}AAAA`;
      assert.equal(
        broker.verifyAccessToken(tampered, { dpopThumbprint: pqDpop.jkt }).valid,
        false,
      );

      // Revocation works on PQ JWT.
      const rev = broker.revokeToken(token);
      assert.equal(rev.revoked, true);
      assert.equal(
        broker.verifyAccessToken(token, { dpopThumbprint: pqDpop.jkt }).reason,
        'token_revoked',
      );
    }
  });
});
