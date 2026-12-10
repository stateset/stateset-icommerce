import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { fixture, call } from '../helpers/kernel-workflow.js';

test('strict gift cards and customer credit retain exact balances across retries and overdrafts', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'gift_cards.create',
    'gift_cards.charge',
    'gift_cards.refund',
    'gift_cards.disable',
    'store_credits.create',
    'store_credits.adjust',
    'store_credits.apply',
  ]);
  const { giftCard } = await call(checker, 'create_gift_card', {
    initialBalance: '15.001',
    code: 'STRICT-1',
  });
  const target = { giftCardId: giftCard.id };
  const charge = () =>
    checker.executeTool(
      'charge_gift_card',
      { ...target, amount: '1.125', orderId: 'A' },
      { idempotencyKey: 'charge-A' },
    );
  const debited = await charge();
  assert.equal(debited.ok, true, JSON.stringify(debited));
  assert.equal(debited.result.transaction.balance_after, '13.876');
  assert.equal((await charge()).result.receipt.receipt_id, debited.result.receipt.receipt_id);
  assert.equal(
    (await checker.executeTool('charge_gift_card', { ...target, amount: '14' })).ok,
    false,
  );
  const refunded = await call(checker, 'refund_to_gift_card', {
    ...target,
    amount: '0.124',
    orderId: 'A',
  });
  assert.match(refunded.transaction.balance_after, /^14(?:\.0+)?$/);
  await call(checker, 'disable_gift_card', target);
  assert.equal(
    (await checker.executeTool('charge_gift_card', { ...target, amount: '1' })).ok,
    false,
  );
  const customer = await commerce.customers.create({
    email: 'credit@example.invalid',
    firstName: 'Store',
    lastName: 'Credit',
  });
  const { credit } = await call(checker, 'create_store_credit', {
    customerId: customer.id,
    amount: '12.050',
  });
  const adjusted = await call(checker, 'adjust_store_credit', {
    creditId: credit.id,
    amount: '-0.350',
    reason: 'Correction',
  });
  assert.match(adjusted.credit.current_balance, /^11\.70*$/);
  const debit = await call(checker, 'apply_store_credit', {
    creditId: credit.id,
    amount: '0.575',
    orderId: 'order-2',
  });
  assert.equal(debit.transaction.balance_after, '11.125');
  assert.equal(
    (
      await checker.executeTool('apply_store_credit', {
        creditId: credit.id,
        amount: '12',
        orderId: 'order-2',
      })
    ).ok,
    false,
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict company, shipping and customer segmentation changes preserve relationships and exact rates', async (t) => {
  const { checker } = await fixture(t, 'all', [
    'companies.create',
    'companies.create_contact',
    'companies.update',
    'companies.delete',
    'segments.create',
    'segments.update',
    'shipping_zones.create',
    'shipping_zones.update',
    'zone_shipping_methods.create',
  ]);
  const { company } = await call(checker, 'create_company', { name: 'Buyer', tags: ['retail'] });
  assert.equal(
    (await call(checker, 'update_company', { companyId: company.id, paymentTermsDays: 30 })).company
      .payment_terms_days,
    30,
  );
  const { contact } = await call(checker, 'create_company_contact', {
    firstName: 'Fin',
    companyIds: [company.id],
  });
  assert.equal(contact.first_name, 'Fin');
  const { segment } = await call(checker, 'create_segment', {
    name: 'Repeat buyers',
    conditions: [{ field: 'orderCount', operator: 'gte', value: 2 }],
  });
  assert.equal(segment.rules[0].value, '2');
  const update = {
    segmentId: segment.id,
    conditions: [{ field: 'city', operator: 'eq', value: 'Paris' }],
  };
  assert.equal(
    (await checker.executeTool('update_segment', { ...update, conditionLogic: 'any' })).ok,
    false,
  );
  assert.equal((await call(checker, 'update_segment', update)).segment.rules[0].value, 'Paris');
  const { zone } = await call(checker, 'create_shipping_zone', {
    name: 'Canada',
    countries: ['CA'],
  });
  assert.equal(
    (await call(checker, 'update_shipping_zone', { zoneId: zone.id, regions: ['BC'] })).zone
      .regions[0],
    'BC',
  );
  const { method } = await call(checker, 'create_shipping_method', {
    zoneId: zone.id,
    name: 'Standard',
    baseRate: '0.125',
    methodType: 'price_based',
    conditions: [{ minPrice: '0', rate: '6.375' }],
  });
  assert.equal(method.conditions[0].rate, '6.375');
  await call(checker, 'delete_company', { companyId: company.id });
});

test('strict stock, topology and activity receipts record their actual source', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'stock_snapshots.capture',
    'stock_snapshots.delete',
    'topology_snapshots.capture',
    'topology_snapshots.delete',
    'activity_logs.record',
  ]);
  await commerce.inventory.createItem({ sku: 'SNAP-A', name: 'Goods', initialQuantity: 3 });
  const { snapshot } = await call(checker, 'capture_stock_snapshot', { label: 'Closing balances' });
  assert.equal(snapshot.lines.find((l) => l.sku === 'SNAP-A').quantity_on_hand, '3');
  await call(checker, 'delete_stock_snapshot', { id: snapshot.id });
  const counters = {
    channelsTotal: '3',
    channelsActive: '2',
    warehousesTotal: '1',
    productsTotal: '15',
    openOrders: '2',
    signals: '{"queue":2}',
  };
  assert.equal(
    (
      await checker.executeTool('capture_topology_snapshot', {
        ...counters,
        productsTotal: '18446744073709551615',
      })
    ).ok,
    false,
  );
  const topology = await call(checker, 'capture_topology_snapshot', counters);
  assert.equal(topology.snapshot.signals.queue, 2);
  await call(checker, 'delete_topology_snapshot', { id: topology.snapshot.id });
  const { entry } = await call(checker, 'record_activity', {
    subjectType: 'order',
    subjectId: randomUUID(),
    action: 'review',
    summary: 'Checked',
    actor: 'ceo',
    actorKind: 'user',
  });
  assert.equal(entry.actor, 'checker');
  assert.equal(entry.actor_kind, 'agent');
});

test('strict production batch changes validate membership and derived status', async (t) => {
  const { checker } = await fixture(t, 'all', [
    'production_batches.create',
    'production_batches.update',
    'production_batches.delete',
    'production_batches.add_work_orders',
    'production_batches.remove_work_order',
  ]);
  const { productionBatch } = await call(checker, 'create_production_batch', { name: 'Run 1' });
  const target = { batchId: productionBatch.id };
  assert.equal(
    (
      await checker.executeTool('add_production_batch_work_orders', {
        ...target,
        workOrderIds: [randomUUID()],
      })
    ).ok,
    false,
  );
  assert.deepEqual(
    (
      await call(checker, 'remove_production_batch_work_order', {
        ...target,
        workOrderId: randomUUID(),
      })
    ).productionBatch.work_order_ids,
    [],
  );
  assert.equal(
    (await call(checker, 'update_production_batch', { ...target, status: 'cancelled' }))
      .productionBatch.status,
    'cancelled',
  );
  assert.equal((await checker.executeTool('delete_production_batch', target)).ok, false);
  const draft = await call(checker, 'create_production_batch', { name: 'Unstarted run' });
  await call(checker, 'delete_production_batch', { batchId: draft.productionBatch.id });
});

test('strict search configuration preserves defaults and requires activation authority', async (t) => {
  const caps = [
    'search_configs.create',
    'search_configs.update',
    'search_configs.set_active',
    'search_configs.delete',
  ];
  const { checker } = await fixture(t, 'all', caps);
  const { searchConfig } = await call(checker, 'create_search_config', {
    name: 'Catalog',
    searchableFields: [{ fieldName: 'sku', weight: 3 }],
  });
  const target = { id: searchConfig.id };
  assert.equal(searchConfig.searchable_fields[0].tokenizer, 'standard');
  const restricted = await checker.executeTool('update_search_config', {
    ...target,
    isActive: true,
  });
  assert.equal(restricted.ok, false);
  assert.equal(
    (await call(checker, 'set_active_search_config', target)).searchConfig.is_active,
    true,
  );
  assert.equal(
    (
      await call(checker, 'update_search_config', {
        ...target,
        facets: [{ fieldName: 'color', displayName: 'Color' }],
      })
    ).searchConfig.facets[0].facet_type,
    'value',
  );
  await call(checker, 'delete_search_config', target);
  const { maker } = await fixture(t, 'all', [
    'search_configs.create',
    'search_configs.update_activation',
  ]);
  const second = await call(maker, 'create_search_config', { name: 'Warehouse' });
  assert.equal(
    (await call(maker, 'update_search_config', { id: second.searchConfig.id, isActive: true }))
      .searchConfig.is_active,
    true,
  );
});

test('strict supplier credit and prepayments settle and reverse the linked obligation', async (t) => {
  const { checker, maker, commerce } = await fixture(t, 'all', [
    'prepayments.create',
    'prepayments.apply',
    'prepayments.reverse_application',
    'prepayments.refund',
    'vendor_credits.create',
    'vendor_credits.apply',
    'vendor_credits.reverse_application',
    'vendor_credits.cancel',
    'payment_obligations.create',
    'payment_obligations.record_payment',
    'payment_obligations.link_bill',
    'payment_obligations.set_status',
    'ap.bill.create',
  ]);
  const supplier = await commerce.purchaseOrders.createSupplier({ name: 'Materials' });
  const header = { supplierId: supplier.id, currency: 'USD' };
  const { obligation } = await call(checker, 'create_payment_obligation', {
    ...header,
    amount: '25.125',
    dueDate: '2026-12-15',
  });
  const { bill } = await call(maker, 'create_bill', {
    ...header,
    dueDate: '2026-12-15T00:00:00Z',
    items: [{ description: 'Components', quantity: '1', unitPrice: '25.125' }],
  });
  const target = { id: obligation.id };
  await call(checker, 'set_payment_obligation_status', { ...target, status: 'scheduled' });
  const linked = await call(checker, 'link_payment_obligation_bill', {
    ...target,
    billId: bill.id,
  });
  assert.deepEqual(linked.obligation.linked_bill_ids, [bill.id]);
  assert.equal(
    (await call(checker, 'record_payment_obligation_payment', { ...target, amount: '3.375' }))
      .obligation.amount_paid,
    '3.375',
  );
  for (const [tool, entity, key, repository] of [
    ['prepayment', 'prepayment', 'prepaymentId', commerce.prepayments],
    ['vendor_credit', 'vendorCredit', 'vendorCreditId', commerce.vendorCredits],
  ]) {
    const entry = (await call(checker, 'create_' + tool, { ...header, amount: '6.125' }))[entity];
    const id = { [key]: entry.id };
    const payment = {
      ...id,
      targetId: obligation.id,
      targetType: 'payment_obligation',
      amount: '2.500',
    };
    const apply = () =>
      checker.executeTool('apply_' + tool, payment, { idempotencyKey: 'apply-' + entry.id });
    const first = await apply();
    assert.equal(first.ok, true, JSON.stringify(first));
    assert.equal(first.result[entity].remaining, '3.625');
    assert.equal((await apply()).result.receipt.receipt_id, first.result.receipt.receipt_id);
    const [application] = await repository.listApplications(entry.id);
    const restored = (
      await call(checker, 'reverse_' + tool + '_application', {
        ...id,
        applicationId: application.id,
      })
    )[entity];
    assert.equal(restored.remaining, '6.125');
    await call(checker, tool === 'prepayment' ? 'refund_prepayment' : 'cancel_vendor_credit', id);
  }
  assert.equal((await commerce.paymentObligations.get(obligation.id)).amountPaid, '3.375');
});
test('strict EDI and staged order processing retain partner references and line resolutions', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'edi_documents.create',
    'edi_documents.set_status',
    'purgatory.ingest',
    'purgatory.map_line',
    'purgatory.post',
    'purgatory.delete',
  ]);
  const { document } = await call(checker, 'create_edi_document', {
    documentType: '850',
    partner: 'North',
    reference: 'PO-7',
    payload: 'PO 7',
  });
  const processed = await call(checker, 'set_edi_document_status', {
    documentId: document.id,
    status: 'processed',
  });
  assert.equal(processed.document.reference, 'PO-7');
  const input = {
    externalOrderId: 'partner-7',
    items: [{ externalSku: 'A', quantity: '0.625' }],
    metadata: '{"partner":"North"}',
  };
  const { order } = await call(checker, 'ingest_purgatory_order', input);
  assert.equal(order.items[0].quantity, '0.625');
  assert.equal((await checker.executeTool('post_purgatory_order', { id: order.id })).ok, false);
  await call(checker, 'map_purgatory_line', {
    id: order.id,
    lineId: order.items[0].id,
    nonPhysical: true,
  });
  assert.equal(
    (await call(checker, 'post_purgatory_order', { id: order.id })).order.is_posted,
    true,
  );
  const other = await call(checker, 'ingest_purgatory_order', {
    ...input,
    externalOrderId: 'partner-8',
  });
  await call(checker, 'delete_purgatory_order', { id: other.order.id });
  assert.equal(await commerce.purgatory.get(other.order.id), null);
});

test('strict review and fraud decisions authenticate reviewers and verify purchase claims', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'reviews.create',
    'reviews.approve',
    'reviews.reject',
    'reviews.flag',
    'fraud.create_rule',
    'fraud.update_rule',
    'fraud.create_assessment',
    'fraud.review_assessment',
  ]);
  const customer = await commerce.customers.create({
    email: 'reviews@example.invalid',
    firstName: 'R',
    lastName: 'Test',
  });
  const product = await commerce.products.create({
    name: 'Sample',
    variants: [{ sku: 'REVIEW', priceExact: '12.50' }],
  });
  await commerce.products.activate(product.id);
  await commerce.inventory.createItem({ sku: 'REVIEW', name: 'Sample', initialQuantity: 1 });
  const order = await commerce.orders.create({
    customerId: customer.id,
    items: [
      { productId: product.id, sku: 'REVIEW', name: 'Sample', quantity: 1, unitPriceExact: '12.5' },
    ],
  });
  const input = { customerId: customer.id, productId: product.id, rating: 4, body: 'A good fit.' };
  assert.equal(
    (await checker.executeTool('create_review', { ...input, orderId: order.id })).ok,
    false,
  );
  const { review } = await call(checker, 'create_review', input);
  assert.equal(review.verified_purchase, false);
  const target = { reviewId: review.id };
  assert.equal((await call(checker, 'approve_review', target)).review.status, 'approved');
  const flag = () =>
    checker.executeTool('flag_review', { ...target, reason: 'spam' }, { idempotencyKey: 'flag-1' });
  const flagged = await flag();
  assert.equal(flagged.ok, true, JSON.stringify(flagged));
  assert.equal(flagged.result.review.reported_count, 1);
  assert.equal((await flag()).result.receipt.receipt_id, flagged.result.receipt.receipt_id);
  assert.equal(
    (await call(checker, 'reject_review', { ...target, reason: 'Spam' })).review.status,
    'rejected',
  );
  const { rule } = await call(checker, 'create_fraud_rule', {
    name: 'Velocity',
    signalType: 'velocity_spike',
    threshold: 0.8,
    action: 'review',
  });
  assert.equal(
    (await call(checker, 'update_fraud_rule', { ruleId: rule.id, enabled: false })).rule.enabled,
    false,
  );
  const risk = await call(checker, 'assess_order_fraud', {
    orderId: order.id,
    signals: [{ signalType: 'velocity_spike', score: 0.9, details: 'Repeated attempts' }],
  });
  assert.equal(risk.assessment.order_id, order.id);
  const reviewed = await call(checker, 'review_flagged_order', {
    orderId: order.id,
    decision: 'accept',
    reviewer: 'spoof',
    reason: 'Reviewed',
  });
  assert.equal(reviewed.assessment.reviewed_by, 'checker');
});

test('strict wishlist membership and loyalty redemption follow persisted product and reward identities', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'wishlists.create',
    'wishlists.add_item',
    'wishlists.remove_item',
    'loyalty.create',
    'loyalty.enroll',
    'loyalty.points.earn',
    'loyalty.points.redeem',
    'rewards.create',
  ]);
  const customer = await commerce.customers.create({
    email: 'loyal@example.invalid',
    firstName: 'Rewards',
    lastName: 'Test',
  });
  const product = await commerce.products.create({ name: 'Saved goods' });
  assert.equal(
    (
      await checker.executeTool('create_wishlist', {
        customerId: customer.id,
        visibility: 'shared',
      })
    ).ok,
    false,
  );
  const { wishlist } = await call(checker, 'create_wishlist', { customerId: customer.id });
  const { item } = await call(checker, 'add_to_wishlist', {
    wishlistId: wishlist.id,
    productId: product.id,
    note: 'Gift',
  });
  assert.equal(item.product_id, product.id);
  await call(checker, 'remove_from_wishlist', { wishlistId: wishlist.id, itemId: product.id });
  assert.deepEqual((await commerce.wishlists.get(wishlist.id)).items, []);
  const { program } = await call(checker, 'create_loyalty_program', {
    name: 'Club',
    pointsPerDollar: 2,
  });
  const target = { programId: program.id, customerId: customer.id };
  const { account } = await call(checker, 'enroll_customer', target);
  await call(checker, 'earn_points', { ...target, points: 10, reason: 'purchase' });
  const { reward } = await call(checker, 'create_reward', {
    programId: program.id,
    name: 'Coupon',
    pointsCost: 7,
    rewardType: 'discount',
    value: '1.125',
  });
  assert.equal(
    (await checker.executeTool('redeem_points', { ...target, points: 1, rewardId: reward.id })).ok,
    false,
  );
  const redeem = () =>
    checker.executeTool(
      'redeem_points',
      { ...target, points: 7, rewardId: reward.id },
      { idempotencyKey: 'coupon-1' },
    );
  const applied = await redeem();
  assert.equal(applied.ok, true, JSON.stringify(applied));
  assert.equal((await redeem()).result.receipt.receipt_id, applied.result.receipt.receipt_id);
  assert.equal((await commerce.loyalty.getAccount(account.id)).pointsBalance, 3);
});

test('strict vendor returns debit warehouse stock and issue one supplier credit', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'vendor_returns.create',
    'vendor_returns.submit',
    'vendor_returns.process',
    'vendor_returns.cancel',
    'warehouse.create',
    'warehouse.location.create',
    'warehouse.count.create',
    'warehouse.count.start',
    'warehouse.count.record',
    'warehouse.count.complete',
  ]);
  const supplier = await commerce.purchaseOrders.createSupplier({ name: 'Vendor' });
  const { warehouse } = await call(checker, 'create_warehouse', { name: 'Returns', code: 'RTN' });
  const { location } = await call(checker, 'create_location', {
    warehouseId: warehouse.id,
    bin: 'Returns',
    locationType: 'bulk',
  });
  const sku = 'VENDOR-RETURN';
  const product = await commerce.products.create({
    name: 'Item',
    variants: [{ sku, priceExact: '4.00' }],
  });
  await commerce.products.activate(product.id);
  await commerce.inventory.createItem({ sku, name: 'Item' });
  const { cycleCount } = await call(checker, 'create_cycle_count', {
    warehouseId: warehouse.id,
    locationId: location.id,
    lines: [{ sku }],
  });
  const count = { cycleCountId: cycleCount.id };
  await call(checker, 'start_cycle_count', count);
  await call(checker, 'record_cycle_counts', { ...count, counts: [{ sku, countedQuantity: '3' }] });
  await call(checker, 'complete_cycle_count', count);
  const create = () =>
    call(checker, 'create_vendor_return', {
      supplierId: supplier.id,
      warehouseId: warehouse.id,
      items: [
        {
          productId: product.id,
          sku,
          sourceLocationId: location.id,
          quantity: '1.25',
          unitCost: '4.00',
        },
      ],
    });
  const first = await create();
  await call(checker, 'cancel_vendor_return', { id: first.vendorReturn.id });
  const target = { id: (await create()).vendorReturn.id };
  await call(checker, 'submit_vendor_return', target);
  assert.equal(
    (await checker.executeTool('process_vendor_return', { ...target, generateCredit: false })).ok,
    false,
  );
  const send = () =>
    checker.executeTool(
      'process_vendor_return',
      { ...target, generateCredit: true },
      { idempotencyKey: 'pickup' },
    );
  const processed = await send();
  assert.equal(processed.ok, true, JSON.stringify(processed));
  assert.equal((await send()).result.receipt.receipt_id, processed.result.receipt.receipt_id);
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '1.75');
  assert.equal((await commerce.vendorCredits.list({ supplierId: supplier.id })).length, 1);
});

test('strict cart edits and lifecycle validate prices and redact tokens from later receipts', async (t) => {
  const caps = [
    'carts.create',
    'carts.item.add',
    'carts.update',
    'carts.payment_method.set',
    'carts.shipping_address.set',
    'carts.shipping.set',
    'carts.billing_address.set',
    'carts.tax.set',
    'carts.item.update',
    'carts.item.remove',
    'carts.items.clear',
    'carts.discount.remove',
    'carts.inventory.reserve',
    'carts.inventory.release',
    'carts.ready_for_payment',
    'carts.checkout.begin',
    'carts.recalculate',
    'carts.abandon',
    'carts.cancel',
    'carts.expire',
    'carts.delete',
  ];
  const { checker, commerce } = await fixture(t, 'all', caps);
  const create = async () => ({
    cartId: (await call(checker, 'create_cart', { customerEmail: 'cart@example.invalid' })).cart.id,
  });
  const target = await create();
  const address = {
    ...target,
    firstName: 'Cart',
    lastName: 'Test',
    line1: '1 Main',
    city: 'Austin',
    state: 'TX',
    postalCode: '78701',
    country: 'US',
  };
  const add = () =>
    call(checker, 'add_cart_item', {
      ...target,
      sku: 'CART-1',
      name: 'Goods',
      quantity: 1,
      unitPrice: '4.25',
    });
  await call(checker, 'update_cart', { ...target, notes: 'Dispatch today' });
  assert.equal(
    (await checker.executeTool('update_cart', { ...target, couponCode: 'SPOOFED' })).ok,
    false,
  );
  await call(checker, 'set_cart_payment', {
    ...target,
    paymentMethod: 'credit_card',
    paymentToken: 'payment-private',
  });
  for (const [name, args] of [
    ['set_cart_shipping_address', address],
    ['set_cart_billing_address', address],
    ['set_cart_shipping', { ...address, shippingMethod: 'ground', shippingAmount: '1.25' }],
  ]) {
    const result = await call(checker, name, args);
    assert.equal(JSON.stringify(result).includes('payment-private'), false);
  }
  await add();
  const [item] = await commerce.carts.getItems(target.cartId);
  assert.equal(
    (await call(checker, 'update_cart_item', { itemId: item.id, quantity: 2 })).item.quantity,
    2,
  );
  await call(checker, 'set_cart_tax', { ...target, taxAmount: '0.75' });
  const recalculated = await call(checker, 'recalculate_cart', target);
  assert.match(recalculated.cart.grand_total, /^10\.5(?:0*)$/);
  assert.equal(recalculated.cart.payment_token, '[redacted]');
  await call(checker, 'remove_cart_discount', target);
  const reserved = await call(checker, 'reserve_cart_inventory', target);
  assert.equal(reserved.cart.inventory_reserved, true);
  assert.equal(
    (await call(checker, 'release_cart_inventory', target)).cart.inventory_reserved,
    false,
  );
  await call(checker, 'remove_cart_item', { itemId: item.id });
  await add();
  await call(checker, 'clear_cart_items', target);
  assert.deepEqual(await commerce.carts.getItems(target.cartId), []);
  await add();
  assert.equal(
    (await call(checker, 'mark_cart_ready_for_payment', target)).cart.status,
    'ready_for_payment',
  );
  assert.equal((await call(checker, 'begin_cart_checkout', target)).cart.status, 'payment_pending');
  await call(checker, 'cancel_cart', target);
  await call(checker, 'delete_cart', target);
  assert.equal((await call(checker, 'abandon_cart', await create())).cart.status, 'abandoned');
  assert.equal((await call(checker, 'expire_cart', await create())).cart.status, 'expired');
  const { maker } = await fixture(t, 'all', ['carts.create', 'carts.update_with_coupon']);
  const cart = (await call(maker, 'create_cart', { customerEmail: 'coupon@example.invalid' })).cart;
  assert.equal(
    (
      await maker.executeTool('update_cart', {
        cartId: cart.id,
        couponCode: 'UNKNOWN',
        notes: 'Rollback',
      })
    ).ok,
    false,
  );
});
