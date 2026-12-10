import assert from 'node:assert/strict';
import { test } from 'node:test';
import { call, fixture } from '../helpers/kernel-workflow.js';

test('strict warranty claims preserve claim limits, reasons and terminal decisions', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'warranties.create',
    'warranties.claim.create',
    'warranties.claim.approve',
    'warranties.claim.deny',
    'warranties.claim.complete',
  ]);
  const customer = await commerce.customers.create({
    firstName: 'A',
    lastName: 'Buyer',
    email: 'warranty@example.invalid',
  });
  const versioned = await checker.executeTool(
    'create_warranty',
    { customerId: customer.id },
    { expectedVersion: 7 },
  );
  assert.equal(versioned.ok, false);
  assert.match(JSON.stringify(versioned), /kernel.expected_version_not_applicable/);
  const { warranty } = await call(checker, 'create_warranty', {
    customerId: customer.id,
    warrantyType: 'limited',
    durationMonths: 18,
  });
  const file = () =>
    checker.executeTool(
      'create_warranty_claim',
      { warrantyId: warranty.id, description: 'Seam failed' },
      { idempotencyKey: 'warranty-file' },
    );
  const first = await file();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  assert.equal((await file()).result.receipt.receipt_id, first.result.receipt.receipt_id);
  const { claim } = first.result;
  assert.equal(
    (await call(checker, 'approve_warranty_claim', { claimId: claim.id })).claim.status,
    'approved',
  );
  assert.equal(
    (
      await call(checker, 'complete_warranty_claim', {
        claimId: claim.id,
        resolution: 'replacement',
      })
    ).claim.status,
    'completed',
  );
  assert.equal(
    (await checker.executeTool('deny_warranty_claim', { claimId: claim.id, reason: 'Late' })).ok,
    false,
  );
  const second = await call(checker, 'create_warranty_claim', {
    warrantyId: warranty.id,
    issueDescription: 'Scratched',
  });
  assert.equal(
    (
      await call(checker, 'deny_warranty_claim', {
        claimId: second.claim.id,
        reason: 'Wear and tear',
      })
    ).claim.status,
    'denied',
  );
});

test('strict credit account and weighted cost commands preserve decimal balances', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'credit.account.create',
    'credit.account.adjust_limit',
    'credit.account.suspend',
    'credit.account.reactivate',
    'costs.item.set',
    'costs.item.average',
  ]);
  const customer = await commerce.customers.create({
    email: 'creditline@example.invalid',
    firstName: 'A',
    lastName: 'Buyer',
  });
  const target = { customerId: customer.id };
  const account = await call(checker, 'create_credit_account', {
    ...target,
    creditLimit: '100.125',
  });
  assert.equal(account.creditAccount.credit_limit, '100.125');
  const raised = await call(checker, 'adjust_credit_limit', {
    ...target,
    newLimit: '150.375',
    reason: 'Contract',
  });
  assert.equal(raised.creditAccount.available_credit, '150.375');
  assert.equal(
    (await call(checker, 'suspend_credit_account', { ...target, reason: 'Past due' })).creditAccount
      .status,
    'suspended',
  );
  assert.equal(
    (await call(checker, 'reactivate_credit_account', target)).creditAccount.status,
    'active',
  );
  const sku = 'WAC-S';
  await commerce.inventory.createItem({ sku, name: 'Goods', initialQuantity: 2 });
  await call(checker, 'set_item_cost', { sku, standardCost: '12.50' });
  const { itemCost } = await call(checker, 'update_average_item_cost', {
    sku,
    quantity: '2',
    unitCost: '6.25',
  });
  assert.equal(itemCost.last_cost, '6.25');
  assert.equal(Number(itemCost.average_cost) > 0, true);
});

test('strict currency and tax commands roll back invalid batches and return only public settings', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'currency.settings.update',
    'currency.settings.enable',
    'currency.settings.base',
    'currency.rate.set',
    'currency.rate.set_many',
    'currency.rate.delete',
    'tax.jurisdiction.create',
    'tax.rate.create',
    'tax.exemption.create',
    'tax.settings.enable',
    'tax.settings.update',
  ]);
  const customer = await commerce.customers.create({
    email: 'taxfree@example.invalid',
    firstName: 'A',
    lastName: 'Buyer',
  });
  await call(checker, 'set_base_currency', { currency: 'CAD' });
  await call(checker, 'enable_currencies', { currencies: ['CAD', 'USD'] });
  const { settings } = await call(checker, 'update_currency_settings', { autoConvert: true });
  assert.equal(settings.base_currency, 'CAD');
  assert.deepEqual(settings.enabled_currencies, ['CAD', 'USD']);
  const usd = { baseCurrency: 'USD', quoteCurrency: 'CAD', rate: '1.3123456789' };
  const { rate } = await call(checker, 'set_exchange_rate', usd);
  assert.equal(rate.rate, usd.rate);
  assert.equal(
    (
      await checker.executeTool('set_exchange_rates', {
        rates: [
          { ...usd, rate: '1.4' },
          { ...usd, rate: '0' },
        ],
      })
    ).ok,
    false,
  );
  assert.equal((await commerce.currency.getRate('USD', 'CAD')).rate, Number(usd.rate));
  const published = await call(checker, 'set_exchange_rates', {
    rates: [
      { ...usd, rate: '1.299' },
      { baseCurrency: 'EUR', quoteCurrency: 'CAD', rate: '1.563' },
    ],
  });
  assert.equal(published.rates.length, 2);
  await call(checker, 'delete_exchange_rate', { rateId: rate.id });
  const { jurisdiction } = await call(checker, 'create_tax_jurisdiction', {
    code: 'CA-BC-TEST',
    countryCode: 'CA',
    stateCode: 'BC',
    level: 'state',
    name: 'British Columbia',
  });
  const taxRate = await call(checker, 'create_tax_rate', {
    jurisdictionId: jurisdiction.id,
    taxType: 'pst',
    rate: '0.07125',
    name: 'PST',
  });
  assert.equal(taxRate.rate.rate, '0.07125');
  const { exemption } = await call(checker, 'create_tax_exemption', {
    customerId: customer.id,
    exemptionType: 'resale',
    certificateNumber: 'BC-101',
  });
  assert.equal(exemption.certificate_number, 'BC-101');
  assert.equal((await call(checker, 'set_tax_enabled', { enabled: true })).settings.enabled, true);
  assert.equal(
    (await call(checker, 'update_tax_settings', { taxShipping: true })).settings.tax_shipping,
    true,
  );
  assert.equal((await checker.executeTool('update_tax_settings', { decimalPlaces: 30 })).ok, false);
});

test('strict custom object updates enforce field definitions and dependent deletes', async (t) => {
  const { checker } = await fixture(t, 'all', [
    'custom_objects.type.create',
    'custom_objects.type.update',
    'custom_objects.type.delete',
    'custom_objects.record.create',
    'custom_objects.record.update',
    'custom_objects.record.delete',
  ]);
  const { type } = await call(checker, 'create_custom_object_type', {
    handle: 'pet',
    displayName: 'Pet',
    fields: [{ key: 'name', fieldType: 'string', required: true }],
  });
  assert.equal(
    (await call(checker, 'update_custom_object_type', { id: type.id, displayName: 'Store pet' }))
      .type.display_name,
    'Store pet',
  );
  assert.equal(
    (await checker.executeTool('create_custom_object', { typeHandle: 'pet', values: { name: 42 } }))
      .ok,
    false,
  );
  const { object } = await call(checker, 'create_custom_object', {
    typeHandle: 'pet',
    handle: 'cat',
    values: { name: 'Tom' },
  });
  assert.equal(
    (
      await call(checker, 'update_custom_object', {
        id: object.id,
        valuesJson: '{"name":"Mittens"}',
      })
    ).object.values.name,
    'Mittens',
  );
  assert.equal((await checker.executeTool('delete_custom_object_type', { id: type.id })).ok, false);
  await call(checker, 'delete_custom_object', { id: object.id });
  await call(checker, 'delete_custom_object_type', { id: type.id });
});

test('strict print jobs preserve FIFO and reject enqueue at revoked stations', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'print.station.pair',
    'print.station.revoke',
    'print.job.enqueue',
    'print.job.pick_up',
    'print.job.complete',
  ]);
  const pair = () =>
    checker.executeTool(
      'pair_print_station',
      { name: 'Receiving', printers: ['Front'] },
      { idempotencyKey: 'pair-once' },
    );
  const first = await pair();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  const { station, token, receipt } = first.result;
  assert.equal(typeof token, 'string');
  assert.ok(token.length > 0);
  assert.equal(JSON.stringify(receipt).includes(token), false);
  const replay = await pair();
  assert.equal(replay.result.receipt.receipt_id, receipt.receipt_id);
  assert.equal(replay.result.token, undefined);
  const target = { stationId: station.id };
  const { job } = await call(checker, 'enqueue_print_job', {
    ...target,
    payloadKind: 'zpl',
    payload: '^XA^XZ',
  });
  assert.equal((await call(checker, 'pick_up_next_print_job', target)).job.id, job.id);
  assert.equal((await checker.executeTool('pick_up_next_print_job', target)).ok, false);
  assert.equal(
    (await call(checker, 'complete_print_job', { jobId: job.id, success: true })).job.status,
    'printed',
  );
  await call(checker, 'revoke_print_station', { id: station.id });
  assert.equal(
    (await checker.executeTool('enqueue_print_job', { ...target, payload: '^XA^XZ' })).ok,
    false,
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('manufacturing completion consumes the BOM and receives finished units exactly once', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'manufacturing.bom.create',
    'manufacturing.bom.component.add',
    'manufacturing.bom.activate',
    'manufacturing.work_order.create',
    'manufacturing.work_order.route',
    'manufacturing.work_order.start',
    'manufacturing.work_order.complete',
    'manufacturing.work_order.cancel',
  ]);
  const product = await commerce.products.create({
    name: 'Finished kit',
    variants: [{ sku: 'MFG-KIT', priceExact: '12.00' }],
  });
  const warehouse = await commerce.warehouse.createWarehouse({ code: 'MFG', name: 'Factory' });
  const location = await commerce.warehouse.createLocation({
    warehouseId: warehouse.id,
    locationType: 'bulk',
    bin: 'A',
  });
  await commerce.warehouse.adjustInventory({
    locationId: location.id,
    sku: 'MFG-COMP',
    quantity: '8.75',
    reason: 'Seed materials',
  });
  const stock = {
    sourceLocationId: location.id,
    outputLocationId: location.id,
    outputSku: 'MFG-KIT',
  };
  const { bom } = await call(checker, 'create_bom', { productId: product.id, name: 'Assembly' });
  const { component } = await call(checker, 'add_bom_component', {
    bomId: bom.id,
    name: 'Feedstock',
    sku: 'MFG-COMP',
    quantity: '1.25',
  });
  assert.equal(component.quantity, '1.25');
  await call(checker, 'activate_bom', { bomId: bom.id });
  const create = () =>
    call(checker, 'create_work_order', {
      productId: product.id,
      bomId: bom.id,
      quantityToBuild: '2',
      stock,
    });
  const target = { workOrderId: (await create()).workOrder.id };
  await call(checker, 'configure_work_order_stock', { ...target, stock });
  await call(checker, 'start_work_order', target);
  const finish = () =>
    checker.executeTool(
      'complete_work_order',
      { ...target, quantityCompleted: '2' },
      { idempotencyKey: 'manufacture-two' },
    );
  const first = await finish();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  assert.equal((await finish()).result.receipt.receipt_id, first.result.receipt.receipt_id);
  const bins = await commerce.warehouse.getLocationInventory(location.id);
  assert.match(bins.find((line) => line.sku === 'MFG-COMP').quantityOnHand, /^6\.25(?:0*)$/);
  assert.match(bins.find((line) => line.sku === 'MFG-KIT').quantityOnHand, /^2(?:\.0+)?$/);
  const cancelled = await call(checker, 'cancel_work_order', {
    workOrderId: (await create()).workOrder.id,
  });
  assert.equal(cancelled.workOrder.status, 'cancelled');
});

test('promotion configuration and redemption seal exact amounts and immutable usage', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'promotions.create',
    'promotions.update',
    'promotions.update_status',
    'promotions.activate',
    'promotions.deactivate',
    'promotions.condition.add',
    'promotions.coupon.create',
    'promotions.usage.record',
    'promotions.cart.apply',
    'promotions.delete',
  ]);
  const { promotion } = await call(checker, 'create_promotion', {
    name: 'Eighth off',
    type: 'percentage_off',
    percentageOff: '0.125',
  });
  const target = { promotionId: promotion.id };
  await call(checker, 'update_promotion', { ...target, updates: { name: 'Store eighth' } });
  const activate = await call(checker, 'update_promotion', {
    ...target,
    updates: { status: 'active' },
  });
  assert.equal(activate.receipt.command_type, 'promotions.update_status');
  await call(checker, 'deactivate_promotion', target);
  await call(checker, 'add_promotion_condition', {
    ...target,
    condition: { conditionType: 'minimum_subtotal', operator: 'greater_than_or_equal', value: '8' },
  });
  await call(checker, 'activate_promotion', target);
  const { coupon } = await call(checker, 'create_coupon', { ...target, code: 'EIGHTH' });
  const cart = await commerce.carts.create({});
  await commerce.carts.addItemExact(cart.id, {
    sku: 'PROMO-SKU',
    name: 'Goods',
    quantity: 1,
    unitPrice: '16.00',
  });
  const { evaluation } = await call(checker, 'apply_cart_promotions', { cartId: cart.id });
  assert.match(evaluation.total_discount, /^2(?:\.0+)?$/);
  assert.match((await commerce.carts.get(cart.id)).grandTotalExact, /^14(?:\.0+)?$/);
  const record = () =>
    checker.executeTool(
      'record_promotion_usage',
      { ...target, couponId: coupon.id, discountAmount: '2.00', currency: 'USD', cartId: cart.id },
      { idempotencyKey: 'coupon-eighth' },
    );
  const first = await record();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  assert.equal((await record()).result.usage.id, first.result.usage.id);
  const unused = await call(checker, 'create_promotion', { name: 'Unused', type: 'free_shipping' });
  await call(checker, 'delete_promotion', { promotionId: unused.promotion.id });
});

test('wishlist conversion quotes catalog prices and clears only purchased products', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'wishlists.convert',
    'wishlists.convert_and_clear',
  ]);
  const owner = await commerce.customers.create({
    email: 'wish@example.invalid',
    firstName: 'W',
    lastName: 'List',
  });
  const wishlist = await commerce.wishlists.create({ customerId: owner.id, name: 'Gifts' });
  const good = await commerce.products.create({
    name: 'For sale',
    variants: [{ sku: 'WISH-GOOD', priceExact: '12.37' }],
  });
  await commerce.products.activate(good.id);
  const draft = await commerce.products.create({ name: 'Withdrawn' });
  await commerce.wishlists.addItem(wishlist.id, { productId: draft.id });
  const target = { wishlistId: wishlist.id };
  assert.equal((await checker.executeTool('convert_wishlist_to_cart', target)).ok, false);
  await commerce.wishlists.addItem(wishlist.id, { productId: good.id, quantity: 2 });
  const kept = await call(checker, 'convert_wishlist_to_cart', target);
  assert.deepEqual(kept.removedFromWishlist, []);
  const convert = () =>
    checker.executeTool(
      'convert_wishlist_to_cart',
      { ...target, clearWishlist: true },
      { idempotencyKey: 'buy-wishlist' },
    );
  const applied = await convert();
  assert.equal(applied.ok, true, JSON.stringify(applied.failure ?? applied.result));
  assert.equal(applied.result.receipt.command_type, 'wishlists.convert_and_clear');
  assert.equal((await convert()).result.cartId, applied.result.cartId);
  assert.equal((await commerce.carts.get(applied.result.cartId)).grandTotalExact, '24.74');
  assert.deepEqual(applied.result.removedFromWishlist, [good.id]);
  assert.deepEqual(
    (await commerce.wishlists.get(wishlist.id)).items.map((i) => i.productId),
    [draft.id],
  );
});

test('month-end dry run, refusal and replay preserve ledger balances and closer identity', async (t) => {
  const { checker, commerce } = await fixture(t, 'finance', [
    'ledger.month.close',
    'ledger.chart.initialize',
    'ledger.posting_config.set',
    'ledger.period.create',
    'ledger.period.open',
    'ledger.journal.create_posted',
  ]);
  const { accounts } = await call(checker, 'initialize_chart_of_accounts');
  const id = (n) => accounts.find((a) => a.account_number === n).id;
  const config = {
    configName: 'Month close',
    cashAccountId: id('1010'),
    accountsReceivableAccountId: id('1100'),
    inventoryAccountId: id('1200'),
    accountsPayableAccountId: id('2010'),
    salesRevenueAccountId: id('4010'),
    cogsAccountId: id('5010'),
  };
  await call(checker, 'set_gl_posting_config', config);
  const { period } = await call(checker, 'create_gl_period', {
    periodName: 'October',
    fiscalYear: 2026,
    periodNumber: 10,
    startDate: '2026-10-01',
    endDate: '2026-10-31',
  });
  const target = { periodId: period.id };
  await call(checker, 'open_gl_period', target);
  assert.equal((await checker.executeTool('close_month', target)).ok, false);
  await call(checker, 'create_journal_entry', {
    entryDate: '2026-10-03',
    description: 'Sale',
    autoPost: true,
    lines: [
      { accountId: id('1010'), debitAmount: '125.25' },
      { accountId: id('4010'), creditAmount: '125.25' },
    ],
  });
  const opts = {
    ...target,
    skipDepreciation: true,
    skipRevenueRecognition: true,
    skipFxRevaluation: true,
  };
  const { report } = await call(checker, 'close_month', { ...opts, dryRun: true });
  assert.equal(report.period_close.total_amount, '125.25');
  assert.equal(report.period_status, 'open');
  const defer = await commerce.generalLedger.createAccount({
    name: 'Deferred services',
    accountNumber: '29015',
    accountType: 'liability',
  });
  await call(checker, 'set_gl_posting_config', {
    ...config,
    unearnedRevenueAccountId: defer.id,
    autoPostRevenueRecognition: true,
  });
  const owner = await commerce.customers.create({
    email: 'month@example.invalid',
    firstName: 'Monthly',
    lastName: 'Contract',
  });
  const contract = async () => {
    const contract = await commerce.revenueRecognition.createContract({
      customerId: owner.id,
      transactionPrice: '42.75',
      effectiveDate: '2026-10-01',
      obligations: [
        {
          description: 'October services',
          allocatedAmount: '42.75',
          recognitionMethod: 'point_in_time',
        },
      ],
    });
    await commerce.revenueRecognition.updateContract(contract.id, { status: 'active' });
    return contract.obligations[0].id;
  };
  const scheduled = await contract();
  const unscheduled = await contract();
  await commerce.revenueRecognition.generateSchedule(scheduled);
  opts.skipRevenueRecognition = false;
  const strictRefusal = await checker.executeTool('close_month', { ...opts, failOnWarnings: true });
  assert.equal(strictRefusal.ok, false);
  assert.ok(
    (await commerce.revenueRecognition.getSchedule(scheduled)).entries.every(
      (e) => e.status === 'deferred',
    ),
  );
  await commerce.revenueRecognition.generateSchedule(unscheduled);
  const finish = () =>
    checker.executeTool('close_month', opts, { idempotencyKey: 'close-october' });
  const first = await finish();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  assert.equal(first.result.report.period_status, 'closed');
  assert.equal(first.result.report.revenue_recognition.entry_count, 2);
  assert.equal(first.result.report.revenue_recognition.total_amount, '85.50');
  assert.ok(
    (await commerce.revenueRecognition.getSchedule(scheduled)).entries.every(
      (e) => e.status === 'recognized',
    ),
  );
  assert.equal(first.result.report.closing_entry.posted_by, 'checker');
  assert.equal((await finish()).result.receipt.receipt_id, first.result.receipt.receipt_id);
});
