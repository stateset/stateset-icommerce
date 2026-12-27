/**
 * Order Tools Test Suite
 *
 * Tests for cli/src/tools/orders.js
 * Covers: list_orders, get_order, create_order, update_order_status,
 *         ship_order, cancel_order
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { orderTools } from '../../src/tools/orders.js';

// ============================================================================
// Helper: find tool by name
// ============================================================================

function findTool(tools, name) {
  const tool = tools.find((t) => t.name === name);
  if (!tool) throw new Error(`Tool '${name}' not found`);
  return tool;
}

// ============================================================================
// Mock factory
// ============================================================================

const mockOrder = {
  id: 'ord_001',
  orderNumber: 'ORD-1001',
  customerId: 'cust_001',
  status: 'pending',
  totalAmount: '59.98',
  currency: 'USD',
  paymentStatus: 'unpaid',
  fulfillmentStatus: 'unfulfilled',
  trackingNumber: null,
  items: [
    {
      id: 'item_001',
      sku: 'WIDGET-001',
      name: 'Widget',
      quantity: 2,
      unitPrice: '29.99',
      total: '59.98',
    },
  ],
  createdAt: '2026-02-21T00:00:00Z',
  updatedAt: '2026-02-21T00:00:00Z',
};

function makeOrderCommerce(overrides = {}) {
  return {
    orders: {
      list: async () => [mockOrder],
      count: async () => 1,
      get: async (_id) => mockOrder,
      create: async (data) => ({ ...mockOrder, ...data }),
      updateStatus: async (_id, status) => ({ ...mockOrder, status }),
      ship: async (_id, trackingNumber) => ({
        ...mockOrder,
        status: 'shipped',
        trackingNumber: trackingNumber || 'TRACK-001',
      }),
      cancel: async (_id) => ({ ...mockOrder, status: 'cancelled' }),
      ...overrides,
    },
  };
}

// ============================================================================
// Structural sanity check
// ============================================================================

describe('Order Tools — structure', () => {
  it('exports an array', () => {
    assert.ok(Array.isArray(orderTools));
  });

  it('has at least 6 tools', () => {
    assert.ok(orderTools.length >= 6, `Expected >= 6, got ${orderTools.length}`);
  });

  it('every tool has name, handler, and permission', () => {
    for (const tool of orderTools) {
      assert.ok(tool.name, 'tool missing name');
      assert.equal(typeof tool.handler, 'function', `${tool.name} missing handler`);
      assert.ok(tool.permission, `${tool.name} missing permission`);
    }
  });
});

// ============================================================================
// list_orders
// ============================================================================

describe('list_orders', () => {
  const tool = findTool(orderTools, 'list_orders');

  it('is a read tool', () => {
    assert.equal(tool.permission, 'read');
  });

  it('returns list with totalCount and returned', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { limit: 50 },
    });
    assert.equal(result.success, true);
    assert.equal(result.totalCount, 1);
    assert.equal(result.returned, 1);
    assert.equal(result.orders.length, 1);
    assert.equal(result.orders[0].id, 'ord_001');
  });

  it('maps all expected fields on each order', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { limit: 50 },
    });
    const o = result.orders[0];
    assert.ok('id' in o);
    assert.ok('orderNumber' in o);
    assert.ok('customerId' in o);
    assert.ok('status' in o);
    assert.ok('totalAmount' in o);
    assert.ok('currency' in o);
    assert.ok('paymentStatus' in o);
    assert.ok('fulfillmentStatus' in o);
    assert.ok('itemCount' in o);
    assert.ok('createdAt' in o);
  });

  it('computes itemCount from items array', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { limit: 50 },
    });
    assert.equal(result.orders[0].itemCount, 1);
  });

  it('respects limit parameter', async () => {
    const manyOrders = Array.from({ length: 10 }, (_, i) => ({
      ...mockOrder,
      id: `ord_${i}`,
    }));
    const commerce = makeOrderCommerce({
      list: async () => manyOrders,
      count: async () => 10,
    });
    const result = await tool.handler({
      commerce,
      params: { limit: 3 },
    });
    assert.equal(result.totalCount, 10);
    assert.equal(result.returned, 3);
    assert.equal(result.orders.length, 3);
  });

  it('returns error when list throws', async () => {
    const commerce = makeOrderCommerce({
      list: async () => {
        throw new Error('DB error');
      },
    });
    try {
      await tool.handler({ commerce, params: { limit: 50 } });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('DB error'));
    }
  });
});

// ============================================================================
// get_order
// ============================================================================

describe('get_order', () => {
  const tool = findTool(orderTools, 'get_order');

  it('is a read tool', () => {
    assert.equal(tool.permission, 'read');
  });

  it('returns order for valid identifier', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { identifier: 'ord_001' },
    });
    assert.equal(result.success, true);
    assert.equal(result.order.id, 'ord_001');
    assert.equal(result.order.orderNumber, 'ORD-1001');
    assert.equal(result.order.status, 'pending');
  });

  it('looks a non-UUID identifier up by order number when the binding supports it', async () => {
    const calls = [];
    const commerce = makeOrderCommerce({
      get: async (id) => {
        calls.push(['get', id]);
        return mockOrder;
      },
      getByNumber: async (number) => {
        calls.push(['getByNumber', number]);
        return mockOrder;
      },
    });
    const byNumber = await tool.handler({ commerce, params: { identifier: 'ORD-1001' } });
    assert.equal(byNumber.success, true);
    const uuid = '3f2504e0-4f89-41d3-9a0c-0305e82c3301';
    await tool.handler({ commerce, params: { identifier: uuid } });
    assert.deepEqual(calls, [
      ['getByNumber', 'ORD-1001'],
      ['get', uuid],
    ]);
  });

  it('maps items array on the returned order', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { identifier: 'ord_001' },
    });
    assert.ok(Array.isArray(result.order.items));
    assert.equal(result.order.items.length, 1);
    assert.equal(result.order.items[0].sku, 'WIDGET-001');
    assert.equal(result.order.items[0].quantity, 2);
  });

  it('returns success: false when order not found', async () => {
    const commerce = makeOrderCommerce({ get: async () => null });
    const result = await tool.handler({
      commerce,
      params: { identifier: 'NONEXISTENT' },
    });
    assert.equal(result.success, false);
    assert.ok(result.error.includes('not found'));
  });

  it('returns error when get throws', async () => {
    const commerce = makeOrderCommerce({
      get: async () => {
        throw new Error('lookup failed');
      },
    });
    try {
      await tool.handler({ commerce, params: { identifier: 'ord_001' } });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('lookup failed'));
    }
  });
});

// ============================================================================
// create_order
// ============================================================================

describe('create_order', () => {
  const tool = findTool(orderTools, 'create_order');

  it('is a write tool', () => {
    assert.equal(tool.permission, 'write');
  });

  it('returns preview when allowApply is false', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: {
        customerId: 'cust_001',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 2, unitPrice: 29.99 }],
        currency: 'USD',
      },
      allowApply: false,
    });
    assert.equal(result.success, false);
    assert.ok(result.hint, 'expected hint field');
    assert.ok(result.wouldCreate, 'expected wouldCreate preview');
    assert.equal(result.wouldCreate.itemCount, 1);
    assert.equal(result.wouldCreate.estimatedTotal, 59.98);
  });

  it('creates order with allowApply: true', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: {
        customerId: 'cust_001',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 2, unitPrice: 29.99 }],
        currency: 'USD',
      },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.ok(result.message.toLowerCase().includes('created'));
    assert.ok(result.order);
    assert.equal(result.order.id, 'ord_001');
  });

  it('calls autoIndexEntity when provided', async () => {
    let indexed = null;
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: {
        customerId: 'cust_001',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 1, unitPrice: 10 }],
      },
      allowApply: true,
      autoIndexEntity: (type, entity) => {
        indexed = { type, entity };
      },
    });
    assert.equal(result.success, true);
    assert.equal(indexed.type, 'order');
    assert.ok(indexed.entity);
  });

  it('returns error when commerce.orders.create throws', async () => {
    const commerce = makeOrderCommerce({
      create: async () => {
        throw new Error('DB write failed');
      },
    });
    try {
      await tool.handler({
        commerce,
        params: {
          customerId: 'cust_001',
          items: [{ sku: 'W-001', name: 'Widget', quantity: 1, unitPrice: 10 }],
        },
        allowApply: true,
      });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('DB write failed'));
    }
  });

  it('routes exact string prices to commerce.orders.createExact', async () => {
    let called = null;
    const commerce = makeOrderCommerce({
      createExact: async (input) => {
        called = input;
        return mockOrder;
      },
    });
    const result = await tool.handler({
      commerce,
      params: {
        customerId: 'cust_001',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 2, unitPrice: '29.99' }],
        currency: 'USD',
      },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.equal(called.items[0].unitPrice, '29.99');
  });

  it('routes coupon checkout to commerce.orders.createWithCouponExact', async () => {
    let args = null;
    const commerce = makeOrderCommerce({
      createWithCouponExact: async (...received) => {
        args = received;
        return mockOrder;
      },
    });
    const result = await tool.handler({
      commerce,
      params: {
        customerId: 'cust_001',
        cartId: '550e8400-e29b-41d4-a716-446655440099',
        couponCode: 'SAVE10',
        discountAmount: '10.00',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 1, unitPrice: '50.00' }],
        currency: 'USD',
      },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.equal(args[0].cartId, '550e8400-e29b-41d4-a716-446655440099');
    assert.equal(args[1], 'SAVE10');
    assert.equal(args[2], '10.00');
  });

  it('refuses couponCode without cartId and discountAmount', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: {
        customerId: 'cust_001',
        couponCode: 'SAVE10',
        items: [{ sku: 'W-001', name: 'Widget', quantity: 1, unitPrice: '50.00' }],
      },
      allowApply: true,
    });
    assert.equal(result.success, false);
    assert.match(result.error, /cartId and discountAmount/);
  });
});

// ============================================================================
// update_order_status
// ============================================================================

describe('update_order_status', () => {
  const tool = findTool(orderTools, 'update_order_status');

  it('is a write tool', () => {
    assert.equal(tool.permission, 'write');
  });

  it('returns preview when allowApply is false', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001', status: 'confirmed' },
      allowApply: false,
    });
    assert.equal(result.success, false);
    assert.ok(result.hint, 'expected hint field');
    assert.ok(result.wouldUpdate);
    assert.equal(result.wouldUpdate.orderId, 'ord_001');
    assert.equal(result.wouldUpdate.newStatus, 'confirmed');
  });

  it('updates status with allowApply: true', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001', status: 'confirmed' },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.ok(result.message.includes('confirmed'));
    assert.equal(result.order.status, 'confirmed');
  });

  it('returns error when updateStatus throws', async () => {
    const commerce = makeOrderCommerce({
      updateStatus: async () => {
        throw new Error('Invalid status transition');
      },
    });
    try {
      await tool.handler({
        commerce,
        params: { orderId: 'ord_001', status: 'shipped' },
        allowApply: true,
      });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('Invalid status transition'));
    }
  });
});

// ============================================================================
// ship_order
// ============================================================================

describe('ship_order', () => {
  const tool = findTool(orderTools, 'ship_order');

  it('is a write tool', () => {
    assert.equal(tool.permission, 'write');
  });

  it('returns preview when allowApply is false', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001', trackingNumber: 'FEDEX-123' },
      allowApply: false,
    });
    assert.equal(result.success, false);
    assert.ok(result.hint, 'expected hint field');
    assert.ok(result.wouldShip);
    assert.equal(result.wouldShip.orderId, 'ord_001');
    assert.equal(result.wouldShip.trackingNumber, 'FEDEX-123');
  });

  it('ships order with allowApply: true', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001', trackingNumber: 'FEDEX-123' },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.ok(result.message.toLowerCase().includes('shipped'));
    assert.equal(result.order.status, 'shipped');
    assert.equal(result.order.trackingNumber, 'FEDEX-123');
  });

  it('ships order without tracking number', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001' },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.equal(result.order.status, 'shipped');
  });

  it('returns error when ship throws', async () => {
    const commerce = makeOrderCommerce({
      ship: async () => {
        throw new Error('Order already shipped');
      },
    });
    try {
      await tool.handler({
        commerce,
        params: { orderId: 'ord_001' },
        allowApply: true,
      });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('Order already shipped'));
    }
  });

  it('declares lines in inputSchema and routes partial shipment to shipLines', async () => {
    const { z } = await import('zod');
    const schema = z.object(tool.inputSchema);

    // Accepts camelCase orderItemId
    const parsedCamel = schema.parse({
      orderId: 'ord_001',
      trackingNumber: 'TRACK-PARTIAL',
      lines: [{ orderItemId: 'item_a', quantity: 1 }],
    });
    assert.deepEqual(parsedCamel.lines, [{ orderItemId: 'item_a', quantity: 1 }]);

    // Accepts snake_case order_item_id
    const parsedSnake = schema.parse({
      orderId: 'ord_001',
      lines: [{ order_item_id: 'item_a', quantity: 1 }],
    });
    assert.deepEqual(parsedSnake.lines, [{ order_item_id: 'item_a', quantity: 1 }]);

    // Rejects empty lines array instead of silently shipping entire order
    assert.throws(() => schema.parse({ orderId: 'ord_001', lines: [] }));

    // Handler routes to shipLines and never calls full-order ship()
    let fullShipCalled = false;
    let shipLinesCall = null;
    const commerce = makeOrderCommerce({
      ship: async () => {
        fullShipCalled = true;
        throw new Error('full ship must not be called when lines are supplied');
      },
      shipLines: async (orderId, trackingNumber, lines) => {
        shipLinesCall = { orderId, trackingNumber, lines };
        return {
          ...mockOrder,
          status: 'partially_shipped',
          fulfillmentStatus: 'partially_fulfilled',
          trackingNumber,
          items: [
            { id: 'item_a', sku: 'SKU-A', quantity: 1, shippedQuantity: 1 },
            { id: 'item_b', sku: 'SKU-B', quantity: 1, shippedQuantity: 0 },
          ],
        };
      },
    });

    const result = await tool.handler({
      commerce,
      params: parsedCamel,
      allowApply: true,
    });
    assert.equal(fullShipCalled, false);
    assert.deepEqual(shipLinesCall, {
      orderId: 'ord_001',
      trackingNumber: 'TRACK-PARTIAL',
      lines: [{ orderItemId: 'item_a', quantity: 1 }],
    });
    assert.equal(result.success, true);
    assert.equal(result.order.status, 'partially_shipped');
    assert.equal(result.order.items[0].shippedQuantity, 1);
    assert.equal(result.order.items[1].shippedQuantity, 0);
  });

  it('preserves partial line selection end-to-end through governed MCP server and Rust Trust Kernel', async (t) => {
    const { mkdtempSync, rmSync } = await import('node:fs');
    const { tmpdir } = await import('node:os');
    const { join } = await import('node:path');
    const { createRequire } = await import('node:module');
    const require = createRequire(import.meta.url);
    const { Commerce } = require('@stateset/embedded');
    const { createEmbeddedAgentToolkit } = await import('../../src/agent-toolkit.js');

    const directory = mkdtempSync(join(tmpdir(), 'governed-ship-order-'));
    const dbPath = join(directory, 'store.db');
    const commerce = new Commerce(dbPath);
    let toolkit = null;
    t.after(async () => {
      if (toolkit) await toolkit.server.close();
      await commerce.close();
      rmSync(directory, { recursive: true, force: true });
    });

    const customer = await commerce.customers.create({
      email: 'partial-mcp@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    const prodA = await commerce.products.create({ name: 'Product A' });
    const prodB = await commerce.products.create({ name: 'Product B' });

    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [
        { productId: prodA.id, sku: 'PARTIAL-A', name: 'Product A', quantity: 1, unitPrice: 25 },
        { productId: prodB.id, sku: 'PARTIAL-B', name: 'Product B', quantity: 1, unitPrice: 35 },
      ],
    });
    await commerce.orders.updateStatus(order.id, 'confirmed');
    await commerce.orders.updateStatus(order.id, 'processing');
    const itemA = order.items.find((i) => i.sku === 'PARTIAL-A');
    const itemB = order.items.find((i) => i.sku === 'PARTIAL-B');
    assert.ok(itemA && itemB);

    const capability = 'orders.ship';
    toolkit = createEmbeddedAgentToolkit({
      commerce,
      dbPath,
      policyStorePath: join(directory, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      kernel: {
        strict: true,
        storeId: 'store:test',
        principal: {
          id: 'agent:fulfillment',
          kind: 'agent',
          tenantId: 'tenant:test',
          delegatedBy: 'operator:test',
          capabilities: [capability],
        },
        policy: {
          version: 'ship-v1',
          trusted_authority_keys: {},
          commands: {
            [capability]: {
              required_capabilities: [capability],
              requires_approval: false,
              requires_tenant: true,
              requires_store: true,
              requires_agent_delegation: true,
              allowed_tenant_ids: ['tenant:test'],
              allowed_store_ids: ['store:test'],
              requires_signed_authority: false,
            },
          },
        },
      },
    });

    const execResult = await toolkit.executeTool(
      'ship_order',
      {
        orderId: order.id,
        trackingNumber: 'MCP-PARTIAL-1',
        lines: [{ orderItemId: itemA.id, quantity: 1 }],
      },
      { idempotencyKey: 'mcp-partial-ship-a' },
    );
    assert.equal(execResult.success, true, JSON.stringify(execResult));
    assert.equal(execResult.result.receipt.command_type, capability);
    assert.ok(execResult.result.receipt.audit_hash);

    const reloaded = await commerce.orders.get(order.id);
    assert.equal(reloaded.status, 'partially_shipped');
    const reloadedA = reloaded.items.find((i) => i.id === itemA.id);
    const reloadedB = reloaded.items.find((i) => i.id === itemB.id);
    assert.equal(reloadedA.shippedQuantity, 1, 'Product A must be shipped');
    assert.equal(reloadedB.shippedQuantity, 0, 'Product B must remain open');
  });

  it('leaves pending order completely unchanged when over-shipment fails through embedded Node binding and ship_order handler', async () => {
    const { createRequire } = await import('node:module');
    const require = createRequire(import.meta.url);
    const { Commerce } = require('@stateset/embedded');

    const commerce = new Commerce(':memory:');
    const customer = await commerce.customers.create({
      email: 'atomic-fail-mcp@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const prod = await commerce.products.create({ name: 'Single Unit' });
    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [
        { productId: prod.id, sku: 'SINGLE-1', name: 'Single Unit', quantity: 1, unitPrice: 50 },
      ],
    });
    assert.equal(order.status, 'pending');
    assert.equal(order.version, 1);

    await assert.rejects(
      () =>
        tool.handler({
          commerce,
          params: {
            orderId: order.id,
            trackingNumber: 'OVERSHIP-1',
            lines: [{ orderItemId: order.items[0].id, quantity: 2 }],
          },
          allowApply: true,
        }),
      /exceeds|remaining|ship/i,
    );

    const after = await commerce.orders.get(order.id);
    assert.equal(after.status, 'pending', 'status must remain pending on rollback');
    assert.equal(after.version, 1, 'version must remain 1 on rollback');
    assert.equal(after.items[0].shippedQuantity, 0, 'shippedQuantity must remain 0');

    // Valid partial shipment directly from pending succeeds atomically in one version bump
    const order2 = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [
        { productId: prod.id, sku: 'SINGLE-A', name: 'A', quantity: 1, unitPrice: 20 },
        { productId: prod.id, sku: 'SINGLE-B', name: 'B', quantity: 1, unitPrice: 30 },
      ],
    });
    const partResult = await tool.handler({
      commerce,
      params: {
        orderId: order2.id,
        trackingNumber: 'PARTIAL-PENDING-1',
        lines: [{ orderItemId: order2.items[0].id, quantity: 1 }],
      },
      allowApply: true,
    });
    assert.equal(partResult.success, true);
    const after2 = await commerce.orders.get(order2.id);
    assert.equal(after2.status, 'partially_shipped');
    assert.equal(after2.version, 2);
    assert.equal(after2.items[0].shippedQuantity, 1);
    assert.equal(after2.items[1].shippedQuantity, 0);
  });
});

// ============================================================================
// cancel_order
// ============================================================================

describe('cancel_order', () => {
  const tool = findTool(orderTools, 'cancel_order');

  it('is a delete tool', () => {
    assert.equal(tool.permission, 'delete');
  });

  it('returns preview when allowApply is false', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001' },
      allowApply: false,
    });
    assert.equal(result.success, false);
    assert.ok(result.hint, 'expected hint field');
    assert.ok(result.wouldCancel);
    assert.equal(result.wouldCancel.orderId, 'ord_001');
  });

  it('cancels order with allowApply: true', async () => {
    const result = await tool.handler({
      commerce: makeOrderCommerce(),
      params: { orderId: 'ord_001' },
      allowApply: true,
    });
    assert.equal(result.success, true);
    assert.ok(result.message.toLowerCase().includes('cancelled'));
    assert.equal(result.order.status, 'cancelled');
  });

  it('returns error when cancel throws', async () => {
    const commerce = makeOrderCommerce({
      cancel: async () => {
        throw new Error('Order cannot be cancelled');
      },
    });
    try {
      await tool.handler({
        commerce,
        params: { orderId: 'ord_001' },
        allowApply: true,
      });
      assert.fail('expected throw');
    } catch (err) {
      assert.ok(err.message.includes('Order cannot be cancelled'));
    }
  });
});
