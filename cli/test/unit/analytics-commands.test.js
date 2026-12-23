/**
 * The `analytics` command prints the figures the binding returns.
 *
 * Four of its reports read fields the binding has never had
 * (`metrics.ordersFulfilled`, `metrics.returnCount`, a revenue row's `orders`,
 * a forecast's `forecastDemand`), so they printed `undefined` in place of
 * every figure. A plain mock cannot see that: a missing field reads as
 * `undefined` without an error. Each report here is given a record holding
 * exactly the fields the binding's `index.d.ts` declares for it, and reading
 * any other field throws.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { executeCommand } from '../../src/commands/index.js';
import { bindingClassMethods, bindingInterfaceFields } from '../helpers/binding-class-methods.js';

const REPORTS = {
  sales: { method: 'salesSummary', output: 'SalesSummaryOutput' },
  revenue: { method: 'revenueByPeriod', output: 'RevenueByPeriodOutput', list: true },
  products: { method: 'topProducts', output: 'TopProductOutput', list: true },
  customers: { method: 'customerMetrics', output: 'CustomerMetricsOutput' },
  health: { method: 'inventoryHealth', output: 'InventoryHealthOutput' },
  low: { method: 'lowStockItems', output: 'LowStockItemOutput', list: true },
  forecast: { method: 'demandForecast', output: 'DemandForecastOutput', list: true },
  fulfillment: { method: 'fulfillmentMetrics', output: 'FulfillmentMetricsOutput' },
  returns: { method: 'returnMetrics', output: 'ReturnMetricsOutput' },
};

/** A record of `interfaceName` that throws when a field it lacks is read. */
function record(interfaceName, { withOptional }) {
  const { required, optional } = bindingInterfaceFields(interfaceName);
  const values = {};
  let n = 0;
  for (const name of required) values[name] = name.endsWith('Exact') ? `${++n}.50` : ++n;
  if (withOptional) for (const name of optional) values[name] = ++n;
  return new Proxy(values, {
    get(target, key) {
      // `then` is read by `await` to see whether the record is a promise.
      if (typeof key === 'symbol' || key in target || optional.has(key) || key === 'then') {
        return target[key];
      }
      throw new Error(`${interfaceName} has no field '${key}'`);
    },
  });
}

/**
 * Reads every cell, so a column the rows lack throws. An absent optional
 * figure is a blank cell, as in the real table renderer.
 */
const output = {
  table: (rows, columns) =>
    rows
      .map((row) => columns.map((column) => String(row[column.key] ?? '')).join(' | '))
      .join('\n'),
};

async function run(action, { withOptional }) {
  const { method, output: interfaceName, list } = REPORTS[action];
  assert.ok(bindingClassMethods('Analytics').has(method), `the binding has no ${method}`);
  const one = record(interfaceName, { withOptional });
  const commerce = { analytics: { [method]: async () => (list ? [one] : one) } };
  const result = await executeCommand('analytics', action, [], {
    commerce,
    output,
    jsonOutput: false,
  });
  return result.formatted;
}

describe('analytics command reports', () => {
  for (const action of Object.keys(REPORTS)) {
    it(`${action}: reads only fields the binding returns`, async () => {
      const formatted = await run(action, { withOptional: true });
      assert.doesNotMatch(formatted, /undefined|NaN|null/);
    });

    it(`${action}: prints no 'undefined' for a figure the store does not have yet`, async () => {
      const formatted = await run(action, { withOptional: false });
      assert.doesNotMatch(formatted, /undefined|NaN|null/);
    });
  }

  it('fulfillment: shows the timing figures and the two current counts', async () => {
    const metrics = {
      avgTimeToShipHours: 32,
      avgTimeToDeliverHours: 72.25,
      onTimeDeliveryPercent: 50,
      shippedToday: 4,
      awaitingShipment: 7,
    };
    const { formatted } = await executeCommand('analytics', 'fulfillment', ['last_quarter'], {
      commerce: { analytics: { fulfillmentMetrics: async () => metrics } },
      output,
      jsonOutput: false,
    });
    assert.match(formatted, /last_quarter/);
    assert.match(formatted, /Avg time to ship:\s+32\.0 h/);
    assert.match(formatted, /Avg time to deliver:\s+72\.3 h/);
    assert.match(formatted, /On-time delivery:\s+50\.0%/);
    assert.match(formatted, /Shipped today:\s+4/);
    assert.match(formatted, /Awaiting shipment:\s+7/);
  });

  it('fulfillment: says so when nothing shipped in the period', async () => {
    const { formatted } = await executeCommand('analytics', 'fulfillment', [], {
      commerce: {
        analytics: { fulfillmentMetrics: async () => ({ shippedToday: 0, awaitingShipment: 2 }) },
      },
      output,
      jsonOutput: false,
    });
    assert.match(formatted, /Avg time to ship:\s+n\/a/);
    assert.match(formatted, /Avg time to deliver:\s+n\/a/);
    assert.match(formatted, /On-time delivery:\s+n\/a/);
    assert.match(formatted, /Awaiting shipment:\s+2/);
  });

  it('returns: shows the count, the rate and the exact amount refunded', async () => {
    const metrics = {
      totalReturns: 3,
      returnRatePercent: 12.5,
      totalRefunded: 41.37,
      totalRefundedExact: '41.375',
    };
    const { formatted } = await executeCommand('analytics', 'returns', [], {
      commerce: { analytics: { returnMetrics: async () => metrics } },
      output,
      jsonOutput: false,
    });
    assert.match(formatted, /Returns:\s+3/);
    assert.match(formatted, /Return rate:\s+12\.5%/);
    assert.match(formatted, /Refunded:\s+41\.375/);
  });

  it('sales: shows the dates covered and the change from the period before', async () => {
    const summary = {
      totalRevenue: 40,
      totalRevenueExact: '40.00',
      orderCount: 4,
      averageOrderValue: 10,
      averageOrderValueExact: '10.00',
      itemsSold: 4,
      uniqueCustomers: 4,
      revenueChangePercent: 33.33333333333333,
      orderCountChangePercent: -12.5,
      periodStart: '2026-07-01T00:00:00+00:00',
      periodEnd: '2026-09-30T23:59:59.999999999+00:00',
    };
    const { formatted } = await executeCommand('analytics', 'sales', ['last_quarter'], {
      commerce: { analytics: { salesSummary: async () => summary } },
      output,
      jsonOutput: false,
    });
    assert.match(formatted, /Covers:\s+2026-07-01 to 2026-09-30/);
    assert.match(formatted, /Revenue change:\s+\+33\.3%/);
    assert.match(formatted, /Order change:\s+-12\.5%/);
  });
});
