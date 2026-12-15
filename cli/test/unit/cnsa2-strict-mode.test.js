import { describe, it, afterEach } from 'node:test';
import assert from 'node:assert/strict';

import { createSyncConfig, isCnsa2StrictEnv } from '../../src/sync/config.js';
import { createOAuthBroker } from '../../src/connectors/oauth-broker.js';
import { buildCryptoInventory, runVerifyCli } from '../../bin/stateset-verify.js';
import { createServerVesSync } from '../../src/server/ves-sync.js';
import { openSqliteDatabase } from '../../src/server/sqlite.js';

describe('v2.5.0 CNSA 2.0 strict mode (--cnsa2-strict / STATESET_CNSA2_STRICT=1)', () => {
  const prevEnv = process.env.STATESET_CNSA2_STRICT;

  afterEach(() => {
    if (prevEnv === undefined) {
      delete process.env.STATESET_CNSA2_STRICT;
    } else {
      process.env.STATESET_CNSA2_STRICT = prevEnv;
    }
  });

  it('detects STATESET_CNSA2_STRICT=1 via isCnsa2StrictEnv()', () => {
    delete process.env.STATESET_CNSA2_STRICT;
    assert.equal(isCnsa2StrictEnv(), false);
    process.env.STATESET_CNSA2_STRICT = '1';
    assert.equal(isCnsa2StrictEnv(), true);
  });

  it('forbids downgrading sync securityProfile below cnsa-2.0 when strict mode is enabled', () => {
    process.env.STATESET_CNSA2_STRICT = '1';
    assert.throws(
      () =>
        createSyncConfig({
          sequencerUrl: 'https://sequencer.stateset.example',
          tenantId: 't-1',
          storeId: 's-1',
          securityProfile: 'hybrid',
        }),
      /CNSA 2\.0 strict mode forbids security profile "hybrid"/,
    );
    assert.throws(
      () =>
        createSyncConfig({
          sequencerUrl: 'https://sequencer.stateset.example',
          tenantId: 't-1',
          storeId: 's-1',
          securityProfile: 'legacy',
        }),
      /CNSA 2\.0 strict mode forbids security profile "legacy"/,
    );
  });

  it('rejects classical EdDSA OAuth signing under cnsa2Strict', () => {
    assert.throws(
      () =>
        createOAuthBroker({
          issuer: 'https://store.stateset.example',
          clients: [{ clientId: 'agent', redirectUris: ['https://agent.example/cb'] }],
          cnsa2Strict: true,
          signingAlg: 'EdDSA',
        }),
      /CNSA 2\.0 strict mode requires OAuth signingAlg 'ML-DSA-87'/,
    );
  });

  it('switches createServerVesSync hash chain to sha384-jcs-v1 under cnsa-2.0 profile', () => {
    const db = openSqliteDatabase(':memory:');
    try {
      const bridge = createServerVesSync({
        db,
        storeId: 'store-cnsa2',
        securityProfile: 'cnsa-2.0',
      });
      const ev = bridge.recordEvent({
        eventType: 'pos.checkout',
        aggregateType: 'order',
        aggregateId: 'ord-1',
        payload: { total: '10.00' },
      });
      assert.equal(ev.hash_algorithm, 'sha384-jcs-v1');
      assert.equal(ev.payload_hash.length, 96);
      assert.equal(bridge.verifyOutboxChain().valid, true);
    } finally {
      db.close();
    }
  });

  it('elevates stateset-verify --crypto-inventory score and closes runtime default gaps under --cnsa2-strict', () => {
    delete process.env.STATESET_CNSA2_STRICT;
    const defaultInv = buildCryptoInventory();
    const strictInv = buildCryptoInventory({ cnsa2Strict: true });

    assert.equal(defaultInv.summary.cnsa2Strict, false);
    assert.equal(strictInv.summary.cnsa2Strict, true);
    assert.ok(
      strictInv.summary.openCnsa2Gaps < defaultInv.summary.openCnsa2Gaps,
      `expected fewer open gaps in strict mode (${strictInv.summary.openCnsa2Gaps} vs ${defaultInv.summary.openCnsa2Gaps})`,
    );
    assert.ok(strictInv.summary.score > defaultInv.summary.score);

    const cliRes = runVerifyCli(['--crypto-inventory', '--cnsa2-strict', '--json']);
    assert.equal(cliRes.exitCode, 0);
    const parsed = JSON.parse(cliRes.stdout);
    assert.equal(parsed.summary.cnsa2Strict, true);
    assert.equal(parsed.summary.score, strictInv.summary.score);
  });

  it('documents --cnsa2-strict on stateset-mcp and stateset-mcp-http entrypoints', async () => {
    const { readFileSync } = await import('node:fs');
    const mcpBin = readFileSync(new URL('../../bin/stateset-mcp.js', import.meta.url), 'utf8');
    const httpBin = readFileSync(
      new URL('../../bin/stateset-mcp-http.js', import.meta.url),
      'utf8',
    );
    const srvBin = readFileSync(new URL('../../bin/stateset-server.js', import.meta.url), 'utf8');
    assert.match(mcpBin, /--cnsa2-strict/);
    assert.match(httpBin, /--cnsa2-strict/);
    assert.match(srvBin, /'cnsa2-strict'/);
  });
});
