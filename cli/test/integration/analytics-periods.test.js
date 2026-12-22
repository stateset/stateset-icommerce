/**
 * The analytics tools report the period asked for, through the real binding.
 *
 * Mocks cannot show any of this. "Last quarter" used to be the same trailing
 * ninety days as "this quarter", so an order placed today counted in both;
 * a sales summary never said which dates it covered; and fulfillment metrics
 * returned no timing figure whatever had shipped.
 */

import { describe, it, before } from 'node:test';
import assert from 'node:assert/strict';

import { Commerce } from '../../src/commerce.js';
import { ALL_DOMAIN_TOOLS } from '../../src/tools/domain-registry.js';
import { validateToolInput } from '../../src/tool-schema.js';

const tool = (name) => ALL_DOMAIN_TOOLS.find((candidate) => candidate.name === name);

async function call(commerce, name, params = {}) {
  const definition = tool(name);
  const parsed = validateToolInput(definition.inputSchema, params);
  assert.ok(
    parsed.success,
    `${name} rejects ${JSON.stringify(params)}: ${JSON.stringify(parsed.error?.issues)}`,
  );
  return definition.handler({ commerce, params: parsed.data, allowApply: true });
}

/** `YYYY-MM-DD` of a UTC date. */
const iso = (year, monthIndex, dayOfMonth) =>
  new Date(Date.UTC(year, monthIndex, dayOfMonth)).toISOString().slice(0, 10);

describe('analytics tools and the period asked for', () => {
  let commerce;
  let order;

  before(async () => {
    commerce = new Commerce(':memory:');
    const customer = await commerce.customers.create({
      email: 'periods@example.com',
      firstName: 'Ada',
      lastName: 'L',
    });
    order = await commerce.orders.create({
      customerId: customer.id,
      items: [{ sku: 'WID-1', name: 'Widget', quantity: 1, unitPriceExact: '10.00' }],
    });
  });

  const now = new Date();
  const year = now.getUTCFullYear();
  const quarterMonth = Math.floor(now.getUTCMonth() / 3) * 3;

  it('counts an order placed today in this quarter and not in last quarter', async () => {
    const thisQuarter = (await call(commerce, 'get_sales_summary', { period: 'this_quarter' }))
      .summary;
    assert.equal(thisQuarter.orderCount, 1);
    assert.equal(thisQuarter.periodStart.slice(0, 10), iso(year, quarterMonth, 1));

    const lastQuarter = (await call(commerce, 'get_sales_summary', { period: 'last_quarter' }))
      .summary;
    assert.equal(lastQuarter.orderCount, 0, 'last quarter ended before today');
    assert.equal(lastQuarter.periodStart.slice(0, 10), iso(year, quarterMonth - 3, 1));
    assert.equal(lastQuarter.periodEnd.slice(0, 10), iso(year, quarterMonth, 0));
    assert.ok(lastQuarter.periodEnd < thisQuarter.periodStart);
  });

  it('counts an order placed today in this year and not in last year', async () => {
    const thisYear = (await call(commerce, 'get_sales_summary', { period: 'this_year' })).summary;
    assert.equal(thisYear.orderCount, 1);
    assert.equal(thisYear.periodStart.slice(0, 10), `${year}-01-01`);

    const lastYear = (await call(commerce, 'get_sales_summary', { period: 'last_year' })).summary;
    assert.equal(lastYear.orderCount, 0, 'last year ended before today');
    assert.equal(lastYear.periodStart.slice(0, 10), `${year - 1}-01-01`);
    assert.equal(lastYear.periodEnd.slice(0, 10), `${year - 1}-12-31`);
  });

  it('reports the change from the period before', async () => {
    const { summary } = await call(commerce, 'get_sales_summary', { period: 'last30days' });
    // One order after none.
    assert.equal(summary.revenueChangePercent, 100);
    assert.equal(summary.orderCountChangePercent, 100);
  });

  it('accepts every period on every report that takes one', async () => {
    const reports = ALL_DOMAIN_TOOLS.filter(
      (candidate) => candidate.domain === 'analytics' || tool(candidate.name)?.inputSchema?.period,
    ).filter((candidate) => candidate.inputSchema?.period && candidate.name.startsWith('get_'));
    const periods = ['yesterday', 'this_quarter', 'last_quarter', 'last_year'];
    const analytics = reports.filter((candidate) =>
      [
        'get_sales_summary',
        'get_revenue_by_period',
        'get_top_products',
        'get_product_performance',
        'get_customer_metrics',
        'get_top_customers',
        'get_inventory_movement',
        'get_order_status_breakdown',
        'get_fulfillment_metrics',
        'get_return_metrics',
      ].includes(candidate.name),
    );
    assert.equal(analytics.length, 10);
    for (const report of analytics) {
      for (const period of periods) {
        const result = await call(commerce, report.name, { period });
        assert.equal(result.success, true, `${report.name} ${period}`);
      }
    }
  });

  it('has no time to ship until something ships, and one afterwards', async () => {
    const before = (await call(commerce, 'get_fulfillment_metrics', {})).metrics;
    assert.equal(before.avgTimeToShipHours, undefined);

    const shipment = await commerce.shipments.create({
      orderId: order.id,
      recipientName: 'Ada',
      shippingAddress: '1 Main',
      estimatedDelivery: new Date(Date.now() + 3 * 86400000).toISOString(),
    });
    await commerce.shipments.markProcessing(shipment.id);
    await commerce.shipments.markReady(shipment.id);
    await commerce.shipments.ship(shipment.id);

    const shipped = (await call(commerce, 'get_fulfillment_metrics', {})).metrics;
    assert.equal(typeof shipped.avgTimeToShipHours, 'number');
    assert.ok(shipped.avgTimeToShipHours >= 0 && shipped.avgTimeToShipHours < 1);
    assert.equal(shipped.avgTimeToDeliverHours, undefined, 'nothing has been delivered');

    // Yesterday ended before the shipment left.
    const yesterday = (await call(commerce, 'get_fulfillment_metrics', { period: 'yesterday' }))
      .metrics;
    assert.equal(yesterday.avgTimeToShipHours, undefined);

    await commerce.shipments.markInTransit(shipment.id);
    await commerce.shipments.markOutForDelivery(shipment.id);
    await commerce.shipments.markDelivered(shipment.id);
    const delivered = (await call(commerce, 'get_fulfillment_metrics', {})).metrics;
    assert.equal(typeof delivered.avgTimeToDeliverHours, 'number');
    assert.equal(
      delivered.onTimeDeliveryPercent,
      100,
      'delivered three days ahead of its estimate',
    );
  });
});
