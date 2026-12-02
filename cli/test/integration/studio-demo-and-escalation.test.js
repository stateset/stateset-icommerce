/**
 * End-to-end integration test for:
 *   1. `stateset studio --demo` live seeded sandbox
 *   2. Cross-process escalation: `stateset-mcp-canonical --approvals-dir <dir>`
 *      persists an escalated buy request that a separate Studio instance loads,
 *      displays in `/api/approvals`, and resolves via `POST /api/approvals/decide`.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import { createStudioServer } from '../../src/studio/server.js';
import { ApprovalQueue, GovernedApprovalBridge } from '../../src/approvals/index.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const STUDIO_BIN = path.resolve(__dirname, '../../bin/stateset-studio.js');
const MCP_BIN = path.resolve(__dirname, '../../bin/stateset-mcp-canonical.js');

const ENVELOPE = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'escalation-e2e', version: '0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

function spawnAndWaitForUrl(bin, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [bin, ...args], { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    const timer = setTimeout(() => {
      child.kill('SIGTERM');
      reject(new Error(`Timeout starting ${bin}: stdout=${out} stderr=${err}`));
    }, 20_000);

    child.stdout.on('data', (chunk) => {
      out += chunk;
      const match = out.match(/http:\/\/127\.0\.0\.1:\d+/);
      if (match) {
        clearTimeout(timer);
        resolve({ child, url: match[0] });
      }
    });
    child.stderr.on('data', (chunk) => {
      err += chunk;
    });
    child.on('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`${bin} exited early (${code}): ${err}`));
    });
  });
}

function sendStdioRpc(child, id, method, params) {
  return new Promise((resolve, reject) => {
    let buf = '';
    const onData = (chunk) => {
      buf += chunk;
      let idx;
      while ((idx = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, idx).trim();
        buf = buf.slice(idx + 1);
        if (!line) continue;
        const msg = JSON.parse(line);
        if (msg.id === id) {
          child.stdout.off('data', onData);
          clearTimeout(timer);
          resolve(msg);
          return;
        }
      }
    };
    const timer = setTimeout(() => {
      child.stdout.off('data', onData);
      reject(new Error(`Timeout waiting for RPC ${method}`));
    }, 20_000);
    child.stdout.on('data', onData);
    child.stdin.write(
      `${JSON.stringify({ jsonrpc: '2.0', id, method, params: { _meta: ENVELOPE, ...params } })}\n`,
    );
  });
}

describe('Studio --demo sandbox & cross-process MCP -> Studio approval persistence', () => {
  it('boots stateset-studio --demo with seeded commerce data and live interactive approval', async () => {
    const { child, url } = await spawnAndWaitForUrl(STUDIO_BIN, ['--demo', '--port', '0']);
    try {
      const overview = await (await fetch(`${url}/api/overview`)).json();
      assert.equal(overview.counts.customers, 1);
      assert.equal(overview.counts.products, 1);
      assert.equal(overview.counts.orders, 1);
      assert.equal(overview.counts.payments, 1);

      const approvals = await (await fetch(`${url}/api/approvals`)).json();
      assert.equal(approvals.pendingCount, 1);
      assert.equal(approvals.canDecide, true);

      const decideRes = await fetch(`${url}/api/approvals/decide`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ requestId: approvals.items[0].id, decision: 'approve' }),
      });
      assert.equal(decideRes.status, 200);
      const decided = await decideRes.json();
      assert.equal(decided.ok, true);
      assert.equal(decided.resumed, true);
      assert.equal(decided.result.released, true);
    } finally {
      child.kill('SIGTERM');
    }
  });

  it('persists MCP spend escalations to --approvals-dir and resolves them in a separate Studio instance', async () => {
    const approvalsDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-approvals-e2e-'));
    const mcp = spawn(
      process.execPath,
      [
        MCP_BIN,
        '--db',
        ':memory:',
        '--apply',
        '--autonomous-max',
        '100.00',
        '--hard-max',
        '500.00',
        '--approvals-dir',
        approvalsDir,
      ],
      { stdio: ['pipe', 'pipe', 'pipe'] },
    );

    const commerce = new Commerce(':memory:');
    const studioQueue = new ApprovalQueue({ storePath: approvalsDir });
    const studioBridge = new GovernedApprovalBridge({
      queue: studioQueue,
      signingSecret: 'cross-process-studio-secret',
    });
    const studio = createStudioServer({
      commerce,
      dbLabel: ':memory:',
      host: '127.0.0.1',
      port: 0,
      approvalBridge: studioBridge,
    });
    const studioInfo = await studio.start();

    try {
      await sendStdioRpc(mcp, 1, 'tools/call', {
        name: 'commerce_sell',
        arguments: { sku: 'XPROC-1', name: 'Server Rack', price: '250.00', initialQuantity: 5 },
      });
      const escalatedRpc = await sendStdioRpc(mcp, 2, 'tools/call', {
        name: 'commerce_buy',
        arguments: {
          customer: { email: 'xproc@example.com' },
          items: [{ sku: 'XPROC-1', name: 'Server Rack', quantity: 1, unitPrice: '250.00' }],
        },
      });
      const escalated = JSON.parse(escalatedRpc.result.content[0].text);
      assert.equal(escalated.status, 'requires_approval');
      assert.ok(escalated.approval?.requestId);

      // Separate Studio instance reloads from approvalsDir and sees the exact MCP escalation
      const listed = await (await fetch(`${studioInfo.url}/api/approvals`)).json();
      assert.equal(listed.pendingCount, 1);
      assert.equal(listed.items[0].id, escalated.approval.requestId);

      // Approve from Studio
      const decided = await (
        await fetch(`${studioInfo.url}/api/approvals/decide`, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ requestId: escalated.approval.requestId, decision: 'approve' }),
        })
      ).json();
      assert.equal(decided.ok, true);
      assert.equal(decided.decision, 'approved');
    } finally {
      mcp.stdin.end();
      mcp.kill('SIGTERM');
      await studio.stop();
      fs.rmSync(approvalsDir, { recursive: true, force: true });
    }
  });
});
