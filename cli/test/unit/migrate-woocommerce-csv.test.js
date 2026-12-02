import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import Database from 'better-sqlite3';
import { Commerce } from '@stateset/embedded';
import { IdMapStore } from '../../src/adapters/id-map-store.js';
import { WooCommerceAdapter } from '../../src/adapters/woocommerce/index.js';
import { wooFileSource, migrateWooCommerce, formatWooReport } from '../../src/migrate/woocommerce.js';
import { csvFileSource, migrateCsv, formatCsvReport, parseCsv } from '../../src/migrate/csv.js';

describe('Multi-platform deterministic migration (WooCommerce & CSV)', () => {
  it('migrates WooCommerce JSON exports idempotently and archives closed orders', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-woo-'));
    try {
      fs.writeFileSync(
        path.join(tmpDir, 'customers.json'),
        JSON.stringify([
          { id: 101, email: 'woo@example.com', first_name: 'Grace', last_name: 'Hopper' },
        ]),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'products.json'),
        JSON.stringify([
          {
            id: 201,
            name: 'Compiler Mug',
            sku: 'WOO-MUG-1',
            price: '18.50',
            manage_stock: true,
            stock_quantity: 25,
          },
        ]),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'orders.json'),
        JSON.stringify([
          {
            id: 301,
            number: '301',
            status: 'processing',
            currency: 'USD',
            total: '37.00',
            customer_id: 101,
            billing: { email: 'woo@example.com', first_name: 'Grace', last_name: 'Hopper' },
            line_items: [{ id: 1, product_id: 201, sku: 'WOO-MUG-1', name: 'Compiler Mug', quantity: 2, price: '18.50' }],
          },
          {
            id: 302,
            number: '302',
            status: 'completed',
            currency: 'USD',
            total: '18.50',
            customer_id: 101,
            billing: { email: 'woo@example.com' },
            line_items: [{ id: 2, product_id: 201, sku: 'WOO-MUG-1', name: 'Compiler Mug', quantity: 1, price: '18.50' }],
          },
        ]),
      );

      const commerce = new Commerce(':memory:');
      const idMapDb = new Database(':memory:');
      const idMap = new IdMapStore(idMapDb);
      const source = wooFileSource(tmpDir, new WooCommerceAdapter());
      const archivePath = path.join(tmpDir, 'archive.jsonl');

      const first = await migrateWooCommerce({ commerce, idMap, source, archivePath });
      assert.equal(first.ok, true);
      assert.equal(first.customers.created, 1);
      assert.equal(first.products.created, 1);
      assert.equal(first.inventory.created, 1);
      assert.equal(first.orders.created, 1);
      assert.equal(first.orders.archived, 1);
      assert.ok(fs.existsSync(archivePath));
      assert.match(formatWooReport(first), /CLEAN/);

      // Second run is idempotent
      const second = await migrateWooCommerce({ commerce, idMap, source });
      assert.equal(second.customers.created, 0);
      assert.equal(second.customers.skipped, 1);
      assert.equal(second.products.created, 0);
      assert.equal(second.orders.created, 0);
      idMapDb.close();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('parses RFC 4180 CSV and imports customers, products, inventory, and orders', async () => {
    const parsed = parseCsv('sku,name,price\n"SKU-1","Widget, ""Pro""",19.99\n');
    assert.equal(parsed.length, 1);
    assert.equal(parsed[0].name, 'Widget, "Pro"');

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-csv-'));
    try {
      fs.writeFileSync(
        path.join(tmpDir, 'customers.csv'),
        'id,email,first_name,last_name\nc1,csv@example.com,Linus,Torvalds\n',
      );
      fs.writeFileSync(
        path.join(tmpDir, 'products.csv'),
        'id,sku,name,price,quantity\np1,CSV-KEY-1,Mechanical Keyboard,149.95,12\n',
      );
      fs.writeFileSync(
        path.join(tmpDir, 'orders.csv'),
        'order_id,customer_email,sku,name,quantity,unit_price,currency\no1,csv@example.com,CSV-KEY-1,Mechanical Keyboard,1,149.95,USD\n',
      );

      const commerce = new Commerce(':memory:');
      const idMapDb = new Database(':memory:');
      const report = await migrateCsv({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source: csvFileSource(tmpDir),
      });

      assert.equal(report.ok, true);
      assert.equal(report.customers.created, 1);
      assert.equal(report.products.created, 1);
      assert.equal(report.inventory.created, 1);
      assert.equal(report.orders.created, 1);
      assert.match(formatCsvReport(report), /CLEAN/);
      idMapDb.close();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
