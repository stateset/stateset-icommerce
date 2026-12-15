import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createMcpHandler } from '@modelcontextprotocol/server';
import { createStatesetV2McpServer } from '../../src/mcp/v2-server.js';
import { createStatesetMcpServer } from '../../src/mcp-server.js';
import { createCanonicalMcpServer } from '../../src/mcp/canonical-mcp-server.js';
import { buildToolAnnotations } from '../../src/mcp/spec-primitives.js';
import { verifyStateProofOffline } from '../../bin/stateset-verify.js';

const ENVELOPE = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'spec-test', version: '1.0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

async function rpcCall(handler, method, params = {}, id = 1) {
  const headers = {
    'content-type': 'application/json',
    accept: 'application/json, text/event-stream',
    'mcp-protocol-version': '2026-07-28',
    'mcp-method': method,
  };
  if (params.name || params.uri) headers['mcp-name'] = params.name || params.uri;
  const req = new Request('http://localhost/mcp', {
    method: 'POST',
    headers,
    body: JSON.stringify({
      jsonrpc: '2.0',
      id,
      method,
      params: { ...params, _meta: ENVELOPE },
    }),
  });
  const res = await handler.fetch(req);
  const text = await res.text();
  assert.equal(res.status, 200, `status ${res.status}: ${text}`);
  if (text.includes('data:')) {
    const datas = text.split('\n').filter((l) => l.startsWith('data:'));
    return JSON.parse(datas[datas.length - 1].slice(5).trim());
  }
  return JSON.parse(text);
}

describe('MCP 2026-07-28 spec primitives (tool annotations, resources, prompts)', () => {
  it('derives accurate MCP ToolAnnotations from permission, domain, and tool name', () => {
    const readTool = buildToolAnnotations({ name: 'list_orders', permission: 'read', policyDomain: 'orders' });
    assert.equal(readTool.title, 'List Orders');
    assert.equal(readTool.readOnlyHint, true);
    assert.equal(readTool.destructiveHint, false);
    assert.equal(readTool.idempotentHint, true);
    assert.equal(readTool.openWorldHint, false);

    const destructiveTool = buildToolAnnotations({ name: 'cancel_order', permission: 'write', policyDomain: 'orders' });
    assert.equal(destructiveTool.readOnlyHint, false);
    assert.equal(destructiveTool.destructiveHint, true);
    assert.equal(destructiveTool.idempotentHint, true);

    const createTool = buildToolAnnotations({ name: 'create_customer', permission: 'write', policyDomain: 'customers' });
    assert.equal(createTool.readOnlyHint, false);
    assert.equal(createTool.destructiveHint, false);
    assert.equal(createTool.idempotentHint, false);

    const openWorldTool = buildToolAnnotations({ name: 'x402_settle_intent_onchain', permission: 'write', policyDomain: 'x402' });
    assert.equal(openWorldTool.openWorldHint, true);
  });

  it('advertises tool annotations, live resources (including offline-verifiable state proof), and prompts on v2 server', async () => {
    const mockCommerce = {
      orders: { list: async () => [{ id: 'ord-1', currency: 'USD', totalAmountExact: '49.95' }] },
      customers: { list: async () => [{ id: 'cust-1', email: 'ada@example.com' }] },
      products: { list: async () => [{ id: 'prod-1', name: 'Merino Tee' }] },
      inventory: { list: async () => [{ sku: 'TEE-M', onHand: 25 }] },
    };

    const handler = createMcpHandler(() =>
      createStatesetV2McpServer({
        createServer: createStatesetMcpServer,
        commerce: mockCommerce,
        dbPath: ':memory:',
        allowApply: false,
        toolProfile: 'core',
      }),
    );

    // 1. Every tool in tools/list carries MCP ToolAnnotations
    const toolsRes = await rpcCall(handler, 'tools/list');
    assert.ok(toolsRes.result.tools.length > 100);
    for (const tool of toolsRes.result.tools) {
      assert.ok(tool.annotations, `${tool.name} must advertise annotations`);
      assert.equal(typeof tool.annotations.readOnlyHint, 'boolean');
      assert.equal(typeof tool.annotations.destructiveHint, 'boolean');
      assert.equal(typeof tool.annotations.idempotentHint, 'boolean');
      assert.equal(typeof tool.annotations.openWorldHint, 'boolean');
    }
    const listOrders = toolsRes.result.tools.find((t) => t.name === 'list_orders');
    assert.equal(listOrders.annotations.readOnlyHint, true);
    assert.equal(listOrders.annotations.destructiveHint, false);

    const cancelOrder = toolsRes.result.tools.find((t) => t.name === 'cancel_order');
    assert.equal(cancelOrder.annotations.readOnlyHint, false);
    assert.equal(cancelOrder.annotations.destructiveHint, true);

    // 2. resources/list & resources/read (summary, capabilities, offline-verifiable state proof)
    const resourcesRes = await rpcCall(handler, 'resources/list', {}, 2);
    const uris = resourcesRes.result.resources.map((r) => r.uri);
    assert.ok(uris.includes('stateset://store/summary'));
    assert.ok(uris.includes('stateset://store/state-proof'));
    assert.ok(uris.includes('stateset://store/capabilities'));

    const summaryRes = await rpcCall(handler, 'resources/read', { uri: 'stateset://store/summary' }, 3);
    const summary = JSON.parse(summaryRes.result.contents[0].text);
    assert.equal(summary.counts.orders, 1);
    assert.equal(summary.counts.customers, 1);
    assert.equal(summary.write_mode, 'preview');

    const proofRes = await rpcCall(handler, 'resources/read', { uri: 'stateset://store/state-proof' }, 4);
    const proof = JSON.parse(proofRes.result.contents[0].text);
    const check = verifyStateProofOffline(proof);
    assert.equal(check.valid, true, `state-proof resource must verify offline: ${check.errors.join(', ')}`);

    // 3. prompts/list & prompts/get
    const promptsRes = await rpcCall(handler, 'prompts/list', {}, 5);
    const promptNames = promptsRes.result.prompts.map((p) => p.name);
    assert.ok(promptNames.includes('checkout_flow'));
    assert.ok(promptNames.includes('refund_triage'));
    assert.ok(promptNames.includes('store_audit_proof'));
    assert.ok(promptNames.includes('inventory_restock_review'));

    const promptGet = await rpcCall(handler, 'prompts/get', { name: 'store_audit_proof' }, 6);
    assert.equal(promptGet.result.messages.length, 1);
    assert.match(promptGet.result.messages[0].content.text, /stateset:\/\/store\/state-proof/);
  });

  it('advertises tool annotations, resources, and prompts on compact 9-tool canonical server', async () => {
    const mockCommerce = {
      orders: { list: async () => [] },
      customers: { list: async () => [] },
      products: { list: async () => [] },
      inventory: { list: async () => [] },
    };
    const handler = createMcpHandler(() =>
      createCanonicalMcpServer({ commerce: mockCommerce, allowApply: false }),
    );
    const toolsRes = await rpcCall(handler, 'tools/list');
    assert.equal(toolsRes.result.tools.length, 9);
    const quote = toolsRes.result.tools.find((t) => t.name === 'commerce_quote');
    assert.equal(quote.annotations.readOnlyHint, true);
    const refund = toolsRes.result.tools.find((t) => t.name === 'commerce_refund');
    assert.equal(refund.annotations.destructiveHint, true);

    const resourcesRes = await rpcCall(handler, 'resources/list', {}, 2);
    assert.equal(resourcesRes.result.resources.length, 3);
    const promptsRes = await rpcCall(handler, 'prompts/list', {}, 3);
    assert.equal(promptsRes.result.prompts.length, 4);
  });
});
