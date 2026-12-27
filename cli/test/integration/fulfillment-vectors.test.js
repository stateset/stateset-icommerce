import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createMcpHandler } from '@modelcontextprotocol/server';
import { Commerce } from '@stateset/embedded';
import { createStatesetMcpServer } from '../../src/mcp-server.js';
import { createStatesetV2McpServer } from '../../src/mcp/v2-server.js';

const scenario = JSON.parse(
  readFileSync(new URL('../../../bindings/test-vectors/fulfillment-v1.json', import.meta.url)),
);

// Use the public transport so a schema stripping line input fails this test.
function mcpClient(commerce, allowApply) {
  const capability = 'orders.ship';
  const kernel = {
    strict: true,
    storeId: 'store:test',
    principal: {
      id: 'agent:shipping',
      kind: 'agent',
      tenantId: 'tenant:test',
      delegatedBy: 'operator:test',
      capabilities: [capability],
    },
    policy: {
      version: 'shipping-1',
      trusted_authority_keys: {},
      commands: {
        [capability]: {
          required_capabilities: [capability],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      },
    },
  };
  const handler = createMcpHandler(() =>
    createStatesetV2McpServer({
      createServer: createStatesetMcpServer,
      commerce,
      kernel,
      allowApply,
      toolProfile: 'core',
      dbPath: ':memory:',
    }),
  );
  return async (orderId, lines, key) => {
    const protocol = '2026-07-28';
    const response = await handler.fetch(
      new Request('http://localhost/mcp', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Accept: 'application/json, text/event-stream',
          'Mcp-Method': 'tools/call',
          'Mcp-Name': 'ship_order',
          'MCP-Protocol-Version': protocol,
        },
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 1,
          method: 'tools/call',
          params: {
            name: 'ship_order',
            arguments: { orderId, lines },
            _meta: {
              'io.modelcontextprotocol/protocolVersion': protocol,
              'io.modelcontextprotocol/clientInfo': { name: 'parity', version: '1' },
              'io.modelcontextprotocol/clientCapabilities': {},
              'stateset.com/idempotency-key': key,
            },
          },
        }),
      }),
    );
    const { result, error } = await response.json();
    assert.equal(error, undefined, JSON.stringify(error));
    return result.structuredContent;
  };
}

for (const route of ['Node', 'MCP']) {
  test(route + ' split shipment matches the shared fulfillment fixture', async (t) => {
    const commerce = new Commerce(':memory:');
    t.after(() => commerce.close());
    const { orders } = commerce;
    const buyer = await commerce.customers.create({
      email: 'split@example.invalid',
      firstName: 'Test',
      lastName: 'Buyer',
    });
    const order = await orders.create({
      customerId: buyer.id,
      items: Object.entries(scenario.ordered).map(([sku, quantity]) => ({
        sku,
        name: sku,
        quantity,
        unitPriceExact: '1.00',
      })),
    });
    await orders.updateStatus(order.id, 'confirmed');
    let current = await orders.updateStatus(order.id, 'processing');
    const apply = route === 'MCP' && mcpClient(commerce, true);
    const preview = route === 'MCP' && mcpClient(commerce, false);
    for (const [i, step] of scenario.steps.entries()) {
      const item = current.items.find((line) => line.sku === step.sku);
      const lines = [{ orderItemId: item.id, quantity: step.quantity }];
      const before = current.version;
      if (route === 'MCP') {
        if (!step.reject) {
          const planned = await preview(order.id, lines, 'preview-' + i);
          assert.equal(planned.preview, true, JSON.stringify(planned));
          assert.equal((await orders.get(order.id)).version, before);
        }
        const outcome = await apply(order.id, lines, 'dispatch-' + i);
        assert.equal(outcome.ok, !step.reject, JSON.stringify(outcome));
        if (!step.reject) {
          const version = (await orders.get(order.id)).version;
          const replay = await apply(order.id, lines, 'dispatch-' + i);
          assert.equal(replay.ok, true, JSON.stringify(replay));
          assert.equal((await orders.get(order.id)).version, version);
        }
      } else if (step.reject) {
        await assert.rejects(orders.shipLines(order.id, null, lines), /exceeds ordered quantity/i);
      } else {
        await orders.shipLines(order.id, null, lines);
      }
      current = await orders.get(order.id);
      if (step.reject) assert.equal(current.version, before);
      assert.equal(current.status, step.status);
      assert.deepEqual(
        Object.fromEntries(current.items.map((item) => [item.sku, item.shippedQuantity])),
        step.shipped,
      );
    }
  });
}
