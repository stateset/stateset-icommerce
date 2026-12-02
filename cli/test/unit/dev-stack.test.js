import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Commerce } from '@stateset/embedded';
import { seedDevStore, buildConnectionSnippets } from '../../src/dev-stack.js';

describe('stateset-dev unified local stack seeding & snippets', () => {
  it('idempotently seeds catalog, inventory, customers, orders, and GL CoA + open period', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-dev-seed-'));
    const dbPath = path.join(tmpDir, 'dev.db');
    try {
      const commerce = new Commerce(dbPath);
      try {
        const first = await seedDevStore(commerce);
        assert.equal(first.products, 3);
        assert.equal(first.customers, 2);
        assert.equal(first.orders, 1);
        assert.ok(first.glAccounts > 0);
        assert.match(first.openPeriodName, /^\d{4}-\d{2}$/);

        // Second run is strictly idempotent (zero duplicate rows).
        const second = await seedDevStore(commerce);
        assert.equal(second.products, 3);
        assert.equal(second.customers, 2);
        assert.equal(second.orders, 1);
      } finally {
        await commerce.close?.();
      }

      const snippets = buildConnectionSnippets({
        mcpUrl: 'http://127.0.0.1:8090',
        studioUrl: 'http://127.0.0.1:4780',
        dbPath,
      });
      assert.equal(
        snippets.claudeDesktopConfig.mcpServers['stateset-dev'].url,
        'http://127.0.0.1:8090/mcp',
      );
      assert.equal(snippets.poppyUrl, 'http://127.0.0.1:8090/.well-known/poppy.json');
      assert.equal(snippets.instinctConfig.mcpUrl, 'http://127.0.0.1:8090/mcp');
      assert.equal(snippets.instinctConfig.protocolRevision, '2026-07-28');
      assert.match(snippets.poppyCheckCmd, /stateset-poppy-check/);
      assert.match(snippets.museConnectorCmd, /stateset-muse/);
      assert.match(snippets.nodeSnippet, /@stateset\/embedded/);
      assert.match(snippets.pythonSnippet, /stateset_embedded/);
      assert.match(snippets.goSnippet, /stateset\.New/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
