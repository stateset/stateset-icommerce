'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { Commerce } = require('../index.js');

test('core parity tranche 2: customers, products, carts, currency', async () => {
  const commerce = new Commerce(':memory:');

  // 1. customers.anonymize
  const customer = await commerce.customers.create({
    email: 'gdpr-user@example.com',
    firstName: 'Grace',
    lastName: 'Hopper',
    phone: '+15551234567',
  });
  const anonymized = await commerce.customers.anonymize(customer.id);
  assert.equal(anonymized.id, customer.id);
  assert.notEqual(anonymized.email, 'gdpr-user@example.com');

  // 2. products.listActive
  const activeProd = await commerce.products.create({
    name: 'Active Hoodie',
    variants: [{ sku: 'HOODIE-ACT', price: 65.0 }],
  });
  await commerce.products.activate(activeProd.id);
  const draftProd = await commerce.products.create({
    name: 'Archived Hoodie',
    variants: [{ sku: 'HOODIE-ARC', price: 65.0 }],
  });
  await commerce.products.archive(draftProd.id);
  const activeList = await commerce.products.listActive();
  assert.equal(activeList.length, 1);
  assert.equal(activeList[0].id, activeProd.id);

  // 3. carts.completeSettledExternally
  const cartCustomer = await commerce.customers.create({
    email: 'buyer@example.com',
    firstName: 'Ada',
    lastName: 'Buyer',
  });
  const cart = await commerce.carts.create({
    customerId: cartCustomer.id,
    customerEmail: cartCustomer.email,
    currency: 'USD',
  });
  await commerce.carts.addItem(cart.id, {
    productId: activeProd.id,
    sku: 'HOODIE-ACT',
    name: 'Active Hoodie',
    quantity: 1,
    unitPriceExact: '65.00',
  });
  await commerce.carts.setShippingAddress(cart.id, {
    firstName: 'Ada',
    lastName: 'Buyer',
    line1: '123 Commerce Way',
    city: 'Austin',
    state: 'TX',
    postalCode: '78701',
    country: 'US',
  });
  const settled = await commerce.carts.completeSettledExternally(cart.id);
  assert.ok(settled.orderId);
  assert.equal(settled.totalChargedExact, '65.00');

  // 4. currency.convertAmount
  await commerce.currency.setRate({
    baseCurrency: 'USD',
    quoteCurrency: 'EUR',
    rate: 0.92,
  });
  const converted = await commerce.currency.convertAmount('100.00', 'USD', 'EUR');
  assert.equal(Number(converted), 92);
});

test('core parity tranche 2: orders (+8 methods) & returns (+2 methods)', async () => {
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'orders-t2@example.com',
    firstName: 'Linus',
    lastName: 'Orders',
  });
  await commerce.inventory.createItem({
    sku: 'SKU-A',
    name: 'Widget A',
    initialQuantity: 5,
  });

  const order = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'SKU-A', name: 'Widget A', quantity: 2, unitPriceExact: '25.00' }],
  });

  const forCustomer = await commerce.orders.listForCustomer(customer.id);
  assert.equal(forCustomer.length, 1);
  assert.equal(forCustomer[0].id, order.id);

  const added = await commerce.orders.addItem(order.id, {
    sku: 'SKU-B',
    name: 'Widget B',
    quantity: 1,
    unitPriceExact: '10.00',
  });
  assert.equal(added.sku, 'SKU-B');
  assert.equal(added.totalExact, '10.00');

  const added2 = await commerce.orders.addItem(order.id, {
    sku: 'SKU-C',
    name: 'Widget C',
    quantity: 1,
    unitPriceExact: '5.00',
  });
  await commerce.orders.removeItem(order.id, added.id);
  await commerce.orders.removeItemWith(order.id, added2.id, { allowOverpayment: true });

  const reloaded = await commerce.orders.get(order.id);
  assert.equal(reloaded.items.length, 1);
  const firstItem = reloaded.items[0];

  // shipLines + deliver
  await commerce.orders.updateStatus(order.id, 'confirmed');
  const partiallyShipped = await commerce.orders.shipLines(order.id, 'TRK-PART-1', [
    { orderItemId: firstItem.id, quantity: 1 },
  ]);
  assert.equal(partiallyShipped.trackingNumber, 'TRK-PART-1');

  const fullyShipped = await commerce.orders.shipLines(order.id, 'TRK-PART-2', [
    { orderItemId: firstItem.id, quantity: 1 },
  ]);
  assert.equal(fullyShipped.status, 'shipped');

  const delivered = await commerce.orders.deliver(order.id);
  assert.equal(delivered.status, 'delivered');

  // returns.update + returns.setItemDisposition
  const ret = await commerce.returns.create({
    orderId: order.id,
    reason: 'defective',
    items: [{ orderItemId: firstItem.id, quantity: 1 }],
  });
  assert.equal(ret.items.length, 1);

  const updatedRet = await commerce.returns.update(ret.id, {
    trackingNumber: 'RMA-TRK-99',
    refundAmount: '25.00',
    refundMethod: 'original_payment',
    notes: 'Verified defect photo',
  });
  assert.equal(updatedRet.trackingNumber, 'RMA-TRK-99');
  assert.equal(updatedRet.refundAmount, '25.00');

  await commerce.returns.approve(ret.id);
  await commerce.returns.update(ret.id, { status: 'in_transit' });
  await commerce.returns.markReceived(ret.id);
  const disposed = await commerce.returns.setItemDisposition(ret.id, ret.items[0].id, {
    disposition: 'restock',
    dispositionBy: 'qa-tech',
  });
  assert.equal(disposed.disposition, 'restock');
  assert.equal(disposed.dispositionBy, 'qa-tech');

  // cancelWith + delete
  const orderToCancel = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'SKU-X', name: 'Cancel Me', quantity: 1, unitPriceExact: '12.00' }],
  });
  const cancelled = await commerce.orders.cancelWith(orderToCancel.id, { voidPayments: true });
  assert.equal(cancelled.status, 'cancelled');

  const orderToDelete = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'SKU-DEL', name: 'Delete Me', quantity: 1, unitPriceExact: '5.00' }],
  });
  await commerce.orders.delete(orderToDelete.id);
  assert.equal(await commerce.orders.get(orderToDelete.id), null);
});

test('core parity tranche 2: shipments (+14 methods)', async () => {
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'ship-t2@example.com',
    firstName: 'Ship',
    lastName: 'Tester',
  });
  const order = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'SHIP-1', name: 'Box', quantity: 2, unitPriceExact: '20.00' }],
  });

  const shipment = await commerce.shipments.create({
    orderId: order.id,
    recipientName: 'Ship Tester',
    shippingAddress: '100 Main St, Austin, TX 78701',
    carrier: 'ups',
    trackingNumber: '1Z999AA10123456784',
  });

  const byNum = await commerce.shipments.getByNumber(shipment.shipmentNumber);
  assert.equal(byNum.id, shipment.id);

  const byTrk = await commerce.shipments.getByTracking('1Z999AA10123456784');
  assert.equal(byTrk.id, shipment.id);

  const forOrd = await commerce.shipments.forOrder(order.id);
  assert.equal(forOrd.length, 1);

  // addItem / getItems / removeItem (without version precondition)
  const item = await commerce.shipments.addItem(shipment.id, {
    sku: 'SHIP-1',
    name: 'Box',
    quantity: 2,
  });
  let items = await commerce.shipments.getItems(shipment.id);
  assert.equal(items.length, 1);
  await commerce.shipments.removeItem(item.id);
  items = await commerce.shipments.getItems(shipment.id);
  assert.equal(items.length, 0);

  // addEvent / getEvents
  const ev = await commerce.shipments.addEvent(shipment.id, {
    eventType: 'label_created',
    location: 'Austin, TX',
    description: 'UPS label generated',
  });
  assert.equal(ev.eventType, 'label_created');
  const events = await commerce.shipments.getEvents(shipment.id);
  assert.ok(events.length >= 1);

  // Lifecycle transitions
  const held = await commerce.shipments.hold(shipment.id);
  assert.equal(held.status, 'on_hold');
  const proc = await commerce.shipments.markProcessing(shipment.id);
  assert.equal(proc.status, 'processing');
  const ready = await commerce.shipments.markReady(shipment.id);
  assert.equal(ready.status, 'ready_to_ship');
  await commerce.shipments.ship(shipment.id, '1Z999AA10123456784');
  const transit = await commerce.shipments.markInTransit(shipment.id);
  assert.equal(transit.status, 'in_transit');
  const out = await commerce.shipments.markOutForDelivery(shipment.id);
  assert.equal(out.status, 'out_for_delivery');
  const failed = await commerce.shipments.markFailed(shipment.id);
  assert.equal(failed.status, 'failed');
});

test('core parity tranche 2: payments (+9 methods), tax (+3 methods), subscriptions (+13 methods)', async () => {
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'pay-tax-sub@example.com',
    firstName: 'Pat',
    lastName: 'Merchant',
  });
  const order = await commerce.orders.create({
    customerId: customer.id,
    currency: 'USD',
    items: [{ sku: 'PRO-1', name: 'Pro Seat', quantity: 1, unitPriceExact: '49.00' }],
  });
  const invoice = await commerce.invoices.create({
    customerId: customer.id,
    items: [{ description: 'Pro Seat', quantity: '1', unitPrice: '49.00' }],
  });

  // Payments
  const payment = await commerce.payments.createExact({
    amount: '49.00',
    currency: 'USD',
    orderId: order.id,
    customerId: customer.id,
    paymentMethod: 'credit_card',
  });
  const byNumber = await commerce.payments.getByNumber(payment.paymentNumber);
  assert.equal(byNumber.id, payment.id);

  const proc = await commerce.payments.markProcessing(payment.id);
  assert.equal(proc.status, 'processing');

  const ordPayments = await commerce.payments.forOrder(order.id);
  assert.equal(ordPayments.length, 1);

  const invPayments = await commerce.payments.forInvoice(invoice.id);
  assert.equal(invPayments.length, 0);

  const openCaps = await commerce.payments.openCapturesForOrder(order.id);
  assert.ok(Array.isArray(openCaps));

  const pm1 = await commerce.payments.createPaymentMethod({
    customerId: customer.id,
    methodType: 'credit_card',
    cardBrand: 'visa',
    cardLast4: '4242',
    cardExpMonth: 12,
    cardExpYear: 2029,
    isDefault: true,
  });
  const pm2 = await commerce.payments.createPaymentMethod({
    customerId: customer.id,
    methodType: 'credit_card',
    cardBrand: 'mastercard',
    cardLast4: '5555',
    isDefault: false,
  });
  assert.equal(pm1.cardLast4, '4242');
  await commerce.payments.setDefaultPaymentMethod(customer.id, pm2.id);
  let pms = await commerce.payments.getPaymentMethods(customer.id);
  assert.equal(pms.length, 2);
  await commerce.payments.deletePaymentMethod(pm1.id);
  pms = await commerce.payments.getPaymentMethods(customer.id);
  assert.equal(pms.length, 1);

  // Tax
  const jurisdiction =
    (await commerce.tax.getJurisdictionByCode('US-CA')) ||
    (await commerce.tax.createJurisdiction({
      name: 'California',
      code: 'US-CA',
      countryCode: 'US',
      stateCode: 'CA',
      level: 'state',
    }));
  await commerce.tax.createRate({
    jurisdictionId: jurisdiction.id,
    taxType: 'sales_tax',
    productCategory: 'standard',
    rate: 0.0725,
    name: 'CA State Sales Tax',
    effectiveFrom: '2025-01-01',
  });
  const addrRates = await commerce.tax.getRatesForAddress(
    { country: 'US', state: 'CA', city: 'San Francisco', postalCode: '94105' },
    'standard',
    '2026-06-01',
  );
  assert.ok(addrRates.length >= 1);

  const exemption = await commerce.tax.createExemption({
    customerId: customer.id,
    exemptionType: 'resale',
    certificateNumber: 'CA-RESALE-123',
    issuingAuthority: 'CDTFA',
    effectiveFrom: '2026-01-01',
    expiresAt: '2026-12-31',
  });
  const verifiedEx = await commerce.tax.verifyExemption(exemption.id, true);
  assert.equal(verifiedEx.verified, true);
  assert.equal(await commerce.tax.customerIsExemptOn(customer.id, '2026-06-15'), true);
  assert.equal(await commerce.tax.customerIsExemptOn(customer.id, '2027-06-15'), false);

  // Subscriptions
  const plan = await commerce.subscriptions.createPlan({
    name: 'Pro Monthly',
    billingInterval: 'monthly',
    price: 29.0,
    currency: 'USD',
    trialDays: 14,
  });
  await commerce.subscriptions.activatePlan(plan.id);
  const activePlans = await commerce.subscriptions.getActivePlans();
  assert.ok(activePlans.some((p) => p.id === plan.id));

  const sub = await commerce.subscriptions.subscribe({
    customerId: customer.id,
    planId: plan.id,
  });
  assert.equal((await commerce.subscriptions.getCustomerSubscriptions(customer.id)).length, 1);
  assert.equal(await commerce.subscriptions.isInTrial(sub.id), true);

  const endingTrials = await commerce.subscriptions.getTrialsEnding(30);
  assert.equal(endingTrials.length, 1);

  // Move to active with past next_billing_date to test active + due/claim/release + billing cycles
  await commerce.subscriptions.update(sub.id, {
    status: 'active',
    nextBillingDate: '2020-01-01T00:00:00Z',
  });
  assert.equal(await commerce.subscriptions.isActive(sub.id), true);
  assert.equal(
    (await commerce.subscriptions.getActiveCustomerSubscriptions(customer.id)).length,
    1,
  );
  const due = await commerce.subscriptions.getDueForBilling('2026-12-01T00:00:00Z');
  assert.equal(due.length, 1);

  const claimed = await commerce.subscriptions.claimDueForBilling(
    10,
    'worker-node-1',
    60,
    '2026-12-01T00:00:00Z',
  );
  assert.equal(claimed.length, 1);

  const claimedCycle = await commerce.subscriptions.createClaimedBillingCycle(
    'worker-node-1',
    sub.id,
    2,
    '2026-11-01T00:00:00Z',
    '2026-12-01T00:00:00Z',
  );
  assert.equal(claimedCycle.cycleNumber, 2);

  const released = await commerce.subscriptions.releaseBillingClaim(sub.id, 'worker-node-1');
  assert.equal(released, true);

  const cycle3 = await commerce.subscriptions.createBillingCycle(
    sub.id,
    3,
    '2026-12-01T00:00:00Z',
    '2027-01-01T00:00:00Z',
  );
  const procCycle = await commerce.subscriptions.updateBillingCycleStatus(cycle3.id, 'processing');
  assert.equal(procCycle.status, 'processing');
  const failedCycle = await commerce.subscriptions.markCycleFailed(cycle3.id);
  assert.equal(failedCycle.status, 'failed');
});
