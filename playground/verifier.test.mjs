import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  buildAuditBundle,
  decodeSharePayload,
  encodeSharePayload,
  gradePoppyManifest,
  POPPY_GRADER_PRESETS,
  renderPoppyBadgeSvg,
  verifyAuditBundle as verifyBrowser,
} from './verifier.js';
import { verifyAuditBundle as verifyCli } from '../cli/bin/stateset-verify.js';

describe('playground browser Web Crypto verifier parity with stateset-verify CLI', () => {
  it('generates sha256-jcs-v1 bundles that pass both browser Web Crypto and CLI stateset-verify', async () => {
    const bundle = await buildAuditBundle(
      [
        {
          request: { command_type: 'customers.create', payload: { email: 'ada@test.local' } },
          receipt: { receipt_id: 'r1', command_type: 'customers.create', status: 'succeeded' },
        },
        {
          request: { command_type: 'payments.create', payload: { amount: '125.50' } },
          receipt: {
            receipt_id: 'r2',
            command_type: 'payments.create',
            status: 'succeeded',
            result: { amount: '125.50', currency: 'USD' },
          },
        },
      ],
      '2026-12-01T12:00:00.000Z',
    );

    const browserRes = await verifyBrowser(bundle);
    const cliRes = verifyCli(bundle);
    assert.equal(browserRes.valid, true);
    assert.equal(cliRes.valid, true);
    assert.equal(browserRes.head_hash, cliRes.head_hash);
    assert.equal(browserRes.checkpoint_hash, cliRes.checkpoint_hash);

    // Tamper 1 cent ($125.50 -> $125.49) and assert both verifiers reject identically
    const tampered = structuredClone(bundle);
    tampered.entries[1].receipt.result.amount = '125.49';
    const browserTamper = await verifyBrowser(tampered);
    const cliTamper = verifyCli(tampered);
    assert.equal(browserTamper.valid, false);
    assert.equal(cliTamper.valid, false);
    assert.equal(browserTamper.reason, 'hash_chain_mismatch');
    assert.equal(browserTamper.first_invalid_sequence, cliTamper.first_invalid_sequence);
  });

  it('grades Poppy v1.0 comparison presets accurately (0/100 F, 60/100 D, 100/100 A+)', () => {
    const bare = gradePoppyManifest(POPPY_GRADER_PRESETS.bare.manifest);
    assert.equal(bare.score, 0);
    assert.equal(bare.grade, 'F');
    assert.equal(bare.museReady, false);
    assert.equal(bare.instinctReady, false);

    const basic = gradePoppyManifest(POPPY_GRADER_PRESETS.basic.manifest);
    assert.equal(basic.score, 60);
    assert.equal(basic.grade, 'D');
    assert.equal(basic.museReady, true);
    assert.equal(basic.instinctReady, false);

    const stateset = gradePoppyManifest(POPPY_GRADER_PRESETS.stateset.manifest);
    assert.equal(stateset.score, 100);
    assert.equal(stateset.grade, 'A+');
    assert.equal(stateset.museReady, true);
    assert.equal(stateset.instinctReady, true);
    assert.equal(stateset.checks.length, 7);
    assert.ok(stateset.checks.every((c) => c.pass));

    const svgA = renderPoppyBadgeSvg(stateset);
    assert.match(svgA, /#10b981/);
    assert.match(svgA, /100\/100 A\+/);
    const svgF = renderPoppyBadgeSvg(bare);
    assert.match(svgF, /#e11d48/);
    assert.match(svgF, /0\/100 F/);

    const token = encodeSharePayload(POPPY_GRADER_PRESETS.stateset.manifest);
    assert.match(token, /^[A-Za-z0-9_-]+$/);
    assert.deepEqual(decodeSharePayload(token), POPPY_GRADER_PRESETS.stateset.manifest);
    assert.equal(decodeSharePayload('!!!not-base64!!!'), null);
  });
});
