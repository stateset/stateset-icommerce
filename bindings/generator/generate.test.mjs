import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { generateBindings } from './generate.mjs';

describe('Binding interface generator (spec.yaml -> TS & Python stubs)', () => {
  it('parses spec.yaml and generates valid TypeScript .d.ts, Python .pyi, and IR', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-bindgen-'));
    try {
      const { ir, ts, pyi, go, openapi } = generateBindings({ outDir: tmpDir });
      assert.ok(ir.domains.length >= 25);
      const totalMethods = ir.domains.reduce((n, d) => n + d.methods.length, 0);
      assert.ok(totalMethods >= 100);

      assert.match(ts, /export interface OrdersClient/);
      assert.match(ts, /export interface GeneratedCommerceClient/);
      assert.match(ts, /readonly orders: OrdersClient;/);

      assert.match(pyi, /class OrdersClient:/);
      assert.match(pyi, /class GeneratedCommerceClient:/);
      assert.match(pyi, /def create\(self,/);

      assert.match(go, /type OrdersClient interface \{/);
      assert.match(go, /type GeneratedCommerceClient interface \{/);
      assert.match(go, /Orders\(\) OrdersClient/);

      const parsedOpenApi = JSON.parse(openapi);
      assert.equal(parsedOpenApi.openapi, '3.1.0');
      assert.ok(Object.keys(parsedOpenApi.paths).length >= 100);

      assert.ok(fs.existsSync(path.join(tmpDir, 'commerce.generated.d.ts')));
      assert.ok(fs.existsSync(path.join(tmpDir, 'commerce_generated.pyi')));
      assert.ok(fs.existsSync(path.join(tmpDir, 'commerce_generated.go')));
      assert.ok(fs.existsSync(path.join(tmpDir, 'openapi.generated.json')));
      assert.ok(fs.existsSync(path.join(tmpDir, 'ir.json')));
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
