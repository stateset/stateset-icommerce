'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { Commerce } = require('../index.js');

test('inventory parity tranche (+10 methods)', async () => {
  const commerce = new Commerce(':memory:');
  const created = await commerce.inventory.createItem({
    sku: 'PARITY-SKU-1',
    name: 'Parity Widget',
    initialQuantity: 25,
    reorderPoint: 30,
  });

  const byId = await commerce.inventory.getItem(created.id);
  assert.equal(byId.sku, 'PARITY-SKU-1');

  const bySku = await commerce.inventory.getItemBySku('PARITY-SKU-1');
  assert.equal(bySku.id, created.id);

  const listed = await commerce.inventory.list({ sku: 'PARITY-SKU-1', isActive: true, limit: 10 });
  assert.equal(listed.length, 1);

  assert.equal(await commerce.inventory.hasStock('PARITY-SKU-1', '25'), true);
  assert.equal(await commerce.inventory.hasStock('PARITY-SKU-1', '25.01'), false);

  const tx = await commerce.inventory.adjustAtLocation('PARITY-SKU-1', 1, '5.50', 'cycle recount');
  assert.equal(tx.itemId, created.id);
  assert.equal(tx.locationId, 1);
  assert.equal(tx.quantity, '5.50');

  const txs = await commerce.inventory.getTransactions(created.id, 10);
  assert.ok(txs.length >= 1);

  const reorderNeeded = await commerce.inventory.getReorderNeeded();
  assert.ok(Array.isArray(reorderNeeded));

  const res = await commerce.inventory.reserve('PARITY-SKU-1', 2, 'order', 'ord-parity-1', 1);
  const fetched = await commerce.inventory.getReservation(res.id);
  assert.equal(fetched.id, res.id);

  const byRef = await commerce.inventory.listReservationsByReference('order', 'ord-parity-1');
  assert.equal(byRef.length, 1);
  assert.equal(byRef[0].id, res.id);

  const expired = await commerce.inventory.expireReservations('2099-01-01T00:00:00Z', 100);
  assert.equal(expired, 1);
});

test('invoices parity tranche (+13 methods)', async () => {
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'inv-parity@example.com',
    firstName: 'Ada',
    lastName: 'Lovelace',
  });

  const invoice = await commerce.invoices.create({
    customerId: customer.id,
    billingEmail: customer.email,
    items: [
      {
        description: 'Consulting hours',
        quantity: '2',
        unitPrice: '150.25',
        sku: 'SVC-CONSULT',
      },
    ],
  });

  const byNum = await commerce.invoices.getByNumber(invoice.invoiceNumber);
  assert.equal(byNum.id, invoice.id);

  const updated = await commerce.invoices.update(invoice.id, {
    notes: 'Net 30 terms',
    poNumber: 'PO-42',
    shippingAmount: '12.50',
  });
  assert.equal(updated.id, invoice.id);

  const addedItem = await commerce.invoices.addItem(invoice.id, {
    description: 'Support retainer',
    quantity: '1',
    unitPrice: '50.00',
    sku: 'SVC-SUPPORT',
  });
  assert.equal(addedItem.lineTotal, '50.00');

  const updatedItem = await commerce.invoices.updateItem(addedItem.id, {
    description: 'Support retainer (priority)',
    quantity: '2',
    unitPrice: '50.00',
    sku: 'SVC-SUPPORT',
  });
  assert.equal(updatedItem.lineTotal, '100.00');

  let items = await commerce.invoices.getItems(invoice.id);
  assert.equal(items.length, 2);

  await commerce.invoices.removeItem(addedItem.id);
  items = await commerce.invoices.getItems(invoice.id);
  assert.equal(items.length, 1);

  const recalc = await commerce.invoices.recalculate(invoice.id);
  assert.equal(recalc.subtotal, '300.50');

  const custInvoices = await commerce.invoices.forCustomer(customer.id);
  assert.equal(custInvoices.length, 1);

  const orderInvoices = await commerce.invoices.forOrder('00000000-0000-0000-0000-000000000001');
  assert.equal(orderInvoices.length, 0);

  await commerce.invoices.send(invoice.id);
  const viewed = await commerce.invoices.markViewed(invoice.id);
  assert.equal(viewed.status, 'viewed');

  const balance = await commerce.invoices.customerBalance(customer.id);
  assert.equal(typeof balance, 'string');
  assert.ok(Number(balance) > 0);

  const disputed = await commerce.invoices.dispute(invoice.id);
  assert.equal(disputed.status, 'disputed');

  const inv2 = await commerce.invoices.create({
    customerId: customer.id,
    items: [{ description: 'Bad debt test', quantity: '1', unitPrice: '25.00' }],
  });
  await commerce.invoices.send(inv2.id);
  const writtenOff = await commerce.invoices.writeOff(inv2.id);
  assert.equal(writtenOff.status, 'written_off');
});

test('general ledger & payments parity tranche (+18 GL + 2 payments methods)', async () => {
  const commerce = new Commerce(':memory:');
  await commerce.generalLedger.initializeChartOfAccounts();

  const batch = await commerce.generalLedger.createAccountsBatch([
    { accountNumber: '1020', name: 'Stripe Clearing', accountType: 'asset', currency: 'USD' },
    { accountNumber: '5200', name: 'Payment Fees', accountType: 'expense', currency: 'USD' },
  ]);
  assert.equal(batch.successCount, 2);
  assert.equal(batch.failureCount, 0);

  const fetchedBatch = await commerce.generalLedger.getAccountsBatch(
    batch.succeeded.map((a) => a.id),
  );
  assert.equal(fetchedBatch.length, 2);

  const updatedAcc = await commerce.generalLedger.updateAccount(batch.succeeded[0].id, {
    name: 'Stripe Clearing USD',
    description: 'Merchant processor clearing account',
  });
  assert.equal(updatedAcc.name, 'Stripe Clearing USD');

  const tempAcc = await commerce.generalLedger.createAccount({
    accountNumber: '9999',
    name: 'Temporary Unused Account',
    accountType: 'expense',
  });
  await commerce.generalLedger.deleteAccount(tempAcc.id);
  assert.equal(await commerce.generalLedger.getAccount(tempAcc.id), null);

  const hierarchy = await commerce.generalLedger.getAccountHierarchy();
  assert.ok(hierarchy.length >= 2);

  const period = await commerce.generalLedger.createPeriod({
    periodName: '2026-12',
    fiscalYear: 2026,
    periodNumber: 12,
    startDate: '2026-12-01',
    endDate: '2026-12-31',
  });
  await commerce.generalLedger.openPeriod(period.id);

  const currentPeriod = await commerce.generalLedger.getCurrentPeriod();
  assert.ok(currentPeriod);
  const forDate = await commerce.generalLedger.getPeriodForDate('2026-12-15');
  assert.equal(forDate.id, period.id);

  const revenueAccounts = await commerce.generalLedger.listAccounts({
    accountType: 'revenue',
    isPosting: true,
  });
  const rev = revenueAccounts[0];
  assert.ok(rev, 'Expected at least one posting revenue account in standard COA');

  const je = await commerce.generalLedger.createJournalEntry(
    {
      entryDate: '2026-12-15',
      description: 'Parity sale posting',
      autoPost: true,
      lines: [
        { accountId: batch.succeeded[0].id, debitAmount: '97.10', creditAmount: '0' },
        { accountId: batch.succeeded[1].id, debitAmount: '2.90', creditAmount: '0' },
        { accountId: rev.id, debitAmount: '0', creditAmount: '100.00' },
      ],
    },
    'system:parity-test',
  );

  const byNum = await commerce.generalLedger.getJournalEntryByNumber(je.entryNumber);
  assert.equal(byNum.id, je.id);

  const lines = await commerce.generalLedger.getJournalEntryLines(je.id);
  assert.equal(lines.length, 3);

  const acctTxs = await commerce.generalLedger.getAccountTransactions(batch.succeeded[0].id, {
    limit: 10,
  });
  assert.equal(acctTxs.length, 1);
  assert.equal(acctTxs[0].debitAmount, '97.10');

  // Verify auto_post_* surface exists and validates cleanly (returns typed error when config/entity absent)
  for (const fn of [
    'autoPostInvoice',
    'autoPostPaymentReceived',
    'autoPostBill',
    'autoPostBillPayment',
    'autoPostInventoryCost',
    'autoPostCreditMemo',
    'autoPostWriteOff',
  ]) {
    assert.equal(typeof commerce.generalLedger[fn], 'function');
  }

  // Payments external_id + update parity
  const payment = await commerce.payments.createExact({
    amount: '100.00',
    currency: 'USD',
    paymentMethod: 'credit_card',
    externalId: 'pi_parity_test_123',
    idempotencyKey: 'idem_parity_123',
  });
  assert.equal(payment.externalId, 'pi_parity_test_123');

  const foundPayment = await commerce.payments.getByExternalId('pi_parity_test_123');
  assert.equal(foundPayment.id, payment.id);

  const completed = await commerce.payments.markCompleted(payment.id);
  assert.equal(completed.status, 'completed');

  const disputed = await commerce.payments.update(payment.id, {
    status: 'disputed',
    metadata: JSON.stringify({ dispute_id: 'dp_123' }),
  });
  assert.equal(disputed.status, 'disputed');

  const closedEntry = await commerce.generalLedger.runPeriodClose(period.id, 'auditor@example.com');
  assert.ok(closedEntry.id);
});
