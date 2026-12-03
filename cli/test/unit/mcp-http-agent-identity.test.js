/**
 * Unit tests for src/mcp/http-agent-identity.js — issuer file validation and
 * the verified-token → kernel-principal mapping used by stateset-mcp-http.
 */

import { describe, it, before } from 'node:test';
import assert from 'node:assert/strict';
import { SignJWT, createLocalJWKSet, exportJWK, generateKeyPair } from 'jose';
import {
  AgentTokenError,
  ISSUER_PRESETS,
  createAgentIdentityResolver,
  parseAgentIssuers,
} from '../../src/mcp/http-agent-identity.js';

const SELLER_ID = '5e00177d-ff7f-424b-8c83-2756e15efbed';
const AGENT_ID = 'f24a431d-108c-46e6-9357-b428c528210e';
const NOW = new Date('2026-12-03T12:00:00Z');
const NOW_S = Math.floor(NOW.getTime() / 1000);

const issuerDoc = (overrides = {}) => ({
  issuers: [
    {
      preset: 'skyfire',
      audience: SELLER_ID,
      principal: { tenant_id: 'tenant:acme', capabilities: ['customers.create', 'carts.create'] },
      ...overrides,
    },
  ],
});

describe('parseAgentIssuers', () => {
  it('fills a Skyfire preset and keeps operator-granted capabilities', () => {
    const [issuer] = parseAgentIssuers(issuerDoc());
    assert.equal(issuer.name, 'skyfire');
    assert.equal(issuer.issuer, 'https://app.skyfire.xyz');
    assert.equal(issuer.jwksUrl.href, 'https://app.skyfire.xyz/.well-known/jwks.json');
    assert.equal(issuer.env, 'production');
    assert.deepEqual(issuer.algorithms, ['ES256']);
    assert.deepEqual(issuer.tokenTypes, ['kya+jwt', 'kya-pay+jwt']);
    assert.deepEqual(issuer.headers, ['kyapay-token', 'skyfire-pay-id']);
    assert.deepEqual(issuer.capabilities, ['customers.create', 'carts.create']);
  });

  it('has a sandbox preset on the sandbox issuer', () => {
    assert.equal(ISSUER_PRESETS['skyfire-sandbox'].issuer, 'https://app-sandbox.skyfire.xyz');
    assert.equal(ISSUER_PRESETS['skyfire-sandbox'].env, 'sandbox');
  });

  it('refuses an issuer with no audience binding unless explicitly unbound', () => {
    assert.throws(() => parseAgentIssuers(issuerDoc({ audience: undefined })), /audience/);
    assert.doesNotThrow(() =>
      parseAgentIssuers(issuerDoc({ audience: undefined, seller_domain: 'shop.example.com' })),
    );
    assert.doesNotThrow(() =>
      parseAgentIssuers(issuerDoc({ audience: undefined, allow_unbound_audience: true })),
    );
  });

  it('refuses plain-http key sets off loopback, symmetric algorithms and auth headers', () => {
    assert.throws(
      () => parseAgentIssuers(issuerDoc({ jwks_uri: 'http://keys.example.com/jwks.json' })),
      /https/,
    );
    assert.doesNotThrow(() =>
      parseAgentIssuers(issuerDoc({ jwks_uri: 'http://127.0.0.1:9/jwks.json' })),
    );
    assert.throws(() => parseAgentIssuers(issuerDoc({ algorithms: ['HS256'] })), /asymmetric/);
    assert.throws(() => parseAgentIssuers(issuerDoc({ algorithms: ['none'] })), /asymmetric/);
    assert.throws(() => parseAgentIssuers(issuerDoc({ headers: ['Authorization'] })), /operator/);
  });

  it('scopes reads to an explicit list and refuses entries that widen past reads', () => {
    const principal = { tenant_id: 'tenant:acme', capabilities: ['carts.create'] };
    const [none] = parseAgentIssuers(issuerDoc({ principal }));
    assert.deepEqual(none.readTools, []);
    const [some] = parseAgentIssuers(
      issuerDoc({ principal: { ...principal, read_tools: ['list_products', 'read:*'] } }),
    );
    assert.deepEqual(some.readTools, ['list_products', 'read:*']);
    for (const bad of ['*', 'permission:write']) {
      assert.throws(
        () => parseAgentIssuers(issuerDoc({ principal: { ...principal, read_tools: [bad] } })),
        /widen/,
      );
    }
  });

  it('requires a principal block, and rejects unknown presets and duplicates', () => {
    assert.throws(() => parseAgentIssuers(issuerDoc({ principal: undefined })), /principal/);
    assert.throws(
      () => parseAgentIssuers(issuerDoc({ principal: { tenant_id: 'tenant:acme' } })),
      /capabilities/,
    );
    assert.throws(() => parseAgentIssuers(issuerDoc({ preset: 'nope' })), /unknown preset/);
    const [one] = issuerDoc().issuers;
    assert.throws(() => parseAgentIssuers({ issuers: [one, one] }), /Duplicate/);
    assert.throws(() => parseAgentIssuers({ issuers: [] }), /no issuers/);
    assert.throws(() => parseAgentIssuers([]), /issuers/);
  });
});

describe('createAgentIdentityResolver', () => {
  let signingKey;
  let otherKey;
  let jwks;

  before(async () => {
    const pair = await generateKeyPair('ES256');
    signingKey = pair.privateKey;
    otherKey = (await generateKeyPair('ES256')).privateKey;
    jwks = { keys: [{ ...(await exportJWK(pair.publicKey)), kid: 'test-key', alg: 'ES256' }] };
  });

  const resolver = (overrides = {}, options = {}) =>
    createAgentIdentityResolver(parseAgentIssuers(issuerDoc(overrides)), {
      keyResolverFor: () => createLocalJWKSet(jwks),
      now: () => NOW,
      ...options,
    });

  const claims = (overrides = {}) => ({
    iss: 'https://app.skyfire.xyz',
    aud: SELLER_ID,
    sub: AGENT_ID,
    env: 'production',
    jti: 'b9821893-7699-4d24-af06-803a6a16476b',
    iat: NOW_S - 30,
    exp: NOW_S + 300,
    hid: { email: 'MaryJane@buyer.example.com', verified: false },
    aid: { id: AGENT_ID, name: 'Agentic Excellence R Us' },
    // Claims an attacker would love to have honoured. None of them may be.
    capabilities: ['payments.create_refund'],
    tenant_id: 'tenant:evil',
    scope: 'admin',
    ...overrides,
  });

  const sign = (payload, { typ = 'kya+jwt', key = signingKey, alg = 'ES256' } = {}) =>
    new SignJWT(payload).setProtectedHeader({ alg, typ, kid: 'test-key' }).sign(key);

  const rejects = async (promise, reason) => {
    await assert.rejects(promise, (error) => {
      assert.ok(error instanceof AgentTokenError, `expected AgentTokenError, got ${error}`);
      assert.equal(error.reason, reason);
      return true;
    });
  };

  it('maps a valid KYA token to a principal built from operator config only', async () => {
    const result = await resolver().verify(await sign(claims()), 'kyapay-token');
    assert.equal(result.issuer, 'skyfire');
    assert.equal(result.agentId, AGENT_ID);
    assert.equal(result.tokenType, 'kya+jwt');
    assert.equal(result.principal.id, `agent:skyfire:${AGENT_ID}`);
    assert.equal(result.principal.kind, 'agent');
    assert.equal(result.principal.tenant_id, 'tenant:acme');
    assert.deepEqual(result.principal.capabilities, ['customers.create', 'carts.create']);
    assert.match(result.principal.delegated_by, /^user:skyfire:[0-9a-f]{32}$/);
    assert.deepEqual(result.toolScope, ['customers.create', 'carts.create']);
    assert.ok(!JSON.stringify(result).toLowerCase().includes('maryjane'), 'email must not leak');
  });

  it('gives the same delegator digest for the same human regardless of email case', async () => {
    const r = resolver();
    const a = await r.verify(await sign(claims()));
    const b = await r.verify(await sign(claims({ hid: { email: 'maryjane@BUYER.example.com' } })));
    const c = await r.verify(await sign(claims({ hid: { email: 'other@buyer.example.com' } })));
    assert.equal(a.principal.delegated_by, b.principal.delegated_by);
    assert.notEqual(a.principal.delegated_by, c.principal.delegated_by);
  });

  it('accepts kya-pay tokens for identity and refuses pay-only tokens', async () => {
    const r = resolver();
    const ok = await r.verify(
      await sign(claims({ amt: '15', cur: 'USD' }), { typ: 'kya-pay+jwt' }),
    );
    assert.equal(ok.tokenType, 'kya-pay+jwt');
    await rejects(r.verify(await sign(claims(), { typ: 'pay+jwt' })), 'wrong_token_type');
    await rejects(r.verify(await sign(claims(), { typ: 'JWT' })), 'wrong_token_type');
  });

  it('rejects a token signed by a key the issuer does not publish', async () => {
    await rejects(resolver().verify(await sign(claims(), { key: otherKey })), 'bad_signature');
  });

  it('rejects a tampered payload', async () => {
    const token = await sign(claims());
    const [h, , s] = token.split('.');
    const forged = Buffer.from(JSON.stringify(claims({ sub: 'someone-else' }))).toString(
      'base64url',
    );
    await rejects(resolver().verify(`${h}.${forged}.${s}`), 'bad_signature');
  });

  it('rejects unknown issuers, garbage, and tokens minted for another seller', async () => {
    const r = resolver();
    await rejects(r.verify(await sign(claims({ iss: 'https://evil.example' }))), 'unknown_issuer');
    await rejects(r.verify('not-a-jwt'), 'malformed_token');
    await rejects(r.verify(await sign(claims({ aud: 'another-seller' }))), 'claim_aud');
  });

  it('enforces seller_domain when that is the configured binding', async () => {
    const r = resolver({ audience: undefined, seller_domain: 'shop.example.com' });
    await r.verify(await sign(claims({ aud: 'anything', sdm: 'shop.example.com' })));
    await rejects(
      r.verify(await sign(claims({ sdm: 'other.example.com' }))),
      'wrong_seller_domain',
    );
  });

  it('enforces seller_service_id when that is the configured binding', async () => {
    const r = resolver({ audience: undefined, seller_service_id: 'svc-1' });
    await r.verify(await sign(claims({ ssi: 'svc-1' })));
    await rejects(r.verify(await sign(claims({ ssi: 'svc-2' }))), 'wrong_seller_service');
    await rejects(r.verify(await sign(claims())), 'wrong_seller_service');
  });

  it('rejects expired, future-dated, over-long and wrong-environment tokens', async () => {
    const r = resolver({ max_token_lifetime_seconds: 3600 });
    await rejects(r.verify(await sign(claims({ iat: NOW_S - 900, exp: NOW_S - 600 }))), 'expired');
    await rejects(r.verify(await sign(claims({ iat: NOW_S + 600 }))), 'issued_in_future');
    await rejects(r.verify(await sign(claims({ exp: NOW_S + 86400 }))), 'lifetime_too_long');
    await rejects(r.verify(await sign(claims({ env: 'sandbox' }))), 'wrong_environment');
  });

  it('requires consistent identity claims', async () => {
    const r = resolver();
    await rejects(r.verify(await sign(claims({ aid: undefined }))), 'missing_identity_claims');
    await rejects(r.verify(await sign(claims({ hid: undefined }))), 'missing_identity_claims');
    await rejects(
      r.verify(await sign(claims({ aid: { id: 'different-agent' } }))),
      'subject_mismatch',
    );
    await rejects(r.verify(await sign(claims({ hid: {} }))), 'missing_human_identity');
    await rejects(
      r.verify(
        await sign(claims({ sub: 'bad id with spaces', aid: { id: 'bad id with spaces' } })),
      ),
      'bad_subject',
    );
  });

  it('honours require_verified_human and allowed_agent_ids', async () => {
    const strict = resolver({ require_verified_human: true });
    await rejects(strict.verify(await sign(claims())), 'human_not_verified');
    await strict.verify(await sign(claims({ hid: { email: 'a@b.example', verified: true } })));

    const listed = resolver({ allowed_agent_ids: ['only-this-agent'] });
    await rejects(listed.verify(await sign(claims())), 'agent_not_allowed');
  });

  it('extracts tokens from the issuer headers and rejects ambiguity', async () => {
    const r = resolver();
    assert.equal(r.extract({ headers: { authorization: 'Bearer x' } }), null);
    assert.deepEqual(r.extract({ headers: { 'kyapay-token': ' tok ' } }), {
      token: 'tok',
      header: 'kyapay-token',
    });
    assert.deepEqual(r.extract({ headers: { 'skyfire-pay-id': 'tok' } }), {
      token: 'tok',
      header: 'skyfire-pay-id',
    });
    assert.ok(r.extract({ headers: { 'kyapay-token': 'tok', 'skyfire-pay-id': 'tok' } }));
    assert.throws(
      () => r.extract({ headers: { 'kyapay-token': 'a', 'skyfire-pay-id': 'b' } }),
      (error) => error instanceof AgentTokenError && error.reason === 'conflicting_headers',
    );
    assert.throws(
      () => r.extract({ headers: { 'kyapay-token': '' } }),
      (error) => error instanceof AgentTokenError && error.reason === 'malformed_header',
    );
  });

  it('rejects a token presented in a header its issuer does not use', async () => {
    await rejects(resolver().verify(await sign(claims()), 'x-other'), 'wrong_header_for_issuer');
  });
});
