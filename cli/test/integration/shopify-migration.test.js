import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import Database from 'better-sqlite3';
import { IdMapStore } from '../../src/adapters/id-map-store.js';
import { ShopifyAdapter } from '../../src/adapters/shopify/index.js';
import { fileSource, migrateShopify, formatReport } from '../../src/migrate/shopify.js';

const fixtures = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  '..',
  'fixtures',
  'shopify-migration',
);

function setup() {
  const commerce = new Commerce(':memory:');
  const db = new Database(':memory:');
  const idMap = new IdMapStore(db);
  const source = fileSource(fixtures, new ShopifyAdapter());
  return { commerce, db, idMap, source };
}

test('migrates customers, catalog, stock and open orders, and verifies them', async () => {
  const { commerce, db, idMap, source } = setup();
  const report = await migrateShopify({ commerce, idMap, source });

  // Customers: three created, one merged on a case-insensitive email, one without an email refused.
  assert.deepEqual(report.counts.customers, {
    source: 5,
    created: 3,
    merged: 1,
    skipped: 0,
    failed: 1,
  });
  // …plus one created later from the guest order's email.
  assert.equal((await commerce.customers.list()).length, 4);
  assert.equal(
    idMap.lookup('shopify', 'customers', '105').statesetId,
    idMap.lookup('shopify', 'customers', '101').statesetId,
  );
  assert.equal((await commerce.customers.getByEmail('noname@example.com')).firstName, 'Unknown');

  // Products keep their Shopify status, so active ones are purchasable.
  assert.deepEqual(report.counts.products, { source: 4, created: 4, skipped: 0, failed: 0 });
  const statuses = Object.fromEntries(
    (await commerce.products.list()).map((p) => [p.slug, p.status]),
  );
  assert.equal(statuses['hex-bolt-m8'], 'active');
  assert.equal(statuses['unreleased-anchor'], 'draft');

  // SKUs the engine cannot hold are renamed, and every rename is reported.
  assert.deepEqual(
    report.skuChanges.map((s) => [s.shopifySku, s.statesetSku]),
    [
      ['', 'SHOPIFY-303'],
      ['TL 242/blue', 'TL-242-blue'],
      ['BOLT-M8-30', 'SHOPIFY-305'],
    ],
  );
  assert.equal((await commerce.products.getVariantBySku('TL-242-blue')).priceExact, '9.99');

  // Orders: three open ones created for what is left to ship; closed and cancelled are not.
  assert.equal(report.counts.orders.source, 5);
  assert.equal(report.counts.orders.created, 3);
  assert.equal(report.counts.orders.notOpen, 2);
  assert.equal(report.counts.orders.failed, 0);
  assert.equal((await commerce.orders.list()).length, 3);

  const first = await commerce.orders.get(idMap.lookup('shopify', 'orders', '501').statesetId);
  assert.equal(first.totalAmountExact, '33.00');
  // Payment status is derived from native payment records, so a Shopify-paid
  // order is flagged in the report and on the order rather than marked paid.
  assert.equal(first.paymentStatus, 'pending');
  assert.match(first.notes, /Shopify order #1001.*do not collect payment again/);
  assert.deepEqual(
    report.paidOnShopify.map((o) => o.order),
    ['#1001', '#1002'],
  );
  assert.deepEqual(first.items.map((i) => [i.sku, i.quantity]).sort(), [
    ['BOLT-M8-30', 50],
    ['SHOPIFY-303', 1],
  ]);
  const partial = await commerce.orders.get(idMap.lookup('shopify', 'orders', '502').statesetId);
  assert.deepEqual(
    partial.items.map((i) => [i.sku, i.quantity]),
    [['BOLT-M8-50', 20]],
  );
  assert.equal(partial.totalAmountExact, '11.00');

  // The guest order got a customer from its email.
  const guest = await commerce.customers.getByEmail('walkin@example.com');
  assert.equal(
    (await commerce.orders.get(idMap.lookup('shopify', 'orders', '503').statesetId)).customerId,
    guest.id,
  );

  // Stock: available equals Shopify's available once open orders hold their units.
  const bolt = await commerce.inventory.getStock('BOLT-M8-30');
  assert.deepEqual(
    [bolt.totalOnHand, bolt.totalAllocated, bolt.totalAvailable],
    ['550', '50', '500'],
  );
  assert.equal((await commerce.inventory.getStock('BOLT-M8-50')).totalAvailable, '120');
  assert.equal((await commerce.inventory.getStock('TL-242-blue')).totalAvailable, '0');
  assert.equal(await commerce.inventory.getStock('SHOPIFY-305'), null); // untracked on Shopify

  // The report says the migration reconciles, and names what it could not carry.
  assert.equal(report.verification.passed, true);
  assert.equal(report.errors, 1); // the customer without an email
  assert.equal(report.ok, false);
  assert.deepEqual(
    report.verification.totalsDifferFromShopify.map((t) => [
      t.order,
      t.statesetTotal,
      t.shopifyTotal,
    ]),
    [
      ['#1001', '33.00', '36.50'],
      ['#1002', '11.00', '55.00'],
    ],
  );
  const text = formatReport(report, { applied: false });
  assert.match(text, /REHEARSAL/);
  assert.match(text, /Verification: PASSED/);
  db.close();
});

test('running it twice changes nothing', async () => {
  const { commerce, db, idMap, source } = setup();
  await migrateShopify({ commerce, idMap, source });
  const again = await migrateShopify({ commerce, idMap, source });

  assert.equal(again.counts.customers.created, 0);
  assert.equal(again.counts.customers.skipped, 4);
  assert.equal(again.counts.products.created, 0);
  assert.equal(again.counts.inventory.created, 0);
  assert.equal(again.counts.orders.created, 0);
  assert.equal(again.counts.orders.skipped, 3);
  assert.equal(again.skuChanges.length, 0);
  assert.equal((await commerce.orders.list()).length, 3);
  assert.equal((await commerce.products.list()).length, 4);
  assert.equal((await commerce.inventory.getStock('BOLT-M8-30')).totalAvailable, '500');
  assert.equal(again.verification.passed, true);
  db.close();
});

test('--orders none migrates the catalog and leaves stock at the Shopify figure', async () => {
  const { commerce, db, idMap, source } = setup();
  const report = await migrateShopify({ commerce, idMap, source, orders: 'none' });
  assert.equal((await commerce.orders.list()).length, 0);
  assert.equal(report.counts.orders.open, 3);
  const bolt = await commerce.inventory.getStock('BOLT-M8-30');
  assert.deepEqual([bolt.totalOnHand, bolt.totalAvailable], ['500', '500']);
  assert.equal(report.verification.passed, true);
  db.close();
});

test('archives every source order, open or not', async () => {
  const { commerce, db, idMap, source } = setup();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'shopify-migration-'));
  const archivePath = path.join(dir, 'orders.jsonl');
  const report = await migrateShopify({ commerce, idMap, source, archivePath });
  const lines = fs
    .readFileSync(archivePath, 'utf8')
    .trim()
    .split('\n')
    .map((l) => JSON.parse(l));
  assert.equal(report.counts.orders.archived, 5);
  assert.deepEqual(
    lines.map((o) => o.id),
    [501, 502, 503, 504, 505],
  );
  fs.rmSync(dir, { recursive: true });
  db.close();
});

test('verification fails when the store does not match the source', async () => {
  const { commerce, db, idMap, source } = setup();
  await migrateShopify({ commerce, idMap, source });
  await commerce.inventory.adjust('BOLT-M8-50', -5, 'drift');
  const again = await migrateShopify({ commerce, idMap, source });
  assert.equal(again.verification.passed, false);
  const stock = again.verification.checks.find((c) => c.name.startsWith('Available stock'));
  assert.deepEqual(stock.mismatches, ['BOLT-M8-50: 115 available, Shopify has 120.']);
  db.close();
});

test('migrates from Shopify admin CSV exports, including stock and shipped lines', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'shopify-migration-csv-'));
  fs.writeFileSync(
    path.join(dir, 'customers_export.csv'),
    'First Name,Last Name,Email\nAda,Lovelace,ada@example.com\nGrace,Hopper,grace@example.com\n',
  );
  fs.writeFileSync(
    path.join(dir, 'products_export.csv'),
    [
      'Handle,Title,Status,Option1 Value,Variant SKU,Variant Price,Variant Inventory Tracker,Variant Inventory Qty',
      'hex-bolt,Hex Bolt,active,30mm,BOLT-30,0.42,shopify,500',
      'hex-bolt,,,50mm,BOLT-50,0.55,shopify,120',
      'gift-wrap,Gift Wrap,active,Default,WRAP,2.00,,0',
    ].join('\n'),
  );
  fs.writeFileSync(
    path.join(dir, 'orders_export.csv'),
    [
      'Name,Email,Financial Status,Fulfillment Status,Currency,Total,Lineitem quantity,Lineitem name,Lineitem price,Lineitem sku,Lineitem fulfillment status,Cancelled at',
      '#2001,ada@example.com,paid,partial,USD,26.50,50,Hex Bolt - 30mm,0.42,BOLT-30,fulfilled,',
      '#2001,ada@example.com,,,,,10,Hex Bolt - 50mm,0.55,BOLT-50,pending,',
      '#2002,ada@example.com,paid,unfulfilled,USD,4.20,10,Hex Bolt - 30mm,0.42,BOLT-30,pending,2026-11-01 10:00:00 -0500',
    ].join('\n'),
  );
  const commerce = new Commerce(':memory:');
  const db = new Database(':memory:');
  const report = await migrateShopify({
    commerce,
    idMap: new IdMapStore(db),
    source: fileSource(dir, new ShopifyAdapter()),
  });

  assert.equal(report.errors, 0, JSON.stringify(report.issues));
  assert.equal(report.verification.passed, true);
  assert.equal(report.ok, true);
  assert.equal(report.counts.customers.created, 2); // no ID column: keyed by email
  assert.equal(report.counts.inventory.created, 2); // gift wrap is untracked
  assert.equal(report.counts.orders.created, 1); // #2002 was cancelled
  const [order] = await commerce.orders.list();
  assert.deepEqual(
    (await commerce.orders.get(order.id)).items.map((i) => [i.sku, i.quantity]),
    [['BOLT-50', 10]],
  );
  assert.equal((await commerce.inventory.getStock('BOLT-30')).totalAvailable, '500');
  const fifty = await commerce.inventory.getStock('BOLT-50');
  assert.deepEqual([fifty.totalOnHand, fifty.totalAvailable], ['130', '120']);
  fs.rmSync(dir, { recursive: true });
  db.close();
});
