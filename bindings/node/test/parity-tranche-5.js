const assert = require('node:assert/strict');
const { createHash, generateKeyPairSync, randomUUID, sign } = require('node:crypto');
const { test } = require('node:test');
const { Commerce, vesX402ComputeSigningHash } = require('../index.js');

function u64be(n) {
  const b = Buffer.alloc(8);
  b.writeBigUInt64BE(BigInt(n));
  return b;
}

function computeX402BatchLeafHash(intent, signingHashBuf, rawSig) {
  const h = createHash('sha256');
  h.update(Buffer.from(intent.id.replace(/-/g, ''), 'hex'));
  h.update(u64be(intent.sequenceNumber));
  h.update(intent.payerAddress);
  h.update(intent.payeeAddress);
  h.update(u64be(intent.amount));
  h.update(intent.asset.toLowerCase());
  h.update(intent.network);
  h.update(u64be(intent.chainId));
  h.update(u64be(intent.nonce));
  h.update(u64be(intent.validUntil));
  h.update(signingHashBuf);
  h.update('ed25519');
  h.update(Buffer.from([1]));
  h.update(u64be(rawSig.length));
  h.update(rawSig);
  h.update(Buffer.from([0]));
  return '0x' + h.digest('hex');
}

test('tranche 5: lots full lifecycle, genealogy, certificates, reservations, and batches', async () => {
  const commerce = new Commerce(':memory:');
  try {
    const whA = await commerce.warehouse.createWarehouse({
      code: 'WH-LOT-A',
      name: 'Lot Warehouse A',
      warehouseType: 'distribution',
    });
    const whB = await commerce.warehouse.createWarehouse({
      code: 'WH-LOT-B',
      name: 'Lot Warehouse B',
      warehouseType: 'distribution',
    });

    const futureExp = new Date(Date.now() + 90 * 86400 * 1000).toISOString();
    const pastExp = new Date(Date.now() - 86400 * 1000).toISOString();

    const lot = await commerce.lots.create({
      lotNumber: 'LOT-T5-001',
      sku: 'SKU-LOT-5',
      quantityProduced: 100,
      expirationDate: futureExp,
      costPerUnit: '12.50',
      initialLocationId: whA.id,
      notes: 'initial batch',
    });
    assert.equal(lot.lotNumber, 'LOT-T5-001');

    const updated = await commerce.lots.update(lot.id, {
      notes: 'updated notes',
      costPerUnit: '13.25',
      attributes: JSON.stringify({ grade: 'A' }),
    });
    assert.equal(updated.id, lot.id);

    const adjTx = await commerce.lots.adjust({
      lotId: lot.id,
      quantityChange: '20.5',
      reason: 'recount surplus',
      locationId: whA.id,
      performedBy: 'qa-bot',
    });
    assert.equal(adjTx.quantity, '20.5');

    const refOrder = randomUUID();
    const consTx = await commerce.lots.consume({
      lotId: lot.id,
      quantity: '5.5',
      referenceType: 'order',
      referenceId: refOrder,
      locationId: whA.id,
      performedBy: 'packer',
    });
    assert.equal(consTx.referenceId, refOrder);

    // Reserve + release
    const res1 = await commerce.lots.reserve({
      lotId: lot.id,
      quantity: '10',
      referenceType: 'order',
      referenceId: randomUUID(),
      expiresInSeconds: 3600,
    });
    assert.ok(res1);
    await commerce.lots.releaseReservation(res1);

    // Reserve + confirm
    const res2 = await commerce.lots.reserve({
      lotId: lot.id,
      quantity: '5',
      referenceType: 'order',
      referenceId: randomUUID(),
    });
    const confirmTx = await commerce.lots.confirmReservation(res2);
    assert.equal(confirmTx.lotId, lot.id);

    // Expired reservation sweep
    await commerce.lots.reserve({
      lotId: lot.id,
      quantity: '2',
      referenceType: 'order',
      referenceId: randomUUID(),
      expiresInSeconds: -60,
    });
    const releasedCount = await commerce.lots.releaseExpiredReservations();
    assert.ok(releasedCount >= 1);

    // Transfer between warehouses + location queries
    const transferTx = await commerce.lots.transfer({
      lotId: lot.id,
      quantity: '15',
      fromLocationId: whA.id,
      toLocationId: whB.id,
      reason: 'rebalance',
    });
    assert.equal(transferTx.toLocationId, whB.id);

    const locs = await commerce.lots.getLocations(lot.id);
    assert.ok(locs.length >= 2);
    const qtyB = await commerce.lots.getQuantityAtLocation(lot.id, whB.id);
    assert.equal(qtyB, '15');

    // Split + genealogy + trace
    const child = await commerce.lots.split({
      lotId: lot.id,
      quantity: '10',
      newLotNumber: 'LOT-T5-CHILD',
      reason: 'sample split',
    });
    assert.equal(child.lotNumber, 'LOT-T5-CHILD');

    const parents = await commerce.lots.getParents(child.id);
    assert.equal(parents.length, 1);
    assert.equal(parents[0].parentLotId, lot.id);

    const children = await commerce.lots.getChildren(lot.id);
    assert.ok(children.some((g) => g.childLotId === child.id));

    const traced = await commerce.lots.trace(child.id);
    assert.equal(traced.lot.id, child.id);

    // Merge two lots
    const srcA = await commerce.lots.create({
      lotNumber: 'LOT-M-A',
      sku: 'SKU-MERGE',
      quantityProduced: 12,
      initialLocationId: whA.id,
    });
    const srcB = await commerce.lots.create({
      lotNumber: 'LOT-M-B',
      sku: 'SKU-MERGE',
      quantityProduced: 8,
      initialLocationId: whA.id,
    });
    const merged = await commerce.lots.merge({
      sourceLotIds: [srcA.id, srcB.id],
      targetLotNumber: 'LOT-M-TARGET',
      reason: 'consolidate',
    });
    assert.equal(merged.lotNumber, 'LOT-M-TARGET');
    assert.equal(merged.quantityProduced, 20);

    // Certificates
    const cert = await commerce.lots.addCertificate({
      lotId: lot.id,
      certificateType: 'coa',
      certificateNumber: 'COA-999',
      issuedBy: 'Lab Corp',
      notes: 'passed',
    });
    assert.equal(cert.certificateNumber, 'COA-999');
    const certs = await commerce.lots.getCertificates(lot.id);
    assert.equal(certs.length, 1);
    await commerce.lots.deleteCertificate(cert.id);
    assert.equal((await commerce.lots.getCertificates(lot.id)).length, 0);

    // Transactions
    const txs = await commerce.lots.getTransactions(lot.id, 50);
    assert.ok(txs.length >= 3);

    // Expire lots
    await commerce.lots.create({
      lotNumber: 'LOT-OLD',
      sku: 'SKU-OLD',
      quantityProduced: 5,
      expirationDate: pastExp,
    });
    const expiredCount = await commerce.lots.expireLots();
    assert.ok(expiredCount >= 1);

    // Batch create & get + delete
    const batch = await commerce.lots.createBatch([
      { lotNumber: 'LOT-BATCH-1', sku: 'SKU-B', quantityProduced: 10 },
      { lotNumber: 'LOT-BATCH-2', sku: 'SKU-B', quantityProduced: 20 },
    ]);
    assert.equal(batch.successCount, 2);
    const fetched = await commerce.lots.getBatch(batch.succeeded.map((l) => l.id));
    assert.equal(fetched.length, 2);

    await commerce.lots.delete(batch.succeeded[1].id);
    assert.equal(await commerce.lots.get(batch.succeeded[1].id), null);
  } finally {
    await commerce.close();
  }
});

test('tranche 5: serials full lifecycle, reservations, history, lookup, validation, and batches', async () => {
  const commerce = new Commerce(':memory:');
  try {
    const wh = await commerce.warehouse.createWarehouse({
      code: 'WH-SER',
      name: 'Serial Warehouse',
      warehouseType: 'distribution',
    });
    const loc1 = await commerce.warehouse.createLocation({
      warehouseId: wh.id,
      code: 'S-01',
      locationType: 'pick',
    });
    const loc2 = await commerce.warehouse.createLocation({
      warehouseId: wh.id,
      code: 'S-02',
      locationType: 'bulk',
    });
    const customer = await commerce.customers.create({
      email: 'serial-owner@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    const lot = await commerce.lots.create({
      lotNumber: 'LOT-SER-1',
      sku: 'SKU-SER-5',
      quantityProduced: 10,
    });

    const sn = await commerce.serials.create({
      serial: 'SN-T5-001',
      sku: 'SKU-SER-5',
      lotId: lot.id,
      lotNumber: lot.lotNumber,
      locationId: loc1.id,
      notes: 'unit 1',
    });
    assert.equal(sn.lotId, lot.id);

    const bulk = await commerce.serials.createBulk({
      sku: 'SKU-SER-5',
      quantity: 3,
      prefix: 'BLK-',
      lotId: lot.id,
      lotNumber: lot.lotNumber,
      locationId: loc1.id,
    });
    assert.equal(bulk.length, 3);

    const upd = await commerce.serials.update(sn.id, {
      notes: 'inspected',
      locationId: loc1.id,
    });
    assert.equal(upd.id, sn.id);

    // Change status (valid transition Available -> InService -> Available) + activate
    const inSvc = await commerce.serials.changeStatus({
      serialId: sn.id,
      newStatus: 'in_service',
      notes: 'calibration',
    });
    assert.equal(inSvc.status, 'InService');
    const backAvail = await commerce.serials.changeStatus({
      serialId: sn.id,
      newStatus: 'available',
      notes: 'calibration complete',
    });
    assert.equal(backAvail.status, 'Available');
    const activated = await commerce.serials.activate(sn.id);
    assert.equal(activated.status, 'Available');

    // Lot-level quarantine / release
    const qCount = await commerce.serials.quarantineForLot(lot.id, 'batch hold');
    assert.ok(qCount >= 4);
    const rqCount = await commerce.serials.releaseQuarantineForLot(lot.id);
    assert.ok(rqCount >= 4);

    // Individual quarantine + releaseQuarantine
    const qOne = await commerce.serials.quarantine(sn.id, 'check');
    assert.equal(qOne.status, 'Quarantined');
    const relOne = await commerce.serials.releaseQuarantine(sn.id);
    assert.equal(relOne.status, 'Available');

    // Reservations: reserve, getReservation, releaseReservation, confirmReservation, releaseExpiredReservations
    const res1 = await commerce.serials.reserve({
      serialId: sn.id,
      referenceType: 'order',
      referenceId: randomUUID(),
      reservedBy: 'agent',
      expiresInSeconds: 600,
    });
    const gotRes = await commerce.serials.getReservation(res1.id);
    assert.equal(gotRes.id, res1.id);
    await commerce.serials.releaseReservation(res1.id);

    const res2 = await commerce.serials.reserve({
      serialId: bulk[0].id,
      referenceType: 'order',
      referenceId: randomUUID(),
      expiresInSeconds: -60,
    });
    assert.ok(res2.id);
    const expReleased = await commerce.serials.releaseExpiredReservations();
    assert.ok(expReleased >= 1);

    const res3 = await commerce.serials.reserve({
      serialId: bulk[1].id,
      referenceType: 'order',
      referenceId: randomUUID(),
    });
    await commerce.serials.confirmReservation(res3.id);

    // Move serial + canShip + validate + lookup + history
    const moved = await commerce.serials.moveSerial({
      serialId: sn.id,
      toLocationId: loc2.id,
      performedBy: 'forklift',
      notes: 'moved to bulk',
    });
    assert.equal(moved.locationId, loc2.id);
    assert.equal(await commerce.serials.canShip(sn.serial), true);

    const valid = await commerce.serials.validate(sn.serial);
    assert.equal(valid.isValid, true);
    assert.equal(valid.serialId, sn.id);

    const lookedUp = await commerce.serials.lookup(sn.serial);
    assert.ok(lookedUp);
    assert.equal(lookedUp.serial.id, sn.id);
    assert.equal(lookedUp.lot.id, lot.id);

    // Mark shipped, mark returned, restock, transfer ownership, getForLot, getForCustomer
    const shipped = await commerce.serials.markShipped(sn.id, randomUUID());
    assert.equal(shipped.status, 'Shipped');

    const returned = await commerce.serials.markReturned(sn.id, randomUUID());
    assert.equal(returned.status, 'Returned');

    await commerce.serials.changeStatus({
      serialId: sn.id,
      newStatus: 'available',
      notes: 'restocked after return',
    });

    const owned = await commerce.serials.transferOwnership({
      serialId: sn.id,
      newOwnerId: customer.id,
      newOwnerType: 'customer',
      notes: 'transferred',
    });
    assert.equal(owned.ownerId, customer.id);

    const forLot = await commerce.serials.getForLot(lot.id);
    assert.ok(forLot.length >= 4);
    const forCust = await commerce.serials.getForCustomer(customer.id);
    assert.ok(forCust.some((s) => s.id === sn.id));

    const history = await commerce.serials.getHistory(sn.id, { limit: 20 });
    assert.ok(history.length >= 3);

    // Batch create / get / getBySerial + scrap + delete
    const batchRes = await commerce.serials.createBatch([
      { sku: 'SKU-SER-B', serial: 'SN-BATCH-1' },
      { sku: 'SKU-SER-B', serial: 'SN-BATCH-2' },
    ]);
    assert.equal(batchRes.successCount, 2);
    const gotBatch = await commerce.serials.getBatch(batchRes.succeeded.map((s) => s.id));
    assert.equal(gotBatch.length, 2);
    const gotByNum = await commerce.serials.getBatchBySerial(['SN-BATCH-1', 'SN-BATCH-2']);
    assert.equal(gotByNum.length, 2);

    const scrapped = await commerce.serials.scrap(batchRes.succeeded[0].id, 'damaged');
    assert.equal(scrapped.status, 'Scrapped');

    await commerce.serials.delete(batchRes.succeeded[1].id);
    assert.equal(await commerce.serials.get(batchRes.succeeded[1].id), null);
  } finally {
    await commerce.close();
  }
});

test('tranche 5: vector offline helpers, erc8004 metadata/responses, events webhooks, and signed checkpoint', async () => {
  const commerce = new Commerce(':memory:');
  try {
    // ---- Vector (offline-safe surface) ----
    const vector = commerce.vector('test-offline-key');
    assert.equal(typeof vector.embed, 'function');
    const prodId = randomUUID();
    assert.equal(await vector.isIndexed('product', prodId), false);
    await vector.unindexProduct(prodId);
    await vector.unindexCustomer(randomUUID());
    await vector.unindexOrder(randomUUID());
    await vector.unindexInventoryItem('42');
    const emptyHits = await vector.searchProductsByEmbedding([0.1, 0.2, 0.3], 5);
    assert.deepEqual(emptyHits, []);
    await assert.rejects(vector.searchProductsByEmbedding([Number.NaN, 0.1]), {
      code: 'VALIDATION',
    });

    // ---- ERC-8004 (+9 methods) ----
    const registry = 'eip155:1:0x1111111111111111111111111111111111111111';
    const agentId = 'agent-t5-1';
    await commerce.erc8004.registerIdentity({
      agentRegistry: registry,
      agentId,
      agentUri: 'https://agents.example.com/t5-1',
    });

    const metaBytes = Buffer.from('stateset-erc8004-meta');
    await commerce.erc8004.setIdentityMetadata(registry, agentId, 'capability_doc', metaBytes);
    const readMeta = await commerce.erc8004.getIdentityMetadata(registry, agentId, 'capability_doc');
    assert.ok(Buffer.isBuffer(readMeta));
    assert.deepEqual(readMeta, metaBytes);
    await commerce.erc8004.deleteIdentityMetadata(registry, agentId, 'capability_doc');
    assert.equal(await commerce.erc8004.getIdentityMetadata(registry, agentId, 'capability_doc'), null);

    const clientAddr = '0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa';
    const fb = await commerce.erc8004.giveFeedback({
      agentRegistry: registry,
      agentId,
      clientAddress: clientAddr,
      value: '950',
      valueDecimals: 2,
      tag1: 'speed',
    });
    const resp = await commerce.erc8004.appendFeedbackResponse({
      agentRegistry: registry,
      agentId,
      clientAddress: clientAddr,
      feedbackIndex: fb.feedbackIndex,
      responderAddress: '0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
      responseUri: 'https://agents.example.com/resp/1',
    });
    assert.equal(resp.feedbackIndex, fb.feedbackIndex);

    const respCount = await commerce.erc8004.feedbackResponseCount(
      registry,
      agentId,
      clientAddr,
      fb.feedbackIndex,
    );
    assert.equal(respCount, '1');

    const clients = await commerce.erc8004.feedbackClients(registry, agentId);
    assert.deepEqual(clients, [clientAddr]);

    const lastIdx = await commerce.erc8004.lastFeedbackIndex(registry, agentId, clientAddr);
    assert.equal(lastIdx, fb.feedbackIndex);

    const validatorAddr = '0xcccccccccccccccccccccccccccccccccccccccc';
    const reqHash = '0x' + 'ab'.repeat(32);
    await commerce.erc8004.requestValidation({
      requestHash: reqHash,
      agentRegistry: registry,
      agentId,
      validatorAddress: validatorAddr,
      requestUri: 'https://validators.example.com/req/1',
    });
    assert.deepEqual(await commerce.erc8004.agentValidations(registry, agentId), [reqHash]);
    assert.deepEqual(await commerce.erc8004.validatorRequests(validatorAddr), [reqHash]);

    // ---- Events / Webhooks (+4 methods) ----
    await assert.rejects(
      commerce.events.registerWebhookStrict({
        name: 'bad-local',
        url: 'http://127.0.0.1:9999/hook',
      }),
      { code: 'VALIDATION' },
    );
    assert.equal(
      await commerce.events.tryRegisterWebhook({
        name: 'bad-local-try',
        url: 'http://127.0.0.1:9999/hook',
      }),
      null,
    );

    const strictId = await commerce.events.registerWebhookStrict({
      name: 'prod-hook',
      url: 'https://example.com/webhooks/stateset',
      secret: 'whsec_test',
      eventTypes: ['customer_created'],
    });
    assert.ok(strictId);
    const tryId = await commerce.events.tryRegisterWebhook({
      name: 'try-hook',
      url: 'https://example.com/webhooks/try',
    });
    assert.ok(tryId);
    assert.deepEqual(await commerce.events.webhookDeliveries(strictId), []);

    // emitEvent + subscription
    const sub = await commerce.events.subscribe();
    const emittedCustId = randomUUID();
    const eventJson = JSON.stringify({
      type: 'customer_created',
      customer_id: emittedCustId,
      email: 'emitted@example.com',
      timestamp: new Date().toISOString(),
    });
    const nextEventPromise = sub.recv();
    await commerce.events.emitEvent(eventJson);
    const received = await nextEventPromise;
    assert.equal(received.event_type, 'customer_created');
    assert.equal(received.customer_id, emittedCustId);
    sub.close();

    await assert.rejects(commerce.events.emitEvent('not-valid-json'), { code: 'VALIDATION' });

    // ---- KernelAudit.signedCheckpoint (+1 method) ----
    await assert.rejects(
      commerce.kernelAudit.signedCheckpoint('signer:1', 'key:1', Buffer.alloc(16)),
      { code: 'VALIDATION' },
    );
    const signedJson = await commerce.kernelAudit.signedCheckpoint(
      'signer:ops',
      'ed25519:v1',
      Buffer.alloc(32, 7),
    );
    const signed = JSON.parse(signedJson);
    assert.equal(signed.signer_id, 'signer:ops');
    assert.equal(signed.key_id, 'ed25519:v1');
    assert.ok(signed.signature);
  } finally {
    await commerce.close();
  }
});

test('tranche 5: x402 full agentic commerce parity (52 new methods)', async () => {
  const commerce = new Commerce(':memory:');
  try {
    // ---- Agent Cards (+8 methods) ----
    const buyer = await commerce.x402.registerAgent({
      name: 'Buyer Agent',
      walletAddress: '0x1111111111111111111111111111111111111111',
      publicKey: '0x' + '11'.repeat(32),
      supportedNetworks: ['set_chain'],
      supportedAssets: ['usdc'],
      a2ASkills: ['buy'],
    });
    const seller = await commerce.x402.registerAgent({
      name: 'Seller Agent',
      walletAddress: '0x2222222222222222222222222222222222222222',
      publicKey: '0x' + '22'.repeat(32),
      supportedNetworks: ['set_chain'],
      supportedAssets: ['usdc'],
      a2ASkills: ['sell', 'quote'],
    });
    const temp = await commerce.x402.registerAgent({
      name: 'Temp Agent',
      walletAddress: '0x3333333333333333333333333333333333333333',
      publicKey: '0x' + '33'.repeat(32),
    });

    const updatedSeller = await commerce.x402.updateAgent(seller.id, {
      description: 'Updated seller agent',
      merchantName: 'Acme Agent Store',
    });
    assert.equal(updatedSeller.merchantName, 'Acme Agent Store');

    assert.equal(await commerce.x402.countAgents({}), 3);
    const activeBefore = await commerce.x402.activeAgents();
    assert.equal(activeBefore.length, 3);

    const verified = await commerce.x402.verifyAgent(seller.id);
    assert.equal(verified.trustLevel, 'verified');
    const verifiedList = await commerce.x402.verifiedAgents();
    assert.ok(verifiedList.some((a) => a.id === seller.id));

    const byTrust = await commerce.x402.agentsByTrustLevel('verified');
    assert.ok(byTrust.some((a) => a.id === seller.id));

    const suspended = await commerce.x402.suspendAgent(temp.id, 'policy audit');
    assert.equal(suspended.active, false);
    assert.equal(suspended.suspensionReason, 'policy audit');
    const reactivated = await commerce.x402.reactivateAgent(temp.id);
    assert.equal(reactivated.active, true);

    await commerce.x402.deleteAgent(temp.id);
    assert.equal(await commerce.x402.getAgent(temp.id), null);

    // ---- Payment Intent Lifecycle, Queries & Convenience (+17 methods) ----
    const cust = await commerce.customers.create({
      email: 'buyer-agent@example.com',
      firstName: 'Buyer',
      lastName: 'Agent',
    });
    const prod = await commerce.products.create({
      name: 'Autonomous Widget',
      variants: [{ sku: 'WIDGET-X', price: 5.0 }],
    });
    await commerce.products.activate(prod.id);
    const order = await commerce.orders.create({
      customerId: cust.id,
      items: [
        {
          productId: prod.id,
          sku: 'WIDGET-X',
          name: 'Autonomous Widget',
          quantity: 1,
          unitPrice: 5.0,
          unitPriceExact: '5.00',
        },
      ],
      currency: 'USD',
    });
    const orderId = order.id;

    const cart = await commerce.carts.create({
      customerEmail: 'buyer-agent@example.com',
      currency: 'USD',
    });
    await commerce.carts.addItem(cart.id, {
      sku: 'WIDGET-CART',
      name: 'Autonomous Cart Widget',
      quantity: 1,
      unitPrice: 12.5,
      unitPriceExact: '12.50',
    });
    const cartId = cart.id;
    const cartIntent = await commerce.x402.createCartPayment({
      cartId,
      payerAddress: buyer.walletAddress,
      payeeAddress: seller.walletAddress,
      amount: '12.50',
      network: 'set_chain',
      asset: 'usdc',
    });
    assert.equal(cartIntent.cartId, cartId);
    assert.equal(cartIntent.amountDecimalExact, '12.50');

    const activeForCart = await commerce.x402.activeIntentForCart(cartId);
    assert.equal(activeForCart.id, cartIntent.id);
    assert.equal((await commerce.x402.intentsForCart(cartId)).length, 1);

    const orderIntent = await commerce.x402.createIntent({
      payerAddress: buyer.walletAddress,
      payeeAddress: seller.walletAddress,
      amount: 5000000,
      orderId,
      signatureScheme: 'ed25519',
    });
    assert.equal((await commerce.x402.intentsForOrder(orderId)).length, 1);
    assert.ok((await commerce.x402.countIntents({})) >= 2);
    assert.ok((await commerce.x402.pendingIntents()).length >= 2);
    assert.ok((await commerce.x402.intentsByStatus('created')).length >= 2);
    assert.equal(await commerce.x402.hasValidSignature(orderIntent.id), false);
    assert.equal(await commerce.x402.isReadyForSettlement(orderIntent.id), false);

    // Sign with real Ed25519 key -> verify signature -> sequence -> batch -> settle
    const { publicKey: edPub, privateKey: edPriv } = generateKeyPairSync('ed25519');
    const rawPub = edPub.export({ type: 'spki', format: 'der' }).subarray(-32);
    const signingHashBuf = vesX402ComputeSigningHash({
      payerAddress: orderIntent.payerAddress,
      payeeAddress: orderIntent.payeeAddress,
      amount: orderIntent.amount,
      asset: orderIntent.asset,
      network: orderIntent.network,
      chainId: orderIntent.chainId,
      validUntil: orderIntent.validUntil,
      nonce: orderIntent.nonce,
    });
    const rawSig = sign(null, signingHashBuf, edPriv);
    const signed = await commerce.x402.signIntent(orderIntent.id, {
      signatureScheme: 'ed25519',
      signature: '0x' + rawSig.toString('hex'),
      publicKey: '0x' + rawPub.toString('hex'),
    });
    assert.equal(signed.status, 'signed');
    assert.equal(await commerce.x402.hasValidSignature(signed.id), true);
    assert.equal(await commerce.x402.isReadyForSettlement(signed.id), true);
    assert.ok((await commerce.x402.signedIntents()).some((i) => i.id === signed.id));

    const batchId = randomUUID();
    const seqIntent = await commerce.x402.markSequenced(signed.id, 42, batchId);
    assert.equal(seqIntent.sequenceNumber, 42);
    assert.equal(seqIntent.batchId, batchId);

    const merkleRoot = computeX402BatchLeafHash(seqIntent, signingHashBuf, rawSig);
    const batched = await commerce.x402.markBatched(signed.id, {
      merkleRoot,
      inclusionProof: [],
      leafIndex: 0,
      totalLeaves: 1,
    });
    assert.equal(batched.batchMerkleRoot, merkleRoot);

    const settled = await commerce.x402.markSettled(signed.id, '0x' + 'ee'.repeat(32), 12345);
    assert.equal(settled.status, 'settled');
    assert.ok((await commerce.x402.settledIntents()).some((i) => i.id === settled.id));

    // Fail / expire / cancel / expireStaleIntents
    const toFail = await commerce.x402.createIntent({
      payerAddress: buyer.walletAddress,
      payeeAddress: seller.walletAddress,
      amount: 1000,
    });
    assert.equal((await commerce.x402.markFailed(toFail.id, 'insufficient funds')).status, 'failed');

    const toExpire = await commerce.x402.createIntent({
      payerAddress: buyer.walletAddress,
      payeeAddress: seller.walletAddress,
      amount: 1000,
    });
    assert.equal((await commerce.x402.markExpired(toExpire.id)).status, 'expired');

    const toCancel = await commerce.x402.createIntent({
      payerAddress: buyer.walletAddress,
      payeeAddress: seller.walletAddress,
      amount: 1000,
    });
    assert.equal((await commerce.x402.cancelIntent(toCancel.id)).status, 'cancelled');

    const staleExpired = await commerce.x402.expireStaleIntents();
    assert.equal(typeof staleExpired, 'number');

    // ---- A2A Quotes (+6 methods) ----
    const quoteItems = [
      {
        lineNumber: 1,
        sku: 'WIDGET-X',
        name: 'Autonomous Widget',
        quantity: 2,
        unitPrice: '25.00',
        total: '50.00',
        availability: 'in_stock',
        leadTimeDays: 2,
      },
    ];
    const quote = await commerce.x402.createQuote({
      buyerAgentId: buyer.id,
      sellerAgentId: seller.id,
      items: quoteItems,
      subtotal: '50.00',
      taxAmount: '4.00',
      shippingAmount: '6.00',
      total: '60.00',
      currency: 'USD',
      paymentNetwork: 'set_chain',
      paymentAsset: 'usdc',
      shippingAddress: {
        firstName: 'Ada',
        lastName: 'Lovelace',
        line1: '100 Main St',
        city: 'San Francisco',
        state: 'CA',
        postalCode: '94105',
        country: 'US',
      },
      validUntil: new Date(Date.now() + 86400 * 1000).toISOString(),
      notes: 'RFQ response',
    });
    assert.equal(quote.total, '60.00');
    assert.equal((await commerce.x402.getQuote(quote.id)).id, quote.id);
    assert.equal((await commerce.x402.getQuoteByNumber(quote.quoteNumber)).id, quote.id);
    const quotedQuote = await commerce.x402.updateQuoteStatus(quote.id, 'quoted');
    assert.equal(quotedQuote.status, 'quoted');
    const acceptedQuote = await commerce.x402.updateQuoteStatus(quote.id, 'accepted');
    assert.equal(acceptedQuote.status, 'accepted');
    assert.equal((await commerce.x402.listQuotes({ buyerAgentId: buyer.id })).length, 1);
    assert.equal(await commerce.x402.countQuotes({ sellerAgentId: seller.id }), 1);

    // ---- A2A Purchases (+8 methods) ----
    const purchase = await commerce.x402.createPurchase({
      buyerAgentId: buyer.id,
      sellerAgentId: seller.id,
      quoteId: quote.id,
      paymentIntentId: settled.id,
      items: quoteItems,
      total: '60.00',
      currency: 'USD',
      fulfillmentType: 'shipping',
    });
    assert.equal(purchase.total, '60.00');
    assert.equal((await commerce.x402.getPurchase(purchase.id)).id, purchase.id);
    assert.equal((await commerce.x402.getPurchaseByNumber(purchase.purchaseNumber)).id, purchase.id);

    await commerce.x402.updatePurchaseStatus(purchase.id, 'payment_pending');
    const paidPurchase = await commerce.x402.updatePurchaseStatus(purchase.id, 'paid');
    assert.equal(paidPurchase.status, 'paid');
    await commerce.x402.updatePurchaseStatus(purchase.id, 'fulfilling');
    await commerce.x402.updatePurchaseStatus(purchase.id, 'shipped');

    const linkedPurchase = await commerce.x402.linkPurchaseToOrder(purchase.id, orderId);
    assert.equal(linkedPurchase.orderId, orderId);

    const confirmed = await commerce.x402.confirmDelivery(
      purchase.id,
      '0x' + 'ff'.repeat(32),
      5,
      'fast delivery',
    );
    assert.equal(confirmed.status, 'completed');
    assert.equal(confirmed.buyerRating, 5);
    assert.equal(confirmed.buyerFeedback, 'fast delivery');
    assert.equal((await commerce.x402.listPurchases({ buyerAgentId: buyer.id })).length, 1);
    assert.equal(await commerce.x402.countPurchases({ sellerAgentId: seller.id }), 1);

    // ---- Credit Ledger (+2 methods) ----
    const acct = await commerce.x402.getOrCreateCreditAccount({
      payerAddress: buyer.walletAddress,
    });
    assert.equal(acct.balance, 0);
    const credTx = await commerce.x402.adjustCreditBalance({
      payerAddress: buyer.walletAddress,
      direction: 'credit',
      amount: 100000,
      reason: 'topup',
    });
    assert.equal(credTx.balanceAfter, 100000);
    const debTx = await commerce.x402.adjustCreditBalance({
      payerAddress: buyer.walletAddress,
      direction: 'debit',
      amount: 25000,
      reason: 'usage',
    });
    assert.equal(debTx.balanceAfter, 75000);

    // ---- A2A Credit Terms (+6 methods) ----
    const tenantId = 'tenant-t5';
    const terms = await commerce.x402.createCreditTerms({
      tenantId,
      creditorAgentId: seller.id,
      debtorAgentId: buyer.id,
      creditLimit: '5000.00',
      currency: 'USDC',
      paymentTerms: 'net_30',
      minTrustTier: 'verified',
    });
    assert.equal(terms.creditLimit, '5000.00');
    assert.equal((await commerce.x402.getCreditTerms(tenantId, terms.id)).id, terms.id);
    assert.equal((await commerce.x402.listCreditTerms({ tenantId })).length, 1);

    const charged = await commerce.x402.chargeCreditTerms({
      tenantId,
      termsId: terms.id,
      amount: '1250.50',
      referenceId: purchase.id,
      notes: 'invoice charge',
    });
    assert.equal(charged.terms.outstandingBalance, '1250.50');
    assert.equal(charged.terms.availableCredit, '3749.50');

    const paidBack = await commerce.x402.recordCreditTermsPayment({
      tenantId,
      termsId: terms.id,
      amount: '250.50',
      referenceId: 'pay-1',
      notes: 'partial repayment',
    });
    assert.equal(paidBack.terms.outstandingBalance, '1000.00');
    assert.equal(paidBack.terms.availableCredit, '4000.00');

    const entries = await commerce.x402.listCreditTermsEntries(tenantId, terms.id);
    assert.equal(entries.length, 2);

    // ---- A2A Agent Messaging (+5 methods) ----
    const msg1 = await commerce.x402.sendAgentMessage({
      tenantId,
      fromAgentId: buyer.id,
      toAgentId: seller.id,
      messageType: 'quote.request',
      payload: JSON.stringify({ sku: 'WIDGET-X', qty: 2 }),
      maxAttempts: 3,
    });
    assert.equal(msg1.messageType, 'quote.request');
    assert.equal((await commerce.x402.getAgentMessage(tenantId, msg1.id)).id, msg1.id);

    const acked = await commerce.x402.acknowledgeAgentMessage(tenantId, msg1.id);
    assert.ok(acked.acknowledgedAt);

    const msg2 = await commerce.x402.sendAgentMessage({
      tenantId,
      conversationId: msg1.conversationId,
      fromAgentId: seller.id,
      toAgentId: buyer.id,
      messageType: 'quote.offer',
      payload: JSON.stringify({ price: '60.00' }),
    });
    const failed = await commerce.x402.failAgentMessage(tenantId, msg2.id, 'endpoint timeout');
    assert.equal(failed.error, 'endpoint timeout');

    const listedMsgs = await commerce.x402.listAgentMessages({
      tenantId,
      conversationId: msg1.conversationId,
    });
    assert.equal(listedMsgs.length, 2);
  } finally {
    await commerce.close();
  }
});
