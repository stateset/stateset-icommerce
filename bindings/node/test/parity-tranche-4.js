'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { Commerce } = require('../index.js');

test('tranche 4: warehouse (+35 methods -> 52/52)', async () => {
  const commerce = new Commerce(':memory:');

  // Warehouses: update + delete
  const wh = await commerce.warehouse.createWarehouse({
    code: 'WH-T4-MAIN',
    name: 'Main Distribution',
    warehouseType: 'distribution',
    timezone: 'UTC',
  });
  const whUpdated = await commerce.warehouse.updateWarehouse(wh.id, {
    name: 'Main Distribution West',
    warehouseType: 'third_party',
    timezone: 'America/Los_Angeles',
    address: {
      street1: '100 Logistics Way',
      city: 'Reno',
      state: 'NV',
      postalCode: '89501',
      country: 'US',
    },
  });
  assert.equal(whUpdated.name, 'Main Distribution West');
  assert.equal(whUpdated.warehouseType, 'ThirdParty');

  const whTmp = await commerce.warehouse.createWarehouse({
    code: 'WH-T4-TMP',
    name: 'Temporary Warehouse',
  });
  await commerce.warehouse.deleteWarehouse(whTmp.id);

  // Zones: create, get, getZones, update, delete
  const zone = await commerce.warehouse.createZone({
    warehouseId: wh.id,
    code: 'Z-COLD',
    name: 'Cold Storage',
    description: 'Chilled goods',
  });
  assert.equal((await commerce.warehouse.getZone(zone.id)).code, 'Z-COLD');
  const zones = await commerce.warehouse.getZones(wh.id);
  assert.ok(zones.some((z) => z.id === zone.id));
  const zoneUpdated = await commerce.warehouse.updateZone(zone.id, {
    name: 'Cold Storage A',
    description: 'Updated chilled goods',
  });
  assert.equal(zoneUpdated.name, 'Cold Storage A');
  const zoneTmp = await commerce.warehouse.createZone({
    warehouseId: wh.id,
    code: 'Z-TMP',
    name: 'Temp Zone',
  });
  await commerce.warehouse.deleteZone(zoneTmp.id);
  assert.equal(await commerce.warehouse.getZone(zoneTmp.id), null);

  // Locations: getByCode, update, delete, count, getForWarehouse, getReceivable, batch
  const locRecv = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'RECV-01',
    locationType: 'receiving',
    zone: 'Z-COLD',
    isReceivable: true,
    isPickable: false,
  });
  const locPick = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'PICK-01',
    locationType: 'pick',
    zone: 'Z-COLD',
    isPickable: true,
    isReceivable: true,
  });
  assert.equal((await commerce.warehouse.getLocationByCode(wh.id, 'RECV-01')).id, locRecv.id);

  const locPickUpdated = await commerce.warehouse.updateLocation(locPick.id, {
    aisle: 'A1',
    rack: 'R2',
    level: 'L1',
    maxWeightKg: '500.25',
    maxVolumeM3: '12.5',
    isPickable: true,
  });
  assert.equal(locPickUpdated.aisle, 'A1');

  const batchRes = await commerce.warehouse.createLocationsBatch([
    { warehouseId: wh.id, code: 'BULK-01', locationType: 'bulk' },
    { warehouseId: wh.id, code: 'BULK-02', locationType: 'bulk' },
  ]);
  assert.equal(batchRes.successCount, 2);
  assert.equal(batchRes.failureCount, 0);
  const batchFetched = await commerce.warehouse.getLocationsBatch(
    batchRes.succeeded.map((l) => l.id),
  );
  assert.equal(batchFetched.length, 2);

  assert.ok((await commerce.warehouse.countLocations({ warehouseId: wh.id })) >= 4);
  assert.ok((await commerce.warehouse.getLocationsForWarehouse(wh.id)).length >= 4);
  const receivables = await commerce.warehouse.getReceivableLocations(wh.id);
  assert.ok(receivables.some((l) => l.id === locRecv.id));

  await commerce.warehouse.deleteLocation(batchRes.succeeded[1].id);

  // Location Inventory + Movements
  const invAdj = await commerce.warehouse.adjustInventory({
    locationId: locRecv.id,
    sku: 'WMS-SKU-1',
    quantity: '50.5',
    reason: 'Initial receipt',
    performedBy: 'tester',
  });
  assert.equal(invAdj.quantityOnHand, '50.5');
  assert.equal((await commerce.warehouse.getLocationInventory(locRecv.id)).length, 1);
  assert.equal((await commerce.warehouse.getInventoryForSku(wh.id, 'WMS-SKU-1')).length, 1);
  assert.equal(
    (await commerce.warehouse.listLocationInventory({ warehouseId: wh.id, sku: 'WMS-SKU-1' }))
      .length,
    1,
  );
  assert.equal(await commerce.warehouse.getTotalOnHand(wh.id, 'WMS-SKU-1'), '50.5');

  const mv = await commerce.warehouse.moveInventory({
    fromLocationId: locRecv.id,
    toLocationId: locPick.id,
    sku: 'WMS-SKU-1',
    quantity: '20.5',
    reason: 'Put-away to pick face',
    performedBy: 'tester',
  });
  assert.equal(mv.quantity, '20.5');
  assert.ok((await commerce.warehouse.getMovements({ warehouseId: wh.id, sku: 'WMS-SKU-1' })).length >= 2);
  assert.ok((await commerce.warehouse.countMovements({ warehouseId: wh.id })) >= 2);

  // Bins: CRUD, levels, adjust, move, reconcile
  const bin1 = await commerce.warehouse.createBin({
    warehouseId: wh.id,
    code: 'BIN-A1',
    zone: 'Z-COLD',
    binType: 'pick',
    capacity: '100',
  });
  const bin2 = await commerce.warehouse.createBin({
    warehouseId: wh.id,
    code: 'BIN-A2',
    zone: 'Z-COLD',
    binType: 'bulk',
    capacity: '200',
  });
  const binTmp = await commerce.warehouse.createBin({
    warehouseId: wh.id,
    code: 'BIN-TMP',
    binType: 'staging',
  });
  assert.equal((await commerce.warehouse.getBin(bin1.id)).code, 'BIN-A1');
  assert.equal((await commerce.warehouse.getBinByCode(wh.id, 'BIN-A1')).id, bin1.id);

  const bin1Updated = await commerce.warehouse.updateBin(bin1.id, {
    shelf: 'S1',
    position: 'P1',
    capacity: '150',
  });
  assert.equal(bin1Updated.capacity, '150');
  const bin1Cleared = await commerce.warehouse.updateBin(bin1.id, { clearCapacity: true });
  assert.equal(bin1Cleared.capacity, undefined);

  assert.ok((await commerce.warehouse.listBins({ warehouseId: wh.id })).length >= 3);
  assert.ok((await commerce.warehouse.countBins({ warehouseId: wh.id })) >= 3);
  await commerce.warehouse.deleteBin(binTmp.id);

  const lvl1 = await commerce.warehouse.adjustBinLevel({
    binId: bin1.id,
    sku: 'WMS-SKU-1',
    quantity: '50.5',
    reason: 'Bin stock load',
  });
  assert.equal(lvl1.quantityOnHand, '50.5');
  assert.equal((await commerce.warehouse.getBinLevels(bin1.id)).length, 1);

  const binMove = await commerce.warehouse.moveBetweenBins({
    fromBinId: bin1.id,
    toBinId: bin2.id,
    sku: 'WMS-SKU-1',
    quantity: '10.5',
    reason: 'Rebalance bins',
  });
  assert.equal(binMove.quantity, '10.5');
  assert.ok((await commerce.warehouse.getBinLevelsForSku(wh.id, 'WMS-SKU-1')).length >= 2);

  const recon = await commerce.warehouse.reconcileBins(wh.id, 'WMS-SKU-1');
  assert.equal(recon.warehouseId, wh.id);
  assert.equal(recon.sku, 'WMS-SKU-1');
});

test('tranche 4: fulfillment (+32 methods -> 46/46)', async () => {
  const commerce = new Commerce(':memory:');

  const customer = await commerce.customers.create({
    email: 'fulfill-t4@example.com',
    firstName: 'Ada',
    lastName: 'Lovelace',
  });
  const product = await commerce.products.create({
    name: 'Widget T4',
    variants: [{ sku: 'FUL-SKU-1', price: 25.0 }],
  });
  await commerce.products.activate(product.id);
  const wh = await commerce.warehouse.createWarehouse({
    code: 'WH-FUL-T4',
    name: 'Fulfillment Center',
  });
  const locPick = await commerce.warehouse.createLocation({
    warehouseId: wh.id,
    code: 'PICK-F1',
    locationType: 'pick',
    isPickable: true,
  });
  await commerce.warehouse.adjustInventory({
    locationId: locPick.id,
    sku: 'FUL-SKU-1',
    quantity: '100',
    reason: 'Seed pick face',
  });

  const order1 = await commerce.orders.create({
    customerId: customer.id,
    items: [
      {
        productId: product.id,
        sku: 'FUL-SKU-1',
        name: 'Widget T4',
        quantity: 2,
        unitPrice: 25.0,
      },
    ],
    currency: 'USD',
  });
  const order2 = await commerce.orders.create({
    customerId: customer.id,
    items: [
      {
        productId: product.id,
        sku: 'FUL-SKU-1',
        name: 'Widget T4',
        quantity: 2,
        unitPrice: 25.0,
      },
    ],
    currency: 'USD',
  });

  // Waves: getWaveByNumber, getWaveOrders, createWavesBatch
  const wave1 = await commerce.fulfillment.createWave({
    warehouseId: wh.id,
    orderIds: [order1.id],
    priority: 1,
    createdBy: 'ops',
  });
  assert.equal((await commerce.fulfillment.getWaveByNumber(wave1.waveNumber)).id, wave1.id);
  const waveOrders = await commerce.fulfillment.getWaveOrders(wave1.id);
  assert.deepEqual(waveOrders, [order1.id]);

  const waveBatch = await commerce.fulfillment.createWavesBatch([
    { warehouseId: wh.id, orderIds: [order2.id], priority: 2 },
  ]);
  assert.equal(waveBatch.successCount, 1);

  // Picks: createPicksForOrder, getPicksForOrder, getPicksForWave, getPicksBatch, countPicks, createPick, completePick, reportShort
  const orderPicks = await commerce.fulfillment.createPicksForOrder(order1.id, wh.id);
  assert.ok(orderPicks.length >= 1);
  assert.ok((await commerce.fulfillment.getPicksForOrder(order1.id)).length >= 1);

  // Over-picking an already fully-picked order line is rejected.
  await assert.rejects(
    commerce.fulfillment.createPick({
      waveId: wave1.id,
      orderId: order1.id,
      orderItemId: order1.items[0].id,
      warehouseId: wh.id,
      sku: 'FUL-SKU-1',
      sourceLocationId: locPick.id,
      quantityRequested: '2',
    }),
    /exceeds remaining unpicked/,
  );

  const manualPick = await commerce.fulfillment.createPick({
    waveId: wave1.id,
    orderId: order2.id,
    orderItemId: order2.items[0].id,
    warehouseId: wh.id,
    sku: 'FUL-SKU-1',
    sourceLocationId: locPick.id,
    quantityRequested: '2',
  });
  assert.ok((await commerce.fulfillment.getPicksForWave(wave1.id)).some((p) => p.id === manualPick.id));
  const fetchedPicks = await commerce.fulfillment.getPicksBatch([orderPicks[0].id, manualPick.id]);
  assert.equal(fetchedPicks.length, 2);
  assert.ok((await commerce.fulfillment.countPicks({ warehouseId: wh.id })) >= 2);

  await commerce.fulfillment.assignPick(orderPicks[0].id, 'picker-1');
  await commerce.fulfillment.startPick(orderPicks[0].id);
  const completedPick = await commerce.fulfillment.completePick({
    pickId: orderPicks[0].id,
    quantityPicked: '2',
    completedBy: 'picker-1',
  });
  assert.equal(completedPick.status, 'Completed');

  await commerce.fulfillment.assignPick(manualPick.id, 'picker-2');
  await commerce.fulfillment.startPick(manualPick.id);
  const shortPick = await commerce.fulfillment.reportShort(manualPick.id, '1', 'Damaged unit');
  assert.equal(shortPick.status, 'Short');

  // Packs + Cartons
  const pack = await commerce.fulfillment.createPack({
    orderId: order1.id,
    notes: 'Fragile items',
  });
  assert.equal((await commerce.fulfillment.getPack(pack.id)).id, pack.id);
  assert.ok((await commerce.fulfillment.listPacks({ orderId: order1.id })).length >= 1);
  assert.ok((await commerce.fulfillment.countPacks({ orderId: order1.id })) >= 1);

  const assignedPack = await commerce.fulfillment.assignPack(pack.id, 'packer-1');
  assert.equal(assignedPack.assignedTo, 'packer-1');
  const startedPack = await commerce.fulfillment.startPack(pack.id);
  assert.equal(startedPack.status, 'in_progress');

  const carton = await commerce.fulfillment.addCarton({
    packTaskId: pack.id,
    packageType: 'box',
    weightKg: '1.25',
    lengthCm: '20',
    widthCm: '15',
    heightCm: '10',
  });
  assert.equal(carton.weightKg, '1.25');
  const cartonItem = await commerce.fulfillment.addCartonItem({
    cartonId: carton.id,
    sku: 'FUL-SKU-1',
    quantity: '2',
  });
  assert.equal(cartonItem.quantity, '2');
  assert.equal((await commerce.fulfillment.getCartons(pack.id)).length, 1);
  assert.equal((await commerce.fulfillment.getCartonItems(carton.id)).length, 1);

  const labeledCarton = await commerce.fulfillment.markLabelPrinted(carton.id);
  assert.equal(labeledCarton.labelPrinted, true);
  const completedPack = await commerce.fulfillment.completePack(pack.id);
  assert.equal(completedPack.status, 'completed');

  const pack2 = await commerce.fulfillment.createPack({ orderId: order2.id });
  const cancelledPack = await commerce.fulfillment.cancelPack(pack2.id);
  assert.equal(cancelledPack.status, 'cancelled');

  // Ships
  const shipment1 = await commerce.shipments.create({
    orderId: order1.id,
    recipientName: 'Ada Lovelace',
    shippingAddress: '10 Downing St',
    carrier: 'ups',
  });
  const ship = await commerce.fulfillment.createShip({
    orderId: order1.id,
    shipmentId: shipment1.id,
    packTaskId: pack.id,
    carrier: 'UPS',
    serviceLevel: 'Ground',
  });
  assert.equal((await commerce.fulfillment.getShip(ship.id)).id, ship.id);
  assert.ok((await commerce.fulfillment.listShips({ orderId: order1.id })).length >= 1);
  assert.ok((await commerce.fulfillment.countShips({ orderId: order1.id })) >= 1);

  const assignedShip = await commerce.fulfillment.assignShip(ship.id, 'shipper-1');
  assert.equal(assignedShip.assignedTo, 'shipper-1');
  const printedShip = await commerce.fulfillment.printLabel(
    ship.id,
    'https://labels.example.test/1z999.pdf',
  );
  assert.equal(printedShip.status, 'label_printed');
  const completedShip = await commerce.fulfillment.completeShip({
    shipTaskId: ship.id,
    trackingNumber: '1Z999AA10123456784',
    shippingCost: '12.45',
    shippedBy: 'shipper-1',
  });
  assert.equal(completedShip.status, 'shipped');
  assert.equal(completedShip.shippingCost, '12.45');

  const shipment2 = await commerce.shipments.create({
    orderId: order2.id,
    recipientName: 'Ada Lovelace',
    shippingAddress: '10 Downing St',
    carrier: 'fedex',
  });
  const ship2 = await commerce.fulfillment.createShip({
    orderId: order2.id,
    shipmentId: shipment2.id,
    packTaskId: pack2.id,
    carrier: 'FedEx',
  });
  const cancelledShip = await commerce.fulfillment.cancelShip(ship2.id);
  assert.equal(cancelledShip.status, 'cancelled');
});

test('tranche 4: quality (+16), work_orders (+15), warranties (+16)', async () => {
  const commerce = new Commerce(':memory:');

  const customer1 = await commerce.customers.create({
    email: 'qww-1@example.com',
    firstName: 'Grace',
    lastName: 'Hopper',
  });
  const customer2 = await commerce.customers.create({
    email: 'qww-2@example.com',
    firstName: 'Alan',
    lastName: 'Turing',
  });
  const product = await commerce.products.create({
    name: 'Precision Module',
    variants: [{ sku: 'QWW-SKU-1', price: 199.0 }],
  });
  await commerce.products.activate(product.id);
  const order = await commerce.orders.create({
    customerId: customer1.id,
    items: [
      {
        productId: product.id,
        sku: 'QWW-SKU-1',
        name: 'Precision Module',
        quantity: 1,
        unitPrice: 199.0,
      },
    ],
    currency: 'USD',
  });

  // ---- Quality (+16) ----
  const defect = await commerce.quality.createDefectCode({
    code: 'DEF-SCRATCH',
    name: 'Surface Scratch',
    description: 'Cosmetic scratch > 2mm',
    category: 'cosmetic',
    severity: 'minor',
  });
  assert.equal((await commerce.quality.getDefectCode('DEF-SCRATCH')).id, defect.id);
  assert.ok((await commerce.quality.listDefectCodes('cosmetic')).some((d) => d.id === defect.id));
  await commerce.quality.deactivateDefectCode(defect.id);

  const insp = await commerce.quality.createInspection({
    inspectionType: 'incoming',
    referenceType: 'order',
    referenceId: order.id,
    assignedTo: 'qa-1',
    items: [{ sku: 'QWW-SKU-1', quantityToInspectExact: '10' }],
  });
  assert.equal((await commerce.quality.getInspectionByNumber(insp.inspectionNumber)).id, insp.id);
  assert.ok((await commerce.quality.countInspections()) >= 1);
  assert.ok((await commerce.quality.getPendingInspections()).some((i) => i.id === insp.id));

  const inspUpdated = await commerce.quality.updateInspection(insp.id, {
    inspectorId: 'qa-2',
    notes: 'Reassigned to QA lead',
  });
  assert.equal(inspUpdated.id, insp.id);

  await commerce.quality.startInspection(insp.id);
  const items = await commerce.quality.getInspectionItems(insp.id);
  assert.equal(items.length, 1);
  const recorded = await commerce.quality.recordInspectionResult({
    itemId: items[0].id,
    quantityPassed: '9',
    quantityFailed: '1',
    result: 'conditional_pass',
    defectCodes: ['DEF-SCRATCH'],
    measurements: JSON.stringify({ toleranceMm: 0.05 }),
    notes: 'Minor cosmetic flaw on 1 unit',
  });
  assert.equal(recorded.quantityPassedExact, '9');
  assert.equal(recorded.quantityFailedExact, '1');
  await commerce.quality.completeInspection(insp.id);

  const inspTmp = await commerce.quality.createInspection({
    inspectionType: 'random',
    referenceType: 'order',
    referenceId: order.id,
  });
  await commerce.quality.deleteInspection(inspTmp.id);
  assert.equal(await commerce.quality.getInspection(inspTmp.id), null);

  const ncr = await commerce.quality.createNcr({
    source: 'inspection',
    severity: 'minor',
    sku: 'QWW-SKU-1',
    quantityAffected: 1,
    description: 'Scratch found',
  });
  assert.equal((await commerce.quality.getNcrByNumber(ncr.ncrNumber)).id, ncr.id);
  assert.ok((await commerce.quality.countNcrs()) >= 1);
  assert.ok((await commerce.quality.getOpenNcrs()).some((n) => n.id === ncr.id));
  const cancelledNcr = await commerce.quality.cancelNcr(ncr.id);
  assert.equal(cancelledNcr.status, 'Cancelled');

  await commerce.quality.createHold({
    sku: 'QWW-SKU-1',
    lotNumber: 'LOT-QWW-1',
    quantityHeld: 5,
    reason: 'Inspection review',
    holdType: 'quality_inspection',
    placedBy: 'qa-2',
  });
  assert.ok((await commerce.quality.getActiveHoldsForSku('QWW-SKU-1')).length >= 1);
  assert.ok((await commerce.quality.getActiveHoldsForLot('LOT-QWW-1')).length >= 1);

  // ---- Work Orders (+15) ----
  const whWo = await commerce.warehouse.createWarehouse({
    code: 'WH-WO-T4',
    name: 'Factory Floor',
  });
  const locSrc = await commerce.warehouse.createLocation({
    warehouseId: whWo.id,
    code: 'SRC-01',
    locationType: 'bulk',
    isPickable: true,
    isReceivable: true,
  });
  const locOut = await commerce.warehouse.createLocation({
    warehouseId: whWo.id,
    code: 'OUT-01',
    locationType: 'bulk',
    isPickable: true,
    isReceivable: true,
  });
  await commerce.inventory.createItem({
    sku: 'COMP-RES-1',
    name: 'Resistor 10k',
    initialQuantity: 100,
  });
  await commerce.inventory.createItem({
    sku: 'COMP-CAP-1',
    name: 'Capacitor 10uF',
    initialQuantity: 100,
  });
  await commerce.inventory.createItem({
    sku: 'QWW-SKU-1',
    name: 'Precision Module',
    initialQuantity: 0,
  });
  await commerce.warehouse.adjustInventory({
    locationId: locSrc.id,
    sku: 'COMP-RES-1',
    quantity: '100',
    reason: 'Factory raw material seed',
  });
  await commerce.warehouse.adjustInventory({
    locationId: locSrc.id,
    sku: 'COMP-CAP-1',
    quantity: '100',
    reason: 'Factory raw material seed',
  });

  const bom = await commerce.bom.create({
    productId: product.id,
    name: 'Precision Module BOM',
  });
  await commerce.bom.addComponent(bom.id, {
    componentSku: 'COMP-RES-1',
    name: 'Resistor 10k',
    quantity: 4,
  });
  await commerce.bom.activate(bom.id);
  const wo = await commerce.workOrders.create({
    productId: product.id,
    bomId: bom.id,
    quantityToBuildExact: '10',
    priority: 'high',
    stock: {
      sourceLocationId: locSrc.id,
      outputLocationId: locOut.id,
      outputSku: 'QWW-SKU-1',
    },
  });
  assert.equal((await commerce.workOrders.getByNumber(wo.workOrderNumber)).id, wo.id);
  assert.ok((await commerce.workOrders.forProduct(product.id)).some((w) => w.id === wo.id));
  assert.ok((await commerce.workOrders.forBom(bom.id)).some((w) => w.id === wo.id));

  const mat = await commerce.workOrders.addMaterial(wo.id, {
    componentSku: 'COMP-CAP-1',
    componentName: 'Capacitor 10uF',
    quantity: '20',
  });
  assert.equal(mat.reservedQuantity, '20');

  await commerce.workOrders.start(wo.id);
  const heldWo = await commerce.workOrders.hold(wo.id);
  assert.equal(heldWo.status, 'on_hold');
  const resumedWo = await commerce.workOrders.resume(wo.id);
  assert.equal(resumedWo.status, 'in_progress');

  const task1 = await commerce.workOrders.addTask(wo.id, {
    sequence: 1,
    taskName: 'Assemble PCB',
    estimatedHours: '2.5',
  });
  const task2 = await commerce.workOrders.addTask(wo.id, {
    sequence: 2,
    taskName: 'Temp QA step',
  });
  assert.equal((await commerce.workOrders.getTasks(wo.id)).length, 2);
  const task1Updated = await commerce.workOrders.updateTask(task1.id, {
    notes: 'Use lead-free solder',
  });
  assert.equal(task1Updated.notes, 'Use lead-free solder');
  const task1Started = await commerce.workOrders.startTask(task1.id);
  assert.equal(task1Started.status, 'in_progress');
  const task1Done = await commerce.workOrders.completeTask(task1.id, '2.25');
  assert.equal(task1Done.status, 'completed');
  assert.equal(task1Done.actualHours, '2.25');
  await commerce.workOrders.removeTask(task2.id);
  assert.equal((await commerce.workOrders.getTasks(wo.id)).length, 1);

  const consumed = await commerce.workOrders.consumeMaterial(mat.id, '15.5');
  assert.equal(consumed.consumedQuantity, '15.5');
  assert.ok((await commerce.workOrders.getMaterials(wo.id)).some((m) => m.id === mat.id));

  const woTmp = await commerce.workOrders.create({
    productId: product.id,
    quantityToBuildExact: '1',
  });
  await commerce.workOrders.delete(woTmp.id);
  assert.equal((await commerce.workOrders.get(woTmp.id)).status, 'cancelled');

  // ---- Warranties (+16) ----
  const war1 = await commerce.warranties.create({
    customerId: customer1.id,
    productId: product.id,
    orderId: order.id,
    warrantyType: 'extended',
    durationMonths: 24,
    serialNumber: 'SN-WAR-T4-001',
  });
  assert.equal((await commerce.warranties.getByNumber(war1.warrantyNumber)).id, war1.id);
  assert.equal((await commerce.warranties.getBySerial('SN-WAR-T4-001')).id, war1.id);
  assert.ok((await commerce.warranties.forCustomer(customer1.id)).some((w) => w.id === war1.id));
  assert.ok((await commerce.warranties.forOrder(order.id)).some((w) => w.id === war1.id));
  assert.equal(await commerce.warranties.isValid(war1.id), true);

  const war1Updated = await commerce.warranties.update(war1.id, {
    coverageDescription: 'Full parts and labor',
    notes: 'Verified receipt',
  });
  assert.equal(war1Updated.id, war1.id);

  const claim = await commerce.warranties.createClaim({
    warrantyId: war1.id,
    issueDescription: 'Power unit humming',
    contactEmail: 'qww-1@example.com',
  });
  assert.equal((await commerce.warranties.getClaim(claim.id)).id, claim.id);
  assert.equal((await commerce.warranties.getClaimByNumber(claim.claimNumber)).id, claim.id);
  const claimUpdated = await commerce.warranties.updateClaim(claim.id, {
    status: 'under_review',
    repairCost: '45.00',
    internalNotes: 'Bench diagnosis started',
  });
  assert.equal(claimUpdated.status, 'under_review');
  assert.equal((await commerce.warranties.getClaims(war1.id)).length, 1);
  assert.ok((await commerce.warranties.listClaims({ warrantyId: war1.id })).length >= 1);
  assert.ok((await commerce.warranties.countClaims({ warrantyId: war1.id })) >= 1);
  const claimCancelled = await commerce.warranties.cancelClaim(claim.id);
  assert.equal(claimCancelled.status, 'cancelled');

  const transferred = await commerce.warranties.transfer(war1.id, customer2.id);
  assert.equal(transferred.customerId, customer2.id);

  const war2 = await commerce.warranties.create({
    customerId: customer1.id,
    durationMonths: 12,
  });
  const expired = await commerce.warranties.expire(war2.id);
  assert.equal(expired.status, 'expired');
  assert.equal(await commerce.warranties.isValid(war2.id), false);

  const war3 = await commerce.warranties.create({
    customerId: customer1.id,
    durationMonths: 12,
  });
  const voided = await commerce.warranties.void(war3.id);
  assert.equal(voided.status, 'voided');
  assert.equal(await commerce.warranties.isValid(war3.id), false);
});
