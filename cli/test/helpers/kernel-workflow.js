import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createStatesetMcpServer } from '../../src/mcp-server.js';
import { getCommerce, getGlobalManager } from '../../src/database.js';

export async function fixture(t, profile, commands = [], strict = true, options = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'erp-mcp-workflow-'));
  const dbPath = join(dir, 'store.db');
  const kernel = commands.length
    ? {
        strict,
        storeId: 'store:erp',
        principal: {
          id: 'checker',
          kind: 'agent',
          tenantId: 'tenant:erp',
          delegatedBy: 'operator',
          capabilities: commands,
        },
        policy: {
          version: 'erp-test',
          commands: Object.fromEntries(
            commands.map((name) => [
              name,
              {
                required_capabilities: [name],
                requires_approval: false,
                requires_tenant: true,
                requires_store: true,
                allowed_tenant_ids: ['tenant:erp'],
                allowed_store_ids: ['store:erp'],
                requires_agent_delegation: true,
                requires_signed_authority: false,
              },
            ]),
          ),
          trusted_authority_keys: {},
        },
      }
    : undefined;
  const maker = createStatesetMcpServer({
    ...options,
    dbPath,
    allowApply: true,
    toolProfile: profile,
    actorId: 'maker',
    kernel: kernel ? { ...kernel, principal: { ...kernel.principal, id: 'maker' } } : undefined,
  });
  const checker = createStatesetMcpServer({
    ...options,
    dbPath,
    allowApply: true,
    toolProfile: profile,
    actorId: 'checker',
    kernel,
  });
  t.after(async () => {
    await maker.dispose();
    await checker.dispose();
    getGlobalManager().close(dbPath);
    rmSync(dir, { recursive: true, force: true });
  });
  return { maker, checker, commerce: getCommerce(dbPath), kernel, dbPath };
}

export async function call(server, name, params = {}) {
  const response = await server.executeTool(name, params);
  assert.equal(
    response.ok,
    true,
    `${name}: ${JSON.stringify(response.failure ?? response.result)}`,
  );
  assert.equal(response.preview, false, `${name} unexpectedly previewed`);
  return response.result;
}
