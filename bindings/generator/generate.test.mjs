import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { generateBindings } from './generate.mjs';

describe('Binding interface generator (spec.yaml -> TS, Python, Go, OpenAPI 3.1 & IR)', () => {
  it('parses spec.yaml domains cleanly and generates TS, Python, Go, OpenAPI 3.1, and IR', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-bindgen-'));
    try {
      const { ir, ts, pyi, go, openapi } = generateBindings({ outDir: tmpDir });
      assert.ok(ir.domains.length >= 19, `expected >=19 domains, got ${ir.domains.length}`);
      const domainNames = new Set(ir.domains.map((d) => d.name));
      assert.ok(domainNames.has('kernel_audit'), 'expected kernel_audit domain');
      assert.ok(!domainNames.has('rust'), 'targets section must not leak into domains');
      assert.ok(!domainNames.has('wasm'), 'targets section must not leak into domains');
      const totalMethods = ir.domains.reduce((n, d) => n + d.methods.length, 0);
      assert.ok(totalMethods >= 115, `expected >=115 methods, got ${totalMethods}`);

      assert.match(ts, /export interface OrdersClient/);
      assert.match(ts, /export interface KernelAuditClient/);
      assert.match(ts, /exportStateProof\(storeId\?: string\): Promise<Record<string, unknown>>;/);
      assert.match(
        ts,
        /exportSignedStateProofMldsa87\(signerId: string, mldsa87SeedHex: string, storeId\?: string\)/,
      );
      assert.match(
        ts,
        /verifyQuorumStateProof\(quorumJson: string, trustedKeysJson: string, requiredThreshold: number\)/,
      );
      assert.match(ts, /export interface GeneratedCommerceClient/);
      assert.match(ts, /readonly orders: OrdersClient;/);
      assert.match(ts, /readonly kernelAudit: KernelAuditClient;/);

      assert.match(pyi, /class OrdersClient:/);
      assert.match(pyi, /class KernelAuditClient:/);
      assert.match(pyi, /def export_state_proof\(self, store_id: Optional\[str\] = None\)/);
      assert.match(pyi, /def export_signed_state_proof_mldsa87\(/);
      assert.match(
        pyi,
        /def verify_quorum_state_proof\(self, quorum_json: str, trusted_keys_json: str, required_threshold: int\)/,
      );
      assert.match(pyi, /class GeneratedCommerceClient:/);
      assert.match(pyi, /def create\(self,/);

      assert.match(go, /type OrdersClient interface \{/);
      assert.match(go, /type KernelAuditClient interface \{/);
      assert.match(go, /ExportStateProof\(ctx context\.Context, storeId string\)/);
      assert.match(
        go,
        /ExportSignedStateProofMldsa87\(ctx context\.Context, signerId string, mldsa87SeedHex string, storeId string\)/,
      );
      assert.match(
        go,
        /VerifyQuorumStateProof\(ctx context\.Context, quorumJson string, trustedKeysJson string, requiredThreshold int32\)/,
      );
      assert.match(go, /type GeneratedCommerceClient interface \{/);
      assert.match(go, /Orders\(\) OrdersClient/);
      assert.match(go, /KernelAudit\(\) KernelAuditClient/);

      const parsedOpenApi = JSON.parse(openapi);
      assert.equal(parsedOpenApi.openapi, '3.1.0');
      assert.ok(Object.keys(parsedOpenApi.paths).length >= 115);
      assert.ok(parsedOpenApi.paths['/api/v1/kernel_audit/export_state_proof']?.get);
      assert.ok(parsedOpenApi.paths['/api/v1/kernel_audit/export_signed_state_proof_mldsa87']?.post);
      assert.ok(parsedOpenApi.paths['/api/v1/kernel_audit/verify_quorum_state_proof']?.post);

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
