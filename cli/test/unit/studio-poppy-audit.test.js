import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { Commerce } from '@stateset/embedded';
import { createStudioServer } from '../../src/studio/server.js';
import { verifyAuditBundle } from '../../bin/stateset-verify.js';

describe('StateSet Studio Poppy v1.0 & KernelAudit bundle endpoints', () => {
  it('serves /api/poppy preview manifest and /api/audit-bundle with offline verification', async () => {
    const commerce = new Commerce(':memory:');
    const studio = createStudioServer({
      commerce,
      dbLabel: ':memory:',
      host: '127.0.0.1',
      port: 0,
      mcpUrl: 'http://127.0.0.1:8090',
    });
    const { url } = await studio.start();
    try {
      const html = await (await fetch(`${url}/`)).text();
      assert.match(html, /data-view="poppy"/);
      assert.match(html, /\/api\/audit-bundle\?download=1/);

      const poppyRes = await fetch(`${url}/api/poppy`);
      assert.equal(poppyRes.status, 200);
      const poppy = await poppyRes.json();
      assert.equal(poppy.ok, true);
      assert.equal(poppy.poppyVersion, '1.0');
      assert.equal(poppy.mcpUrl, 'http://127.0.0.1:8090/mcp');
      assert.equal(poppy.poppyUrl, 'http://127.0.0.1:8090/.well-known/poppy.json');
      assert.equal(poppy.manifest.protocol_version, '1.0');
      assert.equal(poppy.manifest.auth.dpop_supported, true);
      const mcpApi = poppy.manifest.apis.find((a) => a.type === 'mcp');
      assert.equal(mcpApi.url, 'http://127.0.0.1:8090/mcp');
      assert.equal(mcpApi.protocol_revision, '2026-07-28');
      assert.match(poppy.quickstarts.poppyCheck, /stateset-poppy-check/);
      assert.match(poppy.quickstarts.museConnector, /stateset-muse/);
      assert.match(poppy.quickstarts.mcpHttpOauth, /stateset-mcp-http/);

      const auditRes = await fetch(`${url}/api/audit-bundle`);
      assert.equal(auditRes.status, 200);
      const audit = await auditRes.json();
      assert.equal(audit.ok, true);
      assert.equal(audit.available, true);
      assert.equal(audit.verification.valid, true);
      assert.equal(audit.bundle.contract_version, '1.0');
      assert.equal(audit.bundle.algorithm, 'sha256-jcs-v1');

      const downloadRes = await fetch(`${url}/api/audit-bundle?download=1`);
      assert.equal(downloadRes.status, 200);
      assert.match(
        downloadRes.headers.get('content-disposition') || '',
        /stateset-audit-bundle\.json/,
      );
      const rawBundle = await downloadRes.json();
      const verified = verifyAuditBundle(rawBundle);
      assert.equal(verified.valid, true);
    } finally {
      await studio.stop();
      await commerce.close?.();
    }
  });

  it('degrades cleanly on /api/audit-bundle when commerce has no kernelAudit surface', async () => {
    const mockCommerce = {
      customers: { list: async () => [] },
      products: { list: async () => [] },
      orders: { list: async () => [] },
      payments: { list: async () => [] },
      returns: { list: async () => [] },
    };
    const studio = createStudioServer({
      commerce: mockCommerce,
      dbLabel: 'mock-store',
      host: '127.0.0.1',
      port: 0,
    });
    const { url } = await studio.start();
    try {
      const res = await fetch(`${url}/api/audit-bundle`);
      assert.equal(res.status, 200);
      const body = await res.json();
      assert.equal(body.ok, true);
      assert.equal(body.available, false);
      assert.equal(body.bundle, null);
    } finally {
      await studio.stop();
    }
  });
});
