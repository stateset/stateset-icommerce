import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { inventoryTools } from '../../src/tools/inventory.js';
import { shipmentTools } from '../../src/tools/shipments.js';
import { accountsReceivableTools } from '../../src/tools/accounts-receivable.js';
import { accountsPayableTools } from '../../src/tools/accounts-payable.js';
import { creditTools } from '../../src/tools/credit.js';
import { costAccountingTools } from '../../src/tools/cost-accounting.js';
import { warehouseTools } from '../../src/tools/warehouse.js';
import { fulfillmentTools } from '../../src/tools/fulfillment.js';
import { lotTools } from '../../src/tools/lots.js';
import { serialTools } from '../../src/tools/serials.js';
import { qualityTools } from '../../src/tools/quality.js';
import { warrantyTools } from '../../src/tools/warranties.js';
import { manufacturingTools } from '../../src/tools/manufacturing.js';
import { paymentTools } from '../../src/tools/payments.js';
import { generalLedgerTools } from '../../src/tools/general-ledger.js';

const ALL_TOOLS = [
  ...inventoryTools,
  ...shipmentTools,
  ...accountsReceivableTools,
  ...accountsPayableTools,
  ...creditTools,
  ...costAccountingTools,
  ...warehouseTools,
  ...fulfillmentTools,
  ...lotTools,
  ...serialTools,
  ...qualityTools,
  ...warrantyTools,
  ...manufacturingTools,
  ...paymentTools,
  ...generalLedgerTools,
];

const byName = new Map(ALL_TOOLS.map((t) => [t.name, t]));

describe('v2.3.0 read-only MCP tools', () => {
  const NEW_TOOL_NAMES = [
    'list_inventory_items',
    'get_inventory_reorder_needed',
    'get_inventory_transactions',
    'get_inventory_reservation',
    'list_inventory_reservations_by_reference',
    'get_shipment_items',
    'get_shipment_events',
    'get_customer_ar_summary',
    'get_invoices_due_for_dunning',
    'list_collection_activities',
    'list_bill_payments',
    'get_payments_for_bill',
    'get_ap_supplier_summary',
    'get_credit_aging_report',
    'list_credit_holds',
    'get_active_credit_holds',
    'list_credit_applications',
    'list_credit_transactions',
    'list_cost_layers',
    'list_cost_transactions',
    'list_cost_variances',
    'get_cost_variance_summary',
    'list_cost_adjustments',
    'list_warehouse_zones',
    'list_warehouse_bins',
    'get_bin_levels',
    'get_bin_levels_for_sku',
    'get_warehouse_sku_inventory',
    'get_warehouse_sku_on_hand',
    'list_warehouse_movements',
    'list_pack_tasks',
    'get_pack_task',
    'list_pack_cartons',
    'list_carton_items',
    'list_ship_tasks',
    'get_ship_task',
    'trace_lot',
    'get_lot_certificates',
    'get_lot_locations',
    'get_lot_parents',
    'get_lot_children',
    'get_lot_transactions',
    'get_serial_history',
    'get_serial_reservation',
    'list_defect_codes',
    'get_defect_code',
    'list_warranty_claims',
    'get_warranty_claim',
    'get_claims_for_warranty',
    'get_work_order_tasks',
    'get_work_order_materials',
    'list_customer_payment_methods',
    'get_gl_account_hierarchy',
    'get_gl_account_transactions',
    'get_bill_payment_allocations',
    'get_payment_run_bills',
    'generate_ar_statement',
    'get_cost_layer',
    'get_cost_adjustment',
    'get_cost_rollup',
    'check_cost_accounting_books_close',
    'get_credit_hold',
    'get_credit_application',
    'get_warehouse_zone',
    'get_warehouse_bin',
    'get_location_inventory',
    'list_location_inventory',
  ];

  it('registers all 67 new tools with read permission and callable handlers', () => {
    assert.equal(NEW_TOOL_NAMES.length, 67);
    for (const name of NEW_TOOL_NAMES) {
      const tool = byName.get(name);
      assert.ok(tool, `missing tool ${name}`);
      assert.equal(tool.permission, 'read', `${name} must have permission=read`);
      assert.equal(typeof tool.handler, 'function', `${name} must have a handler`);
    }
  });

  it('dispatches representative handlers cleanly and handles missing records', async () => {
    const mockCommerce = {
      inventory: {
        list: async () => [{ sku: 'SKU-1' }],
        getReservation: async (id) => (id === 'res-1' ? { id } : null),
      },
      shipments: {
        getEvents: async (id) => [{ shipmentId: id, status: 'in_transit' }],
      },
      accountsReceivable: {
        getCustomerSummary: async () => null,
      },
      accountsPayable: {
        getPaymentsForBill: async (billId) => [{ billId, amount: '50.00' }],
      },
      credit: {
        getAgingReport: async () => [{ bucket: '0-30', total: '100.00' }],
      },
      costAccounting: {
        getVarianceSummary: async (from, to) => `${from}..${to}:12.50`,
      },
      warehouse: {
        getTotalOnHand: async (wh, sku) => `${wh}:${sku}:42`,
      },
      fulfillment: {
        getPack: async () => null,
      },
      lots: {
        trace: async (lotId) => ({ lotId, upstream: [], downstream: [] }),
      },
      serials: {
        getHistory: async (serialId, filter) => [{ serialId, limit: filter.limit }],
      },
      quality: {
        getDefectCode: async () => null,
      },
      warranties: {
        listClaims: async () => [{ id: 'cl-1' }],
      },
      workOrders: {
        getTasks: async (id) => [{ workOrderId: id, seq: 1 }],
      },
      payments: {
        getPaymentMethods: async (cid) => [{ customerId: cid, brand: 'visa' }],
      },
      generalLedger: {
        getAccountHierarchy: async () => [{ code: '1000', name: 'Cash' }],
        getAccountTransactions: async (accountId, filter) => [{ accountId, limit: filter.limit }],
      },
    };

    const invRes = await byName.get('list_inventory_items').handler({
      commerce: mockCommerce,
      params: {},
    });
    assert.equal(invRes.success, true);
    assert.equal(invRes.count, 1);

    const missingRes = await byName.get('get_inventory_reservation').handler({
      commerce: mockCommerce,
      params: { reservationId: 'res-missing' },
    });
    assert.equal(missingRes.success, false);

    const shipEvents = await byName.get('get_shipment_events').handler({
      commerce: mockCommerce,
      params: { shipmentId: 'shp-1' },
    });
    assert.equal(shipEvents.count, 1);

    const arMissing = await byName.get('get_customer_ar_summary').handler({
      commerce: mockCommerce,
      params: { customerId: '00000000-0000-0000-0000-000000000001' },
    });
    assert.equal(arMissing.success, false);

    const apPays = await byName.get('get_payments_for_bill').handler({
      commerce: mockCommerce,
      params: { billId: '00000000-0000-0000-0000-000000000002' },
    });
    assert.equal(apPays.count, 1);

    const variance = await byName.get('get_cost_variance_summary').handler({
      commerce: mockCommerce,
      params: { from: '2026-01-01T00:00:00Z', to: '2026-01-31T23:59:59Z' },
    });
    assert.equal(variance.success, true);
    assert.match(variance.totalVariance, /12\.50$/);

    const onHand = await byName.get('get_warehouse_sku_on_hand').handler({
      commerce: mockCommerce,
      params: { warehouseId: 1, sku: 'SKU-1' },
    });
    assert.equal(onHand.onHand, '1:SKU-1:42');

    const trace = await byName.get('trace_lot').handler({
      commerce: mockCommerce,
      params: { lotId: '00000000-0000-0000-0000-000000000003' },
    });
    assert.equal(trace.success, true);

    const glTx = await byName.get('get_gl_account_transactions').handler({
      commerce: mockCommerce,
      params: { accountId: '00000000-0000-0000-0000-000000000004', limit: 10 },
    });
    assert.equal(glTx.transactions[0].limit, 10);
  });
});
