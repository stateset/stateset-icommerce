import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sqliteExec, sqliteGet } from '../helpers/sqlite-process.js';
import { fixture, call } from '../helpers/kernel-workflow.js';

test('strict purchasing receives supplier quantities and stock in one transaction', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'suppliers.create',
    'procurement.create',
    'procurement.submit',
    'procurement.approve',
    'procurement.send',
    'procurement.cancel',
    'procurement.receive',
    'warehouse.create',
    'warehouse.location.create',
  ]);
  const { supplier } = await call(checker, 'create_supplier', {
    name: 'Supply Co',
    address: '1 Loading Dock',
  });
  assert.equal(supplier.address, '1 Loading Dock');
  const sku = 'PO-ATOMIC';
  const buy = async () =>
    (
      await call(checker, 'create_purchase_order', {
        supplierId: supplier.id,
        items: JSON.stringify([{ sku, name: 'Goods', quantity: 2, unitCostExact: '12.125' }]),
      })
    ).purchaseOrder;
  const draft = await buy();
  await call(checker, 'cancel_purchase_order', { purchaseOrderId: draft.id });
  const purchase = await buy();
  const target = { purchaseOrderId: purchase.id };
  assert.match(purchase.total, /^24\.25(?:0*)$/);
  await call(checker, 'submit_purchase_order', target);
  const approved = await call(checker, 'approve_purchase_order', {
    ...target,
    approvedBy: 'spoofed',
  });
  assert.equal(approved.purchaseOrder.approved_by, 'checker');
  await call(checker, 'send_purchase_order', target);
  const { warehouse } = await call(checker, 'create_warehouse', { name: 'Receiving', code: 'RCV' });
  const { location } = await call(checker, 'create_location', {
    warehouseId: warehouse.id,
    locationType: 'receiving',
  });
  const receive = {
    ...target,
    warehouseId: warehouse.id,
    receivingLocationId: location.id,
    items: [{ itemId: purchase.items[0].id, quantityReceivedExact: '0.875' }],
  };
  const key = { idempotencyKey: 'supplier-delivery-1' };
  const first = await checker.executeTool('receive_purchase_order', receive, key);
  assert.equal(first.ok, true, JSON.stringify(first));
  assert.equal(
    (await checker.executeTool('receive_purchase_order', receive, key)).result.receipt.receipt_id,
    first.result.receipt.receipt_id,
  );
  assert.equal((await commerce.inventory.getStock(sku)).totalOnHand, '0.875');
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict channels and price lists preserve channel locks and exact product prices', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'channels.create',
    'channels.update',
    'channels.delete',
    'channels.lock.set',
    'price_levels.create',
    'price_levels.update',
    'price_levels.delete',
    'price_levels.entry.set',
    'price_levels.entry.delete',
    'price_schedules.create',
    'price_schedules.update',
    'price_schedules.delete',
    'price_schedules.entry.set',
    'price_schedules.entry.delete',
  ]);
  const c = (n, p) => call(checker, n, p);
  const product = await commerce.products.create({ name: 'Priced goods' });
  const { channel } = await c('create_channel', { name: 'Retail', channelType: 'sales_channel' });
  const channelId = channel.id;
  await c('set_channel_lock', { channelId, locked: true });
  assert.equal(
    (await checker.executeTool('update_channel', { channelId, name: 'Blocked' })).ok,
    false,
  );
  await c('set_channel_lock', { channelId, locked: false });
  await c('update_channel', { channelId, status: 'paused' });
  await c('delete_channel', { channelId });
  for (const [noun, entity] of [
    ['price_level', 'priceLevel'],
    ['price_schedule', 'priceSchedule'],
  ]) {
    const created = (await c('create_' + noun, { name: 'Retail pricing', code: 'RETAIL' }))[entity];
    const target = { [entity + 'Id']: created.id };
    const changed = (await c('update_' + noun, { ...target, name: 'Dealer pricing' }))[entity];
    assert.equal(changed.name, 'Dealer pricing');
    const entryKey = { ...target, productId: product.id };
    const entry = (await c('set_' + noun + '_entry', { ...entryKey, price: '21.123456' })).entry;
    assert.equal(entry.price, '21.123456');
    await c('delete_' + noun + '_entry', entryKey);
    assert.equal((await c('list_' + noun + '_entries', target)).count, 0);
    await c('delete_' + noun, target);
  }
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict supplier and integration mapping batches preserve uniqueness and rollback', async (t) => {
  const { checker, commerce, dbPath } = await fixture(t, 'all', [
    'suppliers.create',
    'supplier_skus.create',
    'supplier_skus.update',
    'supplier_skus.delete',
    'supplier_skus.bulk_upsert',
    'integration_mappings.create',
    'integration_mappings.update',
    'integration_mappings.delete',
    'integration_mappings.bulk_upsert',
    'integration_field_mappings.create',
    'integration_field_mappings.update',
    'integration_field_mappings.delete',
    'integration_field_mappings.bulk_create',
    'integration_field_mappings.bulk_delete',
  ]);
  const c = (n, p) => call(checker, n, p);
  const { supplier } = await c('create_supplier', { name: 'SKU Vendor' });
  const { id: productId } = await commerce.products.create({ name: 'Supplier goods' });
  const { id, unit_cost } = (
    await c('create_supplier_sku', {
      supplierId: supplier.id,
      productId,
      sku: 'Vendor-1',
      unitCost: '11.125',
    })
  ).supplierSku;
  assert.equal(unit_cost, '11.125');
  await c('update_supplier_sku', { supplierSkuId: id, isPreferred: true });
  assert.equal(
    (
      await c('bulk_upsert_supplier_skus', {
        supplierId: supplier.id,
        items: [{ productId, sku: 'Vendor-2', unitCost: '13.625' }],
      })
    ).upserted,
    1,
  );
  await c('delete_supplier_sku', { supplierSkuId: id });
  const map = {
    integration: 'warehouse',
    mappingGroup: 'codes',
    fieldName: 'sku',
    externalValue: 'A',
    internalValue: 'sku-a',
  };
  const { mapping } = await c('create_integration_mapping', map);
  await c('update_integration_mapping', { id: mapping.id, internalValue: 'new-a' });
  assert.equal(
    (await c('bulk_upsert_integration_mappings', { items: [{ ...map, internalValue: 'updated' }] }))
      .affected,
    1,
  );
  await c('delete_integration_mapping', { id: mapping.id });
  const field = {
    integrationAccount: 'warehouse',
    mappingGroup: 'orders',
    sourceField: 'sku',
    destinationField: 'item',
  };
  const f = (await c('create_integration_field_mapping', field)).mapping;
  await c('update_integration_field_mapping', { id: f.id, transform: 'trim' });
  // An abort on the second insert must undo the preceding row and its domain event.
  sqliteExec(
    dbPath,
    "CREATE TRIGGER reject_bad_field BEFORE INSERT ON integration_field_mappings WHEN NEW.source_field='bad' BEGIN SELECT RAISE(ABORT,'test field refusal'); END;",
  );
  const fields = [
    { ...field, sourceField: 'qty' },
    { ...field, sourceField: 'bad' },
  ];
  assert.equal(
    (await checker.executeTool('bulk_create_integration_field_mappings', { items: fields })).ok,
    false,
  );
  assert.equal(
    sqliteGet(
      dbPath,
      "SELECT COUNT(*) AS n FROM integration_field_mappings WHERE source_field='qty'",
    ).n,
    0,
  );
  sqliteExec(dbPath, 'DROP TRIGGER reject_bad_field');
  assert.equal((await c('bulk_create_integration_field_mappings', { items: fields })).affected, 2);
  const { mappings } = await c('list_integration_field_mappings', {
    integrationAccount: 'warehouse',
  });
  await c('delete_integration_field_mapping', { id: f.id });
  assert.equal(
    (
      await c('bulk_delete_integration_field_mappings', {
        ids: mappings.filter((x) => x.id !== f.id).map((x) => x.id),
      })
    ).affected,
    2,
  );
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});

test('strict units preserve conversion dependencies and base selection', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'units.class.create',
    'units.class.delete',
    'units.unit.create',
    'units.unit.set_base',
    'units.unit.delete',
    'units.rule.create',
    'units.rule.delete',
  ]);
  const c = (n, p) => call(checker, n, p);
  const { unitClass } = await c('create_unit_class', { name: 'Mass' });
  const make = (name, abbreviation, factor) =>
    c('create_unit_of_measure', { name, abbreviation, factor, unitClassId: unitClass.id });
  const a = (await make('Kilogram', 'kg', '1')).unitOfMeasure;
  const b = (await make('Gram', 'g', '0.001')).unitOfMeasure;
  await c('set_base_unit_of_measure', { id: a.id });
  const { rule } = await c('create_unit_conversion_rule', {
    ruleType: 'SYSTEM',
    fromUomId: a.id,
    toUomId: b.id,
    factor: '1000',
  });
  assert.equal((await checker.executeTool('delete_unit_of_measure', { id: a.id })).ok, false);
  assert.equal((await checker.executeTool('delete_unit_class', { id: unitClass.id })).ok, false);
  await c('delete_unit_conversion_rule', { id: rule.id });
  await c('delete_unit_of_measure', { id: a.id });
  await c('delete_unit_of_measure', { id: b.id });
  await c('delete_unit_class', { id: unitClass.id });
  assert.equal(JSON.parse(await commerce.kernelAudit.verifyChain()).valid, true);
});
