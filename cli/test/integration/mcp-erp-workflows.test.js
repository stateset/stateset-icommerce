/** Real ERP workflows through MCP and the native engine; no mocked repositories. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStatesetMcpServer } from '../../src/mcp-server.js';
import { sqliteExec, sqliteGet } from '../helpers/sqlite-process.js';
import { fixture, call } from '../helpers/kernel-workflow.js';

for (const governed of [false, true]) {
  test(`operations receives a PO into shelf stock (governed=${governed})`, async (t) => {
    const commands = [
      'receiving.receipt.create',
      'receiving.receipt.create_from_po',
      'receiving.receipt.cancel',
      'receiving.receipt.start',
      'receiving.items.receive',
      'receiving.receipt.complete',
      'receiving.put_away.create',
      'receiving.put_away.assign',
      'receiving.put_away.start',
      'receiving.put_away.complete',
      'receiving.put_away.cancel',
      'warehouse.create',
      'warehouse.location.create',
      'warehouse.count.create',
      'warehouse.count.start',
      'warehouse.count.record',
      'warehouse.count.complete',
      'warehouse.count.cancel',
    ];
    const { checker, commerce } = await fixture(t, 'operations', governed ? commands : []);

    const { warehouse } = await call(checker, 'create_warehouse', {
      code: 'MCP',
      name: 'MCP warehouse',
    });
    const { location: dock } = await call(checker, 'create_location', {
      warehouseId: warehouse.id,
      locationType: 'receiving',
    });
    const { location: shelf } = await call(checker, 'create_location', {
      warehouseId: warehouse.id,
      locationType: 'bulk',
    });
    const supplier = await commerce.purchaseOrders.createSupplier({ name: 'MCP supplier' });
    const po = await commerce.purchaseOrders.create({
      supplierId: supplier.id,
      items: [{ sku: 'MCP-STOCK', name: 'Stock', quantity: 3, unitCostExact: '2.15' }],
    });
    await commerce.purchaseOrders.submit(po.id);
    await commerce.purchaseOrders.approve(po.id, 'buyer');
    await commerce.purchaseOrders.send(po.id);
    const [poLine] = await commerce.purchaseOrders.getItems(po.id);
    const manualCall = await call(checker, 'create_receipt', {
      receiptType: 'purchase_order',
      warehouseId: warehouse.id,
      purchaseOrderId: po.id,
      supplierId: supplier.id,
      items: [{ sku: poLine.sku, poLineId: poLine.id, expectedQuantity: '3', unitCost: '2.15' }],
    });
    const manual = governed ? manualCall.result : manualCall.receipt;
    assert.ok(manual.id);
    await call(checker, 'cancel_receipt', { receiptId: manual.id });
    const purchaseReceipt = await call(checker, 'create_receipt_from_purchase_order', {
      purchaseOrderId: po.id,
      warehouseId: warehouse.id,
    });
    const receipt = governed ? purchaseReceipt.result : purchaseReceipt.receipt;
    const { items } = await call(checker, 'get_receipt', { receiptId: receipt.id });
    assert.equal(items.length, 1);
    await call(checker, 'start_receiving', { receiptId: receipt.id });
    await call(checker, 'receive_receipt_items', {
      receiptId: receipt.id,
      receivingLocationId: dock.id,
      items: [{ receiptItemId: items[0].id, quantityReceived: '3' }],
    });
    await call(checker, 'complete_receiving', { receiptId: receipt.id });
    const putAwayParams = {
      receiptId: receipt.id,
      receiptItemId: items[0].id,
      sku: 'MCP-STOCK',
      toLocationId: shelf.id,
      quantity: '3',
    };
    const cancelled = await call(checker, 'create_put_away', putAwayParams);
    assert.equal(
      (await call(checker, 'cancel_put_away', { putAwayId: cancelled.putAway.id })).putAway.status,
      'cancelled',
    );
    const { putAway } = await call(checker, 'create_put_away', putAwayParams);
    await call(checker, 'assign_put_away', { putAwayId: putAway.id, assignedTo: 'worker' });
    await call(checker, 'start_put_away', { putAwayId: putAway.id });
    await call(checker, 'complete_put_away', { putAwayId: putAway.id });
    assert.match((await commerce.inventory.getStock('MCP-STOCK')).totalOnHand, /^3(?:\.0+)?$/);
    assert.equal(
      (await call(checker, 'get_put_away', { putAwayId: putAway.id })).putAway.status,
      'completed',
    );
    const retry = await checker.executeTool('complete_put_away', { putAwayId: putAway.id });
    assert.equal(retry.ok, false);
    assert.match((await commerce.inventory.getStock('MCP-STOCK')).totalOnHand, /^3(?:\.0+)?$/);
    const countParams = {
      warehouseId: warehouse.id,
      locationId: shelf.id,
      lines: [{ sku: 'MCP-STOCK' }],
    };
    const abandoned = (await call(checker, 'create_cycle_count', countParams)).cycleCount;
    assert.equal(
      (await call(checker, 'cancel_cycle_count', { cycleCountId: abandoned.id })).cycleCount.status,
      'cancelled',
    );
    const count = (await call(checker, 'create_cycle_count', countParams)).cycleCount;
    const cycleCountId = count.id;
    await call(checker, 'start_cycle_count', { cycleCountId });
    await call(checker, 'record_cycle_counts', {
      cycleCountId,
      counts: [{ sku: 'MCP-STOCK', countedQuantity: '2.25' }],
    });
    const completed = await call(checker, 'complete_cycle_count', { cycleCountId });
    assert.equal(completed.cycleCount.status, 'completed');
    assert.equal((await commerce.inventory.getStock('MCP-STOCK')).totalOnHand, '2.25');
    if (governed) {
      const bundle = JSON.parse(await commerce.kernelAudit.exportBundle());
      const ran = bundle.entries.filter(({ receipt }) => receipt.status === 'succeeded');
      assert.deepEqual(
        [...new Set(ran.map(({ receipt }) => receipt.command_type))].sort(),
        commands.sort(),
      );
      assert.ok(
        ran.every(({ audit_hash, receipt }) => audit_hash && receipt.event_ids.length === 1),
      );
      assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
    }
  });
}

test('strict backorders reserve, release and fulfill exact quantities', async (t) => {
  const { checker, commerce } = await fixture(t, 'operations', [
    'backorders.create',
    'backorders.update',
    'backorders.cancel',
    'backorders.fulfill',
    'backorders.allocate',
    'backorders.allocation.confirm',
    'backorders.allocation.release',
    'backorders.allocation.expire',
  ]);
  const sku = 'BACKORDER-SKU';
  const customer = await commerce.customers.create({
    email: 'backorder@example.invalid',
    firstName: 'B',
    lastName: 'O',
  });
  const order = await commerce.orders.create({
    customerId: customer.id,
    items: [{ sku, name: 'Goods', quantity: 2, unitPriceExact: '7.25' }],
  });
  await commerce.inventory.createItem({ sku, name: 'Goods', initialQuantity: 8 });
  const request = { orderId: order.id, customerId: customer.id, sku, quantity: '1.125' };
  const backorder = (await call(checker, 'create_backorder', request)).backorder;
  const target = { backorderId: backorder.id };
  assert.equal(
    (await call(checker, 'update_backorder', { ...target, priority: 'High' })).backorder.priority,
    'high',
  );
  const allocate = async (quantity, extras = {}) =>
    (await call(checker, 'allocate_backorder', { ...target, quantity, ...extras })).allocation;
  const released = await allocate('0.125');
  assert.equal(
    (await call(checker, 'release_backorder_allocation', { allocationId: released.id })).allocation
      .status,
    'released',
  );
  const hold = await allocate('1.125');
  assert.equal(
    (await call(checker, 'confirm_backorder_allocation', { allocationId: hold.id })).allocation
      .status,
    'confirmed',
  );
  const done = await call(checker, 'fulfill_backorder', {
    ...target,
    quantity: '1.125',
    sourceType: 'inventory',
    fulfilledBy: 'spoofed',
  });
  assert.equal(done.backorder.status, 'fulfilled');
  const { history } = await call(checker, 'get_backorder_fulfillment_history', target);
  assert.equal(history[0].fulfilledBy, 'checker');
  const pending = (await call(checker, 'create_backorder', request)).backorder;
  const pendingTarget = { backorderId: pending.id };
  await call(checker, 'allocate_backorder', {
    ...pendingTarget,
    quantity: '0.375',
    expiresAt: '2000-01-01T00:00:00Z',
  });
  assert.equal((await call(checker, 'expire_backorder_allocations')).expired, 1);
  assert.equal(
    (await call(checker, 'cancel_backorder', pendingTarget)).backorder.status,
    'cancelled',
  );
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '6.875');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict warehouse transfers reconcile shortages and pick tasks respect wave state', async (t) => {
  const { checker, commerce } = await fixture(t, 'operations', [
    'warehouse.create',
    'warehouse.location.create',
    'warehouse.count.create',
    'warehouse.count.start',
    'warehouse.count.record',
    'warehouse.count.complete',
    'transfers.create',
    'transfers.ship',
    'transfers.receive_line',
    'transfers.complete',
    'transfers.cancel',
    'fulfillment.wave.create',
    'fulfillment.wave.release',
    'fulfillment.wave.complete',
    'fulfillment.wave.cancel',
    'fulfillment.pick.assign',
    'fulfillment.pick.start',
    'fulfillment.pick.cancel',
  ]);
  const warehouse = (await call(checker, 'create_warehouse', { name: 'Hub', code: 'HUB' }))
    .warehouse;
  const destination = (await call(checker, 'create_warehouse', { name: 'Depot', code: 'DEPOT' }))
    .warehouse;
  const createLocation = async (warehouseId, bin) =>
    (await call(checker, 'create_location', { warehouseId, bin, locationType: 'bulk' })).location;
  const source = await createLocation(warehouse.id, 'S1');
  const dest = await createLocation(destination.id, 'D1');
  const sku = 'TRANSFER-SKU';
  const product = await commerce.products.create({
    name: 'Transfer item',
    variants: [{ sku, priceExact: '1.00' }],
  });
  await commerce.products.activate(product.id);
  await commerce.inventory.createItem({ sku, name: 'Transfer item' });
  const count = (
    await call(checker, 'create_cycle_count', {
      warehouseId: warehouse.id,
      locationId: source.id,
      lines: [{ sku }],
    })
  ).cycleCount;
  await call(checker, 'start_cycle_count', { cycleCountId: count.id });
  await call(checker, 'record_cycle_counts', {
    cycleCountId: count.id,
    counts: [{ sku, countedQuantity: '4' }],
  });
  await call(checker, 'complete_cycle_count', { cycleCountId: count.id });
  const request = {
    sourceLocationId: source.id,
    destinationLocationId: dest.id,
    sourceWarehouseId: '65466235-7b32-4f6e-baa0-fc100d91aeca',
    destinationWarehouseId: '9907e8a1-82ab-4ede-a301-0def61159604',
    items: [{ sku, productId: product.id, quantity: '3' }],
  };
  const unused = (await call(checker, 'create_transfer_order', request)).transferOrder;
  assert.equal(
    (await call(checker, 'cancel_transfer_order', { transferOrderId: unused.id })).transferOrder
      .status,
    'cancelled',
  );
  const order = (await call(checker, 'create_transfer_order', request)).transferOrder;
  const target = { transferOrderId: order.id };
  await call(checker, 'ship_transfer_order', target);
  await call(checker, 'receive_transfer_order_line', {
    ...target,
    itemId: order.items[0].id,
    quantity: '2.25',
  });
  const closed = (await call(checker, 'complete_transfer_order_receiving', target)).transferOrder;
  assert.equal(closed.status, 'received');
  assert.equal(closed.items[0].quantity_variance, '0.75');
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '3.25');

  const customer = await commerce.customers.create({
    email: 'picker@example.invalid',
    firstName: 'P',
    lastName: 'K',
  });
  const sale = await commerce.orders.create({
    customerId: customer.id,
    items: [{ sku, name: 'Transfer item', quantity: 1, unitPriceExact: '1.00' }],
  });
  const waveParams = { warehouseId: warehouse.id, orderIds: [sale.id] };
  const abandoned = (await call(checker, 'create_fulfillment_wave', waveParams)).wave;
  await call(checker, 'cancel_fulfillment_wave', { waveId: abandoned.id });
  const wave = (await call(checker, 'create_fulfillment_wave', waveParams)).wave;
  assert.equal(wave.created_by, 'checker');
  const [line] = sale.items;
  const pick = await commerce.fulfillment.createPick({
    waveId: wave.id,
    orderId: sale.id,
    orderItemId: line.id,
    warehouseId: warehouse.id,
    sku,
    sourceLocationId: source.id,
    quantityRequested: '1',
  });
  await call(checker, 'release_fulfillment_wave', { waveId: wave.id });
  await call(checker, 'assign_pick_task', { pickId: pick.id, assignedTo: 'picker' });
  await call(checker, 'start_pick_task', { pickId: pick.id });
  assert.equal(
    (await checker.executeTool('complete_fulfillment_wave', { waveId: wave.id })).ok,
    false,
  );
  await call(checker, 'cancel_pick_task', { pickId: pick.id });
  assert.equal(
    (await call(checker, 'complete_fulfillment_wave', { waveId: wave.id })).wave.status,
    'completed',
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('finance agent creates, posts and reverses an exact journal, then closes and locks', async (t) => {
  const { checker, dbPath, kernel } = await fixture(t, 'finance', [
    'ledger.post',
    'ledger.reverse',
    'ledger.revalue',
    'ledger.journal.draft',
    'ledger.journal.create_posted',
    'ledger.chart.initialize',
    'ledger.account.create',
    'ledger.void',
    'ledger.period.create',
    'ledger.period.open',
    'ledger.period.close',
    'ledger.period.reopen',
    'ledger.period.lock',
    'ledger.period.reclose',
    'ledger.posting_config.set',
  ]);
  const { accounts } = await call(checker, 'initialize_chart_of_accounts');
  const cash = accounts.find((a) => (a.account_number ?? a.accountNumber) === '1010');
  const sales = accounts.find((a) => (a.account_number ?? a.accountNumber) === '4010');
  const byNumber = (number) => accounts.find((a) => a.account_number === number).id;
  const { config } = await call(checker, 'set_gl_posting_config', {
    configName: 'Governed posting defaults',
    cashAccountId: cash.id,
    accountsReceivableAccountId: byNumber('1100'),
    inventoryAccountId: byNumber('1200'),
    accountsPayableAccountId: byNumber('2010'),
    salesRevenueAccountId: sales.id,
    cogsAccountId: byNumber('5010'),
  });
  assert.equal(config.is_active, true);
  const { account } = await call(checker, 'create_gl_account', {
    accountNumber: '90182',
    accountType: 'expense',
    name: 'Freight adjustments',
  });
  assert.equal(account.name, 'Freight adjustments');
  assert.equal((await call(checker, 'initialize_chart_of_accounts')).count, 0);
  const { period } = await call(checker, 'create_gl_period', {
    periodName: 'October 2026',
    fiscalYear: 2026,
    periodNumber: 10,
    startDate: '2026-10-01',
    endDate: '2026-10-31',
  });
  await call(checker, 'open_gl_period', { periodId: period.id });
  const draft = {
    entryDate: '2026-10-15',
    description: 'Exact sale',
    lines: [
      { accountId: cash.id, debitAmount: '123.45' },
      { accountId: sales.id, creditAmount: '123.45' },
    ],
  };
  const draftOnly = createStatesetMcpServer({
    dbPath,
    kernel,
    allowApply: true,
    toolProfile: 'finance',
    capabilities: ['ledger.journal.draft'],
  });
  t.after(() => draftOnly.dispose());
  const deniedPost = await draftOnly.executeTool('create_journal_entry', {
    ...draft,
    autoPost: true,
  });
  assert.equal(deniedPost.ok, false);
  const { journalEntry } = await call(draftOnly, 'create_journal_entry', draft);
  assert.equal(journalEntry.status, 'draft');
  const postedOnCreation = await call(checker, 'create_journal_entry', {
    ...draft,
    autoPost: true,
  });
  assert.equal(postedOnCreation.receipt.command_type, 'ledger.journal.create_posted');
  assert.equal(postedOnCreation.journalEntry.posted_by, 'checker');
  const voided = await call(checker, 'void_journal_entry', {
    journalEntryId: postedOnCreation.journalEntry.id,
  });
  assert.equal(voided.journalEntry.status, 'voided');
  const posted = await call(checker, 'post_journal_entry', {
    journalEntryId: journalEntry.id,
    postedBy: 'spoofed',
  });
  assert.ok(posted.kernel);
  assert.equal(
    (await call(checker, 'get_journal_entry', { journalEntryId: journalEntry.id })).journalEntry
      .postedBy,
    'checker',
  );
  await call(checker, 'revalue_gl', { asOfDate: '2026-10-16', baseCurrency: 'USD' });
  const reversal = await call(checker, 'reverse_journal_entry', {
    journalEntryId: journalEntry.id,
    reversalDate: '2026-10-16',
  });
  assert.equal(reversal.receipt.command_type, 'ledger.reverse');
  assert.equal(reversal.journalEntry.posted_by, 'checker');
  assert.match(
    (await call(checker, 'get_gl_account_balance', { accountId: cash.id })).balance,
    /^0(?:\.0+)?$/,
  );
  await call(checker, 'close_gl_period', { periodId: period.id });
  await call(checker, 'reopen_gl_period', { periodId: period.id });
  await call(checker, 'create_journal_entry', { ...draft, autoPost: true });
  const reclosed = await call(checker, 'reclose_gl_period', { periodId: period.id });
  assert.equal(reclosed.result.status, 'posted');
  await call(checker, 'reopen_gl_period', { periodId: period.id });
  const replaced = await call(checker, 'reclose_gl_period', { periodId: period.id });
  assert.notEqual(replaced.result.id, reclosed.result.id);
  assert.equal(
    (await call(checker, 'get_journal_entry', { journalEntryId: reclosed.result.id })).journalEntry
      .status,
    'Voided',
  );
  const locked = await call(checker, 'lock_gl_period', { periodId: period.id });
  assert.equal(locked.result.locked_by, 'checker');
  assert.equal(locked.receipt.command_type, 'ledger.period.lock');
  assert.match(
    (await call(checker, 'get_gl_period', { periodId: period.id })).period.status,
    /locked/i,
  );
});

test('bill and payment-run approval require another actor, and pay the exact bill currency', async (t) => {
  const { maker, checker, commerce } = await fixture(t, 'finance', [
    'ap.bill.create',
    'ap.bill.approve',
    'ap.bill.cancel',
    'ap.bill.dispute',
    'ap.bill.dispute.resolve',
    'ap.payment.create',
    'ap.payment.void',
    'ap.run.create',
    'ap.run.approve',
    'ap.run.process',
    'ap.run.cancel',
  ]);
  const supplier = await commerce.purchaseOrders.createSupplier({ name: 'European supplier' });
  const { bill } = await call(maker, 'create_bill', {
    supplierId: supplier.id,
    currency: 'EUR',
    dueDate: '2026-10-31T00:00:00Z',
    items: [{ description: 'Goods', quantity: '1', unitPrice: '18.25' }],
  });
  assert.equal(bill.created_by, 'maker');
  assert.equal((await maker.executeTool('approve_bill', { billId: bill.id })).ok, false);
  await call(maker, 'dispute_bill', { billId: bill.id });
  const resolved = await call(checker, 'resolve_bill_dispute', { billId: bill.id });
  assert.equal(resolved.receipt.status, 'succeeded');
  const approved = await call(checker, 'approve_bill', { billId: bill.id });
  assert.equal(approved.receipt.status, 'succeeded');
  const { result: run } = await call(maker, 'create_bill_payment_run', {
    paymentDate: '2026-10-27T00:00:00Z',
    paymentMethod: 'ach',
    billIds: [bill.id],
  });
  assert.equal(run.currency, 'EUR');
  assert.equal((await maker.executeTool('approve_bill_payment_run', { runId: run.id })).ok, false);
  await call(checker, 'approve_bill_payment_run', { runId: run.id });
  await call(checker, 'process_bill_payment_run', { runId: run.id });
  const paid = (await call(checker, 'get_bill', { billId: bill.id })).bill;
  assert.match(paid.status, /paid/i);
  assert.equal(paid.amountPaid, '18.25');
  const second = (
    await call(maker, 'create_bill', {
      supplierId: supplier.id,
      currency: 'EUR',
      dueDate: '2026-10-31T00:00:00Z',
      items: [{ description: 'Services', quantity: '1', unitPrice: '12.50' }],
    })
  ).bill;
  await call(checker, 'approve_bill', { billId: second.id });
  const cancelledRun = await call(maker, 'create_bill_payment_run', {
    paymentDate: '2026-10-27T00:00:00Z',
    paymentMethod: 'ach',
    billIds: [second.id],
  });
  assert.equal(
    (await call(maker, 'cancel_bill_payment_run', { runId: cancelledRun.result.id })).result.status,
    'cancelled',
  );
  const payment = await call(checker, 'create_bill_payment', {
    supplierId: supplier.id,
    paymentMethod: 'wire',
    currency: 'EUR',
    amount: '12.50',
    allocations: [{ billId: second.id, amount: '12.50' }],
  });
  assert.equal(
    (await call(checker, 'void_bill_payment', { paymentId: payment.result.id })).result.status,
    'voided',
  );
  assert.equal(
    (await call(checker, 'cancel_bill', { billId: second.id })).bill.status,
    'cancelled',
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('receivables agent applies cash, writes off part, reverses and releases cash', async (t) => {
  const { checker, commerce } = await fixture(t, 'finance', [
    'invoices.create',
    'invoices.send',
    'invoices.void',
    'invoices.payment.record',
    'ar.payment.apply',
    'ar.payment.unapply',
    'ar.credit_memo.create',
    'ar.credit_memo.apply',
    'ar.credit_memo.void',
    'ar.write_off.create',
    'ar.write_off.reverse',
  ]);
  const customer = await commerce.customers.create({
    email: 'mcp-ar@example.invalid',
    firstName: 'AR',
    lastName: 'Test',
  });
  const { invoice } = await call(checker, 'create_invoice', {
    customerId: customer.id,
    items: JSON.stringify([{ description: 'Goods', quantity: '1', unitPrice: '100.00' }]),
  });
  await call(checker, 'send_invoice', { invoiceId: invoice.id });
  const payment = await commerce.payments.create({
    customerId: customer.id,
    amountExact: '20.00',
    currency: 'USD',
  });
  await commerce.payments.markCompleted(payment.id);
  const { result: applications } = await call(checker, 'apply_payment_to_invoices', {
    paymentId: payment.id,
    applications: [{ invoiceId: invoice.id, amount: '20.00' }],
  });
  const { result: writeOff } = await call(checker, 'create_write_off', {
    invoiceId: invoice.id,
    amount: '10.00',
    reason: 'small_balance',
  });
  assert.notEqual(
    (await call(checker, 'get_invoice', { invoiceId: invoice.id })).invoice.status.toLowerCase(),
    'written_off',
  );
  assert.equal(writeOff.approved_by, 'checker');
  await call(checker, 'reverse_write_off', { writeOffId: writeOff.id });
  await call(checker, 'unapply_invoice_payment', { applicationId: applications[0].id });
  assert.match(
    (await call(checker, 'get_invoice', { invoiceId: invoice.id })).invoice.amountPaid,
    /^0(?:\.0+)?$/,
  );
  const credit = {
    customerId: customer.id,
    amount: '8.75',
    reason: 'billing_error',
    originalInvoiceId: invoice.id,
  };
  const memo = (await call(checker, 'create_credit_memo', credit)).creditMemo;
  const applied = await call(checker, 'apply_credit_memo', {
    creditMemoId: memo.id,
    invoiceId: invoice.id,
    amount: '3.25',
  });
  assert.equal(applied.result.applied_amount, '3.25');
  assert.equal(
    (await checker.executeTool('void_credit_memo', { creditMemoId: memo.id })).ok,
    false,
  );
  const unused = (await call(checker, 'create_credit_memo', credit)).creditMemo;
  assert.equal(
    (await call(checker, 'void_credit_memo', { creditMemoId: unused.id })).creditMemo.status,
    'voided',
  );
  const paid = await call(checker, 'record_invoice_payment', {
    invoiceId: invoice.id,
    amount: '15.25',
    paymentId: '37eb2970-723a-4816-a0c0-cb763f47f685',
  });
  assert.equal(paid.invoice.balance_due, '81.50');
  const second = await call(checker, 'create_invoice', {
    customerId: customer.id,
    items: JSON.stringify([
      { description: 'Additional goods', quantity: '1', unitPriceExact: '9.75' },
    ]),
  });
  await call(checker, 'send_invoice', { invoiceId: second.invoice.id });
  assert.equal(
    (await call(checker, 'void_invoice', { invoiceId: second.invoice.id })).invoice.status,
    'voided',
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('governed stock adjustment seals the same mutation once across preview, retries and a failed audit insert', async (t) => {
  const { checker, commerce, dbPath, kernel } = await fixture(t, 'all', [
    'inventory.adjust',
    'backorders.allocate_available',
  ]);
  const sku = 'GOVERNED-STOCK';
  await commerce.inventory.createItem({ sku, name: 'Stock' });
  const params = { sku, quantity: '0.125', reason: 'count correction' };
  const options = { idempotencyKey: 'adjust-1' };
  const preview = createStatesetMcpServer({
    dbPath,
    toolProfile: 'all',
    allowApply: false,
    kernel,
  });
  t.after(() => preview.dispose());
  const first = await preview.executeTool('adjust_inventory', params, options);
  assert.equal(first.result.receipt.status, 'previewed', JSON.stringify(first));
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0');
  const gated = createStatesetMcpServer({
    dbPath,
    toolProfile: 'all',
    allowApply: true,
    kernel,
    permissionGate: { checkPermission: async () => ({ allowed: false, preview: true }) },
  });
  t.after(() => gated.dispose());
  const gatedResult = await gated.executeTool('adjust_inventory', params, {
    idempotencyKey: 'gate-preview',
    forcePreview: false,
  });
  assert.equal(gatedResult.result.receipt.status, 'previewed');
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0');
  sqliteExec(
    dbPath,
    "CREATE TRIGGER reject_adjust_audit BEFORE INSERT ON kernel_receipt_audit_log BEGIN SELECT RAISE(ABORT, 'test audit refusal'); END;",
  );
  const failed = await checker.executeTool('adjust_inventory', params, options);
  assert.equal(failed.ok, false);
  assert.match(failed.error, /test audit refusal/);
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0');
  sqliteExec(dbPath, 'DROP TRIGGER reject_adjust_audit');
  const [a, b] = await Promise.all([
    checker.executeTool('adjust_inventory', params, options),
    checker.executeTool('adjust_inventory', params, options),
  ]);
  assert.equal(a.result.receipt.status, 'succeeded', JSON.stringify(a));
  assert.equal(a.result.receipt.receipt_id, b.result.receipt.receipt_id);
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0.125');
  const replay = await checker.replayMutation({
    requestId: a.requestId,
    tool: 'adjust_inventory',
    dryRun: false,
  });
  assert.equal(replay.replay.status, 'success', JSON.stringify(replay));
  assert.equal(replay.replay.result.receipt.receipt_id, a.result.receipt.receipt_id);
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0.125');
  const conflict = await checker.executeTool(
    'adjust_inventory',
    { ...params, quantity: '2' },
    options,
  );
  assert.equal(conflict.result.receipt.error_code, 'kernel.idempotency_conflict');
  assert.equal(
    sqliteGet(
      dbPath,
      "SELECT count(*) AS n FROM kernel_outbox WHERE event_type='inventory.adjust.v1'",
    ).n,
    1,
  );
  const allocation = await call(checker, 'auto_allocate_inventory', { sku });
  assert.deepEqual(allocation.allocations, []);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict subscription plan commands preserve exact prices and enforce separate lifecycle capabilities', async (t) => {
  const names = [
    'subscriptions.plan.create',
    'subscriptions.plan.update',
    'subscriptions.plan.activate',
    'subscriptions.plan.archive',
  ];
  const { checker, commerce, dbPath, kernel } = await fixture(t, 'all', names);
  const created = await call(checker, 'create_subscription_plan', {
    name: 'Governed monthly',
    billingInterval: 'monthly',
    price: '19.123456789012345678',
    setupFee: '0.12',
  });
  assert.equal(created.plan.price, '19.123456789012345678');
  const params = { planId: created.plan.id };
  const limited = createStatesetMcpServer({
    dbPath,
    toolProfile: 'all',
    allowApply: true,
    kernel: {
      ...kernel,
      principal: { ...kernel.principal, capabilities: ['subscriptions.plan.update'] },
    },
  });
  t.after(() => limited.dispose());
  const denied = await limited.executeTool('activate_subscription_plan', params);
  assert.equal(denied.result.receipt.error_code, 'kernel.policy_denied');
  const bad = await limited.executeTool('update_subscription_plan', {
    ...params,
    updates: { status: 'active' },
  });
  assert.equal(bad.ok, false);
  const updated = await call(limited, 'update_subscription_plan', {
    ...params,
    updates: { price: '20.00001' },
  });
  assert.equal(updated.plan.price, '20.00001');
  assert.equal(updated.plan.status, 'draft');
  const active = await call(checker, 'activate_subscription_plan', params);
  assert.equal(active.plan.status, 'active');
  const archived = await call(checker, 'archive_subscription_plan', params);
  assert.equal(archived.plan.status, 'archived');
  const refused = await checker.executeTool('activate_subscription_plan', params);
  assert.equal(refused.result.receipt.status, 'rejected');
  assert.equal((await commerce.subscriptions.getPlan(params.planId)).status, 'archived');
});

test('strict subscription lifecycle and billing keep cycle changes inside their receipts', async (t) => {
  const { checker, commerce, kernel, dbPath } = await fixture(t, 'all', [
    'subscriptions.enroll',
    'subscriptions.pause',
    'subscriptions.resume',
    'subscriptions.update',
    'subscriptions.update_status',
    'subscriptions.cancel',
    'subscriptions.cycle.skip',
    'subscriptions.cycle.mark_paid',
  ]);
  const customer = await commerce.customers.create({
    email: 'member@example.com',
    firstName: 'M',
    lastName: 'Ember',
  });
  const plan = await commerce.subscriptions.createPlan({
    name: 'Monthly',
    priceExact: '12.50',
    billingInterval: 'monthly',
  });
  await commerce.subscriptions.activatePlan(plan.id);
  const enrolled = await call(checker, 'create_subscription', {
    customerId: customer.id,
    planId: plan.id,
    skipTrial: true,
  });
  const target = { subscriptionId: enrolled.subscription.id };
  const { subscription } = await call(checker, 'update_subscription', {
    ...target,
    updates: { price: '11.125' },
  });
  assert.equal(subscription.price, '11.125');
  const termsOnly = createStatesetMcpServer({
    dbPath,
    toolProfile: 'all',
    allowApply: true,
    kernel,
    capabilities: ['subscriptions.update'],
  });
  t.after(() => termsOnly.dispose());
  const denied = await termsOnly.executeTool('update_subscription', {
    ...target,
    updates: { status: 'paused' },
  });
  assert.equal(denied.ok, false);
  const skipped = await call(checker, 'skip_billing_cycle', {
    ...target,
    reason: 'Skipped shipment',
  });
  assert.ok(skipped.nextBillingDate);
  const { cycles } = await call(checker, 'list_billing_cycles', target);
  assert.ok(cycles.find((cycle) => cycle.status === 'skipped'));
  const cycle = cycles.find((cycle) => cycle.status === 'scheduled');
  const paid = await call(checker, 'mark_billing_cycle_paid', { cycleId: cycle.id });
  assert.equal(paid.billingCycle.status, 'paid');
  assert.equal(
    (await call(checker, 'pause_subscription', { ...target, reason: 'Vacation' })).subscription
      .status,
    'paused',
  );
  assert.equal((await call(checker, 'resume_subscription', target)).subscription.status, 'active');
  const statusUpdate = await call(checker, 'update_subscription', {
    ...target,
    updates: { status: 'paused' },
  });
  assert.equal(statusUpdate.receipt.command_type, 'subscriptions.update_status');
  const ended = await call(checker, 'cancel_subscription', { ...target, immediate: true });
  assert.equal(ended.subscription.status, 'expired');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('governed membership enrollment and renewal require matching settled payments', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'subscriptions.membership.enroll',
    'subscriptions.membership.renew',
  ]);
  const customer = await commerce.customers.create({
    email: 'purchaser@example.com',
    firstName: 'Paid',
    lastName: 'Member',
  });
  const plan = await commerce.subscriptions.createPlan({
    name: 'Membership',
    priceExact: '10.00',
    billingInterval: 'monthly',
  });
  await commerce.subscriptions.activatePlan(plan.id);
  const order = await commerce.orders.create({
    customerId: customer.id,
    items: [{ sku: 'MEMBER', name: 'Membership', quantity: 1, unitPriceExact: '10.00' }],
  });
  await commerce.orders.updateStatus(order.id, 'confirmed');
  const payment = await commerce.payments.create({
    customerId: customer.id,
    orderId: order.id,
    amountExact: '10.00',
    currency: 'USD',
  });
  const purchase = { paymentId: payment.id, planId: plan.id };
  const pending = await checker.executeTool('enroll_paid_membership', purchase);
  assert.equal(pending.ok, false);
  await commerce.payments.markCompleted(payment.id);
  const enrolled = await call(checker, 'enroll_paid_membership', purchase);
  assert.equal(enrolled.subscription.next_billing_date, null);
  assert.equal(
    (await call(checker, 'enroll_paid_membership', purchase)).subscription.id,
    enrolled.subscription.id,
  );
  const renewal = await commerce.payments.create({
    customerId: customer.id,
    amountExact: '11.25',
    currency: 'USD',
  });
  await commerce.payments.markCompleted(renewal.id);
  const params = {
    subscriptionId: enrolled.subscription.id,
    paymentId: renewal.id,
    invoiceKey: 'processor:inv1',
    periodStart: '2027-01-01T00:00:00Z',
    periodEnd: '2027-02-01T00:00:00Z',
    tax: '1.25',
  };
  const { billingCycle } = await call(checker, 'record_paid_renewal', params);
  assert.equal(billingCycle.status, 'paid');
  assert.equal(billingCycle.tax, '1.25');
  assert.equal(
    (await call(checker, 'record_paid_renewal', params)).billingCycle.id,
    billingCycle.id,
  );
  assert.equal(
    (await checker.executeTool('record_paid_renewal', { ...params, tax: '1.10' })).ok,
    false,
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict supplier inbound shipment receipts cap the quantity across retries', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'warehouse.inbound.create',
    'warehouse.inbound.in_transit',
    'warehouse.inbound.arrive',
    'warehouse.inbound.receive_line',
    'warehouse.inbound.cancel',
  ]);
  const supplier = await commerce.purchaseOrders.createSupplier({ name: 'Receiving supplier' });
  const product = await commerce.products.create({ name: 'Inbound goods' });
  const request = {
    supplierId: supplier.id,
    items: [{ productId: product.id, sku: 'INBOUND-FRACTION', quantityExpected: '1.375' }],
  };
  const create = async () =>
    (await call(checker, 'create_inbound_shipment', request)).inboundShipment;
  const cancelled = await create();
  assert.equal(
    (await call(checker, 'cancel_inbound_shipment', { shipmentId: cancelled.id })).inboundShipment
      .status,
    'cancelled',
  );
  const inbound = await create();
  const target = { shipmentId: inbound.id };
  await call(checker, 'mark_inbound_shipment_in_transit', target);
  await call(checker, 'mark_inbound_shipment_arrived', target);
  const line = { ...target, itemId: inbound.items[0].id, quantity: '0.375' };
  const options = { idempotencyKey: 'inbound-first-line' };
  const send = () => checker.executeTool('receive_inbound_shipment_line', line, options);
  const first = await send();
  assert.equal(first.result.inboundShipment.status, 'partially_received');
  assert.equal((await send()).result.receipt.receipt_id, first.result.receipt.receipt_id);
  assert.equal(
    (await checker.executeTool('receive_inbound_shipment_line', { ...line, quantity: '1.1' })).ok,
    false,
  );
  const full = (await call(checker, 'receive_inbound_shipment_line', { ...line, quantity: '1' }))
    .inboundShipment;
  assert.equal(full.status, 'received');
  assert.equal(full.items[0].quantity_received, '1.375');
  assert.equal((await checker.executeTool('cancel_inbound_shipment', target)).ok, false);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict payment failure and cancellation release the order money guard', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'payments.fail',
    'payments.cancel',
    'orders.transition',
    'inventory.order.fulfill',
  ]);
  const customer = await commerce.customers.create({
    email: 'cancellation@example.invalid',
    firstName: 'Payment',
    lastName: 'Test',
  });
  const sku = 'POST-SHIPPED';
  await commerce.inventory.createItem({ sku, name: 'Goods', initialQuantity: 5 });
  const makeOrder = () =>
    commerce.orders.create({
      customerId: customer.id,
      items: [{ sku, name: 'Goods', quantity: 1, unitPriceExact: '8' }],
    });
  const order = await makeOrder();
  const target = { orderId: order.id };
  const pay = () =>
    commerce.payments.create({
      ...target,
      customerId: customer.id,
      amountExact: '8',
      currency: 'USD',
    });
  const first = await pay();
  assert.equal((await checker.executeTool('cancel_order', target)).ok, false);
  const failed = await call(checker, 'mark_failed_payment', {
    paymentId: first.id,
    reason: 'Declined',
    code: 'X',
  });
  assert.equal(failed.payment.failure_code, 'X');
  const second = await pay();
  assert.equal(
    (await call(checker, 'cancel_payment', { paymentId: second.id })).payment.status,
    'cancelled',
  );
  assert.equal((await call(checker, 'cancel_order', target)).order.status, 'cancelled');
  const shipped = await makeOrder();
  const stock = { orderId: shipped.id };
  assert.equal((await commerce.inventory.getStock(sku)).totalAllocated, '1');
  assert.equal((await checker.executeTool('fulfill_order_stock', stock)).ok, false);
  await commerce.orders.ship(shipped.id);
  await call(checker, 'fulfill_order_stock', stock);
  await call(checker, 'fulfill_order_stock', stock);
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '4');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict lot quarantine fences linked serials and preserves fractional stock', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'lots.create',
    'lots.quarantine',
    'lots.release_quarantine',
    'serials.create',
    'serials.sell',
    'serials.quarantine',
  ]);
  const sku = 'TRACE-SKU';
  const { lot } = await call(checker, 'create_lot', {
    sku,
    lotNumber: 'TRACE-LOT',
    quantityProduced: '2.125',
  });
  assert.equal(lot.quantity_produced, '2.125');
  const { serial } = await call(checker, 'create_serial', {
    sku,
    serial: 'TRACE-1',
    lotNumber: lot.lot_number,
  });
  assert.equal(serial.lot_id, lot.id);
  const customer = await commerce.customers.create({
    email: 'trace@example.invalid',
    firstName: 'Serial',
    lastName: 'Buyer',
  });
  const sale = { serialId: serial.id, customerId: customer.id };
  const { lot: held } = await call(checker, 'quarantine_lot', {
    lotId: lot.id,
    reason: 'Supplier recall',
  });
  assert.equal(held.quantity_quarantined, '2.125');
  assert.equal((await checker.executeTool('mark_serial_sold', sale)).ok, false);
  await call(checker, 'release_lot_quarantine', { lotId: lot.id });
  assert.equal(
    (await call(checker, 'mark_serial_sold', sale)).serial.current_owner_id,
    customer.id,
  );
  const second = (await call(checker, 'create_serial', { sku, serial: 'TRACE-2' })).serial;
  assert.equal(
    (await call(checker, 'quarantine_serial', { serialId: second.id, reason: 'Damage' })).serial
      .status,
    'quarantined',
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict quality inspection, NCR disposition and hold release retain their audit records', async (t) => {
  const { checker, commerce, dbPath } = await fixture(t, 'all', [
    'quality.inspection.create',
    'quality.inspection.start',
    'quality.inspection.complete',
    'quality.ncr.create',
    'quality.ncr.close',
    'quality.hold.create',
    'quality.hold.release',
  ]);
  const sku = 'QC-SKU';
  const inspection = (
    await call(checker, 'create_inspection', {
      inspectionType: 'Incoming',
      referenceType: 'receipt',
      referenceId: 'ed66b4ba-d852-4003-9b7e-e14473ebce80',
      items: [{ sku, quantityToInspect: '1.125' }],
    })
  ).inspection;
  const target = { inspectionId: inspection.id };
  await call(checker, 'start_inspection', target);
  assert.equal((await checker.executeTool('complete_inspection', target)).ok, false);
  await commerce.quality.recordInspectionResult({
    itemId: inspection.items[0].id,
    quantityPassed: '1.125',
    quantityFailed: '0',
    result: 'pass',
  });
  assert.equal((await call(checker, 'complete_inspection', target)).inspection.status, 'passed');
  const report = (
    await call(checker, 'create_ncr', {
      sku,
      source: 'supplier',
      severity: 'minor',
      description: 'Damage',
      quantityAffected: '0.125',
    })
  ).ncr;
  const close = { ncrId: report.id, disposition: 'scrap', dispositionQuantity: '0.125' };
  assert.equal((await checker.executeTool('close_ncr', { ncrId: report.id })).ok, false);
  sqliteExec(
    dbPath,
    "CREATE TRIGGER reject_ncr_close BEFORE UPDATE OF status ON non_conformances WHEN NEW.status='closed' BEGIN SELECT RAISE(ABORT,'test close refusal'); END;",
  );
  assert.equal((await checker.executeTool('close_ncr', close)).ok, false);
  assert.equal(
    sqliteGet(dbPath, 'SELECT disposition FROM non_conformances WHERE id=?', [report.id])
      .disposition,
    null,
  );
  sqliteExec(dbPath, 'DROP TRIGGER reject_ncr_close');
  assert.equal((await call(checker, 'close_ncr', close)).ncr.status, 'closed');
  const { hold } = await call(checker, 'create_quality_hold', {
    sku,
    quantityHeld: '0.125',
    reason: 'Damage',
    holdType: 'damage',
    placedBy: 'spoofed',
  });
  assert.equal(hold.placed_by, 'checker');
  const release = await call(checker, 'release_quality_hold', {
    holdId: hold.id,
    releasedBy: 'spoofed',
    notes: 'Inspected',
  });
  assert.equal(release.hold.released_by, 'checker');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict subledgers post exact depreciation, asset disposal and revenue recognition', async (t) => {
  const { checker, commerce } = await fixture(t, 'finance', [
    'assets.create',
    'assets.place_in_service',
    'assets.dispose',
    'assets.write_off',
    'assets.schedule.generate',
    'assets.depreciation.post',
    'revenue.contract.create',
    'revenue.schedule.generate',
    'revenue.recognize',
  ]);
  const create = async () =>
    (
      await call(checker, 'create_fixed_asset', {
        name: 'Packing machine',
        category: 'equipment',
        acquisitionCost: '120.00',
        acquisitionDate: '2026-01-01',
        depreciationMethod: 'straight_line',
        usefulLifeMonths: 12,
      })
    ).asset;
  const place = async (id) =>
    call(checker, 'place_asset_in_service', { assetId: id, inServiceDate: '2026-01-01' });
  const asset = await create();
  const target = { assetId: asset.id };
  await place(asset.id);
  const { schedule } = await call(checker, 'generate_depreciation_schedule', target);
  assert.equal(schedule.entries.length, 12);
  const posted = (await call(checker, 'post_depreciation', { ...target, periods: 2 })).result;
  assert.match(posted.accumulated_depreciation, /^20(?:\.0+)?$/);
  const disposed = await call(checker, 'dispose_fixed_asset', {
    ...target,
    disposalDate: '2026-03-01',
    disposalProceeds: '105.25',
  });
  assert.equal(disposed.asset.disposal.gain_loss, '5.25');
  const damaged = await create();
  await place(damaged.id);
  assert.equal(
    (await call(checker, 'write_off_fixed_asset', { assetId: damaged.id, reason: 'Damaged' })).asset
      .status,
    'written_off',
  );
  const customer = await commerce.customers.create({
    email: 'revenue@example.invalid',
    firstName: 'Paid',
    lastName: 'Contract',
  });
  const { contract } = await call(checker, 'create_revenue_contract', {
    customerId: customer.id,
    transactionPrice: '110.01',
    effectiveDate: '2026-01-01',
    obligations: [
      {
        description: 'Services',
        allocatedAmount: '110.01',
        recognitionMethod: 'ratable_over_time',
        recognitionStart: '2026-01-01',
        recognitionEnd: '2026-03-01',
      },
    ],
  });
  const obligation = { obligationId: contract.obligations[0].id };
  const scheduled = (await call(checker, 'generate_revenue_schedule', obligation)).schedule;
  assert.equal(scheduled.total_amount, '110.01');
  const recognize = { ...obligation, through: '2026-03-31' };
  assert.equal((await checker.executeTool('recognize_revenue', recognize)).ok, false);
  await commerce.revenueRecognition.updateContract(contract.id, { status: 'active' });
  const recognized = (await call(checker, 'recognize_revenue', recognize)).result;
  assert.ok(recognized.entries.every((e) => e.status === 'recognized'));
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict AP bill editing, line items, and payment clearing persist atomically', async (t) => {
  const { maker, checker, commerce } = await fixture(t, 'finance', [
    'ap.bill.create',
    'ap.bill.update',
    'ap.bill.item.add',
    'ap.bill.item.remove',
    'ap.bill.approve',
    'ap.payment.create',
    'ap.payment.clear',
  ]);

  const supplier = await commerce.purchaseOrders.createSupplier({
    name: 'Acme Components',
    email: 'ap@acme.example',
  });
  const dueDate = new Date(Date.now() + 14 * 86_400_000).toISOString();
  const newDueDate = new Date(Date.now() + 30 * 86_400_000).toISOString();

  const { bill } = await call(maker, 'create_bill', {
    supplierId: supplier.id,
    dueDate,
    currency: 'USD',
    paymentTerms: 'NET15',
    items: [{ description: 'Base chassis', quantity: '2', unitPrice: '100.00' }],
  });

  const { bill: updatedBill } = await call(maker, 'update_bill', {
    billId: bill.id,
    dueDate: newDueDate,
    paymentTerms: 'NET30',
    referenceNumber: 'INV-ACME-42',
    memo: 'Updated terms after review',
  });
  assert.equal(updatedBill.payment_terms, 'NET30');
  assert.equal(updatedBill.reference_number, 'INV-ACME-42');

  const { item: addedItem } = await call(maker, 'add_bill_item', {
    billId: bill.id,
    description: 'Expedited freight',
    quantity: '1',
    unitPrice: '50.00',
  });
  assert.equal(addedItem.bill_id, bill.id);
  const afterAdd = await commerce.accountsPayable.getBill(bill.id);
  assert.match(afterAdd.totalAmount, /^250(?:\.0+)?$/);

  const removed = await maker.executeTool('remove_bill_item', { itemId: addedItem.id });
  assert.equal(removed.ok, true, JSON.stringify(removed));
  assert.equal(removed.result.receipt.status, 'succeeded');
  const afterRemove = await commerce.accountsPayable.getBill(bill.id);
  assert.match(afterRemove.totalAmount, /^200(?:\.0+)?$/);

  await call(checker, 'approve_bill', { billId: bill.id });
  const paymentRes = await checker.executeTool('create_bill_payment', {
    supplierId: supplier.id,
    paymentMethod: 'ach',
    amount: '200.00',
    currency: 'USD',
    allocations: [{ billId: bill.id, amount: '200.00' }],
  });
  assert.equal(paymentRes.ok, true, JSON.stringify(paymentRes));
  const paymentId = paymentRes.result.result.id;

  const clearedRes = await checker.executeTool('clear_bill_payment', { paymentId });
  assert.equal(clearedRes.ok, true, JSON.stringify(clearedRes));
  assert.equal(clearedRes.result.result.status, 'cleared');

  const storedPayment = await commerce.accountsPayable.getPayment(paymentId);
  assert.equal(storedPayment.status, 'cleared');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict invoice lifecycle, line item edits, write-off, and AR collections & dunning', async (t) => {
  const { checker, commerce } = await fixture(t, 'finance', [
    'invoices.create',
    'invoices.update',
    'invoices.item.add',
    'invoices.item.update',
    'invoices.item.remove',
    'invoices.recalculate',
    'invoices.send',
    'invoices.mark_viewed',
    'invoices.dispute',
    'invoices.write_off',
    'ar.collection.log',
    'ar.collection.status.update',
    'ar.dunning.send',
  ]);

  const customer = await commerce.customers.create({
    email: 'billing@northstar.example',
    firstName: 'Nora',
    lastName: 'Vance',
  });

  const { invoice } = await call(checker, 'create_invoice', {
    customerId: customer.id,
    currency: 'USD',
    items: JSON.stringify([
      { description: 'Annual platform license', quantity: '1', unitPrice: '100.00' },
    ]),
  });

  const { invoice: updated } = await call(checker, 'update_invoice', {
    invoiceId: invoice.id,
    dueDate: '2025-01-01T00:00:00Z',
    paymentTerms: 'NET30',
    poNumber: 'PO-9001',
    billingName: 'Northstar Labs',
    notes: 'Updated draft terms',
  });
  assert.equal(updated.payment_terms, 'NET30');
  assert.equal(updated.po_number, 'PO-9001');

  const { item: extraLine } = await call(checker, 'add_invoice_item', {
    invoiceId: invoice.id,
    description: 'Onboarding package',
    sku: 'SVC-ONBOARD',
    quantity: '1',
    unitPrice: '50.00',
  });
  assert.equal(extraLine.invoice_id, invoice.id);

  const { item: editedLine } = await call(checker, 'update_invoice_item', {
    itemId: extraLine.id,
    description: 'Enterprise onboarding package',
    sku: 'SVC-ONBOARD-ENT',
    quantity: '2',
    unitPrice: '40.00',
  });
  assert.equal(editedLine.description, 'Enterprise onboarding package');

  const { invoice: recalculated } = await call(checker, 'recalculate_invoice', {
    invoiceId: invoice.id,
  });
  assert.match(recalculated.total, /^180(?:\.0+)?$/);

  const removedLine = await checker.executeTool('remove_invoice_item', { itemId: extraLine.id });
  assert.equal(removedLine.ok, true, JSON.stringify(removedLine));
  const afterLineRemove = await commerce.invoices.get(invoice.id);
  assert.match(afterLineRemove.total, /^100(?:\.0+)?$/);

  await call(checker, 'send_invoice', { invoiceId: invoice.id });
  const { invoice: viewed } = await call(checker, 'mark_invoice_viewed', {
    invoiceId: invoice.id,
  });
  assert.equal(viewed.status, 'viewed');

  const { activity: logged } = await call(checker, 'log_collection_activity', {
    invoiceId: invoice.id,
    activityType: 'promise_to_pay',
    notes: 'Customer committed to wire next week',
    contactMethod: 'phone',
    contactResult: 'reached_ap',
    promiseToPayDate: new Date(Date.now() + 7 * 86_400_000).toISOString(),
    promiseToPayAmount: '100.00',
  });
  assert.equal(logged.invoice_id, invoice.id);
  assert.equal(logged.activity_type, 'promise_to_pay');
  assert.ok(logged.performed_by, 'kernel binds performed_by from operator principal');

  const statusRes = await checker.executeTool('update_collection_status', {
    invoiceId: invoice.id,
    status: 'promise_to_pay',
  });
  assert.equal(statusRes.ok, true, JSON.stringify(statusRes));
  assert.equal(statusRes.result.result, 'promise_to_pay');

  const { activity: dunning } = await call(checker, 'send_dunning_letter', {
    invoiceId: invoice.id,
    letterType: 'reminder_1',
  });
  assert.equal(dunning.invoice_id, invoice.id);
  assert.equal(dunning.activity_type, 'dunning_letter_sent');
  assert.ok(dunning.performed_by, 'kernel binds sent_by from operator principal');

  const { invoice: disputed } = await call(checker, 'dispute_invoice', { invoiceId: invoice.id });
  assert.equal(disputed.status, 'disputed');

  const { invoice: badDebt } = await call(checker, 'create_invoice', {
    customerId: customer.id,
    currency: 'USD',
    items: JSON.stringify([
      { description: 'Uncollectible consulting', quantity: '1', unitPrice: '75.00' },
    ]),
  });
  await call(checker, 'send_invoice', { invoiceId: badDebt.id });
  const { invoice: writtenOff } = await call(checker, 'write_off_invoice', {
    invoiceId: badDebt.id,
  });
  assert.equal(writtenOff.status, 'written_off');
  assert.match(writtenOff.balance_due, /^0(?:\.0+)?$/);

  const writeOffs = await commerce.accountsReceivable.listWriteOffs({ invoiceId: badDebt.id });
  assert.equal(writeOffs.length, 1);
  assert.match(writeOffs[0].amount, /^75(?:\.0+)?$/);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict cost accounting lifecycle: layers, variances, maker-checker adjustments, and BOM rollup', async (t) => {
  const { maker, checker, commerce } = await fixture(t, 'finance', [
    'costs.item.set',
    'costs.layer.create',
    'costs.variance.record',
    'costs.adjustment.create',
    'costs.adjustment.approve',
    'costs.adjustment.apply',
    'costs.adjustment.reject',
    'costs.rollup.calculate',
  ]);

  await call(maker, 'set_item_cost', {
    sku: 'COST-WIDGET-01',
    costMethod: 'standard',
    standardCost: '15.00',
    materialCost: '10.00',
    laborCost: '3.00',
    overheadCost: '2.00',
  });

  const { layer } = await call(maker, 'create_cost_layer', {
    sku: 'COST-WIDGET-01',
    quantity: '10',
    unitCost: '14.50',
    sourceType: 'purchase',
  });
  assert.equal(layer.sku, 'COST-WIDGET-01');
  assert.match(layer.total_cost, /^145(?:\.0+)?$/);

  const { variance } = await call(maker, 'record_cost_variance', {
    sku: 'COST-WIDGET-01',
    varianceType: 'purchase',
    standardCost: '15.00',
    actualCost: '14.50',
    quantity: '10',
    notes: 'Supplier bulk rebate',
  });
  assert.equal(variance.sku, 'COST-WIDGET-01');
  assert.match(variance.total_variance, /^-5(?:\.0+)?$/);

  const { adjustment: pendingAdj } = await call(maker, 'create_cost_adjustment', {
    sku: 'COST-WIDGET-01',
    adjustmentType: 'standard_cost_update',
    newCost: '16.25',
    reason: 'Q4 standard cost refresh',
  });
  assert.equal(pendingAdj.status, 'pending');
  assert.ok(pendingAdj.created_by, 'kernel binds created_by from maker principal');

  const selfApprove = await maker.executeTool('approve_cost_adjustment', {
    adjustmentId: pendingAdj.id,
  });
  assert.equal(selfApprove.ok, false, 'maker must not self-approve their own cost adjustment');

  const { adjustment: approvedAdj } = await call(checker, 'approve_cost_adjustment', {
    adjustmentId: pendingAdj.id,
  });
  assert.equal(approvedAdj.status, 'approved');
  assert.ok(approvedAdj.approved_by, 'kernel binds approved_by from checker principal');

  const { adjustment: appliedAdj } = await call(checker, 'apply_cost_adjustment', {
    adjustmentId: pendingAdj.id,
  });
  assert.equal(appliedAdj.status, 'applied');
  const updatedCost = await commerce.costAccounting.getItemCost('COST-WIDGET-01');
  assert.match(updatedCost.standardCost, /^16\.250*$/);

  const { adjustment: toReject } = await call(maker, 'create_cost_adjustment', {
    sku: 'COST-WIDGET-01',
    adjustmentType: 'correction',
    newCost: '99.00',
    reason: 'Erroneous entry',
  });
  const { adjustment: rejectedAdj } = await call(checker, 'reject_cost_adjustment', {
    adjustmentId: toReject.id,
  });
  assert.equal(rejectedAdj.status, 'rejected');

  await call(maker, 'set_item_cost', {
    sku: 'COST-ASSEMBLY-01',
    costMethod: 'standard',
    standardCost: '10.00',
    materialCost: '0.00',
    laborCost: '5.00',
    overheadCost: '2.50',
  });
  const assemblyProduct = await commerce.products.create({ name: 'Costed Assembly' });
  const bom = await commerce.bom.create({
    productId: assemblyProduct.id,
    name: 'Costed Assembly BOM',
  });
  await commerce.bom.addComponent(bom.id, {
    name: 'Costed Widget',
    componentSku: 'COST-WIDGET-01',
    quantityExact: '2',
  });
  await commerce.bom.activate(bom.id);

  const { rollup } = await call(checker, 'calculate_cost_rollup', {
    sku: 'COST-ASSEMBLY-01',
    bomId: bom.id,
  });
  assert.equal(rollup.sku, 'COST-ASSEMBLY-01');
  assert.match(rollup.material_cost, /^32\.50*$/);
  assert.match(rollup.total_cost, /^40(?:\.0+)?$/);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict credit management lifecycle: account updates, reservations, charges, payments, holds, applications, and ledger', async (t) => {
  const { checker, commerce } = await fixture(t, 'finance', [
    'credit.account.create',
    'credit.account.update',
    'credit.reservation.reserve',
    'credit.reservation.release',
    'credit.charge',
    'credit.payment.apply',
    'credit.hold.place',
    'credit.hold.release',
    'credit.application.submit',
    'credit.application.review',
    'credit.application.withdraw',
    'credit.transaction.record',
  ]);

  const customer = await commerce.customers.create({
    email: 'credit-ops@acme.example',
    firstName: 'Clara',
    lastName: 'Credit',
  });
  const order1 = await commerce.orders.create({
    customerId: customer.id,
    items: [{ sku: 'CRD-1', name: 'Enterprise Seat', quantity: 1, unitPriceExact: '250.00' }],
  });
  const order2 = await commerce.orders.create({
    customerId: customer.id,
    items: [{ sku: 'CRD-2', name: 'Support Tier', quantity: 1, unitPriceExact: '100.00' }],
  });

  const { creditAccount: created } = await call(checker, 'create_credit_account', {
    customerId: customer.id,
    creditLimit: '1000.00',
    paymentTerms: 'NET30',
  });

  const { creditAccount: updated } = await call(checker, 'update_credit_account', {
    creditAccountId: created.id,
    creditLimit: '1500.00',
    paymentTerms: 'NET45',
    riskRating: 'low',
    notes: 'Upgraded enterprise terms',
  });
  assert.match(updated.credit_limit, /^1500(?:\.0+)?$/);
  assert.equal(updated.payment_terms, 'NET45');
  assert.equal(updated.risk_rating, 'low');

  const { creditAccount: reserved } = await call(checker, 'reserve_credit', {
    customerId: customer.id,
    orderId: order1.id,
    amount: '250.00',
  });
  assert.match(reserved.hold_amount, /^250(?:\.0+)?$/);

  const { creditAccount: reserved2 } = await call(checker, 'reserve_credit', {
    customerId: customer.id,
    orderId: order2.id,
    amount: '100.00',
  });
  assert.match(reserved2.hold_amount, /^350(?:\.0+)?$/);

  const { creditAccount: releasedRes } = await call(checker, 'release_credit_reservation', {
    customerId: customer.id,
    orderId: order2.id,
  });
  assert.match(releasedRes.hold_amount, /^250(?:\.0+)?$/);

  const { creditAccount: charged } = await call(checker, 'charge_credit', {
    customerId: customer.id,
    orderId: order1.id,
    amount: '250.00',
  });
  assert.match(charged.current_balance, /^250(?:\.0+)?$/);
  assert.match(charged.hold_amount, /^0(?:\.0+)?$/);

  const { creditAccount: afterPayment } = await call(checker, 'apply_credit_payment', {
    customerId: customer.id,
    amount: '100.00',
  });
  assert.match(afterPayment.current_balance, /^150(?:\.0+)?$/);

  const { transaction: memoTx } = await call(checker, 'record_credit_transaction', {
    customerId: customer.id,
    transactionType: 'adjustment',
    amount: '25.00',
    notes: 'Manual ledger reconciliation note',
  });
  assert.equal(memoTx.customer_id, customer.id);
  assert.equal(memoTx.transaction_type, 'adjustment');

  const { hold: placedHold } = await call(checker, 'place_credit_hold', {
    customerId: customer.id,
    orderId: order2.id,
    holdType: 'manual',
    holdAmount: '100.00',
    reason: 'Manual underwriting review',
  });
  assert.equal(placedHold.status, 'active');
  assert.ok(placedHold.placed_by, 'kernel binds placed_by from operator principal');

  const { hold: releasedHold } = await call(checker, 'release_credit_hold', {
    holdId: placedHold.id,
    releaseNotes: 'Underwriting cleared',
  });
  assert.equal(releasedHold.status, 'released');
  assert.ok(releasedHold.released_by, 'kernel binds released_by from operator principal');

  const { application: submittedApp } = await call(checker, 'submit_credit_application', {
    customerId: customer.id,
    requestedLimit: '2500.00',
    businessName: 'Acme Corp',
    yearsInBusiness: 8,
    annualRevenue: '5000000.00',
  });
  assert.equal(submittedApp.status, 'pending');

  const { application: approvedApp } = await call(checker, 'review_credit_application', {
    applicationId: submittedApp.id,
    status: 'approved',
    approvedLimit: '2000.00',
    decisionNotes: 'Approved for Q4 expansion',
  });
  assert.equal(approvedApp.status, 'approved');
  assert.ok(approvedApp.reviewed_by, 'kernel binds reviewed_by from operator principal');
  const refreshedAccount = await commerce.credit.getCreditAccountByCustomer(customer.id);
  assert.match(refreshedAccount.creditLimit, /^2000(?:\.0+)?$/);

  const { application: withdrawApp } = await call(checker, 'submit_credit_application', {
    customerId: customer.id,
    requestedLimit: '5000.00',
    businessName: 'Acme Corp',
  });
  const { application: withdrawnApp } = await call(checker, 'withdraw_credit_application', {
    applicationId: withdrawApp.id,
  });
  assert.equal(withdrawnApp.status, 'withdrawn');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict manufacturing lifecycle: BOM edits, work order hold/resume, tasks, and material consumption', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'manufacturing.bom.create',
    'manufacturing.bom.update',
    'manufacturing.bom.component.add',
    'manufacturing.bom.component.update',
    'manufacturing.bom.component.remove',
    'manufacturing.bom.activate',
    'manufacturing.work_order.create',
    'manufacturing.work_order.start',
    'manufacturing.work_order.hold',
    'manufacturing.work_order.resume',
    'manufacturing.work_order.task.add',
    'manufacturing.work_order.task.update',
    'manufacturing.work_order.task.remove',
    'manufacturing.work_order.task.start',
    'manufacturing.work_order.task.complete',
    'manufacturing.work_order.material.add',
    'manufacturing.work_order.material.consume',
    'manufacturing.work_order.complete',
  ]);

  const finished = await commerce.products.create({
    name: 'Precision Sensor',
    variants: [{ sku: 'SENSOR-FIN-1', priceExact: '120.00' }],
  });
  const wh = await commerce.warehouse.createWarehouse({ code: 'MFG-1', name: 'Plant 1' });
  const loc = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'FLOOR-A',
    locationType: 'bulk',
  });
  await commerce.warehouse.adjustInventory({
    locationId: loc.id,
    sku: 'RES-10K',
    quantity: '50',
    reason: 'Initial manufacturing stock',
  });
  await commerce.warehouse.adjustInventory({
    locationId: loc.id,
    sku: 'CASE-ALU',
    quantity: '20',
    reason: 'Initial enclosure stock',
  });

  const { bom } = await call(checker, 'create_bom', {
    name: 'Sensor Assembly Rev A',
    productId: finished.id,
    revision: 'A',
  });

  const { bom: renamedBom } = await call(checker, 'update_bom', {
    bomId: bom.id,
    name: 'Sensor Assembly Rev B',
    description: 'Updated BOM specification',
    revision: 'B',
  });
  assert.equal(renamedBom.name, 'Sensor Assembly Rev B');
  assert.equal(renamedBom.revision, 'B');

  const { component: comp1 } = await call(checker, 'add_bom_component', {
    bomId: bom.id,
    name: '10k Resistor',
    sku: 'RES-10K',
    quantity: '2',
    unitOfMeasure: 'each',
  });
  const { component: comp2 } = await call(checker, 'add_bom_component', {
    bomId: bom.id,
    name: 'Temp Sticker',
    sku: 'STICKER-TMP',
    quantity: '1',
    unitOfMeasure: 'each',
  });

  const { component: editedComp } = await call(checker, 'update_bom_component', {
    componentId: comp1.id,
    name: '10k Precision Resistor',
    sku: 'RES-10K',
    quantity: '4',
    unitOfMeasure: 'each',
  });
  assert.equal(editedComp.name, '10k Precision Resistor');
  assert.match(editedComp.quantity, /^4(?:\.0+)?$/);

  const removedComp = await checker.executeTool('remove_bom_component', {
    componentId: comp2.id,
  });
  assert.equal(removedComp.ok, true, JSON.stringify(removedComp));
  assert.equal((await commerce.bom.getComponents(bom.id)).length, 1);

  await call(checker, 'activate_bom', { bomId: bom.id });

  const { workOrder } = await call(checker, 'create_work_order', {
    productId: finished.id,
    bomId: bom.id,
    quantityToBuild: '5',
    stock: {
      sourceLocationId: loc.id,
      outputLocationId: loc.id,
      outputSku: 'SENSOR-FIN-1',
    },
  });

  const { task: task1 } = await call(checker, 'add_work_order_task', {
    workOrderId: workOrder.id,
    sequence: 1,
    taskName: 'PCB Soldering',
    estimatedHours: '2.5',
  });
  const { task: task2 } = await call(checker, 'add_work_order_task', {
    workOrderId: workOrder.id,
    sequence: 2,
    taskName: 'Temporary Check',
  });

  const { task: updatedTask } = await call(checker, 'update_work_order_task', {
    taskId: task1.id,
    taskName: 'SMT PCB Soldering',
    estimatedHours: '3.0',
    notes: 'Reflow oven profile B',
  });
  assert.equal(updatedTask.task_name, 'SMT PCB Soldering');

  const removedTask = await checker.executeTool('remove_work_order_task', { taskId: task2.id });
  assert.equal(removedTask.ok, true, JSON.stringify(removedTask));

  const { material: extraMat } = await call(checker, 'add_work_order_material', {
    workOrderId: workOrder.id,
    componentSku: 'CASE-ALU',
    componentName: 'Aluminum Enclosure',
    quantity: '5',
  });
  assert.equal(extraMat.component_sku, 'CASE-ALU');

  await call(checker, 'start_work_order', { workOrderId: workOrder.id });
  const { workOrder: held } = await call(checker, 'hold_work_order', { workOrderId: workOrder.id });
  assert.equal(held.status, 'on_hold');
  const { workOrder: resumed } = await call(checker, 'resume_work_order', {
    workOrderId: workOrder.id,
  });
  assert.equal(resumed.status, 'in_progress');

  const { task: startedTask } = await call(checker, 'start_work_order_task', { taskId: task1.id });
  assert.equal(startedTask.status, 'in_progress');
  const { task: completedTask } = await call(checker, 'complete_work_order_task', {
    taskId: task1.id,
    actualHours: '2.75',
  });
  assert.equal(completedTask.status, 'completed');

  const { material: consumed } = await call(checker, 'consume_work_order_material', {
    materialId: extraMat.id,
    quantity: '5',
  });
  assert.match(consumed.consumed_quantity, /^5(?:\.0+)?$/);

  const { workOrder: finishedWo } = await call(checker, 'complete_work_order', {
    workOrderId: workOrder.id,
    quantityCompleted: '5',
  });
  assert.equal(finishedWo.status, 'completed');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict quality lifecycle: inspection updates, item results, NCR cancellation, and defect codes', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'quality.inspection.create',
    'quality.inspection.update',
    'quality.inspection.start',
    'quality.inspection.result.record',
    'quality.inspection.complete',
    'quality.ncr.create',
    'quality.ncr.cancel',
    'quality.defect_code.create',
    'quality.defect_code.deactivate',
  ]);

  const { defectCode } = await call(checker, 'create_defect_code', {
    code: 'SURF-001',
    name: 'Surface Scratch',
    description: 'Visible scratch > 2mm on anodized finish',
    category: 'cosmetic',
    severity: 'minor',
  });
  assert.equal(defectCode.code, 'SURF-001');
  assert.equal(defectCode.is_active, true);

  const { inspection } = await call(checker, 'create_inspection', {
    inspectionType: 'receiving',
    referenceType: 'purchase_order',
    referenceId: '00000000-0000-0000-0000-000000000042',
    items: [{ sku: 'CASE-ALU', quantityToInspect: '10' }],
  });

  const { inspection: updatedInsp } = await call(checker, 'update_inspection', {
    inspectionId: inspection.id,
    inspectorId: 'inspector-qa-1',
    notes: 'Priority incoming lot check',
  });
  assert.equal(updatedInsp.inspector_id, 'inspector-qa-1');

  await call(checker, 'start_inspection', { inspectionId: inspection.id });
  const itemId = inspection.items[0].id;
  const { item: recordedItem } = await call(checker, 'record_inspection_result', {
    itemId,
    quantityPassed: '9',
    quantityFailed: '1',
    result: 'conditional_pass',
    defectCodes: ['SURF-001'],
    measurements: JSON.stringify({ toleranceMm: 0.02 }),
    notes: '1 housing had minor cosmetic mark',
  });
  assert.equal(recordedItem.result, 'conditional_pass');
  assert.match(recordedItem.quantity_passed, /^9(?:\.0+)?$/);
  assert.match(recordedItem.quantity_failed, /^1(?:\.0+)?$/);

  const { inspection: completedInsp } = await call(checker, 'complete_inspection', {
    inspectionId: inspection.id,
  });
  assert.equal(completedInsp.status, 'partial_pass');

  const { ncr } = await call(checker, 'create_ncr', {
    source: 'inspection',
    severity: 'minor',
    sku: 'CASE-ALU',
    quantityAffected: '1',
    description: 'Duplicate NCR opened in error',
  });
  const { ncr: cancelledNcr } = await call(checker, 'cancel_ncr', { ncrId: ncr.id });
  assert.equal(cancelledNcr.status, 'cancelled');

  const deactivated = await checker.executeTool('deactivate_defect_code', {
    defectCodeId: defectCode.id,
  });
  assert.equal(deactivated.ok, true, JSON.stringify(deactivated));
  const storedCode = await commerce.quality.getDefectCode('SURF-001');
  assert.equal(storedCode.isActive, false);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict procurement lifecycle: supplier updates, PO line edits, acknowledgement, hold, and completion', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'suppliers.create',
    'suppliers.update',
    'procurement.create',
    'procurement.update',
    'procurement.item.add',
    'procurement.item.update',
    'procurement.item.remove',
    'procurement.submit',
    'procurement.approve',
    'procurement.send',
    'procurement.acknowledge',
    'procurement.hold',
    'procurement.receive',
    'procurement.complete',
  ]);

  const wh = await commerce.warehouse.createWarehouse({ code: 'PROC-1', name: 'Receiving Hub' });
  const dock = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'DOCK-A',
    locationType: 'receiving',
  });

  const { supplier } = await call(checker, 'create_supplier', {
    name: 'Acme Components',
    email: 'sales@acme.invalid',
  });
  const { supplier: updatedSupplier } = await call(checker, 'update_supplier', {
    supplierId: supplier.id,
    contactName: 'Dana Buyer',
    paymentTerms: 'net30',
    leadTimeDays: 14,
    minimumOrder: '100.00',
  });
  assert.equal(updatedSupplier.contact_name, 'Dana Buyer');
  assert.equal(updatedSupplier.payment_terms, 'net30');
  assert.equal(updatedSupplier.lead_time_days, 14);

  const { purchaseOrder: po } = await call(checker, 'create_purchase_order', {
    supplierId: supplier.id,
    items: JSON.stringify([
      { sku: 'PO-SKU-1', name: 'Bearing Pack', quantity: 5, unitCostExact: '10.00' },
    ]),
  });

  const { purchaseOrder: editedPo } = await call(checker, 'update_purchase_order', {
    purchaseOrderId: po.id,
    paymentTerms: 'net45',
    shippingCost: '15.00',
    notes: 'Priority air freight',
  });
  assert.equal(editedPo.payment_terms, 'net45');
  assert.match(editedPo.total, /^65(?:\.0+)?$/);

  const { item: addedItem } = await call(checker, 'add_purchase_order_item', {
    purchaseOrderId: po.id,
    sku: 'PO-SKU-2',
    name: 'Seal Kit',
    quantity: '2',
    unitCost: '20.00',
  });
  const { item: tempItem } = await call(checker, 'add_purchase_order_item', {
    purchaseOrderId: po.id,
    sku: 'PO-SKU-TMP',
    name: 'Temp Line',
    quantity: '1',
    unitCost: '5.00',
  });

  const removed = await checker.executeTool('remove_purchase_order_item', { itemId: tempItem.id });
  assert.equal(removed.ok, true, JSON.stringify(removed));

  const { item: updatedItem } = await call(checker, 'update_purchase_order_item', {
    itemId: addedItem.id,
    sku: 'PO-SKU-2',
    name: 'Heavy-Duty Seal Kit',
    quantity: '3',
    unitCost: '25.00',
  });
  assert.equal(updatedItem.name, 'Heavy-Duty Seal Kit');
  assert.match(updatedItem.line_total, /^75(?:\.0+)?$/);

  await call(checker, 'submit_purchase_order', { purchaseOrderId: po.id });
  await call(checker, 'approve_purchase_order', {
    purchaseOrderId: po.id,
    approvedBy: 'spoofed',
  });
  await call(checker, 'send_purchase_order', { purchaseOrderId: po.id });

  const { purchaseOrder: acked } = await call(checker, 'acknowledge_purchase_order', {
    purchaseOrderId: po.id,
    supplierReference: 'SUP-CONF-88',
  });
  assert.equal(acked.status, 'acknowledged');
  assert.equal(acked.supplier_reference, 'SUP-CONF-88');

  const lines = await commerce.purchaseOrders.getItems(po.id);
  assert.equal(lines.length, 2);
  await call(checker, 'receive_purchase_order', {
    purchaseOrderId: po.id,
    warehouseId: wh.id,
    receivingLocationId: dock.id,
    items: lines.map((line) => ({
      itemId: line.id,
      quantityReceivedExact: String(line.quantityOrderedExact ?? line.quantityOrdered),
    })),
  });

  const { purchaseOrder: completed } = await call(checker, 'complete_purchase_order', {
    purchaseOrderId: po.id,
  });
  assert.equal(completed.status, 'completed');

  const { purchaseOrder: heldPo } = await call(checker, 'create_purchase_order', {
    supplierId: supplier.id,
    items: JSON.stringify([
      { sku: 'PO-HOLD-1', name: 'Hold Item', quantity: 1, unitCostExact: '12.00' },
    ]),
  });
  await call(checker, 'submit_purchase_order', { purchaseOrderId: heldPo.id });
  const { purchaseOrder: onHold } = await call(checker, 'hold_purchase_order', {
    purchaseOrderId: heldPo.id,
  });
  assert.equal(onHold.status, 'on_hold');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict warranty lifecycle: updates, transfers, claim edits, cancellation, expire, and void', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'warranties.create',
    'warranties.update',
    'warranties.transfer',
    'warranties.expire',
    'warranties.void',
    'warranties.claim.create',
    'warranties.claim.update',
    'warranties.claim.cancel',
  ]);

  const alice = await commerce.customers.create({
    email: 'alice.warranty@example.invalid',
    firstName: 'Alice',
    lastName: 'Owner',
  });
  const bob = await commerce.customers.create({
    email: 'bob.warranty@example.invalid',
    firstName: 'Bob',
    lastName: 'Transferee',
  });

  const { warranty } = await call(checker, 'create_warranty', {
    customerId: alice.id,
    warrantyType: 'extended',
    durationMonths: 24,
    serialNumber: 'SN-WAR-1001',
  });

  const { warranty: updatedWarranty } = await call(checker, 'update_warranty', {
    warrantyId: warranty.id,
    coverageDescription: 'Full parts and labor coverage',
    notes: 'Gold protection tier',
  });
  assert.equal(updatedWarranty.coverage_description, 'Full parts and labor coverage');
  assert.equal(updatedWarranty.notes, 'Gold protection tier');

  const { claim } = await call(checker, 'create_warranty_claim', {
    warrantyId: warranty.id,
    issueDescription: 'Intermittent display flicker',
  });
  const { claim: updatedClaim } = await call(checker, 'update_warranty_claim', {
    claimId: claim.id,
    status: 'under_review',
    repairCost: '45.50',
    internalNotes: 'Bench triage started',
  });
  assert.equal(updatedClaim.status, 'under_review');
  assert.match(updatedClaim.repair_cost, /^45\.50?$/);

  const { claim: cancelledClaim } = await call(checker, 'cancel_warranty_claim', {
    claimId: claim.id,
  });
  assert.equal(cancelledClaim.status, 'cancelled');

  const { warranty: transferred } = await call(checker, 'transfer_warranty', {
    warrantyId: warranty.id,
    newCustomerId: bob.id,
  });
  assert.equal(transferred.status, 'transferred');
  assert.equal(transferred.customer_id, bob.id);

  const { warranty: expired } = await call(checker, 'expire_warranty', {
    warrantyId: warranty.id,
  });
  assert.equal(expired.status, 'expired');

  const { warranty: secondWarranty } = await call(checker, 'create_warranty', {
    customerId: alice.id,
    durationMonths: 12,
    serialNumber: 'SN-WAR-1002',
  });
  const { warranty: voided } = await call(checker, 'void_warranty', {
    warrantyId: secondWarranty.id,
  });
  assert.equal(voided.status, 'voided');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict lot lifecycle: updates, adjustments, reservations, consumption, transfers, split, merge, and certificates', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'lots.create',
    'lots.update',
    'lots.adjust',
    'lots.consume',
    'lots.reserve',
    'lots.reservation.release',
    'lots.reservation.confirm',
    'lots.transfer',
    'lots.split',
    'lots.merge',
    'lots.certificate.add',
  ]);

  const whA = await commerce.warehouse.createWarehouse({ code: 'LOT-WH-A', name: 'Lot Hub A' });
  const whB = await commerce.warehouse.createWarehouse({ code: 'LOT-WH-B', name: 'Lot Hub B' });
  await commerce.inventory.createItem({
    sku: 'BATCH-COFFEE',
    name: 'Single Origin Coffee',
    initialQuantity: 0,
  });
  await commerce.costAccounting.setItemCost({
    sku: 'BATCH-COFFEE',
    standardCost: '10.00',
    costMethod: 'fifo',
  });

  const { lot: lot1 } = await call(checker, 'create_lot', {
    sku: 'BATCH-COFFEE',
    quantityProduced: '100',
    lotNumber: 'LOT-COF-001',
    initialLocationId: whA.id,
  });
  assert.equal(lot1.lot_number, 'LOT-COF-001');

  const { lot: updatedLot } = await call(checker, 'update_lot', {
    lotId: lot1.id,
    costPerUnit: '12.50',
    notes: 'Single-origin medium roast',
    attributes: JSON.stringify({ roast: 'medium', origin: 'Ethiopia' }),
  });
  assert.match(updatedLot.cost_per_unit, /^12\.50?$/);
  assert.equal(updatedLot.notes, 'Single-origin medium roast');

  const { transaction: adjTx } = await call(checker, 'adjust_lot', {
    lotId: lot1.id,
    quantityChange: '10',
    reason: 'Recount gain',
    locationId: whA.id,
  });
  assert.match(adjTx.quantity, /^10(?:\.0+)?$/);

  const { reservationId: res1 } = await call(checker, 'reserve_lot', {
    lotId: lot1.id,
    quantity: '15',
    referenceType: 'order',
    referenceId: '11111111-1111-4111-8111-000000000101',
    expiresInSeconds: 3600,
  });
  assert.ok(res1);

  const released = await checker.executeTool('release_lot_reservation', {
    reservationId: res1,
  });
  assert.equal(released.ok, true, JSON.stringify(released));

  const { reservationId: res2 } = await call(checker, 'reserve_lot', {
    lotId: lot1.id,
    quantity: '20',
    referenceType: 'order',
    referenceId: '11111111-1111-4111-8111-000000000102',
  });
  const { transaction: confirmTx } = await call(checker, 'confirm_lot_reservation', {
    reservationId: res2,
  });
  assert.match(confirmTx.quantity, /^-?20(?:\.0+)?$/);

  const { transaction: consumeTx } = await call(checker, 'consume_lot', {
    lotId: lot1.id,
    quantity: '10',
    referenceType: 'work_order',
    referenceId: '11111111-1111-4111-8111-000000000103',
    locationId: whA.id,
  });
  assert.match(consumeTx.quantity, /^-?10(?:\.0+)?$/);

  const { transaction: transferTx } = await call(checker, 'transfer_lot', {
    lotId: lot1.id,
    quantity: '30',
    fromLocationId: whA.id,
    toLocationId: whB.id,
    reason: 'Rebalance regional hub',
  });
  assert.equal(transferTx.from_location_id, whA.id);
  assert.equal(transferTx.to_location_id, whB.id);

  const { lot: childLot } = await call(checker, 'split_lot', {
    lotId: lot1.id,
    quantity: '25',
    newLotNumber: 'LOT-COF-SPLIT-01',
    reason: 'Sample allocation',
  });
  assert.equal(childLot.lot_number, 'LOT-COF-SPLIT-01');
  assert.match(childLot.quantity_remaining, /^25(?:\.0+)?$/);

  const { lot: lot2 } = await call(checker, 'create_lot', {
    sku: 'BATCH-COFFEE',
    quantityProduced: '15',
    lotNumber: 'LOT-COF-002',
    initialLocationId: whA.id,
  });

  const { lot: mergedLot } = await call(checker, 'merge_lots', {
    sourceLotIds: [childLot.id, lot2.id],
    targetLotNumber: 'LOT-COF-MERGED-01',
    reason: 'Consolidate roast batches',
  });
  assert.equal(mergedLot.lot_number, 'LOT-COF-MERGED-01');
  assert.match(mergedLot.quantity_remaining, /^40(?:\.0+)?$/);

  const { certificate } = await call(checker, 'add_lot_certificate', {
    lotId: mergedLot.id,
    certificateType: 'coa',
    certificateNumber: 'COA-2026-99',
    issuedBy: 'StateSet QA Lab',
    notes: 'Moisture and roast profile verified',
  });
  assert.equal(certificate.certificate_type, 'coa');
  assert.equal(certificate.certificate_number, 'COA-2026-99');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict warehouse lifecycle: updates, zones, bins, location/bin stock moves, and reconciliation', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'warehouse.create',
    'warehouse.update',
    'warehouse.location.create',
    'warehouse.location.update',
    'warehouse.zone.create',
    'warehouse.zone.update',
    'warehouse.bin.create',
    'warehouse.bin.update',
    'warehouse.inventory.adjust',
    'warehouse.inventory.move',
    'warehouse.bin.adjust_level',
    'warehouse.bin.move',
  ]);

  await commerce.inventory.createItem({
    sku: 'LOC-SKU-1',
    name: 'Location Tracked Item',
    initialQuantity: 0,
  });
  await commerce.inventory.createItem({
    sku: 'BIN-SKU-1',
    name: 'Bin Tracked Item',
    initialQuantity: 0,
  });

  const { warehouse } = await call(checker, 'create_warehouse', {
    code: 'WH-OPS-1',
    name: 'West Fulfillment',
    warehouseType: 'distribution',
  });

  const { warehouse: updatedWh } = await call(checker, 'update_warehouse', {
    warehouseId: warehouse.id,
    name: 'West Fulfillment Hub',
    timezone: 'America/Los_Angeles',
    address: {
      street1: '100 Dock Way',
      city: 'Reno',
      state: 'NV',
      postalCode: '89501',
      country: 'US',
    },
  });
  assert.equal(updatedWh.name, 'West Fulfillment Hub');
  assert.equal(updatedWh.timezone, 'America/Los_Angeles');

  const { zone } = await call(checker, 'create_warehouse_zone', {
    warehouseId: warehouse.id,
    code: 'Z-COLD',
    name: 'Cold Storage',
    description: 'Temperature controlled',
  });
  assert.equal(zone.code, 'Z-COLD');

  const { zone: updatedZone } = await call(checker, 'update_warehouse_zone', {
    zoneId: zone.id,
    name: 'Cold Chain Zone A',
    description: '2-8C controlled storage',
    isActive: true,
  });
  assert.equal(updatedZone.name, 'Cold Chain Zone A');

  const { location: loc1 } = await call(checker, 'create_location', {
    warehouseId: warehouse.id,
    locationType: 'bulk',
    zone: 'Z-COLD',
    aisle: 'A1',
    rack: 'R1',
    bin: 'B1',
  });
  const { location: loc2 } = await call(checker, 'create_location', {
    warehouseId: warehouse.id,
    locationType: 'pick',
    zone: 'Z-COLD',
    aisle: 'A1',
    rack: 'R2',
    bin: 'B1',
  });

  const { location: updatedLoc } = await call(checker, 'update_location', {
    locationId: loc1.id,
    maxWeightKg: '500.5',
    isPickable: true,
  });
  assert.equal(updatedLoc.is_pickable, true);

  const { inventory: adjInv } = await call(checker, 'adjust_location_inventory', {
    locationId: loc1.id,
    sku: 'LOC-SKU-1',
    quantity: '50',
    reason: 'Initial location receipt',
  });
  assert.match(adjInv.quantity_on_hand, /^50(?:\.0+)?$/);

  const { movement: locMove } = await call(checker, 'move_location_inventory', {
    fromLocationId: loc1.id,
    toLocationId: loc2.id,
    sku: 'LOC-SKU-1',
    quantity: '15',
    reason: 'Forward pick restock',
  });
  assert.equal(locMove.from_location_id, loc1.id);
  assert.equal(locMove.to_location_id, loc2.id);

  const { bin: bin1 } = await call(checker, 'create_warehouse_bin', {
    warehouseId: warehouse.id,
    code: 'BIN-A1',
    zone: 'Z-COLD',
    binType: 'bulk',
    capacity: '200',
  });
  const { bin: bin2 } = await call(checker, 'create_warehouse_bin', {
    warehouseId: warehouse.id,
    code: 'BIN-P1',
    zone: 'Z-COLD',
    binType: 'pick',
    capacity: '100',
  });

  const { bin: updatedBin } = await call(checker, 'update_warehouse_bin', {
    binId: bin1.id,
    aisle: 'A2',
    capacity: '250',
  });
  assert.equal(updatedBin.aisle, 'A2');

  const { binLevel } = await call(checker, 'adjust_bin_level', {
    binId: bin1.id,
    sku: 'BIN-SKU-1',
    quantity: '40',
    reason: 'Inbound bin receipt',
  });
  assert.match(binLevel.quantity_on_hand, /^40(?:\.0+)?$/);

  const { movement: binMove } = await call(checker, 'move_between_bins', {
    fromBinId: bin1.id,
    toBinId: bin2.id,
    sku: 'BIN-SKU-1',
    quantity: '12',
    reason: 'Replenish pick bin',
  });
  assert.equal(binMove.from_bin_id, bin1.id);
  assert.equal(binMove.to_bin_id, bin2.id);

  const recon = await checker.executeTool('reconcile_warehouse_bins', {
    warehouseId: warehouse.id,
    sku: 'BIN-SKU-1',
  });
  assert.equal(recon.ok, true, JSON.stringify(recon));
  assert.match(recon.result.reconciliation.binOnHand, /^40(?:\.0+)?$/);
  assert.equal(recon.result.reconciliation.isBalanced, true);
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict serial lifecycle: validation, updates, reservations, moves, shipping, returns, ownership, lot quarantine, activation, and scrapping', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'lots.create',
    'serials.create',
    'serials.update',
    'serials.status.change',
    'serials.reserve',
    'serials.reservation.release',
    'serials.reservation.confirm',
    'serials.move',
    'serials.ownership.transfer',
    'serials.ship',
    'serials.return',
    'serials.activate',
    'serials.quarantine',
    'serials.release_quarantine',
    'serials.lot.quarantine',
    'serials.lot.release_quarantine',
    'serials.scrap',
  ]);

  const wh = await commerce.warehouse.createWarehouse({ code: 'SER-WH', name: 'Serial Hub' });
  const loc1 = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'SER-LOC-1',
    locationType: 'bulk',
  });
  const loc2 = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'SER-LOC-2',
    locationType: 'pick',
  });

  const { lot } = await call(checker, 'create_lot', {
    sku: 'SER-WIDGET',
    quantityProduced: '5',
    lotNumber: 'LOT-SER-01',
    initialLocationId: wh.id,
  });

  const { serial: ser1 } = await call(checker, 'create_serial', {
    sku: 'SER-WIDGET',
    serial: 'SN-LIFE-001',
    lotNumber: lot.lot_number,
  });
  const { serial: ser2 } = await call(checker, 'create_serial', {
    sku: 'SER-WIDGET',
    serial: 'SN-LIFE-002',
    lotNumber: lot.lot_number,
  });
  const { serial: ser3 } = await call(checker, 'create_serial', {
    sku: 'SER-WIDGET',
    serial: 'SN-LIFE-003',
    lotNumber: lot.lot_number,
  });

  const validated = await checker.executeTool('validate_serial', { serial: 'SN-LIFE-001' });
  assert.equal(validated.ok, true, JSON.stringify(validated));
  assert.equal(validated.result.validation.isValid, true);
  assert.equal(validated.result.validation.status.toLowerCase(), 'available');

  const { serial: updatedSer } = await call(checker, 'update_serial', {
    serialId: ser1.id,
    locationId: loc1.id,
    notes: 'Calibrated unit',
    attributes: JSON.stringify({ hw: 'rev-b' }),
  });
  assert.equal(updatedSer.current_location_id, loc1.id);
  assert.equal(updatedSer.notes, 'Calibrated unit');

  const { serial: movedSer } = await call(checker, 'move_serial', {
    serialId: ser1.id,
    toLocationId: loc2.id,
    notes: 'Staged for pick',
  });
  assert.equal(movedSer.current_location_id, loc2.id);

  const { reservation: res1 } = await call(checker, 'reserve_serial', {
    serialId: ser1.id,
    referenceType: 'order',
    referenceId: '22222222-2222-4222-8222-000000000001',
    expiresInSeconds: 3600,
  });
  assert.equal(res1.serial_id, ser1.id);

  const releasedRes = await checker.executeTool('release_serial_reservation', {
    reservationId: res1.id,
  });
  assert.equal(releasedRes.ok, true, JSON.stringify(releasedRes));

  const { reservation: res2 } = await call(checker, 'reserve_serial', {
    serialId: ser1.id,
    referenceType: 'order',
    referenceId: '22222222-2222-4222-8222-000000000002',
  });
  const confirmedRes = await checker.executeTool('confirm_serial_reservation', {
    reservationId: res2.id,
  });
  assert.equal(confirmedRes.ok, true, JSON.stringify(confirmedRes));

  const { serial: shippedSer } = await call(checker, 'mark_serial_shipped', {
    serialId: ser1.id,
    shipmentId: '22222222-2222-4222-8222-000000000003',
  });
  assert.equal(shippedSer.status, 'shipped');

  const { serial: activatedSer } = await call(checker, 'activate_serial', {
    serialId: ser1.id,
  });
  assert.ok(activatedSer.activated_at);

  const { serial: returnedSer } = await call(checker, 'mark_serial_returned', {
    serialId: ser1.id,
    returnId: '22222222-2222-4222-8222-000000000004',
  });
  assert.equal(returnedSer.status, 'returned');

  const { serial: serviceSer } = await call(checker, 'change_serial_status', {
    serialId: ser1.id,
    newStatus: 'in_service',
    notes: 'Bench inspection',
  });
  assert.equal(serviceSer.status, 'in_service');

  const { serial: restockedSer } = await call(checker, 'change_serial_status', {
    serialId: ser1.id,
    newStatus: 'available',
    notes: 'Passed QC recertification',
  });
  assert.equal(restockedSer.status, 'available');

  const { serial: transferredSer } = await call(checker, 'transfer_serial_ownership', {
    serialId: ser1.id,
    newOwnerId: '22222222-2222-4222-8222-000000000005',
    newOwnerType: 'distributor',
    notes: 'Regional dealer consignment',
  });
  assert.equal(transferredSer.status, 'transferred');
  assert.equal(transferredSer.current_owner_type, 'distributor');

  const { count: lotQuarantined } = await call(checker, 'quarantine_serials_for_lot', {
    lotId: lot.id,
    reason: 'Lot quality hold',
  });
  assert.equal(lotQuarantined, 2);

  const { count: lotReleased } = await call(checker, 'release_serials_quarantine_for_lot', {
    lotId: lot.id,
  });
  assert.equal(lotReleased, 2);

  await call(checker, 'quarantine_serial', {
    serialId: ser2.id,
    reason: 'Isolated cosmetic issue',
  });
  const { serial: releasedSer } = await call(checker, 'release_serial_quarantine', {
    serialId: ser2.id,
  });
  assert.equal(releasedSer.status, 'available');

  const { serial: scrappedSer } = await call(checker, 'scrap_serial', {
    serialId: ser3.id,
    reason: 'Failed drop test',
  });
  assert.equal(scrappedSer.status, 'scrapped');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict fulfillment lifecycle: pick creation, completion, shortage, pack, cartons, labels, and ship tasks', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'fulfillment.pick.create',
    'fulfillment.pick.create_for_order',
    'fulfillment.pick.assign',
    'fulfillment.pick.start',
    'fulfillment.pick.complete',
    'fulfillment.pick.report_short',
    'fulfillment.pack.create',
    'fulfillment.pack.assign',
    'fulfillment.pack.start',
    'fulfillment.pack.complete',
    'fulfillment.pack.cancel',
    'fulfillment.carton.add',
    'fulfillment.carton.item.add',
    'fulfillment.carton.mark_label_printed',
    'fulfillment.ship.create',
    'fulfillment.ship.assign',
    'fulfillment.ship.print_label',
    'fulfillment.ship.complete',
    'fulfillment.ship.cancel',
  ]);

  const wh = await commerce.warehouse.createWarehouse({
    code: 'FUL-WH-1',
    name: 'Fulfillment Center',
  });
  const pickLoc = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'PICK-A1',
    locationType: 'pick',
    isPickable: true,
    isReceivable: true,
  });
  await commerce.inventory.createItem({
    sku: 'FUL-SKU-1',
    name: 'Fulfillment Widget',
    initialQuantity: 0,
  });
  await commerce.warehouse.adjustInventory({
    locationId: pickLoc.id,
    sku: 'FUL-SKU-1',
    quantity: '20',
    reason: 'Seed pick stock',
  });

  const customer = await commerce.customers.create({
    email: 'fulfillment.buyer@example.invalid',
    firstName: 'Alex',
    lastName: 'Buyer',
  });
  const order1 = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'FUL-SKU-1', name: 'Fulfillment Widget', quantity: 3, unitPrice: 25 }],
  });
  const shipment1 = await commerce.shipments.create({
    orderId: order1.id,
    recipientName: 'Alex Buyer',
    shippingAddress: '100 Main St, Reno, NV 89501',
  });

  const { picks } = await call(checker, 'create_picks_for_order', {
    orderId: order1.id,
    warehouseId: wh.id,
  });
  assert.equal(picks.length, 1);

  await call(checker, 'assign_pick_task', { pickId: picks[0].id, assignedTo: 'picker-1' });
  await call(checker, 'start_pick_task', { pickId: picks[0].id });
  const { pick: completedPick } = await call(checker, 'complete_pick_task', {
    pickId: picks[0].id,
    quantityPicked: '3',
  });
  assert.equal(completedPick.status, 'completed');

  const { pack: pack1 } = await call(checker, 'create_pack_task', {
    orderId: order1.id,
    notes: 'Pack securely',
  });
  const { pack: assignedPack } = await call(checker, 'assign_pack_task', {
    packTaskId: pack1.id,
    assignedTo: 'packer-1',
  });
  assert.equal(assignedPack.status, 'assigned');

  const { pack: startedPack } = await call(checker, 'start_pack_task', {
    packTaskId: pack1.id,
  });
  assert.equal(startedPack.status, 'in_progress');

  const { carton: carton1 } = await call(checker, 'add_pack_carton', {
    packTaskId: pack1.id,
    packageType: 'box',
    weightKg: '1.5',
    lengthCm: '20',
    widthCm: '15',
    heightCm: '10',
  });
  assert.equal(carton1.package_type, 'box');

  const { item: cartonItem } = await call(checker, 'add_carton_item', {
    cartonId: carton1.id,
    sku: 'FUL-SKU-1',
    quantity: '3',
  });
  assert.match(cartonItem.quantity, /^3(?:\.0+)?$/);

  const { carton: labeledCarton } = await call(checker, 'mark_carton_label_printed', {
    cartonId: carton1.id,
  });
  assert.equal(labeledCarton.label_printed, true);

  const { pack: completedPack } = await call(checker, 'complete_pack_task', {
    packTaskId: pack1.id,
  });
  assert.equal(completedPack.status, 'completed');

  const { ship: ship1 } = await call(checker, 'create_ship_task', {
    orderId: order1.id,
    shipmentId: shipment1.id,
    packTaskId: pack1.id,
    carrier: 'UPS',
    serviceLevel: 'ground',
  });
  const { ship: assignedShip } = await call(checker, 'assign_ship_task', {
    shipTaskId: ship1.id,
    assignedTo: 'dock-3',
  });
  assert.equal(assignedShip.assigned_to, 'dock-3');

  const { ship: labeledShip } = await call(checker, 'print_ship_task_label', {
    shipTaskId: ship1.id,
    labelUrl: 'https://labels.example.invalid/1Z999',
  });
  assert.equal(labeledShip.status, 'label_printed');

  const { ship: completedShip } = await call(checker, 'complete_ship_task', {
    shipTaskId: ship1.id,
    trackingNumber: '1Z999AA10123456784',
    shippingCost: '12.50',
  });
  assert.equal(completedShip.status, 'shipped');

  // Exercise direct pick creation, shortage reporting, pack cancellation, and ship cancellation
  const order2 = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'FUL-SKU-1', name: 'Fulfillment Widget', quantity: 2, unitPrice: 25 }],
  });
  const shipment2 = await commerce.shipments.create({
    orderId: order2.id,
    recipientName: 'Alex Buyer',
    shippingAddress: '100 Main St, Reno, NV 89501',
  });

  const { pick: pick2 } = await call(checker, 'create_pick_task', {
    orderId: order2.id,
    orderItemId: order2.items[0].id,
    warehouseId: wh.id,
    sku: 'FUL-SKU-1',
    sourceLocationId: pickLoc.id,
    quantityRequested: '2',
  });
  const { pick: shortPick } = await call(checker, 'report_pick_short', {
    pickId: pick2.id,
    shortQuantity: '2',
    reason: 'Damaged shelf units',
  });
  assert.equal(shortPick.status, 'short');

  const { pack: pack2 } = await call(checker, 'create_pack_task', { orderId: order2.id });
  const { pack: cancelledPack } = await call(checker, 'cancel_pack_task', {
    packTaskId: pack2.id,
  });
  assert.equal(cancelledPack.status, 'cancelled');

  const { ship: ship2 } = await call(checker, 'create_ship_task', {
    orderId: order2.id,
    shipmentId: shipment2.id,
    packTaskId: pack2.id,
    carrier: 'FedEx',
  });
  const { ship: cancelledShip } = await call(checker, 'cancel_ship_task', {
    shipTaskId: ship2.id,
  });
  assert.equal(cancelledShip.status, 'cancelled');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict x402 intents, A2A credit terms, agent cards, messaging, and purchase delivery lifecycle', async (t) => {
  const commands = [
    'x402.intent.cancel',
    'a2a.credit_terms.create',
    'a2a.credit_terms.charge',
    'a2a.credit_terms.payment.record',
    'agent_cards.update',
    'agent_cards.suspend',
    'agent_cards.reactivate',
    'a2a.purchase.status.update',
    'a2a.purchase.confirm_delivery',
  ];
  const { checker, commerce } = await fixture(t, 'all', commands);

  // 1. x402 payment intent cancellation
  const seededIntent = await commerce.x402.createIntent({
    payerAddress: '0x1111111111111111111111111111111111111111',
    payeeAddress: '0x2222222222222222222222222222222222222222',
    amount: 5_000_000,
    asset: 'usdc',
    network: 'set_chain',
  });
  const { intent: cancelledIntent } = await call(checker, 'x402_cancel_intent', {
    intentId: seededIntent.id,
  });
  assert.equal(cancelledIntent.id, seededIntent.id);
  assert.equal(cancelledIntent.status, 'cancelled');

  // 2. Agent card update, suspend, and reactivate
  const buyer = await commerce.x402.registerAgent({
    name: 'Buyer Agent',
    walletAddress: '0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
    publicKey: '0x' + '11'.repeat(32),
    supportedNetworks: ['set_chain'],
    supportedAssets: ['usdc'],
    a2ASkills: ['buy'],
  });
  const seller = await commerce.x402.registerAgent({
    name: 'Seller Agent',
    walletAddress: '0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
    publicKey: '0x' + '22'.repeat(32),
    supportedNetworks: ['set_chain'],
    supportedAssets: ['usdc'],
    a2ASkills: ['sell'],
  });

  const { agent: updatedSeller } = await call(checker, 'update_agent_card', {
    agentId: seller.id,
    name: 'Seller Agent Pro',
    description: 'Verified A2A supplier',
    supportedNetworks: ['set_chain', 'base'],
    supportedAssets: ['usdc', 'ssusd'],
    skills: ['sell', 'quote', 'fulfill'],
    maxTransactionAmount: 100_000_000,
  });
  assert.equal(updatedSeller.name, 'Seller Agent Pro');
  assert.equal(updatedSeller.description, 'Verified A2A supplier');
  assert.deepEqual(updatedSeller.a2a_skills, ['sell', 'quote', 'fulfill']);

  const { agent: suspendedSeller } = await call(checker, 'suspend_agent_card', {
    agentId: seller.id,
    reason: 'Routine compliance audit',
  });
  assert.equal(suspendedSeller.active, false);
  assert.equal(suspendedSeller.suspension_reason, 'Routine compliance audit');

  const { agent: reactivatedSeller } = await call(checker, 'reactivate_agent_card', {
    agentId: seller.id,
  });
  assert.equal(reactivatedSeller.active, true);
  assert.equal(reactivatedSeller.suspension_reason, null);

  // 3. A2A bilateral credit terms create, read, list, charge, payment, entries + strict tenant isolation
  const { terms: createdTerms } = await call(checker, 'x402_create_credit_terms', {
    creditorAgentId: seller.id,
    debtorAgentId: buyer.id,
    creditLimit: '500.00',
    currency: 'USD',
    paymentTerms: 'net_30',
    minTrustTier: 'standard',
  });
  assert.equal(createdTerms.tenant_id, 'tenant:erp');
  assert.match(String(createdTerms.credit_limit), /^500(?:\.0+)?$/);

  const fetchedTerms = await call(checker, 'x402_get_credit_terms', {
    termsId: createdTerms.id,
  });
  assert.equal(fetchedTerms.terms.id, createdTerms.id);

  const crossTenantRead = await checker.executeTool('x402_get_credit_terms', {
    termsId: createdTerms.id,
    tenantId: 'tenant:other',
  });
  assert.equal(crossTenantRead.ok, false);

  const listedTerms = await call(checker, 'x402_list_credit_terms', {
    creditorAgentId: seller.id,
    status: 'active',
  });
  assert.equal(listedTerms.count, 1);
  assert.equal(listedTerms.terms[0].id, createdTerms.id);

  const { movement: chargeMovement } = await call(checker, 'x402_charge_credit_terms', {
    termsId: createdTerms.id,
    amount: '125.50',
    referenceId: 'INV-A2A-1001',
    notes: 'Initial draw',
  });
  assert.match(String(chargeMovement.terms.outstanding_balance), /^125\.50?$/);
  assert.equal(chargeMovement.entry.entry_type, 'charge');

  const { movement: paymentMovement } = await call(checker, 'x402_record_credit_terms_payment', {
    termsId: createdTerms.id,
    amount: '25.50',
    referenceId: 'PAY-A2A-2001',
    notes: 'Partial settlement',
  });
  assert.match(String(paymentMovement.terms.outstanding_balance), /^100(?:\.0+)?$/);
  assert.equal(paymentMovement.entry.entry_type, 'payment');

  const entriesRes = await call(checker, 'x402_list_credit_terms_entries', {
    termsId: createdTerms.id,
  });
  assert.equal(entriesRes.count, 2);
  assert.equal(entriesRes.entries[0].entryType, 'charge');
  assert.equal(entriesRes.entries[1].entryType, 'payment');

  // 4. Tenant-scoped durable A2A agent message read
  const seededMsg = await commerce.x402.sendAgentMessage({
    tenantId: 'tenant:erp',
    fromAgentId: buyer.id,
    toAgentId: seller.id,
    messageType: 'order.ping',
    payload: JSON.stringify({ orderRef: 'A2A-77' }),
  });
  const fetchedMsg = await call(checker, 'x402_get_agent_message', {
    messageId: seededMsg.id,
  });
  assert.equal(fetchedMsg.message.id, seededMsg.id);
  assert.equal(fetchedMsg.message.messageType, 'order.ping');

  const crossTenantMsg = await checker.executeTool('x402_get_agent_message', {
    messageId: seededMsg.id,
    tenantId: 'tenant:other',
  });
  assert.equal(crossTenantMsg.ok, false);

  // 5. A2A purchase status progression & one-shot delivery confirmation
  const purchase = await commerce.x402.createPurchase({
    buyerAgentId: buyer.id,
    sellerAgentId: seller.id,
    items: [
      {
        lineNumber: 1,
        sku: 'A2A-ITEM-1',
        name: 'Autonomous Widget',
        quantity: 2,
        unitPrice: '50.00',
        total: '100.00',
      },
    ],
    total: '100.00',
    currency: 'USD',
  });

  const { purchase: paymentPending } = await call(checker, 'x402_update_purchase_status', {
    purchaseId: purchase.id,
    status: 'payment_pending',
  });
  assert.equal(paymentPending.status, 'payment_pending');

  const { purchase: paid } = await call(checker, 'x402_update_purchase_status', {
    purchaseId: purchase.id,
    status: 'paid',
  });
  assert.equal(paid.status, 'paid');

  const { purchase: shipped } = await call(checker, 'x402_update_purchase_status', {
    purchaseId: purchase.id,
    status: 'shipped',
  });
  assert.equal(shipped.status, 'shipped');

  const { purchase: confirmed } = await call(checker, 'x402_confirm_delivery', {
    purchaseId: purchase.id,
    signature: 'ed25519-delivery-proof-001',
    rating: 5,
    feedback: 'Delivered ahead of schedule',
  });
  assert.equal(confirmed.status, 'completed');
  assert.equal(confirmed.buyer_rating, 5);
  assert.equal(confirmed.buyer_feedback, 'Delivered ahead of schedule');

  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});
