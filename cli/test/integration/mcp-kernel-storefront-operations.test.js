import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fixture, call } from '../helpers/kernel-workflow.js';

test('governed customer address changes enforce ownership and account status grants', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'customers.find_or_create',
    'customers.update',
    'customers.update_status',
    'customers.delete',
    'customers.address.add',
    'customers.address.update',
    'customers.address.delete',
    'customers.address.set_default',
  ]);
  const newCustomer = { email: 'first@example.invalid', firstName: 'First', lastName: 'Buyer' };
  const { customer } = await call(checker, 'find_or_create_customer', newCustomer);
  const same = await call(checker, 'find_or_create_customer', {
    ...newCustomer,
    email: 'FIRST@example.invalid',
  });
  assert.equal(same.customer.id, customer.id);
  const target = { customerId: customer.id };
  assert.equal(
    (await call(checker, 'update_customer', { ...target, firstName: 'Ava' })).customer.first_name,
    'Ava',
  );
  const addressInput = {
    ...target,
    firstName: 'Ava',
    lastName: 'Buyer',
    line1: '1 Main',
    city: 'Salem',
    postalCode: '97301',
    country: 'US',
    addressType: 'both',
  };
  const { address } = await call(checker, 'add_customer_address', addressInput);
  const other = await call(checker, 'find_or_create_customer', {
    ...newCustomer,
    email: 'second@example.invalid',
  });
  assert.equal(
    (
      await checker.executeTool('update_customer_address', {
        ...addressInput,
        addressId: address.id,
        customerId: other.customer.id,
      })
    ).ok,
    false,
  );
  const changed = await call(checker, 'update_customer_address', {
    ...addressInput,
    addressId: address.id,
    city: 'Portland',
  });
  assert.equal(changed.address.city, 'Portland');
  await call(checker, 'set_default_customer_address', {
    ...target,
    addressId: address.id,
    addressType: 'both',
  });
  assert.equal((await commerce.customers.getAddresses(customer.id))[0].isDefault, true);
  await call(checker, 'delete_customer_address', { addressId: address.id });
  assert.equal((await commerce.customers.getAddresses(customer.id)).length, 0);
  assert.equal(
    (await call(checker, 'update_customer', { ...target, status: 'inactive' })).customer.status,
    'inactive',
  );
  await call(checker, 'delete_customer', target);
  assert.equal((await commerce.customers.get(customer.id)).status, 'deleted');
});

test('governed catalog edits enforce product lifecycle and exact variant pricing', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'products.update',
    'products.update_status',
    'products.activate',
    'products.archive',
    'products.delete',
    'products.variant.add',
    'products.variant.update',
    'products.variant.delete',
  ]);
  const product = await commerce.products.create({ name: 'Shirt' });
  const target = { productId: product.id };
  assert.equal(
    (await call(checker, 'update_product', { ...target, name: 'Blue shirt' })).product.name,
    'Blue shirt',
  );
  const input = { sku: 'SKU-BLUE', price: '12.50', name: 'Blue' };
  const { variant } = await call(checker, 'add_product_variant', { ...target, ...input });
  assert.match(variant.price, /^12\.50?$/);
  const changed = await call(checker, 'update_product_variant', {
    ...input,
    variantId: variant.id,
    price: '9.25',
  });
  assert.equal(changed.variant.price, '9.25');
  assert.equal((await call(checker, 'activate_product', target)).product.status, 'active');
  assert.equal((await call(checker, 'archive_product', target)).product.status, 'archived');
  assert.equal(
    (await checker.executeTool('update_product', { ...target, status: 'active' })).ok,
    false,
  );
  await call(checker, 'delete_product_variant', { variantId: variant.id });
  await call(checker, 'delete_product', target);
  const restricted = await fixture(t, 'all', ['products.update']);
  const draft = await restricted.commerce.products.create({ name: 'Draft' });
  assert.equal(
    (
      await restricted.checker.executeTool('update_product', {
        productId: draft.id,
        status: 'active',
      })
    ).ok,
    false,
  );
  assert.equal((await restricted.commerce.products.get(draft.id)).status, 'draft');
});

test('governed order pricing reserves once and shipment manifests enforce versions and transitions', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'orders.create',
    'shipments.create',
    'shipments.update',
    'shipments.update_status',
    'shipments.item.add',
    'shipments.item.remove',
    'shipments.ship',
    'shipments.deliver',
    'shipments.cancel',
  ]);
  const customer = await commerce.customers.create({
    email: 'buyer@example.invalid',
    firstName: 'Active',
    lastName: 'Buyer',
  });
  const sku = 'ORDER-SKU';
  const product = await commerce.products.create({
    name: 'Order item',
    variants: [{ sku, priceExact: '12.50' }],
  });
  await commerce.products.activate(product.id);
  await commerce.inventory.createItem({ sku, name: 'Order item', initialQuantity: 5 });
  const items = [{ sku, name: 'Order item', quantity: 2, unitPrice: '12.50' }];
  const quote = { customerId: customer.id, items };
  const buy = () => checker.executeTool('create_order', quote, { idempotencyKey: 'buy-once' });
  const first = await buy();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  const { order, receipt } = first.result;
  assert.equal((await buy()).result.receipt.receipt_id, receipt.receipt_id);
  assert.equal(order.items[0].product_id, product.id);
  assert.match(order.total_amount, /^25(?:\.0+)?$/);
  const stock = await commerce.inventory.getStock(sku);
  assert.equal(Number(stock.totalAvailable), 3);
  assert.equal(
    (
      await checker.executeTool('create_order', {
        ...quote,
        items: [{ ...items[0], unitPrice: '0.001' }],
      })
    ).ok,
    false,
  );
  const shipmentInputs = {
    orderId: order.id,
    recipientName: 'Buyer',
    shippingAddress: '1 Main, Salem',
  };
  const { shipment } = await call(checker, 'create_shipment', shipmentInputs);
  const target = { shipmentId: shipment.id };
  const added = { ...target, sku, name: 'Order item', quantity: 1, orderItemId: order.items[0].id };
  const { item } = await call(checker, 'add_shipment_item', {
    ...added,
    expectedVersion: shipment.version,
  });
  assert.equal(
    (
      await checker.executeTool('remove_shipment_item', {
        itemId: item.id,
        expectedVersion: shipment.version,
      })
    ).ok,
    false,
  );
  await call(checker, 'remove_shipment_item', { itemId: item.id });
  await call(checker, 'add_shipment_item', { ...added, quantity: 2 });
  assert.equal((await checker.executeTool('add_shipment_item', added)).ok, false);
  await call(checker, 'update_shipment', { ...target, recipientName: 'Recipient' });
  for (const status of ['processing', 'ready_to_ship'])
    await call(checker, 'update_shipment', { ...target, status });
  assert.equal(
    (await call(checker, 'ship_shipment', { ...target, trackingNumber: 'S1' })).shipment.status,
    'shipped',
  );
  for (const status of ['in_transit', 'out_for_delivery'])
    await call(checker, 'update_shipment', { ...target, status });
  assert.equal((await call(checker, 'deliver_shipment', target)).shipment.status, 'delivered');
  assert.equal((await checker.executeTool('cancel_shipment', target)).ok, false);
  const extra = await call(checker, 'create_shipment', shipmentInputs);
  assert.equal(
    (await call(checker, 'cancel_shipment', { shipmentId: extra.shipment.id })).shipment.status,
    'cancelled',
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});
