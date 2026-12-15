import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

import {
  BUILT_IN_COMMANDS,
  writeOffCreationFacts,
  purchaseOrderCreationFacts,
} from '../../src/kernel-proof-approver.js';

const __dirname = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = resolve(__dirname, '..', '..', '..');

describe('v2.5.0 NSR proof approvers (ar.write_off.create & procurement.create)', () => {
  it('registers ar.write_off.create and procurement.create in BUILT_IN_COMMANDS', () => {
    assert.ok(Object.hasOwn(BUILT_IN_COMMANDS, 'ar.write_off.create'));
    assert.ok(Object.hasOwn(BUILT_IN_COMMANDS, 'procurement.create'));
    assert.equal(
      BUILT_IN_COMMANDS['ar.write_off.create'].subject({ payload: { invoice_id: 'inv-1' } }),
      'inv-1',
    );
    assert.equal(
      BUILT_IN_COMMANDS['procurement.create'].subject({ payload: { supplier_id: 'sup-1' } }),
      'sup-1',
    );
  });

  it('extracts authoritative store facts for ar.write_off.create and fails closed on unknown invoice', async () => {
    const mockCommerce = {
      currency: { decimalPlaces: (code) => (code === 'JPY' ? 0 : 2) },
      invoices: {
        get: async (id) =>
          id === 'inv-overdue'
            ? {
                id: 'inv-overdue',
                customerId: 'cust-42',
                status: 'overdue',
                currency: 'USD',
                balanceDueExact: '125.50',
                dueDate: '2025-01-01T00:00:00Z',
              }
            : null,
      },
    };

    const factsFn = writeOffCreationFacts(mockCommerce, {
      now: () => Date.parse('2025-05-01T00:00:00Z'),
    });

    const missing = await factsFn({ payload: { invoice_id: 'inv-missing', amount: '10.00' } });
    assert.deepEqual(missing, []);

    const facts = await factsFn({
      payload: { invoice_id: 'inv-overdue', amount: '125.50', reason: 'uncollectible' },
    });
    const byPred = Object.fromEntries(facts.map((f) => [f.predicate.name, f.predicate.args]));
    assert.deepEqual(byPred.write_off_invoice_status, ['inv-overdue', 'overdue']);
    assert.deepEqual(byPred.write_off_currency, ['inv-overdue', 'USD']);
    assert.deepEqual(byPred.write_off_amount, ['inv-overdue', 12550]);
    assert.deepEqual(byPred.write_off_invoice_balance, ['inv-overdue', 12550]);
    assert.deepEqual(byPred.write_off_customer, ['inv-overdue', 'cust-42']);
    assert.deepEqual(byPred.write_off_reason, ['inv-overdue', 'uncollectible']);
    assert.equal(byPred.write_off_days_overdue[0], 'inv-overdue');
    assert.ok(byPred.write_off_days_overdue[1] >= 119);
  });

  it('extracts authoritative store facts for procurement.create and fails closed on unknown supplier', async () => {
    const mockCommerce = {
      currency: { decimalPlaces: () => 2 },
      purchaseOrders: {
        getSupplier: async (id) =>
          id === 'sup-active'
            ? { id: 'sup-active', active: true, status: 'active', currency: 'USD' }
            : id === 'sup-inactive'
              ? { id: 'sup-inactive', active: false, status: 'inactive', currency: 'USD' }
              : null,
      },
    };

    const factsFn = purchaseOrderCreationFacts(mockCommerce);

    assert.deepEqual(await factsFn({ payload: { supplier_id: 'sup-unknown', items: [] } }), []);

    const activeFacts = await factsFn({
      payload: {
        supplier_id: 'sup-active',
        currency: 'USD',
        expected_date: '2026-01-15',
        items: [
          { sku: 'SKU-1', quantity: 10, unit_cost: '12.50' },
          { sku: 'SKU-2', quantity: 2, unit_cost: '50.00' },
        ],
      },
    });
    const activeByPred = Object.fromEntries(
      activeFacts.map((f) => [f.predicate.name, f.predicate.args]),
    );
    assert.deepEqual(activeByPred.po_supplier_active, ['sup-active']);
    assert.deepEqual(activeByPred.po_currency, ['sup-active', 'USD']);
    assert.deepEqual(activeByPred.po_total, ['sup-active', 22500]);
    assert.deepEqual(activeByPred.po_item_count, ['sup-active', 2]);
    assert.deepEqual(activeByPred.po_has_expected_date, ['sup-active']);

    const inactiveFacts = await factsFn({
      payload: {
        supplier_id: 'sup-inactive',
        items: [{ sku: 'SKU-1', quantity: 1, unit_cost: '5.00' }],
      },
    });
    assert.equal(
      inactiveFacts.some((f) => f.predicate.name === 'po_supplier_active'),
      false,
    );
  });

  it('ships valid JSON example policies for write-offs and purchase orders', () => {
    const writeOffPolicy = JSON.parse(
      readFileSync(resolve(REPO_ROOT, 'kernel/examples/nsr-write-off-policy.json'), 'utf8'),
    );
    assert.equal(writeOffPolicy.goal, 'may_write_off_invoice');
    assert.ok(Array.isArray(writeOffPolicy.rules) && writeOffPolicy.rules.length > 0);

    const poPolicy = JSON.parse(
      readFileSync(resolve(REPO_ROOT, 'kernel/examples/nsr-po-policy.json'), 'utf8'),
    );
    assert.equal(poPolicy.goal, 'may_create_purchase_order');
    assert.ok(Array.isArray(poPolicy.rules) && poPolicy.rules.length > 0);
  });
});
