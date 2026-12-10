import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fixture } from '../helpers/kernel-workflow.js';

const sourceRow = (id) => ({
  id,
  email: id + '@example.invalid',
  first_name: 'Al',
  last_name: 'I',
});
async function setup(t, names, extra = []) {
  const context = await fixture(t, 'all', [
    ...names.map((n) => 'host.' + n),
    'customers.create',
    'integration_mappings.bulk_upsert',
    ...extra,
  ]);
  const root = join(dirname(context.dbPath), 'imports');
  await mkdir(root, { mode: 0o700 });
  context.kernel.hostEffects = { fileRoots: { input: root } };
  const source = (file, body) => writeFile(join(root, file), body, { mode: 0o600 });
  const run = (name, args, key) => context.checker.executeTool(name, args, { idempotencyKey: key });
  return { ...context, source, run };
}
test('CSV and JSON imports write governed customers, persist mappings and replay across jobs', async (t) => {
  const { source, run, commerce } = await setup(t, ['import_csv', 'import_json']);
  await source('customer.csv', 'Id,Email,First Name,Last Name\n42,import@example.invalid,Al,I\n');
  const args = { filePath: 'customer.csv', entityType: 'customers', dryRun: false };
  const first = await run('import_csv', args, 'csv-a');
  assert.equal(
    first.result?.receipt?.status,
    'succeeded',
    JSON.stringify(first.failure ?? first.result),
  );
  assert.equal(first.result.totalCreated, 1);
  assert.equal(first.result.childCount, 2);
  assert.equal(
    (await run('import_csv', args, 'csv-a')).result.receipt.audit_hash,
    first.result.receipt.audit_hash,
  );
  assert.equal((await run('import_csv', args, 'csv-b')).result.totalSkipped, 1);
  await source('data.json', JSON.stringify({ customers: [sourceRow('cf')] }));
  const j = { filePath: 'data.json', entityType: 'customers', dryRun: false };
  assert.equal((await run('import_json', j, 'json-a')).result.totalCreated, 1);
  await source('data.json', JSON.stringify({ customers: [sourceRow('replacement')] }));
  const conflict = await run('import_json', j, 'json-a');
  assert.equal(conflict.result?.receipt?.error_code, 'kernel.idempotency_conflict');
  assert.equal((await commerce.customers.list({})).length, 2);
});
test('native Shopify file and shadow calls preserve exact prices, preview parity and explicit writes', async (t) => {
  const { source, run, commerce } = await setup(
    t,
    ['import_shopify_shadow_data', 'import_shopify_data'],
    ['products.create'],
  );
  await source(
    'shop.json',
    JSON.stringify({
      customers: [sourceRow('shadow')],
      products: [
        {
          id: 'p',
          title: 'Widget',
          variants: [{ sku: 'WIDGET-IMPORTED', title: 'exact', price: '1234567890.1234' }],
        },
      ],
    }),
  );
  const shadow = { source: 'json', filePath: 'shop.json', entities: ['customers'] };
  const preview = await run('import_shopify_shadow_data', shadow, 'shadow-preview');
  assert.equal(
    preview.result?.receipt?.status,
    'previewed',
    JSON.stringify(preview.failure ?? preview.result),
  );
  assert.equal(preview.result.projection.wouldCreate, 1);
  assert.equal(preview.result.projection.parity[0].localCount, 0);
  assert.equal(preview.result.projection.parity[0].projectedCreates, 1);
  assert.equal((await commerce.customers.list({})).length, 0);
  const applied = await run(
    'import_shopify_shadow_data',
    { ...shadow, dryRun: false, applyWrites: true },
    'shadow-apply',
  );
  assert.equal(
    applied.result?.writesApplied,
    true,
    JSON.stringify(applied.failure ?? applied.result),
  );
  assert.equal(applied.result.parity[0].localCount, 1);
  const product = await run(
    'import_shopify_data',
    { source: 'json', filePath: 'shop.json', entities: ['products'], dryRun: false },
    'shop-file',
  );
  assert.equal(product.result?.totalCreated, 1, JSON.stringify(product.failure ?? product.result));
  const [p] = await commerce.products.list({});
  const variants = await commerce.products.getVariants(p.id);
  assert.equal(variants[0].priceExact, '1234567890.1234');
});
test('WooCommerce and Shopify remote imports bind the operator host and credentials and recheck every child', async (t) => {
  const { run, kernel, commerce } = await setup(t, [
    'import_woocommerce_data',
    'import_shopify_data',
  ]);
  const site = 'https://shop.example.invalid';
  Object.assign(kernel.hostEffects, {
    commands: { import_woocommerce_data: { allowedUrls: [site] } },
    imports: {
      woocommerce: {
        siteUrl: site,
        consumerKeyEnv: 'KERNEL_TEST_WOO_USER',
        consumerSecretEnv: 'KERNEL_TEST_WOO_KEY',
      },
      shopify: {
        shopDomain: 'example.myshopify.com',
        apiVersion: '2026-01',
        accessTokenEnv: 'KERNEL_TEST_SHOP_TOKEN',
      },
    },
  });
  for (const [k, v] of Object.entries({
    KERNEL_TEST_WOO_USER: 'ck_demo',
    KERNEL_TEST_WOO_KEY: 'cs_demo',
    KERNEL_TEST_SHOP_TOKEN: 'shop_token',
  })) {
    process.env[k] = v;
    t.after(() => delete process.env[k]);
  }
  let requests = 0;
  t.mock.method(globalThis, 'fetch', async (url, opts) => {
    requests++;
    assert.equal(opts.method, 'GET');
    assert.equal(opts.redirect, 'error');
    if (new URL(url).origin === site) {
      assert.match(opts.headers.Authorization, /^Basic /);
      return Response.json([sourceRow('woo')], { headers: { 'x-wp-totalpages': '1' } });
    }
    assert.equal(new URL(url).hostname, 'example.myshopify.com');
    assert.equal(opts.headers['X-Shopify-Access-Token'], 'shop_token');
    return Response.json({ customers: [sourceRow('remote-shop')] });
  });
  const woo = { siteUrl: site, entities: ['customers'], dryRun: false };
  const ok = await run('import_woocommerce_data', woo, 'woo-once');
  assert.equal(ok.result?.totalCreated, 1, JSON.stringify(ok.failure ?? ok.result));
  await run('import_woocommerce_data', woo, 'woo-once');
  assert.equal(requests, 1);
  const shop = await run(
    'import_shopify_data',
    { source: 'api', entities: ['customers'], dryRun: false },
    'shop-api',
  );
  assert.equal(shop.result?.totalCreated, 1, JSON.stringify(shop.failure ?? shop.result));
  assert.equal((await commerce.customers.list({})).length, 2);
  const wrong = await run(
    'import_woocommerce_data',
    { ...woo, siteUrl: 'https://another.invalid' },
    'bad-url',
  );
  assert.equal(wrong.ok, false);
  assert.equal(requests, 2);
});
test('missing parser and a partially applied source record cannot return success', async (t) => {
  const { source, run, commerce } = await setup(t, ['import_json']);
  const p = { filePath: 'bad.json', entityType: 'customers', dryRun: false };
  await source('bad.json', '{"wrong":[]}');
  const invalid = await run('import_json', p, 'invalid-file');
  assert.equal(
    invalid.result?.receipt?.error_code,
    'kernel.host_effect_failed',
    JSON.stringify(invalid.failure ?? invalid.result),
  );
  await source('bad.json', JSON.stringify({ customers: [sourceRow('one'), { id: 'bad' }] }));
  const partial = await run('import_json', p, 'partial');
  assert.equal(partial.result?.receipt?.error_code, 'kernel.host_effect_uncertain');
  assert.equal(partial.result.totalCreated, 1);
  await run('import_json', p, 'partial');
  assert.equal((await commerce.customers.list({})).length, 1);
});
test('imports dependency-ordered rows, combines inventory levels, and exposes scoped audit summaries', async (t) => {
  const { source, run, checker, commerce } = await setup(
    t,
    ['import_shopify_data'],
    ['orders.create', 'inventory.item.create'],
  );
  await source(
    'store.json',
    JSON.stringify({
      customers: [sourceRow('buyer')],
      orders: [
        {
          id: 'po',
          customer: { id: 'buyer' },
          currency: 'USD',
          total_price: '12.50',
          financial_status: 'paid',
          line_items: [{ sku: 'SHELF', name: 'Shelf', quantity: 2, price: '6.25' }],
        },
      ],
      inventory: [
        { inventory_item_id: 'I', sku: 'SHELF', location_id: 'east', available: 4 },
        { inventory_item_id: 'I', sku: 'SHELF', location_id: 'west', available: 7 },
      ],
    }),
  );
  const args = {
    source: 'json',
    filePath: 'store.json',
    entities: ['orders', 'inventory', 'customers'],
    dryRun: false,
  };
  const imported = await run('import_shopify_data', args, 'full-store');
  assert.equal(
    imported.result?.totalCreated,
    3,
    JSON.stringify(imported.failure ?? imported.result),
  );
  const orders = await commerce.orders.list({});
  assert.equal(orders.length, 1);
  const stock = await commerce.inventory.getStock('SHELF');
  assert.equal(Number(stock.totalOnHand), 11);
  const history = await checker.executeTool('import_status', {});
  assert.equal(history.result.receiptId, imported.result.receipt.receipt_id);
  const mappings = await checker.executeTool('list_id_mappings', {
    platform: 'shopify',
    entityType: 'orders',
  });
  assert.equal(mappings.result.count, 1);
  assert.equal(mappings.result.mappings[0].statesetId, orders[0].id);
  assert.match(mappings.result.mappings[0].externalIdDigest, /^[a-f0-9]{64}$/);
});
test('overlapping incremental jobs share a stable source creation claim', async (t) => {
  const { run, source, commerce } = await setup(t, ['import_json']);
  await source('overlap.json', JSON.stringify([sourceRow('same-source')]));
  const p = { filePath: 'overlap.json', entityType: 'customers', dryRun: false };
  const [a, b] = await Promise.all([
    run('import_json', p, 'overlap-a'),
    run('import_json', p, 'overlap-b'),
  ]);
  for (const result of [a, b])
    assert.equal(
      result.result.receipt.status,
      'succeeded',
      JSON.stringify(result.failure ?? result.result),
    );
  assert.equal(a.result.totalCreated + b.result.totalCreated, 1);
  assert.equal(a.result.totalSkipped + b.result.totalSkipped, 1);
  assert.equal((await commerce.customers.list({})).length, 1);
  assert.equal((await commerce.integrationMappings.list({ fieldName: 'external_id' })).length, 1);
});
