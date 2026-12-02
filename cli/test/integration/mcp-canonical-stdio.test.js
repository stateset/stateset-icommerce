/**
 * End-to-end stdio MCP integration test for `stateset-mcp-canonical`.
 *
 * Spawns the real `cli/bin/stateset-mcp-canonical.js` binary and drives it over
 * line-delimited JSON-RPC (MCP protocol 2026-07-28) to verify:
 *   - Exactly 9 tools exposed (8 canonical verbs + commerce_discover_tools)
 *   - Preview-by-default safety when `--apply` is omitted
 *   - Full end-to-end `commerce_sell` -> `commerce_quote` -> `commerce_buy`
 *   - Exact-decimal `--autonomous-max` escalation & `--hard-max` fail-closed denial
 *   - Progressive discovery across the 990+ domain catalog via `commerce_discover_tools`
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BIN = path.resolve(__dirname, '../../bin/stateset-mcp-canonical.js');

const ENVELOPE = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'canonical-stdio-test', version: '0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

function spawnCanonicalClient(args = []) {
  const child = spawn(process.execPath, [BIN, ...args], { stdio: ['pipe', 'pipe', 'pipe'] });
  const pending = new Map();
  let buffer = '';
  let stderr = '';
  let nextId = 1;

  child.stderr.on('data', (chunk) => {
    stderr += chunk;
  });

  child.stdout.on('data', (chunk) => {
    buffer += chunk;
    let newline;
    while ((newline = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, newline).trim();
      buffer = buffer.slice(newline + 1);
      if (!line) continue;
      const message = JSON.parse(line);
      const waiter = pending.get(message.id);
      if (waiter) {
        pending.delete(message.id);
        clearTimeout(waiter.timer);
        waiter.resolve(message);
      }
    }
  });

  const rejectAll = (err) => {
    for (const { reject, timer } of pending.values()) {
      clearTimeout(timer);
      reject(err);
    }
    pending.clear();
  };

  child.on('error', rejectAll);
  child.on('exit', (code, signal) => {
    rejectAll(
      new Error(`stateset-mcp-canonical exited (code=${code}, signal=${signal}): ${stderr.trim()}`),
    );
  });

  return {
    request(method, params = {}) {
      const id = nextId++;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(`Timeout waiting for ${method} (stderr: ${stderr.trim()})`));
        }, 20_000);
        pending.set(id, { resolve, reject, timer });
        const payload = {
          jsonrpc: '2.0',
          id,
          method,
          params: { _meta: ENVELOPE, ...params },
        };
        child.stdin.write(`${JSON.stringify(payload)}\n`);
      });
    },
    close() {
      child.stdin.end();
      child.kill('SIGTERM');
    },
  };
}

function parseToolText(rpcResponse) {
  const text = rpcResponse?.result?.content?.[0]?.text;
  assert.ok(text, `Expected text content in MCP response: ${JSON.stringify(rpcResponse)}`);
  return JSON.parse(text);
}

describe('stateset-mcp-canonical stdio MCP protocol', () => {
  it('exposes exactly 9 tools and enforces preview-only by default', async () => {
    const client = spawnCanonicalClient(['--db', ':memory:']);
    try {
      const listResp = await client.request('tools/list');
      const names = (listResp.result?.tools || []).map((t) => t.name).sort();
      assert.deepEqual(names, [
        'commerce_buy',
        'commerce_discover_tools',
        'commerce_fulfill',
        'commerce_pay',
        'commerce_quote',
        'commerce_refund',
        'commerce_return_order',
        'commerce_sell',
        'commerce_subscribe',
      ]);

      const preview = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_sell',
          arguments: { sku: 'MCP-PREV-1', name: 'Preview Mug', price: '15.00', initialQuantity: 5 },
        }),
      );
      assert.equal(preview.status, 'preview');
    } finally {
      client.close();
    }
  });

  it('executes governed buy, enforces autonomous/hard spend caps, and discovers extended tools over stdio', async () => {
    const client = spawnCanonicalClient([
      '--db',
      ':memory:',
      '--apply',
      '--autonomous-max',
      '100.00',
      '--hard-max',
      '500.00',
    ]);
    try {
      const sold = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_sell',
          arguments: { sku: 'MCP-UNIT-1', name: 'Widget', price: '40.00', initialQuantity: 20 },
        }),
      );
      assert.equal(sold.status, 'succeeded');

      const quoted = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_quote',
          arguments: {
            items: [{ sku: 'MCP-UNIT-1', quantity: 2, unitPrice: '40.00' }],
            taxRate: '0.0825',
          },
        }),
      );
      assert.equal(quoted.status, 'succeeded');
      assert.equal(quoted.result.subtotal, '80.00');
      assert.equal(quoted.result.allInStock, true);

      // Under autonomous cap ($80 <= $100) -> succeeds
      const bought = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_buy',
          arguments: {
            customer: { email: 'mcp-buyer@example.com' },
            items: [{ sku: 'MCP-UNIT-1', name: 'Widget', quantity: 2, unitPrice: '40.00' }],
            payImmediately: true,
          },
        }),
      );
      assert.equal(bought.status, 'succeeded');
      assert.equal(bought.result.total, '80.00');

      // Above autonomous cap ($200 > $100, <= $500) -> requires_approval
      const escalated = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_buy',
          arguments: {
            customer: { email: 'mcp-buyer@example.com' },
            items: [{ sku: 'MCP-UNIT-1', name: 'Widget', quantity: 5, unitPrice: '40.00' }],
          },
        }),
      );
      assert.equal(escalated.status, 'requires_approval');

      // Above hard cap ($600 > $500) -> denied fail-closed
      const denied = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_buy',
          arguments: {
            customer: { email: 'mcp-buyer@example.com' },
            items: [{ sku: 'MCP-UNIT-1', name: 'Widget', quantity: 15, unitPrice: '40.00' }],
          },
        }),
      );
      assert.equal(denied.status, 'denied');

      // Progressive discovery finds extended ERP tools
      const discovered = parseToolText(
        await client.request('tools/call', {
          name: 'commerce_discover_tools',
          arguments: { query: 'general ledger journal', limit: 5 },
        }),
      );
      assert.ok(discovered.count > 0);
      assert.ok(discovered.totalCatalogSize > 500);
    } finally {
      client.close();
    }
  });
});
