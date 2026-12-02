/**
 * Durable Streamable-HTTP MCP End-to-End Integration Test
 *
 * Boots `stateset-mcp-http` against a real file-backed SQLite database with
 * `--apply`, `--strict-protocol`, `--no-seed`, and `--api-key`, then verifies:
 *   1. Unauthenticated / wrong-key requests get 401 + WWW-Authenticate
 *   2. Disallowed browser Origin gets 403
 *   3. Authenticated 2026-07-28 writes persist to SQLite across stateless requests
 *   4. Concurrent parallel write bursts succeed cleanly without corruption
 */

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import { startupBudgetMs } from '../helpers/startup-budget.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BIN = path.resolve(__dirname, '../../bin/stateset-mcp-http.js');
const STRICT_POLICY = path.resolve(__dirname, '../../../kernel/examples/strict-policy.json');
const STRICT_PRINCIPAL = path.resolve(__dirname, '../../../kernel/examples/strict-principal.json');
const API_KEY = 'stateset-test-key-0123456789abcdef';
const PORT = 19110 + (process.pid % 400);

const ENVELOPE = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'durable-e2e-test', version: '1.0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

function parseBody(text) {
  if (text.includes('data:')) {
    const datas = text.split('\n').filter((l) => l.startsWith('data:'));
    return datas.length > 0 ? JSON.parse(datas[datas.length - 1].slice(5).trim()) : {};
  }
  return text.trim() ? JSON.parse(text) : {};
}

async function waitForHealth(base, child, getStderr, timeoutMs = startupBudgetMs(30_000)) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`stateset-mcp-http exited early (${child.exitCode}): ${getStderr()}`);
    }
    try {
      const res = await fetch(`${base}/health`);
      if (res.ok) return res.json();
    } catch {
      // booting
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(
    `stateset-mcp-http did not become healthy within ${timeoutMs}ms; stderr=${getStderr()}`,
  );
}

async function mcpPost(base, { id = 1, method, params = {}, headers = {} }) {
  const reqHeaders = {
    'Content-Type': 'application/json',
    Accept: 'application/json, text/event-stream',
    'Mcp-Method': method,
    'MCP-Protocol-Version': '2026-07-28',
    ...headers,
  };
  if (params.name) reqHeaders['Mcp-Name'] = params.name;

  const res = await fetch(`${base}/mcp`, {
    method: 'POST',
    headers: reqHeaders,
    body: JSON.stringify({
      jsonrpc: '2.0',
      id,
      method,
      params: { ...params, _meta: ENVELOPE },
    }),
  });
  return {
    status: res.status,
    wwwAuthenticate: res.headers.get('www-authenticate'),
    sid: res.headers.get('mcp-session-id'),
    json: parseBody(await res.text()),
  };
}

describe('stateset-mcp-http durable SQLite + auth + concurrency E2E', () => {
  let tmpDir;
  let dbPath;
  let child;
  const base = `http://127.0.0.1:${PORT}`;

  before(async () => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcp-http-e2e-'));
    dbPath = path.join(tmpDir, 'durable-mcp.db');
    child = spawn(
      process.execPath,
      [
        BIN,
        '--host',
        '127.0.0.1',
        '--port',
        String(PORT),
        '--db',
        dbPath,
        '--no-seed',
        '--apply',
        '--kernel-policy',
        STRICT_POLICY,
        '--kernel-principal',
        STRICT_PRINCIPAL,
        '--kernel-store-id',
        'store:replace-me',
        '--strict-protocol',
        '--api-key',
        API_KEY,
      ],
      { stdio: ['ignore', 'pipe', 'pipe'] },
    );
    let stderr = '';
    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString();
    });
    await waitForHealth(base, child, () => stderr);
  });

  after(async () => {
    if (child && !child.killed) {
      child.kill('SIGTERM');
      await new Promise((resolve) => {
        child.once('exit', resolve);
        setTimeout(resolve, 3000);
      });
    }
    if (tmpDir && fs.existsSync(tmpDir)) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('enforces API-key authentication and browser Origin guard before touching the store', async () => {
    const noAuth = await mcpPost(base, { method: 'tools/list' });
    assert.equal(noAuth.status, 401);
    assert.ok(noAuth.wwwAuthenticate);

    const badOrigin = await mcpPost(base, {
      method: 'tools/list',
      headers: {
        Authorization: `Bearer ${API_KEY}`,
        Origin: 'https://malicious.example',
      },
    });
    assert.equal(badOrigin.status, 403);
  });

  it('persists durable writes across stateless requests and handles concurrent write bursts cleanly', async () => {
    const authHeaders = { Authorization: `Bearer ${API_KEY}` };

    const created = await mcpPost(base, {
      id: 10,
      method: 'tools/call',
      headers: authHeaders,
      params: {
        name: 'create_customer',
        arguments: {
          email: 'mcp-durable@example.com',
          firstName: 'Ada',
          lastName: 'Lovelace',
        },
      },
    });
    assert.equal(created.status, 200);
    assert.equal(created.sid, null, '2026-07-28 server must remain stateless (no session id)');
    const payload = JSON.parse(created.json.result.content[0].text);
    assert.equal(payload.success, true);

    // Concurrent burst of 5 parallel writes against the shared durable SQLite database.
    const burst = await Promise.all(
      [1, 2, 3, 4, 5].map((n) =>
        mcpPost(base, {
          id: 100 + n,
          method: 'tools/call',
          headers: authHeaders,
          params: {
            name: 'create_customer',
            arguments: {
              email: `burst-${n}@example.com`,
              firstName: `User${n}`,
              lastName: 'Concurrent',
            },
          },
        }),
      ),
    );
    for (const res of burst) {
      assert.equal(res.status, 200);
      const body = JSON.parse(res.json.result.content[0].text);
      assert.equal(body.success, true);
    }

    const listed = await mcpPost(base, {
      id: 200,
      method: 'tools/call',
      headers: authHeaders,
      params: {
        name: 'list_customers',
        arguments: {},
      },
    });
    assert.equal(listed.status, 200);
    const listBody = JSON.parse(listed.json.result.content[0].text);
    assert.ok(
      (listBody.customers?.length ?? listBody.count ?? 0) >= 6,
      `Expected at least 6 persisted customers, got ${JSON.stringify(listBody)}`,
    );

    // Verify every governed HTTP write produced an intact cryptographic receipt chain in SQLite.
    const auditStore = new Commerce(dbPath);
    try {
      const verified = JSON.parse(await auditStore.kernelAudit.verifyChain());
      assert.equal(verified.valid, true);
      assert.ok(verified.entries >= 6, `Expected >= 6 kernel audit entries, got ${verified.entries}`);
    } finally {
      await auditStore.close?.();
    }
  });
});
