import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { importTools } from '../../src/tools/import.js';

// ---------------------------------------------------------------------------
// Tool definition validation
// ---------------------------------------------------------------------------

describe('importTools — module exports', () => {
  it('exports an array of 12 tools', () => {
    assert.ok(Array.isArray(importTools));
    assert.equal(importTools.length, 12);
  });

  it('exports expected tool names', () => {
    const names = importTools.map((t) => t.name);
    assert.deepStrictEqual(names, [
      'import_shopify_data',
      'import_shopify_shadow_data',
      'import_status',
      'list_id_mappings',
      'import_csv',
      'import_json',
      'export_data',
      'import_woocommerce_data',
      'configure_stripe_webhooks',
      'configure_checkout_com_webhooks',
      'configure_adyen_webhooks',
      'configure_woocommerce_webhooks',
    ]);
  });
});

// ---------------------------------------------------------------------------
// Tool schema validation
// ---------------------------------------------------------------------------

describe('importTools — schema shapes', () => {
  const byName = Object.fromEntries(importTools.map((t) => [t.name, t]));

  it('import_shopify_data has required source field', () => {
    const tool = byName['import_shopify_data'];
    assert.ok(tool.inputSchema.source);
    assert.equal(tool.permission, 'write');
    assert.ok(tool.description.includes('Shopify'));
  });

  it('import_shopify_shadow_data has shadow mode fields', () => {
    const tool = byName['import_shopify_shadow_data'];
    assert.ok(tool.inputSchema.source);
    assert.ok(tool.inputSchema.entities);
    assert.ok(tool.inputSchema.applyWrites);
    assert.equal(tool.permission, 'write');
    assert.ok(tool.description.includes('shadow mode'));
  });

  it('import_status has empty inputSchema', () => {
    const tool = byName['import_status'];
    assert.deepStrictEqual(tool.inputSchema, {});
    assert.equal(tool.permission, 'read');
  });

  it('list_id_mappings requires platform', () => {
    const tool = byName['list_id_mappings'];
    assert.ok(tool.inputSchema.platform);
    assert.equal(tool.permission, 'read');
  });

  it('import_csv requires filePath and entityType', () => {
    const tool = byName['import_csv'];
    assert.ok(tool.inputSchema.filePath);
    assert.ok(tool.inputSchema.entityType);
    assert.equal(tool.permission, 'write');
  });

  it('import_json requires filePath and entityType', () => {
    const tool = byName['import_json'];
    assert.ok(tool.inputSchema.filePath);
    assert.ok(tool.inputSchema.entityType);
    assert.equal(tool.permission, 'write');
  });

  it('export_data requires entityType', () => {
    const tool = byName['export_data'];
    assert.ok(tool.inputSchema.entityType);
    assert.equal(tool.permission, 'read');
  });
});

// ---------------------------------------------------------------------------
// Handler behavior — apply guard
// ---------------------------------------------------------------------------

describe('importTools — apply guard', () => {
  const byName = Object.fromEntries(importTools.map((t) => [t.name, t]));

  it('import_shopify_data returns preview when allowApply is false', async () => {
    const result = await byName['import_shopify_data'].handler({
      commerce: {},
      params: { source: 'api', entities: ['customers'] },
      allowApply: false,
    });
    assert.ok(result.error.includes('--apply'));
    assert.ok(result.hint);
    assert.ok(result.wouldDo);
  });

  it('import_shopify_shadow_data enforces --apply when applyWrites=true', async () => {
    const result = await byName['import_shopify_shadow_data'].handler({
      commerce: {},
      params: { source: 'api', entities: ['customers'], applyWrites: true },
      allowApply: false,
    });
    assert.ok(result.error.includes('--apply'));
    assert.ok(result.hint);
    assert.ok(result.wouldDo);
  });

  it('import_csv returns preview when allowApply is false', async () => {
    const result = await byName['import_csv'].handler({
      commerce: {},
      params: { filePath: '/tmp/data.csv', entityType: 'customers', platform: 'shopify' },
      allowApply: false,
    });
    assert.ok(result.error.includes('--apply'));
    assert.ok(result.hint);
  });

  it('import_json returns preview when allowApply is false', async () => {
    const result = await byName['import_json'].handler({
      commerce: {},
      params: { filePath: '/tmp/data.json', entityType: 'products', platform: 'shopify' },
      allowApply: false,
    });
    assert.ok(result.error.includes('--apply'));
    assert.ok(result.hint);
  });

  // Without an operator-mounted listener there is nothing to register a source
  // on, and the standalone receiver has no Checkout.com or Adyen endpoint. These
  // used to answer `success: true` with a start command naming an environment
  // variable that nothing reads.
  it('configure_checkout_com_webhooks enforces --apply and refuses when no listener is mounted', async () => {
    const preview = await byName['configure_checkout_com_webhooks'].handler({
      commerce: {},
      params: { webhookSecret: 'whsec_cko_test', port: 3005 },
      allowApply: false,
    });
    assert.ok(preview.error.includes('--apply'));

    const applied = await byName['configure_checkout_com_webhooks'].handler({
      commerce: {},
      params: { webhookSecret: 'whsec_cko_test', port: 3005 },
      allowApply: true,
    });
    assert.equal(applied.success, false);
    assert.match(applied.error, /Nothing was registered/);
    assert.match(applied.error, /--kernel-host-effects/);
    assert.equal(applied.source, undefined);
    assert.equal(applied.instructions, undefined);
    assert.ok(!JSON.stringify(applied).includes('CHECKOUT_COM_WEBHOOK_SECRET'));
    assert.ok(!JSON.stringify(applied).includes('whsec_cko_test'));
  });

  it('configure_adyen_webhooks validates the hex HMAC key, enforces --apply, and refuses when no listener is mounted', async () => {
    const preview = await byName['configure_adyen_webhooks'].handler({
      commerce: {},
      params: { hmacKey: '00112233445566778899aabbccddeeff', port: 3006 },
      allowApply: false,
    });
    assert.ok(preview.error.includes('--apply'));

    const badHex = await byName['configure_adyen_webhooks'].handler({
      commerce: {},
      params: { hmacKey: 'not-hex!!', port: 3006 },
      allowApply: true,
    });
    assert.equal(badHex.success, false);
    assert.match(badHex.error, /hexadecimal/i);

    const applied = await byName['configure_adyen_webhooks'].handler({
      commerce: {},
      params: { hmacKey: '00112233445566778899aabbccddeeff', port: 3006 },
      allowApply: true,
    });
    assert.equal(applied.success, false);
    assert.match(applied.error, /Nothing was registered/);
    assert.match(applied.error, /--kernel-host-effects/);
    assert.equal(applied.source, undefined);
    assert.equal(applied.instructions, undefined);
    assert.ok(!JSON.stringify(applied).includes('ADYEN_HMAC_KEY'));
    assert.ok(!JSON.stringify(applied).includes('00112233445566778899aabbccddeeff'));
  });

  // A tool result is read by the model and kept in transcripts and audit logs.
  for (const [name, variable] of [
    ['configure_stripe_webhooks', 'STRIPE_WEBHOOK_SECRET'],
    ['configure_woocommerce_webhooks', 'WOOCOMMERCE_WEBHOOK_SECRET'],
  ]) {
    it(`${name} does not repeat the signing secret in its answer`, async () => {
      const applied = await byName[name].handler({
        commerce: {},
        params: { webhookSecret: 'whsec_do_not_echo', port: 3007 },
        allowApply: true,
      });
      assert.equal(applied.success, true);
      assert.ok(!JSON.stringify(applied).includes('whsec_do_not_echo'));
      // The start command names the variable the receiver reads instead.
      assert.ok(applied.instructions[0].includes(`${variable}=<secret>`));
      const receiver = readFileSync(
        new URL('../../bin/stateset-webhooks.js', import.meta.url),
        'utf8',
      );
      assert.ok(receiver.includes(`process.env.${variable}`));
    });
  }

  it('the standalone receiver the refusal names has no Checkout.com or Adyen endpoint', () => {
    const receiver = readFileSync(
      new URL('../../bin/stateset-webhooks.js', import.meta.url),
      'utf8',
    );
    assert.doesNotMatch(receiver, /checkout-com|adyen/i);
    for (const name of ['configure_checkout_com_webhooks', 'configure_adyen_webhooks']) {
      assert.match(byName[name].description, /--kernel-host-effects/);
    }
  });
});

// ---------------------------------------------------------------------------
// Handler behavior — import_status
// ---------------------------------------------------------------------------

describe('importTools — import_status handler', () => {
  const byName = Object.fromEntries(importTools.map((t) => [t.name, t]));

  it('returns hasResult false when no import has run', async () => {
    const result = await byName['import_status'].handler({
      commerce: {},
      params: {},
    });
    assert.equal(result.success, true);
    assert.equal(result.hasResult, false);
    assert.ok(result.message.includes('import'));
  });
});

// ---------------------------------------------------------------------------
// Handler behavior — error paths (modules not available)
// ---------------------------------------------------------------------------

describe('importTools — error handling', () => {
  const byName = Object.fromEntries(importTools.map((t) => [t.name, t]));

  it('import_shopify_data catches module errors gracefully', async () => {
    // The dynamic imports will fail in test because adapter modules
    // expect a real commerce object. The handler wraps in try/catch.
    const result = await byName['import_shopify_data'].handler({
      commerce: {},
      params: { source: 'api', entities: ['customers'] },
      allowApply: true,
    });
    assert.equal(result.success, false);
    assert.ok(result.error);
  });

  it('import_shopify_shadow_data catches module errors gracefully', async () => {
    const result = await byName['import_shopify_shadow_data'].handler({
      commerce: {},
      params: { source: 'api', entities: ['customers'], applyWrites: false },
      allowApply: true,
    });
    assert.equal(result.success, false);
    assert.equal(result.shadowMode, true);
    assert.ok(result.error);
  });

  it('import_csv catches module errors gracefully', async () => {
    const result = await byName['import_csv'].handler({
      commerce: {},
      params: { filePath: '/tmp/nonexistent.csv', entityType: 'customers' },
      allowApply: true,
    });
    assert.equal(result.success, false);
    assert.ok(result.error);
  });

  it('import_json catches module errors gracefully', async () => {
    const result = await byName['import_json'].handler({
      commerce: {},
      params: { filePath: '/tmp/nonexistent.json', entityType: 'products' },
      allowApply: true,
    });
    assert.equal(result.success, false);
    assert.ok(result.error);
  });

  it('export_data catches module errors gracefully', async () => {
    const result = await byName['export_data'].handler({
      commerce: {},
      params: { entityType: 'customers' },
    });
    assert.equal(result.success, false);
    assert.ok(result.error);
  });

  it('list_id_mappings catches module errors gracefully', async () => {
    const result = await byName['list_id_mappings'].handler({
      commerce: {},
      params: { platform: 'shopify' },
    });
    assert.equal(result.success, false);
    assert.ok(result.error);
  });
});

// ---------------------------------------------------------------------------
// Handler behavior — descriptions are non-empty
// ---------------------------------------------------------------------------

describe('importTools — descriptions', () => {
  it('all tools have non-empty descriptions', () => {
    for (const tool of importTools) {
      assert.ok(tool.description, `${tool.name} missing description`);
      assert.ok(tool.description.length > 10, `${tool.name} description too short`);
    }
  });

  it('all tools have handler functions', () => {
    for (const tool of importTools) {
      assert.equal(typeof tool.handler, 'function', `${tool.name} missing handler`);
    }
  });

  it('all tools have a permission field', () => {
    for (const tool of importTools) {
      assert.ok(
        ['read', 'write', 'admin'].includes(tool.permission),
        `${tool.name} has invalid permission: ${tool.permission}`,
      );
    }
  });
});
