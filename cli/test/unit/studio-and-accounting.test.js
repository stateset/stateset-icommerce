import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createHash, generateKeyPairSync, sign as cryptoSign } from 'node:crypto';
import Database from 'better-sqlite3';
import { Commerce } from '@stateset/embedded';
import { createStudioServer, verifyEconomicReceiptSignatures } from '../../src/studio/server.js';
import {
  exportXeroSalesCsv,
  exportQuickBooksIif,
  buildAccountingAuditPacket,
  renderInvoiceHtml,
} from '../../src/compliance/accounting-export.js';
import {
  BACKEND_PARITY_MATRIX,
  inspectSqliteStore,
  exportPortabilityEnvelope,
  importPortabilityEnvelope,
} from '../../src/db/portability.js';
import {
  ApprovalQueue,
  ApprovalChain,
  ApprovalTier,
  GovernedApprovalBridge,
  issueDecisionToken,
} from '../../src/approvals/index.js';

describe('StateSet Studio, Accounting Exports & DB Portability', () => {
  it('refuses non-loopback Studio bind without explicit allowRemote + authToken', () => {
    const commerce = new Commerce(':memory:');
    assert.throws(
      () => createStudioServer({ commerce, host: '0.0.0.0' }),
      /Refusing non-loopback bind/,
    );
  });

  it('serves live overview, orders, receipt verification, and accountant exports over HTTP', async () => {
    const commerce = new Commerce(':memory:');
    const cust = await commerce.customers.create({
      email: 'finance@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
      acceptsMarketing: false,
    });
    const product = await commerce.products.create({
      name: 'LED Matrix',
      variants: [{ sku: 'LED-1', name: 'LED Matrix', price: 100.0 }],
    });
    await commerce.products.update(product.id, { status: 'active' });
    const order = await commerce.orders.create({
      customerId: cust.id,
      items: [{ sku: 'LED-1', name: 'LED Matrix', quantity: 1, unitPrice: 100.0 }],
      currency: 'USD',
    });

    const studio = createStudioServer({
      commerce,
      dbLabel: ':memory:',
      host: '127.0.0.1',
      port: 0,
    });
    const info = await studio.start();
    try {
      const htmlRes = await fetch(`${info.url}/`);
      assert.equal(htmlRes.status, 200);
      assert.match(await htmlRes.text(), /StateSet Studio/);

      const overview = await (await fetch(`${info.url}/api/overview`)).json();
      assert.equal(overview.counts.customers, 1);
      assert.equal(overview.counts.products, 1);
      assert.equal(overview.counts.orders, 1);

      const recovery = await (await fetch(`${info.url}/api/recovery`)).json();
      assert.equal(recovery.healthy, true);
      assert.equal(recovery.alertCount, 0);

      const xeroRes = await fetch(`${info.url}/api/export/accounting?format=xero`);
      assert.equal(xeroRes.status, 200);
      const xeroCsv = await xeroRes.text();
      assert.match(xeroCsv, /\*InvoiceNumber/);
      assert.match(xeroCsv, /100\.00/);

      const iifRes = await fetch(`${info.url}/api/export/accounting?format=quickbooks`);
      const iifText = await iifRes.text();
      assert.match(iifText, /!TRNS/);
      assert.match(iifText, /-100\.00/);

      const invRes = await fetch(
        `${info.url}/api/export/accounting?format=invoice&orderId=${order.id}`,
      );
      assert.equal(invRes.status, 200);
      assert.match(await invRes.text(), /Invoice #/);

      const verifyRes = await fetch(`${info.url}/api/receipts/verify`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          receipt_id: 'r-1',
          command_type: 'payments.create',
          agent_id: 'agent:test',
          tax: { jurisdiction: 'US-CA', tax_collected: { amount: '8.25', currency: 'USD' } },
          signatures: [],
        }),
      });
      const verified = await verifyRes.json();
      assert.equal(verified.validStructure, true);
      assert.equal(verified.tax.jurisdiction, 'US-CA');
      assert.equal(verified.signingSha256.length, 64);
    } finally {
      await studio.stop();
    }
  });

  it('produces exact-decimal Xero CSV, balanced QuickBooks IIF, SHA-256 audit packet, and HTML invoice', () => {
    const sampleOrders = [
      {
        id: 'ord-1',
        orderNumber: 'ORD-1001',
        customerEmail: 'buyer@acme.test',
        currency: 'USD',
        totalAmount: '108.25',
        taxAmount: '8.25',
        taxJurisdiction: 'US-CA',
        createdAt: '2026-11-20T12:00:00Z',
        items: [{ sku: 'SKU-1', name: 'Widget', quantity: 2, unitPrice: '50.00' }],
      },
    ];
    const sampleReceipts = [
      {
        receipt_id: 'rcpt-1',
        command_type: 'payments.create',
        status: 'succeeded',
        agent_id: 'agent:1',
        tax: { jurisdiction: 'DE', tax_collected: { amount: '19.00', currency: 'EUR' } },
        signatures: [{ signer_id: 'agent:1' }],
      },
    ];

    const csv = exportXeroSalesCsv(sampleOrders);
    assert.match(csv, /ORD-1001/);
    assert.match(csv, /OUTPUT,8\.25/);

    const iif = exportQuickBooksIif(sampleOrders);
    assert.match(iif, /108\.25/);
    assert.match(iif, /-100\.00/);
    assert.match(iif, /-8\.25/);

    const packet = buildAccountingAuditPacket({
      storeName: 'Acme Store',
      orders: sampleOrders,
      payments: [{ amount: '108.25' }],
      receipts: sampleReceipts,
    });
    assert.equal(packet.summary.grossSales, '108.25');
    assert.equal(packet.summary.totalTaxCollected, '8.25');
    assert.equal(packet.summary.netSales, '100.00');
    assert.equal(packet.taxByJurisdiction.length, 2);
    assert.equal(packet.manifestSha256.length, 64);

    const html = renderInvoiceHtml(sampleOrders[0], { receiptDigest: packet.manifestSha256 });
    assert.match(html, /ORD-1001/);
    assert.match(html, /EconomicReceipt SHA-256/);
  });

  it('inspects SQLite stores, checks Postgres readiness, and exports portability envelopes', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-db-port-'));
    const dbPath = path.join(tmpDir, 'store.db');
    try {
      const commerce = new Commerce(dbPath);
      await commerce.customers.create({
        email: 'port@example.com',
        firstName: 'Port',
        lastName: 'User',
        acceptsMarketing: false,
      });

      const info = inspectSqliteStore(dbPath, Database);
      assert.equal(info.integrityOk, true);
      assert.ok(info.tableCount > 10);
      assert.equal(info.postgresReadiness.ready, true);

      const envelope = await exportPortabilityEnvelope(commerce, {
        domains: ['customers', 'orders'],
      });
      assert.equal(envelope.format_version, 1);
      assert.equal(envelope.counts.customers, 1);
      assert.ok(
        BACKEND_PARITY_MATRIX.some((d) => d.domain === 'vector' && d.postgres === 'unsupported'),
      );

      // Round-trip import into a fresh store
      const targetCommerce = new Commerce(':memory:');
      const importReport = await importPortabilityEnvelope(targetCommerce, envelope);
      assert.equal(importReport.ok, true);
      assert.equal(importReport.customers.created, 1);
      assert.equal((await targetCommerce.customers.list()).length, 1);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('handles /api/approvals and signed /api/approvals/callback resume inside Studio', async () => {
    const commerce = new Commerce(':memory:');
    const queue = new ApprovalQueue({});
    queue.registerChain(
      new ApprovalChain({
        name: 'Studio Escalation',
        domain: 'orders',
        tiers: [
          new ApprovalTier({
            level: 1,
            name: 'Ops',
            approvers: ['ops:lead'],
            requiredApprovals: 1,
          }),
        ],
      }),
    );
    const secret = 'studio-callback-secret';
    const bridge = new GovernedApprovalBridge({ queue, signingSecret: secret });
    let resumedOrder = null;
    const suspended = await bridge.suspendAction({
      domain: 'orders',
      title: 'Approve $500 PO',
      amount: 500,
      requestedBy: 'agent:buyer',
      actionPayload: { po: 'PO-500' },
      resumeFn: async (payload) => {
        resumedOrder = payload.po;
        return { executed: true, po: payload.po };
      },
    });

    const studio = createStudioServer({
      commerce,
      dbLabel: ':memory:',
      host: '127.0.0.1',
      port: 0,
      approvalBridge: bridge,
    });
    const info = await studio.start();
    try {
      const list = await (await fetch(`${info.url}/api/approvals`)).json();
      assert.equal(list.pendingCount, 1);
      assert.equal(list.items[0].id, suspended.requestId);

      const token = issueDecisionToken({
        requestId: suspended.requestId,
        decision: 'approve',
        approverId: 'ops:lead',
        secret,
      });
      const cbRes = await fetch(
        `${info.url}/api/approvals/callback?token=${encodeURIComponent(token)}`,
      );
      assert.equal(cbRes.status, 200);
      const cbJson = await cbRes.json();
      assert.equal(cbJson.ok, true);
      assert.equal(cbJson.resumed, true);
      assert.equal(resumedOrder, 'PO-500');

      const inv = await (await fetch(`${info.url}/api/inventory`)).json();
      assert.ok(Array.isArray(inv.items));
      const gl = await (await fetch(`${info.url}/api/ledger`)).json();
      assert.ok(Array.isArray(gl.items));

      // Also verify interactive Studio POST /api/approvals/decide
      const suspended2 = await bridge.suspendAction({
        domain: 'orders',
        title: 'Reject $900 PO',
        amount: 900,
        requestedBy: 'agent:buyer',
        actionPayload: { po: 'PO-900' },
      });
      const decideRes = await fetch(`${info.url}/api/approvals/decide`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          requestId: suspended2.requestId,
          decision: 'reject',
          reason: 'Over budget',
        }),
      });
      assert.equal(decideRes.status, 200);
      const decideJson = await decideRes.json();
      assert.equal(decideJson.ok, true);
      assert.equal(decideJson.decision, 'rejected');

      // Verify real Ed25519 cryptographic EconomicReceipt signature & tamper rejection
      const { publicKey, privateKey } = generateKeyPairSync('ed25519');
      const spkiDer = publicKey.export({ format: 'der', type: 'spki' });
      const rawPubHex = spkiDer.subarray(spkiDer.length - 32).toString('hex');
      const unsignedReceipt = {
        agent_id: 'agent:crypto',
        command_type: 'payments.create',
        receipt_id: 'rcpt-ed25519-1',
        signatures: [],
        tax: { jurisdiction: 'US-CA', tax_collected: { amount: '8.25', currency: 'USD' } },
      };
      const precheck = verifyEconomicReceiptSignatures(unsignedReceipt);
      const sigHex = cryptoSign(
        null,
        Buffer.from(precheck.signingSha256, 'hex'),
        privateKey,
      ).toString('hex');
      const signedReceipt = {
        ...unsignedReceipt,
        signatures: [
          { signer_id: 'agent:merchant', key_id: 'k1', algorithm: 'ed25519', signature: sigHex },
        ],
      };

      const validVerify = await (
        await fetch(`${info.url}/api/receipts/verify`, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ receipt: signedReceipt, trustedKeys: { k1: rawPubHex } }),
        })
      ).json();
      assert.equal(validVerify.signaturesChecked, true);
      assert.equal(validVerify.allSignaturesValid, true);

      const tampered = {
        ...signedReceipt,
        tax: { jurisdiction: 'US-OR', tax_collected: { amount: '0.00', currency: 'USD' } },
      };
      const badVerify = verifyEconomicReceiptSignatures(tampered, { k1: rawPubHex });
      assert.equal(badVerify.allSignaturesValid, false);
    } finally {
      await studio.stop();
    }
  });

  it('exports a live, consistent, SHA-256 verified SQLite store.db snapshot from Studio', async () => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-studio-db-export-'));
    const liveDbPath = path.join(tmp, 'live.db');
    const commerce = new Commerce(liveDbPath);
    const studio = createStudioServer({
      commerce,
      dbLabel: liveDbPath,
      host: '127.0.0.1',
      port: 0,
    });
    const info = await studio.start();
    try {
      const cust = await commerce.customers.create({
        email: 'snapshot@example.com',
        firstName: 'Grace',
        lastName: 'Snapshot',
      });
      const product = await commerce.products.create({
        name: 'Snapshot Widget',
        variants: [{ sku: 'SNAP-1', name: 'Default', price: 49.5 }],
      });
      await commerce.products.activate(product.id);
      const order = await commerce.orders.create({
        customerId: cust.id,
        items: [
          {
            productId: product.id,
            sku: 'SNAP-1',
            name: 'Snapshot Widget',
            quantity: 1,
            unitPriceExact: '49.50',
          },
        ],
        currency: 'USD',
      });

      const res = await fetch(`${info.url}/api/export/store.db`);
      assert.equal(res.status, 200);
      assert.equal(res.headers.get('content-type'), 'application/x-sqlite3');
      const shaHeader = res.headers.get('x-stateset-backup-sha256');
      assert.ok(shaHeader && shaHeader.length === 64);

      const bytes = Buffer.from(await res.arrayBuffer());
      assert.equal(bytes.subarray(0, 16).toString('utf8'), 'SQLite format 3\0');
      assert.equal(createHash('sha256').update(bytes).digest('hex'), shaHeader);

      const downloadedPath = path.join(tmp, 'downloaded.db');
      fs.writeFileSync(downloadedPath, bytes);
      const reopened = new Commerce(downloadedPath);
      try {
        const persisted = await reopened.orders.get(order.id);
        assert.ok(persisted, 'downloaded SQLite snapshot must contain live order');
        assert.equal(persisted.totalAmountExact, '49.50');
      } finally {
        await reopened.close();
      }
    } finally {
      await studio.stop();
      await commerce.close();
      fs.rmSync(tmp, { recursive: true, force: true });
    }

    // Even an ephemeral :memory: store can be downloaded as a real SQLite 3 store.db file
    const memCommerce = new Commerce(':memory:');
    const memStudio = createStudioServer({
      commerce: memCommerce,
      dbLabel: ':memory:',
      host: '127.0.0.1',
      port: 0,
    });
    const memInfo = await memStudio.start();
    try {
      const res = await fetch(`${memInfo.url}/api/export/store.db`);
      assert.equal(res.status, 200);
      const bytes = Buffer.from(await res.arrayBuffer());
      assert.equal(bytes.subarray(0, 16).toString('utf8'), 'SQLite format 3\0');
    } finally {
      await memStudio.stop();
      await memCommerce.close();
    }

    // Backends without maintenance backup support fail cleanly with HTTP 400
    const noBackupStudio = createStudioServer({
      commerce: { maintenance: { supportsBackup: async () => false } },
      dbLabel: 'postgres://readonly',
      host: '127.0.0.1',
      port: 0,
    });
    const noBackupInfo = await noBackupStudio.start();
    try {
      const res = await fetch(`${noBackupInfo.url}/api/export/store.db`);
      assert.equal(res.status, 400);
    } finally {
      await noBackupStudio.stop();
    }
  });
});
