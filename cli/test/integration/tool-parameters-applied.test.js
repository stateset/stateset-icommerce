/**
 * Tool parameters change what the engine does.
 *
 * Each case here is a parameter that a tool accepted and the engine never
 * received: the handler passed it under a name the binding does not read, in a
 * format the binding refuses, or for a field the engine does not have. The
 * handlers run against a real in-memory store, because a mock accepts any key.
 * The sweep in tool-params-reach-engine.test.js finds the class; these pin the
 * behaviour of the ones that were fixed.
 */

import { describe, it, before } from 'node:test';
import assert from 'node:assert/strict';

import { Commerce } from '../../src/commerce.js';
import { ALL_DOMAIN_TOOLS } from '../../src/tools/domain-registry.js';
import { validateToolInput } from '../../src/tool-schema.js';

function tool(name) {
  const found = ALL_DOMAIN_TOOLS.find((t) => t.name === name);
  assert.ok(found, `tool ${name} is registered`);
  return found;
}

/** Validate against the tool's own schema, then run its handler with writes on. */
async function call(commerce, name, params = {}) {
  const definition = tool(name);
  const parsed = validateToolInput(definition.inputSchema, params);
  assert.ok(
    parsed.success,
    `${name} rejects ${JSON.stringify(params)}: ${JSON.stringify(parsed.error?.issues)}`,
  );
  return definition.handler({
    commerce,
    params: parsed.data,
    allowApply: true,
    actorId: 'test-operator',
  });
}

function rejects(name, params) {
  return !validateToolInput(tool(name).inputSchema, params).success;
}

const params = (name) => Object.keys(tool(name).inputSchema);

describe('get_gl_account_transactions', () => {
  let commerce;
  let cash;

  before(async () => {
    commerce = new Commerce(':memory:');
    cash = (
      await call(commerce, 'create_gl_account', {
        accountNumber: '1010',
        name: 'Cash',
        accountType: 'asset',
      })
    ).account;
    const revenue = (
      await call(commerce, 'create_gl_account', {
        accountNumber: '4010',
        name: 'Revenue',
        accountType: 'revenue',
      })
    ).account;
    for (const [periodNumber, startDate, endDate] of [
      [3, '2026-03-01', '2026-03-31'],
      [4, '2026-04-01', '2026-04-30'],
    ]) {
      const { period } = await call(commerce, 'create_gl_period', {
        periodName: `2026-${periodNumber}`,
        fiscalYear: 2026,
        periodNumber,
        startDate,
        endDate,
      });
      await call(commerce, 'open_gl_period', { periodId: period.id });
    }
    for (const [entryDate, autoPost] of [
      ['2026-03-10', true],
      ['2026-03-20', false],
      ['2026-04-05', true],
    ]) {
      const result = await call(commerce, 'create_journal_entry', {
        entryDate,
        description: `Sale on ${entryDate}`,
        autoPost,
        lines: [
          { accountId: cash.id, debitAmount: '10.00' },
          { accountId: revenue.id, creditAmount: '10.00' },
        ],
      });
      assert.equal(result.success, true);
    }
  });

  it('takes calendar dates, the format the engine reads', async () => {
    const march = await call(commerce, 'get_gl_account_transactions', {
      accountId: cash.id,
      fromDate: '2026-03-01',
      toDate: '2026-03-31',
    });
    assert.equal(march.count, 2, 'the posted and the draft March lines');
  });

  it('refuses a timestamp, which the engine would refuse', () => {
    assert.ok(
      rejects('get_gl_account_transactions', {
        accountId: cash.id,
        fromDate: '2026-03-01T00:00:00Z',
      }),
    );
  });

  it('filters by entry status', async () => {
    const all = await call(commerce, 'get_gl_account_transactions', { accountId: cash.id });
    const posted = await call(commerce, 'get_gl_account_transactions', {
      accountId: cash.id,
      status: 'posted',
    });
    const draft = await call(commerce, 'get_gl_account_transactions', {
      accountId: cash.id,
      status: 'draft',
    });
    assert.deepEqual([all.count, posted.count, draft.count], [3, 2, 1]);
  });

  it('pages: a later page is not the first page again', async () => {
    const page = async (offset) =>
      (
        await call(commerce, 'get_gl_account_transactions', {
          accountId: cash.id,
          limit: 1,
          offset,
        })
      ).transactions.map((line) => line.id);
    const pages = [await page(0), await page(1), await page(2), await page(3)];
    assert.deepEqual(
      pages.map((ids) => ids.length),
      [1, 1, 1, 0],
    );
    assert.equal(new Set(pages.flat()).size, 3, 'three different lines');
  });

  it('says that it returns lines of every status', () => {
    const { description } = tool('get_gl_account_transactions');
    assert.doesNotMatch(description, /^List posted/i);
    assert.match(description, /every entry status/);
  });
});

describe('list_warehouse_bins', () => {
  let commerce;
  let warehouseId;

  before(async () => {
    commerce = new Commerce(':memory:');
    warehouseId = (
      await call(commerce, 'create_warehouse', {
        code: 'WH1',
        name: 'Main',
        warehouseType: 'distribution',
      })
    ).warehouse.id;
    await commerce.warehouse.createBin({ warehouseId, code: 'A-01', zone: 'A', binType: 'pick' });
    await commerce.warehouse.createBin({ warehouseId, code: 'B-01', zone: 'B', binType: 'bulk' });
  });

  const codes = async (filter) =>
    (await call(commerce, 'list_warehouse_bins', filter)).bins.map((bin) => bin.code).sort();

  it('filters by the zone recorded on the bin', async () => {
    assert.deepEqual(await codes({ zone: 'A' }), ['A-01']);
  });

  it('filters by bin type', async () => {
    assert.deepEqual(await codes({ binType: 'bulk' }), ['B-01']);
  });

  it('filters by active state', async () => {
    assert.deepEqual(await codes({ isActive: false }), []);
    assert.deepEqual(await codes({ isActive: true }), ['A-01', 'B-01']);
  });

  it('no longer offers a numeric zone id, which bins do not have', () => {
    assert.ok(!params('list_warehouse_bins').includes('zoneId'));
  });
});

describe('fulfillment task lists', () => {
  it('offer the filters pack tasks have', () => {
    assert.deepEqual(params('list_pack_tasks').sort(), [
      'assignedTo',
      'limit',
      'offset',
      'orderId',
      'status',
    ]);
  });

  it('offer the filters ship tasks have', () => {
    assert.deepEqual(params('list_ship_tasks').sort(), [
      'carrier',
      'limit',
      'offset',
      'orderId',
      'status',
    ]);
  });
});

describe('analytics reports without a SKU filter', () => {
  for (const name of ['get_product_performance', 'get_inventory_movement']) {
    it(`${name} does not offer one`, () => {
      assert.deepEqual(params(name), ['period']);
      assert.doesNotMatch(tool(name).description, /filtered by SKU/i);
    });
  }
});

describe('create_review', () => {
  let commerce;
  let buyer;
  let other;
  let bought;
  let notBought;
  let order;

  before(async () => {
    commerce = new Commerce(':memory:');
    buyer = await commerce.customers.create({
      email: 'ada@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    other = await commerce.customers.create({
      email: 'grace@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    bought = await commerce.products.create({
      name: 'Widget',
      variants: [{ sku: 'WID-1', name: 'Widget', price: 10 }],
    });
    notBought = await commerce.products.create({
      name: 'Gadget',
      variants: [{ sku: 'GAD-1', name: 'Gadget', price: 20 }],
    });
    await commerce.products.activate(bought.id);
    await commerce.products.activate(notBought.id);
    order = await commerce.orders.create({
      customerId: buyer.id,
      items: [{ sku: 'WID-1', name: 'Widget', quantity: 1, unitPriceExact: '10.00' }],
    });
  });

  const review = (overrides) =>
    call(commerce, 'create_review', {
      productId: bought.id,
      customerId: buyer.id,
      rating: 5,
      body: 'Does what it says.',
      ...overrides,
    });

  it('marks the review a verified purchase when the order holds the product', async () => {
    const result = await review({ orderId: order.id });
    assert.equal(result.success, true);
    assert.equal(result.review.verifiedPurchase, true);
  });

  it('leaves a review without an order unverified', async () => {
    const result = await review({ customerId: other.id });
    assert.equal(result.success, true);
    assert.equal(result.review.verifiedPurchase, false);
  });

  it('refuses an order that does not hold the product', async () => {
    const result = await review({ productId: notBought.id, orderId: order.id });
    assert.equal(result.success, false);
    assert.match(result.error, /does not include/);
  });

  it("refuses another customer's order", async () => {
    const result = await review({ customerId: other.id, orderId: order.id });
    assert.equal(result.success, false);
    assert.match(result.error, /does not belong/);
  });

  it('refuses an order that does not exist', async () => {
    const result = await review({ orderId: '00000000-0000-4000-8000-000000000000' });
    assert.equal(result.success, false);
    assert.match(result.error, /not found/);
  });
});

describe('create_work_order', () => {
  it('records the schedule it is given', async () => {
    const commerce = new Commerce(':memory:');
    const { warehouse } = await call(commerce, 'create_warehouse', {
      code: 'WH1',
      name: 'Main',
      warehouseType: 'distribution',
    });
    const { location } = await call(commerce, 'create_location', {
      warehouseId: warehouse.id,
      locationType: 'bulk',
      zone: 'A',
    });
    const product = await commerce.products.create({
      name: 'Widget',
      variants: [{ sku: 'WID-1', name: 'Widget', price: 10 }],
    });

    const result = await call(commerce, 'create_work_order', {
      productId: product.id,
      quantityToBuild: '5',
      stock: {
        sourceLocationId: location.id,
        outputLocationId: location.id,
        outputSku: 'WID-1',
      },
      scheduledStart: '2026-07-01T08:00:00Z',
      scheduledEnd: '2026-07-02T17:00:00+02:00',
    });

    assert.equal(result.success, true);
    assert.equal(Date.parse(result.workOrder.scheduledStart), Date.parse('2026-07-01T08:00:00Z'));
    assert.equal(Date.parse(result.workOrder.scheduledEnd), Date.parse('2026-07-02T15:00:00Z'));

    const stored = await commerce.workOrders.get(result.workOrder.id);
    assert.equal(Date.parse(stored.scheduledStart), Date.parse('2026-07-01T08:00:00Z'));
    assert.equal(Date.parse(stored.scheduledEnd), Date.parse('2026-07-02T15:00:00Z'));
  });

  it('refuses a schedule that is not a timestamp', () => {
    assert.ok(
      rejects('create_work_order', {
        productId: 'p',
        quantityToBuild: '5',
        stock: { sourceLocationId: 1, outputLocationId: 1, outputSku: 'WID-1' },
        scheduledStart: 'next tuesday',
      }),
    );
  });
});

describe('agent card tools', () => {
  let commerce;
  const wallet = `0x${'11'.repeat(20)}`;
  let registered;

  before(async () => {
    commerce = new Commerce(':memory:');
    registered = await call(commerce, 'register_agent_card', {
      name: 'Widget Seller',
      walletAddress: wallet,
      publicKey: 'ab'.repeat(32),
      supportedNetworks: ['base'],
      supportedAssets: ['usdc'],
      paymentAddresses: { bitcoin: 'bc1qexampleaddress' },
      skills: ['sell', 'quote'],
      endpointUrl: 'https://agent.example.com/a2a',
      description: 'Sells widgets',
    });
  });

  it('register_agent_card records skills and payment addresses and reports the card', () => {
    assert.equal(registered.success, true);
    assert.deepEqual(
      {
        walletAddress: registered.agent.walletAddress,
        trustLevel: registered.agent.trustLevel,
        supportedNetworks: registered.agent.supportedNetworks,
        supportedAssets: registered.agent.supportedAssets,
        paymentAddresses: registered.agent.paymentAddresses,
        skills: registered.agent.skills,
      },
      {
        walletAddress: wallet,
        trustLevel: 'standard',
        supportedNetworks: ['base'],
        supportedAssets: ['usdc'],
        paymentAddresses: { bitcoin: 'bc1qexampleaddress' },
        skills: ['commerce.sell', 'commerce.quote'],
      },
    );
  });

  it('get_agent_card reports the whole card', async () => {
    const { agent } = await call(commerce, 'get_agent_card', { walletAddress: wallet });
    assert.equal(agent.walletAddress, wallet);
    assert.equal(agent.publicKey, 'ab'.repeat(32));
    assert.equal(agent.trustLevel, 'standard');
    assert.equal(agent.endpointUrl, 'https://agent.example.com/a2a');
    assert.deepEqual(agent.skills, ['commerce.sell', 'commerce.quote']);
    assert.deepEqual(agent.paymentAddresses, { bitcoin: 'bc1qexampleaddress' });
    assert.ok(Date.parse(agent.createdAt) > 0);
  });

  it('discover_agents finds the card by a skill it registered', async () => {
    const found = await call(commerce, 'discover_agents', { skill: 'quote' });
    assert.equal(found.count, 1);
    assert.equal(found.agents[0].walletAddress, wallet);
    assert.deepEqual(found.agents[0].supportedNetworks, ['base']);
    assert.equal(found.agents[0].endpointUrl, 'https://agent.example.com/a2a');
    const none = await call(commerce, 'discover_agents', { skill: 'fulfill' });
    assert.equal(none.count, 0);
  });

  it('list_agent_cards reports wallet and trust level and filters by trust level', async () => {
    const all = await call(commerce, 'list_agent_cards', {});
    assert.equal(all.agents[0].walletAddress, wallet);
    assert.equal(all.agents[0].trustLevel, 'standard');
    assert.equal((await call(commerce, 'list_agent_cards', { trustLevel: 'verified' })).count, 0);

    const verified = await call(commerce, 'verify_agent', { agentId: registered.agent.id });
    assert.equal(verified.agent.trustLevel, 'verified');
    assert.equal((await call(commerce, 'list_agent_cards', { trustLevel: 'verified' })).count, 1);
  });
});
