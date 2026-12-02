import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync, sign } from 'node:crypto';
import {
  buildOAuthProtectedResourceMetadata,
  buildPoppyManifest,
  computeJwkThumbprint,
  parsePoppySessionHeader,
  verifyDpopProof,
} from '../../src/connectors/poppy.js';

function b64u(input) {
  return Buffer.from(input)
    .toString('base64')
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}

function makeDpopJwt({ alg, privateKey, publicJwk, method, url, iat, jti = 'jti-12345678' }) {
  const header = b64u(JSON.stringify({ typ: 'dpop+jwt', alg, jwk: publicJwk }));
  const payload = b64u(JSON.stringify({ jti, htm: method, htu: url, iat }));
  const signingInput = Buffer.from(`${header}.${payload}`, 'utf8');
  const sig =
    alg === 'EdDSA'
      ? sign(null, signingInput, privateKey)
      : sign('sha256', signingInput, { key: privateKey, dsaEncoding: 'ieee-p1363' });
  return `${header}.${payload}.${b64u(sig)}`;
}

describe('Personal Agent Protocol (Poppy v1.0) discovery & DPoP verification', () => {
  it('builds a spec-aligned poppy.json manifest with OpenAPI, MCP, OAuth, and Trust Kernel extensions', () => {
    const manifest = buildPoppyManifest({
      publicUrl: 'https://shop.example.com',
      organizationName: 'Acme Robotics',
      openApiPath: '/openapi.json',
      mcpPath: '/mcp',
      oauthIssuer: 'https://auth.example.com',
      allowApply: true,
      webUrl: 'https://shop.example.com',
    });

    assert.equal(manifest.protocol_version, '1.0');
    assert.equal(manifest.organization.name, 'Acme Robotics');
    assert.equal(manifest.organization.domain, 'shop.example.com');
    assert.equal(manifest.auth.issuer, 'https://auth.example.com');
    assert.deepEqual(manifest.auth.scopes, ['poppy:read', 'poppy:write']);
    assert.equal(manifest.apis.length, 2);
    assert.equal(manifest.apis[0].type, 'openapi');
    assert.equal(manifest.apis[0].url, 'https://shop.example.com/openapi.json');
    assert.equal(manifest.apis[1].type, 'mcp');
    assert.equal(manifest.apis[1].protocol_revision, '2026-07-28');
    assert.equal(manifest.extensions.stateset_trust_kernel.audit_contract, 'sha256-jcs-v1');
    assert.equal(manifest.extensions.stateset_trust_kernel.writes_preview_by_default, true);
  });

  it('builds RFC 9728 OAuth Protected Resource metadata', () => {
    const meta = buildOAuthProtectedResourceMetadata({
      publicUrl: 'https://shop.example.com',
      oauthIssuer: 'https://auth.example.com',
      allowApply: false,
      resourcePath: '/mcp',
    });
    assert.equal(meta.resource, 'https://shop.example.com/mcp');
    assert.deepEqual(meta.authorization_servers, ['https://auth.example.com']);
    assert.deepEqual(meta.scopes_supported, ['poppy:read']);
    assert.deepEqual(meta.dpop_signing_alg_values_supported, ['ES256', 'EdDSA']);
  });

  it('verifies valid ES256 and EdDSA DPoP proofs and rejects method/URL tampering', () => {
    const now = 1_796_200_000;
    const url = 'https://shop.example.com/v1/tools/list_products';

    // ES256 (P-256)
    const ec = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
    const ecJwk = ec.publicKey.export({ format: 'jwk' });
    const ecJwt = makeDpopJwt({
      alg: 'ES256',
      privateKey: ec.privateKey,
      publicJwk: ecJwk,
      method: 'POST',
      url,
      iat: now,
    });
    const ecOk = verifyDpopProof(ecJwt, { method: 'POST', url, nowSeconds: now });
    assert.equal(ecOk.valid, true);
    assert.equal(ecOk.jkt, computeJwkThumbprint(ecJwk));

    // Tampered method rejected
    const wrongMethod = verifyDpopProof(ecJwt, { method: 'GET', url, nowSeconds: now });
    assert.equal(wrongMethod.valid, false);
    assert.equal(wrongMethod.reason, 'dpop_htm_mismatch');

    // Tampered URL rejected
    const wrongUrl = verifyDpopProof(ecJwt, {
      method: 'POST',
      url: 'https://shop.example.com/v1/tools/create_product',
      nowSeconds: now,
    });
    assert.equal(wrongUrl.valid, false);
    assert.equal(wrongUrl.reason, 'dpop_htu_mismatch');

    // EdDSA (Ed25519)
    const ed = generateKeyPairSync('ed25519');
    const edJwk = ed.publicKey.export({ format: 'jwk' });
    const edJwt = makeDpopJwt({
      alg: 'EdDSA',
      privateKey: ed.privateKey,
      publicJwk: edJwk,
      method: 'POST',
      url,
      iat: now,
    });
    const edOk = verifyDpopProof(edJwt, { method: 'POST', url, nowSeconds: now });
    assert.equal(edOk.valid, true);
    assert.equal(edOk.alg, 'EdDSA');
  });

  it('validates Poppy-Session headers cleanly', () => {
    assert.equal(parsePoppySessionHeader(undefined).present, false);
    assert.equal(parsePoppySessionHeader('poppy-sess_0123456789').valid, true);
    assert.equal(parsePoppySessionHeader('bad header with spaces\r\n').valid, false);
  });
});
