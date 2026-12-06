/**
 * End-to-end subprocess CLI tests for `stateset-db` and multi-platform `stateset-migrate`.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DB_BIN = path.resolve(__dirname, '../../bin/stateset-db.js');
const MIGRATE_BIN = path.resolve(__dirname, '../../bin/stateset-migrate.js');

function runBin(bin, args) {
  return execFileSync(process.execPath, [bin, ...args], { encoding: 'utf8' });
}

describe('CLI end-to-end: stateset-migrate (csv/stripe) & stateset-db (export/import/inspect/parity)', () => {
  it('migrates CSV via CLI preview then --apply, exports portable JSON, imports into a fresh DB, and inspects it', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-cli-e2e-'));
    try {
      const csvDir = path.join(tmpDir, 'csv-src');
      fs.mkdirSync(csvDir);
      fs.writeFileSync(
        path.join(csvDir, 'customers.csv'),
        'id,email,first_name,last_name\nc1,e2e@example.com,Ada,Lovelace\n',
      );
      fs.writeFileSync(
        path.join(csvDir, 'products.csv'),
        'id,sku,name,price,quantity\np1,E2E-SKU-1,Optical Sensor,89.50,15\n',
      );

      const srcDb = path.join(tmpDir, 'source.db');
      const dstDb = path.join(tmpDir, 'target.db');
      const dumpJson = path.join(tmpDir, 'export.json');

      // 1. Preview migration does NOT create source.db
      const preview = JSON.parse(runBin(MIGRATE_BIN, ['csv', '--from', csvDir, '--db', srcDb, '--json']));
      assert.equal(preview.ok, true);
      assert.equal(preview.applied, false);
      assert.equal(fs.existsSync(srcDb), false);

      // 2. Apply migration creates source.db
      const applied = JSON.parse(
        runBin(MIGRATE_BIN, ['csv', '--from', csvDir, '--db', srcDb, '--apply', '--json']),
      );
      assert.equal(applied.ok, true);
      assert.equal(applied.applied, true);
      assert.equal(applied.customers.created, 1);
      assert.equal(applied.products.created, 1);
      assert.equal(fs.existsSync(srcDb), true);

      // 3. Inspect source.db
      const inspected = JSON.parse(runBin(DB_BIN, ['inspect', '--db', srcDb, '--json']));
      assert.equal(inspected.integrityOk, true);
      assert.equal(inspected.postgresReadiness.ready, true);

      // 4. Export portability envelope from source.db
      runBin(DB_BIN, ['export', '--db', srcDb, '--out', dumpJson]);
      const envelope = JSON.parse(fs.readFileSync(dumpJson, 'utf8'));
      assert.equal(envelope.format_version, 1);
      assert.equal(envelope.counts.customers, 1);
      assert.equal(envelope.counts.products, 1);

      // 5. Preview import into dstDb (does not create dstDb)
      const importPreview = JSON.parse(
        runBin(DB_BIN, ['import', '--in', dumpJson, '--db', dstDb, '--json']),
      );
      assert.equal(importPreview.ok, true);
      assert.equal(importPreview.applied, false);
      assert.equal(fs.existsSync(dstDb), false);

      // 6. Apply import into dstDb
      const importApplied = JSON.parse(
        runBin(DB_BIN, ['import', '--in', dumpJson, '--db', dstDb, '--apply', '--json']),
      );
      assert.equal(importApplied.ok, true);
      assert.equal(importApplied.applied, true);
      assert.equal(importApplied.customers.created, 1);
      assert.equal(importApplied.products.created, 1);
      assert.equal(fs.existsSync(dstDb), true);

      // 7. Parity JSON command
      const parity = JSON.parse(runBin(DB_BIN, ['parity', '--json']));
      assert.ok(parity.domains.length >= 20);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('migrates Checkout.com and Adyen JSON exports via stateset-migrate preview and --apply', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pay-migrate-e2e-'));
    try {
      const ckoDir = path.join(tmpDir, 'cko');
      const adyenDir = path.join(tmpDir, 'adyen');
      fs.mkdirSync(ckoDir);
      fs.mkdirSync(adyenDir);

      fs.writeFileSync(
        path.join(ckoDir, 'payments.json'),
        JSON.stringify([{ id: 'pay_e2e_cko', amount: 1999, currency: 'USD', status: 'Captured' }]),
      );
      fs.writeFileSync(
        path.join(adyenDir, 'payments.json'),
        JSON.stringify([
          {
            pspReference: 'PSP-E2E-ADYEN',
            resultCode: 'Authorised',
            captured: true,
            amount: { value: 2500, currency: 'EUR' },
          },
        ]),
      );

      const ckoDb = path.join(tmpDir, 'cko.db');
      const ckoPreview = JSON.parse(
        runBin(MIGRATE_BIN, ['checkout-com', '--from', ckoDir, '--db', ckoDb, '--json']),
      );
      assert.equal(ckoPreview.ok, true);
      assert.equal(ckoPreview.applied, false);
      assert.equal(ckoPreview.payments.created, 1);
      assert.equal(fs.existsSync(ckoDb), false);

      const ckoApplied = JSON.parse(
        runBin(MIGRATE_BIN, ['checkout.com', '--from', ckoDir, '--db', ckoDb, '--apply', '--json']),
      );
      assert.equal(ckoApplied.ok, true);
      assert.equal(ckoApplied.applied, true);
      assert.equal(ckoApplied.payments.created, 1);
      assert.equal(fs.existsSync(ckoDb), true);

      const adyenDb = path.join(tmpDir, 'adyen.db');
      const adyenPreview = JSON.parse(
        runBin(MIGRATE_BIN, ['adyen', '--from', adyenDir, '--db', adyenDb, '--json']),
      );
      assert.equal(adyenPreview.ok, true);
      assert.equal(adyenPreview.applied, false);
      assert.equal(adyenPreview.payments.created, 1);
      assert.equal(fs.existsSync(adyenDb), false);

      const adyenApplied = JSON.parse(
        runBin(MIGRATE_BIN, ['adyen', '--from', adyenDir, '--db', adyenDb, '--apply', '--json']),
      );
      assert.equal(adyenApplied.ok, true);
      assert.equal(adyenApplied.applied, true);
      assert.equal(adyenApplied.payments.created, 1);
      assert.equal(fs.existsSync(adyenDb), true);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
