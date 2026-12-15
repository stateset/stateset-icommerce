import { describe, it, after } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';

import { openSqliteDatabase } from '../../src/server/sqlite.js';
import { createB2bFederationNode, handleFederationRoutes } from '../../src/server/b2b-federation.js';

function startFederationServer(federation) {
  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString('utf8');
    const handled = await handleFederationRoutes(req, res, url.pathname, req.method, {
      federation,
      readJsonBody: async () => (raw ? JSON.parse(raw) : {}),
      sendJson: (response, status, payload) => {
        response.writeHead(status, { 'content-type': 'application/json' });
        response.end(JSON.stringify(payload));
      },
    });
    if (!handled) {
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'Not found' }));
    }
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({ server, url: `http://127.0.0.1:${port}` });
    });
  });
}

describe('Live two-org B2B ICP/VES federation E2E (CNSA 2.0 SHA-384)', () => {
  const cleanups = [];
  after(async () => {
    for (const fn of cleanups) await fn();
  });

  it('completes autonomous PO -> Ack -> ASN -> Invoice -> Settlement across two live org nodes and rejects tampering', async () => {
    const sharedSecret = 'b2b-federation-cnsa2-shared-secret-key';
    const buyerDb = openSqliteDatabase(':memory:');
    const supplierDb = openSqliteDatabase(':memory:');

    const buyer = createB2bFederationNode({
      db: buyerDb,
      orgId: 'org:acme-retail',
      orgName: 'Acme Retail Inc.',
    });
    const supplier = createB2bFederationNode({
      db: supplierDb,
      orgId: 'org:nordic-mills',
      orgName: 'Nordic Textile Mills',
    });

    const buyerSrv = await startFederationServer(buyer);
    const supplierSrv = await startFederationServer(supplier);
    cleanups.push(
      () => new Promise((r) => { buyerSrv.server.closeAllConnections?.(); buyerSrv.server.close(r); }),
      () => new Promise((r) => { supplierSrv.server.closeAllConnections?.(); supplierSrv.server.close(r); }),
      () => buyerDb.close(),
      () => supplierDb.close(),
    );

    buyer.registerPeer('org:nordic-mills', { url: supplierSrv.url, sharedSecret });
    supplier.registerPeer('org:acme-retail', { url: buyerSrv.url, sharedSecret });

    const tradeId = 'trade:po-2026-0091';

    // 1. Buyer issues PO -> Supplier receives over live HTTP
    const po = await buyer.sendToPeer({
      tradeId,
      eventType: 'po.issued',
      toOrgId: 'org:nordic-mills',
      payload: {
        po_number: 'PO-2026-0091',
        currency: 'USD',
        total_amount: '12500.00',
        items: [{ sku: 'MERINO-BLK-L', quantity: 250, unit_price: '50.00' }],
      },
    });
    assert.equal(po.ack.status, 'accepted');

    // Duplicate replay is idempotent
    const dupRes = await fetch(`${supplierSrv.url}/api/ops/federation/receive`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(po.envelope),
    });
    assert.equal(dupRes.status, 200);
    assert.equal((await dupRes.json()).status, 'duplicate');

    // 2. Supplier acknowledges PO -> Buyer
    const ack = await supplier.sendToPeer({
      tradeId,
      eventType: 'po.acknowledged',
      toOrgId: 'org:acme-retail',
      payload: { confirmed_ship_date: '2026-12-20', supplier_ref: 'SO-7741' },
    });
    assert.equal(ack.ack.status, 'accepted');

    // 3. Supplier sends ASN shipment with lot traceability -> Buyer
    const asn = await supplier.sendToPeer({
      tradeId,
      eventType: 'asn.shipped',
      toOrgId: 'org:acme-retail',
      payload: { carrier: 'DHL', tracking: 'DHL-9920183', lot_number: 'LOT-NM-88' },
    });
    assert.equal(asn.ack.status, 'accepted');

    // 4. Supplier issues invoice -> Buyer
    const inv = await supplier.sendToPeer({
      tradeId,
      eventType: 'invoice.issued',
      toOrgId: 'org:acme-retail',
      payload: { invoice_number: 'INV-7741', amount: '12500.00', currency: 'USD' },
    });
    assert.equal(inv.ack.status, 'accepted');

    // 5. Buyer records x402/ACH settlement -> Supplier
    const settle = await buyer.sendToPeer({
      tradeId,
      eventType: 'settlement.recorded',
      toOrgId: 'org:nordic-mills',
      payload: { rail: 'x402-usdc', amount: '12500.00', tx_ref: '0xabc123def' },
    });
    assert.equal(settle.ack.status, 'accepted');

    // Both orgs independently verify identical SHA-384 head hashes & settled state
    const buyerVerify = await (await fetch(`${buyerSrv.url}/api/ops/federation/verify?tradeId=${encodeURIComponent(tradeId)}`)).json();
    const supplierVerify = await (await fetch(`${supplierSrv.url}/api/ops/federation/verify?tradeId=${encodeURIComponent(tradeId)}`)).json();
    assert.equal(buyerVerify.valid, true);
    assert.equal(supplierVerify.valid, true);
    assert.equal(buyerVerify.settled, true);
    assert.equal(supplierVerify.settled, true);
    assert.equal(buyerVerify.envelopes, 5);
    assert.equal(buyerVerify.head_hash, supplierVerify.head_hash);
    assert.equal(buyerVerify.head_hash.length, 96);

    // Tampered envelope is rejected
    const badRes = await fetch(`${supplierSrv.url}/api/ops/federation/receive`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        ...po.envelope,
        envelope_id: 'forged-id',
        payload: { ...po.envelope.payload, total_amount: '1.00' },
      }),
    });
    assert.equal(badRes.status, 400);
    assert.equal((await badRes.json()).accepted, false);
  });
});
