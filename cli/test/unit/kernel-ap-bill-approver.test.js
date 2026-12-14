import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { apBillApprovalFacts, BUILT_IN_COMMANDS } from '../../src/kernel-proof-approver.js';

describe('apBillApprovalFacts', () => {
  it('registers ap.bill.approve in BUILT_IN_COMMANDS', () => {
    assert.ok(Object.hasOwn(BUILT_IN_COMMANDS, 'ap.bill.approve'));
    assert.equal(
      BUILT_IN_COMMANDS['ap.bill.approve'].subject({ payload: { bill_id: 'bill-1' } }),
      'bill-1',
    );
  });

  it('extracts authoritative minor-unit facts, PO link, and maker-checker separation', async () => {
    const commerce = {
      accountsPayable: {
        getBill: async (id) =>
          id === 'bill-1'
            ? {
                id: 'bill-1',
                status: 'pending',
                currency: 'USD',
                totalAmountExact: '125.50',
                amountDueExact: '125.50',
                supplierId: 'sup-9',
                purchaseOrderId: 'po-42',
                createdBy: 'agent:ap-clerk',
              }
            : null,
      },
      currency: {
        decimalPlaces: (code) => (code === 'JPY' ? 0 : 2),
      },
    };

    const gather = apBillApprovalFacts(commerce);

    // Different actor than creator -> bill_maker_differs present.
    const facts = await gather({
      payload: { bill_id: 'bill-1' },
      principal: { id: 'agent:ap-approver' },
    });
    assert.deepEqual(facts, [
      { predicate: { name: 'bill_status', args: ['bill-1', 'pending'] } },
      { predicate: { name: 'bill_currency', args: ['bill-1', 'USD'] } },
      { predicate: { name: 'bill_total', args: ['bill-1', 12550] } },
      { predicate: { name: 'bill_amount_due', args: ['bill-1', 12550] } },
      { predicate: { name: 'bill_supplier', args: ['bill-1', 'sup-9'] } },
      { predicate: { name: 'bill_has_purchase_order', args: ['bill-1'] } },
      { predicate: { name: 'bill_maker_differs', args: ['bill-1'] } },
    ]);

    // Same actor as creator -> bill_maker_differs omitted (self-approval blocked by policy).
    const selfFacts = await gather({
      payload: { bill_id: 'bill-1' },
      principal: { id: 'agent:ap-clerk' },
    });
    assert.equal(
      selfFacts.some((f) => f.predicate.name === 'bill_maker_differs'),
      false,
    );

    // Unknown bill -> empty facts (policy fails closed).
    const missing = await gather({
      payload: { bill_id: 'bill-missing' },
      principal: { id: 'agent:ap-approver' },
    });
    assert.deepEqual(missing, []);
  });
});
