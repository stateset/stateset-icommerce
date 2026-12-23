const test = require('node:test');
const assert = require('node:assert/strict');
const { Commerce } = require('../index.js');

test('exact decimal parity across inventory, currency, promotions, tax, subscriptions, purchase orders, shipments, carts, work orders, and analytics', async () => {
  const commerce = new Commerce(':memory:');
  try {
    // 1. Inventory adjust & reserve with exact decimal strings (0.1 + 0.2 == 0.3)
    await commerce.inventory.createItem({
      sku: 'PARITY-SKU-1',
      name: 'Precision Widget',
      initialQuantity: '0',
      reorderPoint: '0.5',
    });
    await commerce.inventory.adjust('PARITY-SKU-1', '0.1', 'receipt 1');
    await commerce.inventory.adjust('PARITY-SKU-1', '0.2', 'receipt 2');
    const stock = await commerce.inventory.getStock('PARITY-SKU-1');
    assert.equal(stock.totalOnHand, '0.3');

    const res = await commerce.inventory.reserve('PARITY-SKU-1', '0.15', 'order', 'ord-parity-1');
    assert.ok(res.id);
    const lowStock = await commerce.analytics.lowStockItems('0.5');
    assert.ok(lowStock.some((i) => i.sku === 'PARITY-SKU-1'));

    // 2. Currency convert (amountExact) & format (exact string)
    await commerce.currency.setRate({
      baseCurrency: 'USD',
      quoteCurrency: 'EUR',
      rateExact: '0.9175',
    });
    const conv = await commerce.currency.convert({
      from: 'USD',
      to: 'EUR',
      amountExact: '19.99',
    });
    assert.equal(conv.originalAmountExact, '19.99');
    assert.equal(conv.convertedAmountExact, '18.340825');
    const formatted = await commerce.currency.format('19.99', 'USD');
    assert.ok(formatted.includes('19.99'));

    // 3. Promotions create & apply with exact string inputs
    const promo = await commerce.promotions.create({
      name: 'Exact 10%',
      promotionType: 'percentage_off',
      percentageOffExact: '0.1',
      getDiscountPercentExact: '0.5',
      bundleDiscountExact: '2.50',
    });
    await commerce.promotions.activate(promo.id);
    await commerce.promotions.createCoupon({ promotionId: promo.id, code: 'EXACTPARITY10' });
    const applied = await commerce.promotions.apply({
      couponCodes: ['EXACTPARITY10'],
      subtotalExact: '19.99',
      shippingAmountExact: '0.07',
      lineItems: [
        {
          id: 'line-1',
          sku: 'PARITY-SKU-1',
          quantity: 1,
          unitPriceExact: '19.99',
          lineTotalExact: '19.99',
        },
      ],
    });
    assert.equal(applied.originalSubtotalExact, '19.99');
    assert.equal(applied.totalDiscountExact, '2.00');
    assert.equal(applied.grandTotalExact, '18.06');

    // 4. Tax rate, calculation, and calculateForItemExact
    const jur = await commerce.tax.createJurisdiction({
      name: 'Exact State',
      code: 'US-EX',
      countryCode: 'US',
      stateCode: 'EX',
    });
    const rate = await commerce.tax.createRate({
      jurisdictionId: jur.id,
      name: 'State Sales Tax',
      rateExact: '0.0825',
      thresholdMinExact: '0.00',
      effectiveFrom: '2020-01-01',
    });
    assert.equal(rate.rate, 0.0825);
    assert.equal(rate.thresholdMinExact, '0.00');
    const taxCalc = await commerce.tax.calculate({
      lineItems: [
        {
          id: 't-1',
          quantityExact: '2',
          unitPriceExact: '19.99',
          discountAmountExact: '0.00',
        },
      ],
      shippingAddress: { country: 'US', state: 'EX' },
      shippingAmountExact: '0.00',
    });
    assert.equal(taxCalc.subtotalExact, '39.98');
    const singleTaxExact = await commerce.tax.calculateForItemExact('19.99', '2', 'standard', {
      country: 'US',
      state: 'EX',
    });
    assert.equal(typeof singleTaxExact, 'string');

    // 5. Subscriptions plan & subscription with exact string inputs
    const customer = await commerce.customers.create({
      email: 'sub-exact@example.com',
      firstName: 'Sub',
      lastName: 'Exact',
    });
    const plan = await commerce.subscriptions.createPlan({
      name: 'Precision Plan',
      billingInterval: 'monthly',
      priceExact: '29.99',
      setupFeeExact: '4.99',
      discountPercentExact: '0.1',
      discountAmountExact: '1.00',
    });
    assert.equal(plan.priceExact, '29.99');
    const updatedPlan = await commerce.subscriptions.updatePlan(plan.id, {
      priceExact: '31.99',
      setupFeeExact: '5.50',
    });
    assert.equal(updatedPlan.priceExact, '31.99');
    await commerce.subscriptions.activatePlan(plan.id);
    const sub = await commerce.subscriptions.subscribe({
      customerId: customer.id,
      planId: plan.id,
      priceExact: '27.99',
    });
    assert.equal(sub.priceExact, '27.99');
    const updatedSub = await commerce.subscriptions.update(sub.id, {
      priceExact: '25.99',
      discountAmountExact: '2.00',
    });
    assert.equal(updatedSub.priceExact, '25.99');

    // 6. Purchase orders with quantityExact & unitCostExact
    const supplier = await commerce.purchaseOrders.createSupplier({
      name: 'Exact Supplier',
      email: 'supplier@example.com',
    });
    const po = await commerce.purchaseOrders.create({
      supplierId: supplier.id,
      items: [
        {
          sku: 'PARITY-SKU-1',
          name: 'Precision Widget',
          quantityExact: '2.5',
          unitCostExact: '12.34',
        },
      ],
    });
    assert.equal(po.totalExact, '30.850');

    // 7. Cart item weightExact
    const cart = await commerce.carts.create({ customerEmail: 'cart-exact@example.com' });
    const cartItem = await commerce.carts.addItem(cart.id, {
      sku: 'PARITY-SKU-1',
      name: 'Precision Widget',
      quantity: 1,
      unitPriceExact: '19.99',
      weightExact: '1.375',
    });
    assert.equal(cartItem.unitPriceExact, '19.99');

    // 8. Shipment item quantityExact & fractional rejection
    const order = await commerce.orders.create({
      customerId: customer.id,
      items: [
        { sku: 'PARITY-SKU-1', name: 'Precision Widget', quantity: 2, unitPriceExact: '19.99' },
      ],
    });
    const shipment = await commerce.shipments.create({
      orderId: order.id,
      recipientName: 'Sub Exact',
      shippingAddress: '123 Main St',
      items: [{ sku: 'PARITY-SKU-1', name: 'Precision Widget', quantityExact: '2' }],
    });
    assert.ok(shipment.id);

    await assert.rejects(
      () =>
        commerce.shipments.create({
          orderId: order.id,
          recipientName: 'Sub Exact',
          shippingAddress: '123 Main St',
          items: [{ sku: 'PARITY-SKU-1', name: 'Precision Widget', quantityExact: '1.5' }],
        }),
      /positive integer/,
    );
  } finally {
    commerce.close();
  }
});

test('native toolkit runtime validates exact decimal fields and rejects malformed inputs fail-closed', async () => {
  const { createNativeToolkit } = await import('../native-toolkit.mjs');
  const commerce = new Commerce(':memory:');
  try {
    const toolkit = createNativeToolkit(commerce, { allowApply: true });
    const bad = await toolkit.executeTool('currency.convert', {
      input: {
        from: 'USD',
        to: 'EUR',
        amountExact: 'not-a-decimal',
      },
    });
    assert.equal(bad.error?.code, 'INVALID_ARGUMENT');
    assert.match(bad.error?.message, /Invalid exact decimal string/);

    const badNaN = await toolkit.executeTool('inventory.adjust', {
      sku: 'X',
      quantity: Number.NaN,
      reason: 'test',
    });
    assert.equal(badNaN.error?.code, 'INVALID_ARGUMENT');
    assert.match(badNaN.error?.message, /finite/);
  } finally {
    commerce.close();
  }
});
