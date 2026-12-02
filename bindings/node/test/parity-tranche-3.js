'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Commerce } = require('../index.js');

test('tranche 3: accounts_payable (+15) & accounts_receivable (+13)', async () => {
  const commerce = new Commerce(':memory:');

  // Supplier + Bills
  const supplier = await commerce.purchaseOrders.createSupplier({
    name: 'Acme AP Supplier',
    supplierCode: 'SUP-AP-T3',
    email: 'ap@acme.test',
  });

  const bill1 = await commerce.accountsPayable.createBill({
    supplierId: supplier.id,
    dueDate: '2026-12-31T00:00:00Z',
    paymentTerms: 'Net 30',
    items: [{ description: 'Raw Steel', quantity: '2', unitPrice: '100.00' }],
  });
  const updatedBill = await commerce.accountsPayable.updateBill(bill1.id, {
    paymentTerms: 'Net 45',
    referenceNumber: 'INV-SUP-1',
    memo: 'Updated terms',
  });
  assert.equal(updatedBill.id, bill1.id);

  const extraItem = await commerce.accountsPayable.addBillItem(bill1.id, {
    description: 'Freight',
    quantity: '1',
    unitPrice: '25.00',
  });
  assert.equal(extraItem.amountExact, '25.00');
  await commerce.accountsPayable.removeBillItem(extraItem.id);

  const batchBills = await commerce.accountsPayable.createBillsBatch([
    {
      supplierId: supplier.id,
      dueDate: '2026-12-31T00:00:00Z',
      items: [{ description: 'Batch Item 1', quantity: '1', unitPrice: '50.00' }],
    },
    {
      supplierId: supplier.id,
      dueDate: '2026-12-31T00:00:00Z',
      items: [{ description: 'Batch Item 2', quantity: '1', unitPrice: '75.00' }],
    },
  ]);
  assert.equal(batchBills.successCount, 2);
  const fetchedBatch = await commerce.accountsPayable.getBillsBatch(
    batchBills.succeeded.map((b) => b.id),
  );
  assert.equal(fetchedBatch.length, 2);

  // Delete draft bill
  const deletableBill = batchBills.succeeded[1];
  await commerce.accountsPayable.deleteBill(deletableBill.id);
  assert.equal(await commerce.accountsPayable.getBill(deletableBill.id), null);

  // Approve & pay bill1 + create payment + allocations + clear + payment run bills
  await commerce.accountsPayable.approveBill(bill1.id, null, 'cfo@test');
  const paidBill1 = await commerce.accountsPayable.payBill(bill1.id, {
    amount: '100.00',
    paymentMethod: 'ach',
    referenceNumber: 'ACH-001',
  });
  assert.equal(paidBill1.amountPaid, '100.00');

  const bill2 = batchBills.succeeded[0];
  await commerce.accountsPayable.approveBill(bill2.id, null, 'cfo@test');
  const apPayment = await commerce.accountsPayable.createPayment({
    supplierId: supplier.id,
    paymentMethod: 'ach',
    amount: '50.00',
    allocations: [{ billId: bill2.id, amount: '50.00' }],
  });
  const byPayNum = await commerce.accountsPayable.getPaymentByNumber(apPayment.paymentNumber);
  assert.equal(byPayNum.id, apPayment.id);

  const listedPayments = await commerce.accountsPayable.listPayments({
    supplierId: supplier.id,
  });
  assert.ok(listedPayments.length >= 1);
  const countPayments = await commerce.accountsPayable.countPayments({
    supplierId: supplier.id,
  });
  assert.ok(countPayments >= 1);

  const cleared = await commerce.accountsPayable.clearPayment(apPayment.id);
  assert.equal(cleared.status, 'cleared');

  const allocs = await commerce.accountsPayable.getPaymentAllocations(apPayment.id);
  assert.equal(allocs.length, 1);
  const billPayments = await commerce.accountsPayable.getPaymentsForBill(bill2.id);
  assert.equal(billPayments.length, 1);

  // Payment run bills + supplier summary
  const bill3 = await commerce.accountsPayable.createBill({
    supplierId: supplier.id,
    dueDate: '2026-12-31T00:00:00Z',
    items: [{ description: 'Run Item', quantity: '1', unitPrice: '40.00' }],
  });
  await commerce.accountsPayable.approveBill(bill3.id, null, 'cfo@test');
  const run = await commerce.accountsPayable.createPaymentRun(
    {
      paymentDate: '2026-12-15T00:00:00Z',
      paymentMethod: 'ach',
      billIds: [bill3.id],
    },
    'treasury@test',
  );
  const runBills = await commerce.accountsPayable.getPaymentRunBills(run.id);
  assert.equal(runBills.length, 1);
  assert.equal(runBills[0].id, bill3.id);

  const suppSummary = await commerce.accountsPayable.getSupplierSummary(supplier.id);
  assert.ok(suppSummary);
  assert.equal(suppSummary.supplierId, supplier.id);

  // Accounts Receivable (+13)
  const customer = await commerce.customers.create({
    email: 'ar-t3@example.com',
    firstName: 'Ada',
    lastName: 'Receivable',
  });
  const inv = await commerce.invoices.create({
    customerId: customer.id,
    billingEmail: customer.email,
    dueDate: '2025-01-01T00:00:00Z',
    items: [{ description: 'Annual Platform License', quantity: '1', unitPrice: '500.00' }],
  });
  await commerce.invoices.send(inv.id);

  const custAging = await commerce.accountsReceivable.getCustomerAging(customer.id);
  assert.ok(custAging);
  assert.equal(custAging.customerId, customer.id);

  const agingReport = await commerce.accountsReceivable.getAgingReport({
    customerId: customer.id,
  });
  assert.ok(agingReport.length >= 1);

  const activity = await commerce.accountsReceivable.logCollectionActivity({
    invoiceId: inv.id,
    activityType: 'phone_call',
    notes: 'Called AP desk',
    contactMethod: 'phone',
    contactResult: 'promised payment',
    promiseToPayAmount: '500.00',
    performedBy: 'collector@test',
  });
  assert.equal(activity.activityType, 'phone_call');

  const activities = await commerce.accountsReceivable.listCollectionActivities({
    invoiceId: inv.id,
  });
  assert.ok(activities.length >= 1);

  await commerce.accountsReceivable.updateCollectionStatus(inv.id, 'reminder_1_sent');
  const dueForDunning = await commerce.accountsReceivable.getInvoicesDueForDunning();
  assert.ok(Array.isArray(dueForDunning));

  const dunning = await commerce.accountsReceivable.sendDunningLetter(
    inv.id,
    'reminder_2',
    'collector@test',
  );
  assert.equal(dunning.dunningLetterType, 'reminder_2');

  const cm = await commerce.accountsReceivable.createCreditMemo({
    customerId: customer.id,
    originalInvoiceId: inv.id,
    reason: 'goodwill',
    amount: '25.00',
  });
  const cmByNum = await commerce.accountsReceivable.getCreditMemoByNumber(cm.creditMemoNumber);
  assert.equal(cmByNum.id, cm.id);

  const wo = await commerce.accountsReceivable.createWriteOff(
    {
      invoiceId: inv.id,
      amount: '10.00',
      reason: 'small_balance',
      notes: 'Rounding write-off',
    },
    'controller@test',
  );
  const fetchedWo = await commerce.accountsReceivable.getWriteOff(wo.id);
  assert.equal(fetchedWo.id, wo.id);

  const custSummary = await commerce.accountsReceivable.getCustomerSummary(customer.id);
  assert.ok(custSummary);
  assert.equal(custSummary.customerId, customer.id);

  const stmt = await commerce.accountsReceivable.generateStatement({
    customerId: customer.id,
    currency: 'USD',
    includePaidInvoices: true,
  });
  assert.equal(stmt.customerId, customer.id);

  const avgDays = await commerce.accountsReceivable.getAverageDaysToPay(customer.id);
  assert.ok(avgDays === null || typeof avgDays === 'number');

  const batchSummaries = await commerce.accountsReceivable.getCustomersBatch([customer.id]);
  assert.equal(batchSummaries.length, 1);
});

test('tranche 3: cost_accounting (+24) & credit (+20)', async () => {
  const commerce = new Commerce(':memory:');

  // Cost Accounting (+24)
  await commerce.inventory.createItem({
    sku: 'COST-SKU-1',
    name: 'Costed Widget',
    initialQuantity: 10,
  });
  await commerce.costAccounting.setItemCost({
    sku: 'COST-SKU-1',
    costMethod: 'fifo',
    standardCost: '10.00',
    materialCost: '6.00',
    laborCost: '2.50',
    overheadCost: '1.50',
  });
  const updatedLast = await commerce.costAccounting.updateLastCost('COST-SKU-1', '11.25');
  assert.equal(updatedLast.lastCost, '11.25');

  const layer1 = await commerce.costAccounting.createCostLayer({
    sku: 'COST-SKU-1',
    quantity: '10',
    unitCost: '10.00',
    sourceType: 'purchase',
  });
  const layer2 = await commerce.costAccounting.createCostLayer({
    sku: 'COST-SKU-1',
    quantity: '10',
    unitCost: '12.00',
    sourceType: 'purchase',
  });
  assert.equal((await commerce.costAccounting.getCostLayer(layer1.id)).id, layer1.id);
  assert.equal((await commerce.costAccounting.listCostLayers({ sku: 'COST-SKU-1' })).length, 2);
  assert.equal(await commerce.costAccounting.getLayersRemaining('COST-SKU-1'), '20');

  const fifoTxs = await commerce.costAccounting.issueFifo({
    sku: 'COST-SKU-1',
    quantity: '5',
    notes: 'FIFO sale',
  });
  assert.equal(fifoTxs.length, 1);
  assert.equal(fifoTxs[0].unitCost, '10.00');

  const lifoTxs = await commerce.costAccounting.issueLifo({
    sku: 'COST-SKU-1',
    quantity: '5',
    notes: 'LIFO sale',
  });
  assert.equal(lifoTxs.length, 1);
  assert.equal(lifoTxs[0].unitCost, '12.00');
  assert.equal(await commerce.costAccounting.getLayersRemaining('COST-SKU-1'), '10');

  const manualTx = await commerce.costAccounting.recordCostTransaction({
    sku: 'COST-SKU-1',
    transactionType: 'adjustment',
    quantity: '1',
    unitCost: '10.00',
    layerId: layer2.id,
    notes: 'Cycle count adjustment',
  });
  assert.equal(manualTx.sku, 'COST-SKU-1');
  assert.ok((await commerce.costAccounting.listCostTransactions({ sku: 'COST-SKU-1' })).length >= 3);

  const variance = await commerce.costAccounting.recordVariance({
    sku: 'COST-SKU-1',
    varianceType: 'purchase',
    standardCost: '10.00',
    actualCost: '12.00',
    quantity: '5',
    notes: 'Tariff surcharge',
  });
  assert.equal(variance.totalVariance, '10.00');
  assert.equal((await commerce.costAccounting.listVariances({ sku: 'COST-SKU-1' })).length, 1);
  const varSummary = await commerce.costAccounting.getVarianceSummary(
    '2020-01-01T00:00:00Z',
    '2030-01-01T00:00:00Z',
  );
  assert.equal(Number(varSummary), 10);

  const adj1 = await commerce.costAccounting.createAdjustment({
    sku: 'COST-SKU-1',
    adjustmentType: 'standard_cost_update',
    newCost: '11.50',
    reason: 'Annual cost revision',
    createdBy: 'cost-acct',
  });
  assert.equal((await commerce.costAccounting.getAdjustment(adj1.id)).id, adj1.id);
  assert.equal((await commerce.costAccounting.listAdjustments({ sku: 'COST-SKU-1' })).length, 1);
  const approvedAdj = await commerce.costAccounting.approveAdjustment(adj1.id, 'cfo@test');
  assert.equal(approvedAdj.status, 'approved');
  const appliedAdj = await commerce.costAccounting.applyAdjustment(adj1.id);
  assert.equal(appliedAdj.status, 'applied');

  const adj2 = await commerce.costAccounting.createAdjustment({
    sku: 'COST-SKU-1',
    adjustmentType: 'revaluation',
    newCost: '99.00',
    reason: 'Typo',
  });
  const rejectedAdj = await commerce.costAccounting.rejectAdjustment(adj2.id);
  assert.equal(rejectedAdj.status, 'rejected');

  const rollup = await commerce.costAccounting.calculateRollup('COST-SKU-1');
  assert.equal(rollup.sku, 'COST-SKU-1');
  assert.equal((await commerce.costAccounting.getRollup('COST-SKU-1')).sku, 'COST-SKU-1');

  const valuation = await commerce.costAccounting.getInventoryValuation('fifo');
  assert.equal(valuation.valuationMethod, 'Fifo');

  const skuSummary = await commerce.costAccounting.getSkuCostSummary('COST-SKU-1');
  assert.ok(skuSummary);
  assert.equal(skuSummary.sku, 'COST-SKU-1');

  const cogs = await commerce.costAccounting.transactionCogs('2026-01-01', '2026-12-31');
  assert.equal(cogs.from, '2026-01-01');
  const closeCheck = await commerce.costAccounting.closeBooksCheck();
  assert.equal(typeof closeCheck.isReady, 'boolean');

  // Credit Management (+20)
  const customer = await commerce.customers.create({
    email: 'credit-t3@example.com',
    firstName: 'B2B',
    lastName: 'Buyer',
  });
  const order = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'COST-SKU-1', name: 'Bulk Unit', quantity: 10, unitPriceExact: '50.00' }],
  });

  const acct = await commerce.credit.createCreditAccount({
    customerId: customer.id,
    creditLimit: '5000.00',
    paymentTerms: 'Net 30',
  });
  const updatedAcct = await commerce.credit.updateCreditAccount(acct.id, {
    creditLimit: '7500.00',
    riskRating: 'low',
    notes: 'Verified D&B rating',
  });
  assert.equal(updatedAcct.creditLimit, '7500.00');

  const reserved = await commerce.credit.reserveCredit(customer.id, order.id, '500.00');
  assert.equal(reserved.creditAvailable, '7000.00');
  const releasedRes = await commerce.credit.releaseCreditReservation(customer.id, order.id);
  assert.equal(releasedRes.id, acct.id);

  const charged = await commerce.credit.chargeCredit(customer.id, order.id, '500.00');
  assert.equal(charged.creditUsed, '500.00');
  const afterPay = await commerce.credit.applyPayment(customer.id, '200.00');
  assert.equal(afterPay.creditUsed, '300.00');

  const hold = await commerce.credit.placeHold({
    customerId: customer.id,
    orderId: order.id,
    holdType: 'manual',
    holdAmount: '500.00',
    reason: 'Compliance check',
    placedBy: 'risk@test',
  });
  assert.equal((await commerce.credit.getHold(hold.id)).id, hold.id);
  assert.equal((await commerce.credit.listHolds({ customerId: customer.id })).length, 1);
  assert.equal((await commerce.credit.getActiveHolds(customer.id)).length, 1);
  assert.equal((await commerce.credit.getHoldsForOrder(order.id)).length, 1);
  const releasedHold = await commerce.credit.releaseHold({
    holdId: hold.id,
    releasedBy: 'risk@test',
    releaseNotes: 'Cleared',
  });
  assert.equal(releasedHold.status, 'released');

  const app1 = await commerce.credit.submitApplication({
    customerId: customer.id,
    requestedLimit: '25000.00',
    businessName: 'Buyer Corp',
    yearsInBusiness: 7,
    annualRevenue: '5000000.00',
  });
  assert.equal((await commerce.credit.getApplication(app1.id)).id, app1.id);
  assert.equal((await commerce.credit.listApplications({ customerId: customer.id })).length, 1);
  const reviewed = await commerce.credit.reviewApplication({
    applicationId: app1.id,
    approvedLimit: '20000.00',
    status: 'approved',
    reviewedBy: 'underwriter@test',
    decisionNotes: 'Approved at 20k',
  });
  assert.equal(reviewed.status, 'approved');

  const app2 = await commerce.credit.submitApplication({
    customerId: customer.id,
    requestedLimit: '100000.00',
  });
  const withdrawn = await commerce.credit.withdrawApplication(app2.id);
  assert.equal(withdrawn.status, 'withdrawn');

  const tx = await commerce.credit.recordTransaction({
    customerId: customer.id,
    transactionType: 'adjustment',
    amount: '-50.00',
    notes: 'Rebate credit',
  });
  assert.equal(tx.customerId, customer.id);
  assert.ok((await commerce.credit.listTransactions({ customerId: customer.id })).length >= 1);

  const summary = await commerce.credit.getCustomerSummary(customer.id);
  assert.ok(summary);
  assert.equal(summary.customerId, customer.id);

  const aging = await commerce.credit.getAgingReport();
  assert.ok(Array.isArray(aging));
});

test('tranche 3: purchase_orders (+13), receiving (+6), bom (+6), segments, stock_snapshots, edi, maintenance', async () => {
  const commerce = new Commerce(':memory:');

  // Purchase Orders (+13)
  const supp1 = await commerce.purchaseOrders.createSupplier({
    name: 'Global Parts',
    supplierCode: 'GP-001',
    email: 'gp@test.example',
  });
  const byCode = await commerce.purchaseOrders.getSupplierByCode('GP-001');
  assert.equal(byCode.id, supp1.id);
  const updSupp = await commerce.purchaseOrders.updateSupplier(supp1.id, {
    leadTimeDays: 14,
    minimumOrder: '100.00',
    paymentTerms: 'net_30',
  });
  assert.equal(updSupp.id, supp1.id);
  assert.ok((await commerce.purchaseOrders.countSuppliers({ activeOnly: true })) >= 1);

  const tempSupp = await commerce.purchaseOrders.createSupplier({
    name: 'Temp Supplier',
    supplierCode: 'TMP-999',
  });
  await commerce.purchaseOrders.deleteSupplier(tempSupp.id);
  assert.equal((await commerce.purchaseOrders.getSupplier(tempSupp.id)).isActive, false);

  const po = await commerce.purchaseOrders.create({
    supplierId: supp1.id,
    items: [{ sku: 'PART-1', name: 'Bolt', quantity: 10, unitCostExact: '1.50' }],
  });
  assert.equal((await commerce.purchaseOrders.getByNumber(po.poNumber)).id, po.id);
  assert.equal((await commerce.purchaseOrders.forSupplier(supp1.id)).length, 1);

  const updPo = await commerce.purchaseOrders.update(po.id, {
    shippingCost: '15.00',
    notes: 'Expedite',
  });
  assert.equal(updPo.id, po.id);

  const addedPoItem = await commerce.purchaseOrders.addItem(po.id, {
    sku: 'PART-2',
    name: 'Nut',
    quantity: 20,
    unitCostExact: '0.50',
  });
  const updatedPoItem = await commerce.purchaseOrders.updateItem(addedPoItem.id, {
    sku: 'PART-2',
    name: 'Hex Nut',
    quantity: 25,
    unitCostExact: '0.55',
  });
  assert.equal(updatedPoItem.quantityOrderedExact, '25');
  await commerce.purchaseOrders.removeItem(addedPoItem.id);

  // Warehouse + Location (needed for PO receiving and Receiving domain tests)
  const wh = await commerce.warehouse.createWarehouse({
    code: 'WH-T3',
    name: 'Tranche 3 Warehouse',
    warehouseType: 'distribution',
  });
  const loc = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'REC-DOCK-1',
    locationType: 'receiving',
  });
  await commerce.inventory.createItem({
    sku: 'PART-1',
    name: 'Bolt',
    initialQuantity: 0,
  });

  await commerce.purchaseOrders.submit(po.id);
  await commerce.purchaseOrders.approve(po.id, 'buyer@test');
  await commerce.purchaseOrders.send(po.id);
  const acked = await commerce.purchaseOrders.acknowledge(po.id, 'SUP-REF-42');
  assert.equal(acked.status, 'acknowledged');
  const poItems = await commerce.purchaseOrders.getItems(po.id);
  await commerce.purchaseOrders.receive(
    po.id,
    [{ itemId: poItems[0].id, quantityReceivedExact: '10' }],
    wh.id,
    loc.id,
  );
  const completedPo = await commerce.purchaseOrders.complete(po.id);
  assert.equal(completedPo.status, 'completed');

  const po2 = await commerce.purchaseOrders.create({
    supplierId: supp1.id,
    items: [{ sku: 'PART-HOLD', name: 'Washer', quantity: 5, unitCostExact: '1.00' }],
  });
  await commerce.purchaseOrders.submit(po2.id);
  const heldPo = await commerce.purchaseOrders.hold(po2.id);
  assert.equal(heldPo.status, 'on_hold');

  // Receiving (+6)
  const batchRec = await commerce.receiving.createReceiptsBatch([
    { receiptType: 'purchase_order', warehouseId: wh.id, carrier: 'UPS' },
    { receiptType: 'purchase_order', warehouseId: wh.id, carrier: 'FedEx' },
  ]);
  assert.equal(batchRec.successCount, 2);
  const fetchedRecs = await commerce.receiving.getReceiptsBatch(
    batchRec.succeeded.map((r) => r.id),
  );
  assert.equal(fetchedRecs.length, 2);

  const updRec = await commerce.receiving.updateReceipt(batchRec.succeeded[0].id, {
    trackingNumber: 'TRK-REC-1',
    notes: 'Dock 2',
  });
  assert.equal(updRec.trackingNumber, 'TRK-REC-1');
  assert.deepEqual(
    await commerce.receiving.getPendingPutAways(batchRec.succeeded[0].id),
    [],
  );
  assert.ok((await commerce.receiving.countPutAways({ warehouseId: wh.id })) >= 1);

  await commerce.receiving.deleteReceipt(batchRec.succeeded[1].id);
  assert.equal(await commerce.receiving.getReceipt(batchRec.succeeded[1].id), null);

  // BOM (+6)
  const prod = await commerce.products.create({
    name: 'Assembly Drone',
    variants: [{ sku: 'DRONE-1', price: 299.0 }],
  });
  const bom = await commerce.bom.create({
    name: 'Drone v1 BOM',
    productId: prod.id,
    revision: '1.0',
  });
  assert.equal((await commerce.bom.getByNumber(bom.bomNumber)).id, bom.id);
  assert.equal((await commerce.bom.forProduct(prod.id)).length, 1);

  const updBom = await commerce.bom.update(bom.id, {
    revision: '1.1',
    description: 'Updated motor spec',
  });
  assert.equal(updBom.revision, '1.1');

  const comp = await commerce.bom.addComponent(bom.id, {
    componentSku: 'MOTOR-1',
    name: 'Brushless Motor',
    quantity: 4,
  });
  const updComp = await commerce.bom.updateComponent(comp.id, {
    componentSku: 'MOTOR-1',
    name: 'Brushless Motor Pro',
    quantity: 4,
  });
  assert.equal(updComp.name, 'Brushless Motor Pro');
  await commerce.bom.removeComponent(comp.id);
  await commerce.bom.delete(bom.id);
  assert.equal((await commerce.bom.get(bom.id)).status, 'obsolete');

  // Segments (+1)
  const segCustomer = await commerce.customers.create({
    email: 'vip-seg@example.com',
    firstName: 'Vip',
    lastName: 'Member',
  });
  const seg = await commerce.segments.create({ name: 'VIPs', segmentType: 'static' });
  await commerce.segments.addMember(seg.id, segCustomer.id);
  assert.equal(await commerce.segments.countMembers(seg.id), 1);

  // Stock Snapshots (+1)
  const aging = await commerce.stockSnapshots.inventoryAging('2026-12-01');
  assert.equal(aging.asOf, '2026-12-01');
  assert.ok(Array.isArray(aging.buckets));

  // EDI Documents (+1)
  assert.equal(typeof (await commerce.ediDocuments.isSupported()), 'boolean');

  // Maintenance (+3)
  const exported = await commerce.maintenance.exportAll({ domains: ['customers'] });
  assert.ok(exported.data.includes('vip-seg@example.com'));
  const targetCommerce = new Commerce(':memory:');
  const imported = await targetCommerce.maintenance.importAll(exported.data, {
    domains: ['customers'],
    onConflict: 'skip',
  });
  assert.ok(imported.totalCreated >= 1);

  const tmpFile = path.join(os.tmpdir(), `stateset-export-t3-${Date.now()}.json`);
  try {
    const fileReport = await commerce.maintenance.exportToFile(tmpFile);
    assert.ok(fileReport.total >= 1);
    assert.ok(fs.existsSync(tmpFile));
  } finally {
    fs.rmSync(tmpFile, { force: true });
  }
});
