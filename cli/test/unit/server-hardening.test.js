import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import Database from 'better-sqlite3';

import { renderProductDetailPage } from '../../src/server/storefront-seo.js';
import { renderPublicStorefront } from '../../src/server/storefront-html.js';
import {
  assertOutboundUrlSafeAtDispatch,
  isBlockedSsrfIp,
  validateOutboundWebhookUrl,
} from '../../src/server/outbound-webhooks.js';
import { handleEmailShippingTaxRoutes } from '../../src/server/routes/email-shipping-tax.js';
import { handleOpsRoutes } from '../../src/server/routes/ops.js';
import { handleStorefrontRoutes } from '../../src/server/routes/storefront.js';
import { handlePosRoutes } from '../../src/server/routes/pos.js';
import { createB2bFederationNode } from '../../src/server/b2b-federation.js';
import { createServerVesSync } from '../../src/server/ves-sync.js';
import { ServerEventBus } from '../../src/server/event-bus.js';
import { openSqliteDatabase } from '../../src/server/sqlite.js';
import { ServerStateStore } from '../../src/server/store.js';
import { createExpressCheckout } from '../../src/checkout/express.js';
import { buildLiveStateProof } from '../../src/tools/state-proof-builder.js';
import { verifyStateProofOffline } from '../../bin/stateset-verify.js';

describe('server security & correctness hardening', () => {
  it('prevents stored XSS when rendering SKU or storeName inside CSP-nonce inline scripts', () => {
    const evilSku = "SKU'</script><script>alert(1)</script>";
    const pdp = renderProductDetailPage({
      product: {
        sku: evilSku,
        name: 'Test Mug',
        price: '19.99',
        currency: 'USD',
        inStock: true,
        available: 5,
      },
      storefront: {
        storeName: "Bob's </script><img onerror=alert(1)>",
        tagline: "Tag'line</script>",
        currency: 'USD',
        accentColor: '#2563eb',
      },
      origin: 'https://shop.example.com',
      reviews: [],
      reviewSummary: { count: 0, averageRating: 0 },
    });
    assert.ok(!pdp.html.includes('</script><script>alert(1)</script>'));
    assert.ok(!pdp.html.includes("'SKU'"));

    const home = renderPublicStorefront({
      serverName: "Acme'</script><script>alert(2)</script>",
      storefront: {
        storeName: "Acme'</script><script>alert(2)</script>",
        tagline: "Fast'</script>",
        currency: 'USD',
        accentColor: '#2563eb',
        checkoutEnabled: true,
      },
    });
    assert.ok(!home.html.includes('</script><script>alert(2)</script>'));
  });

  it('blocks SSRF targets including RFC1918, CGNAT, ULA, link-local, and IPv6-mapped metadata IPs', async () => {
    assert.equal(isBlockedSsrfIp('10.0.0.1'), true);
    assert.equal(isBlockedSsrfIp('172.16.5.1'), true);
    assert.equal(isBlockedSsrfIp('192.168.1.10'), true);
    assert.equal(isBlockedSsrfIp('100.64.0.1'), true);
    assert.equal(isBlockedSsrfIp('169.254.169.254'), true);
    assert.equal(isBlockedSsrfIp('::ffff:169.254.169.254'), true);
    assert.equal(isBlockedSsrfIp('::ffff:a9fe:a9fe'), true);
    assert.equal(isBlockedSsrfIp('fd00:ec2::254'), true);
    assert.equal(isBlockedSsrfIp('fe80::1'), true);
    assert.equal(isBlockedSsrfIp('93.184.216.34'), false);

    const badUrls = [
      'https://169.254.169.254/latest/meta-data/',
      'https://[::ffff:169.254.169.254]/latest/meta-data/',
      'https://[::ffff:10.0.0.5]/internal',
      'https://10.0.0.1/secret',
      'https://172.16.0.1/secret',
      'https://192.168.0.1/secret',
      'https://[fd00:ec2::254]/latest/meta-data/',
      'https://metadata.google.internal/computeMetadata/v1/',
    ];
    for (const u of badUrls) {
      assert.equal(validateOutboundWebhookUrl(u).ok, false, `expected ${u} to be rejected`);
      await assert.rejects(() => assertOutboundUrlSafeAtDispatch(u, { skipDns: true }));
    }
  });

  it('enforces write guards on POST /api/server/email/recover-carts (apply:true) and /api/ops/federation/send', async () => {
    const emailResponses = [];
    const writeGuardBlocked = (res) => {
      emailResponses.push({ status: 403, payload: { error: 'preview-only' } });
      return false;
    };
    const emailHandled = await handleEmailShippingTaxRoutes(
      {},
      {},
      '/api/server/email/recover-carts',
      'POST',
      {
        emailService: { getResolvedConfig: () => ({ configured: true }) },
        commerce: { carts: {} },
        requireAuth: () => ({ principal: { id: 'op', name: 'op', role: 'operator' } }),
        checkCommerceWriteGuards: writeGuardBlocked,
        readJsonBody: async () => ({ apply: true }),
        sendJson: (_res, status, payload) => emailResponses.push({ status, payload }),
      },
    );
    assert.equal(emailHandled, true);
    assert.equal(emailResponses[0].status, 403);

    const fedResponses = [];
    let sentToPeer = false;
    const fedHandled = await handleOpsRoutes(
      {},
      {},
      '/api/ops/federation/send',
      'POST',
      new URL('http://localhost/api/ops/federation/send'),
      {
        federation: {
          sendToPeer: async () => {
            sentToPeer = true;
            return {};
          },
        },
        requireAuth: () => ({ principal: { id: 'op', name: 'op', role: 'operator' } }),
        checkCommerceWriteGuards: () => {
          fedResponses.push({ status: 403, payload: { error: 'preview-only' } });
          return false;
        },
        readJsonBody: async () => ({ tradeId: 't1', eventType: 'po.issued', toOrgId: 'peer' }),
        sendJson: (_res, status, payload) => fedResponses.push({ status, payload }),
      },
    );
    assert.equal(fedHandled, true);
    assert.equal(fedResponses[0].status, 403);
    assert.equal(sentToPeer, false);
  });

  it('keeps express resolvePaymentLink read-only when recordView is false', () => {
    const db = new Database(':memory:');
    const express = createExpressCheckout({ db });
    const created = express.createPaymentLink({
      items: [{ sku: 'SKU-1', name: 'Test item', quantity: 1, unitPrice: 25 }],
      currency: 'USD',
    });
    const r1 = express.resolvePaymentLink(created.linkId, { recordView: false });
    const r2 = express.resolvePaymentLink(created.linkId, { recordView: false });
    assert.equal(r1.link.views, 0);
    assert.equal(r2.link.views, 0);

    const r3 = express.resolvePaymentLink(created.linkId, { recordView: true });
    assert.equal(r3.link.views, 1);
    db.close();
  });

  it('fails closed on storefront checkout when stripe_checkout key is missing before mutating orders or gift cards', async () => {
    const store = new ServerStateStore({ dbPath: ':memory:' });
    store.updateStorefrontConfig({
      enabled: true,
      checkoutEnabled: true,
      paymentMode: 'stripe_checkout',
      paymentMethods: ['stripe_checkout', 'invoice'],
    });
    let orderCreated = false;
    let giftCardCharged = false;
    const responses = [];

    const handled = await handleStorefrontRoutes(
      { headers: { 'idempotency-key': 'idem-stripe-missing-1' } },
      {},
      '/api/storefront/checkout',
      'POST',
      new URL('http://localhost/api/storefront/checkout'),
      {
        store,
        commerce: {
          customers: {
            getByEmail: async () => ({ id: 'cust-1', email: 'buyer@example.com' }),
          },
          orders: {
            createExact: async () => {
              orderCreated = true;
              return { id: 'ord-1', orderNumber: 'ORD-1' };
            },
          },
          giftCards: {
            charge: async () => {
              giftCardCharged = true;
              return { id: 'tx-1', balanceAfter: '0.00' };
            },
          },
        },
        eventBus: { publish: () => {} },
        meta: { serverName: 'Test Store' },
        allowApply: true,
        stripeSecretKey: '',
        checkPublicStorefrontRateLimit: () => true,
        resolveStorefrontQuote: async () => ({
          quote: {
            currency: 'USD',
            items: [{ sku: 'SKU-1', name: 'Item', quantity: 1, unitPrice: '50.00' }],
            subtotal: '50.00',
            discountAmount: '0.00',
            shippingAmount: '0.00',
            taxAmount: '0.00',
            total: '50.00',
            giftCardApplied: '10.00',
            appliedGiftCard: { appliedAmount: '10.00', remainingBalance: '0.00' },
            amountDue: '40.00',
          },
          giftCard: { id: 'gc-1', code: 'GIFT10' },
          outOfStock: [],
        }),
        readJsonBody: async () => ({
          email: 'buyer@example.com',
          firstName: 'Ada',
          lastName: 'Lovelace',
          paymentMethod: 'stripe_checkout',
          items: [{ sku: 'SKU-1', quantity: 1 }],
        }),
        sendJson: (_res, status, payload) => responses.push({ status, payload }),
        safeCommerceList: async () => [],
        getOrigin: () => 'http://localhost:3000',
      },
    );
    assert.equal(handled, true);
    assert.equal(responses[0].status, 503);
    assert.equal(orderCreated, false);
    assert.equal(giftCardCharged, false);
    // In-flight idempotency lock must be released on failure so retry succeeds later.
    assert.equal(store.getStorefrontIdempotency('idem-stripe-missing-1'), null);
    store.close();
  });

  it('rejects foreign SKUs and prevents double-restocking on POS partial refunds', async () => {
    const store = new ServerStateStore({ dbPath: ':memory:' });
    const adjustments = [];
    const order = {
      id: 'ord-pos-1',
      orderNumber: 'ORD-POS-1',
      currency: 'USD',
      totalAmountExact: '100.00',
      items: [{ sku: 'WIDGET-1', name: 'Widget', quantity: 2, unitPrice: '50.00' }],
    };

    const callRefund = async (body) => {
      const responses = [];
      await handlePosRoutes({ headers: {} }, {}, '/api/pos/orders/ord-pos-1/refund', 'POST', {
        store,
        commerce: {
          orders: { get: async () => order },
          inventory: {
            adjust: async (sku, qty, reason) => adjustments.push({ sku, qty, reason }),
          },
          payments: { list: async () => [] },
        },
        eventBus: { publish: () => {} },
        requireAuth: () => ({ principal: { id: 'op', name: 'Cashier', role: 'operator' } }),
        checkCommerceWriteGuards: () => true,
        readJsonBody: async () => body,
        sendJson: (_res, status, payload) => responses.push({ status, payload }),
        safeCommerceList: async (fn) => (await fn()) || [],
      });
      return responses[0];
    };

    // 1. Foreign SKU must be rejected with 400
    const foreignRes = await callRefund({
      amount: '10.00',
      items: [{ sku: 'EVIL-FOREIGN-SKU', quantity: 99 }],
    });
    assert.equal(foreignRes.status, 400);
    assert.equal(adjustments.length, 0);

    // 2. First partial refund restocks 1 unit
    const partial1 = await callRefund({
      amount: '50.00',
      items: [{ sku: 'WIDGET-1', quantity: 1 }],
    });
    assert.equal(partial1.status, 201);
    assert.equal(adjustments.length, 1);
    assert.equal(adjustments[0].qty, 1);

    // 3. Trying to restock 2 more units exceeds remaining 1 unit -> rejected with 400
    const excess = await callRefund({
      amount: '50.00',
      items: [{ sku: 'WIDGET-1', quantity: 2 }],
    });
    assert.equal(excess.status, 400);

    // 4. Omitting body.items on second partial refund only restocks remaining 1 unit (not 2!)
    const partial2 = await callRefund({ amount: '50.00' });
    assert.equal(partial2.status, 201);
    assert.equal(adjustments.length, 2);
    assert.equal(adjustments[1].qty, 1);
    store.close();
  });

  it('auto-captures real ServerEventBus events in VES sync and rejects SSRF hub URLs', async () => {
    const db = openSqliteDatabase(':memory:');
    const bus = new ServerEventBus();
    const sync = createServerVesSync({
      db,
      nodeId: 'pos-edge-1',
      storeId: 'store:edge',
      securityProfile: 'cnsa-2.0',
    });
    const detach = sync.attachToEventBus(bus);

    bus.publish('commerce.pos.sale_completed', {
      order_id: 'ord-sale-1',
      items: [{ sku: 'COFFEE-1', quantity: 2 }],
      total: '12.00',
    });
    // Companion order.created for POS must not create a duplicate event
    bus.publish('commerce.order.created', {
      order_id: 'ord-sale-1',
      source: 'pos',
      items: [{ sku: 'COFFEE-1', quantity: 2 }],
    });
    detach();

    const outbox = sync.listOutbox();
    assert.equal(outbox.length, 1);
    assert.equal(outbox[0].event_type, 'commerce.pos.sale_completed');
    assert.equal(outbox[0].aggregate_id, 'ord-sale-1');

    // SSRF hub URL must be rejected
    await assert.rejects(
      () => sync.pushPending({ targetHubUrl: 'https://169.254.169.254' }),
      /Blocked/i,
    );
    await assert.rejects(
      () => sync.pullFromHub({ targetHubUrl: 'https://[::ffff:169.254.169.254]' }),
      /Blocked/i,
    );
    db.close();
  });

  it('builds exact state proofs using getStock, generalLedger, exact decimals, and vesSync head_hash', async () => {
    const vesDb = openSqliteDatabase(':memory:');
    const vesSync = createServerVesSync({
      db: vesDb,
      nodeId: 'node-proof-1',
      storeId: 'store:proof',
      securityProfile: 'cnsa-2.0',
    });
    const ev = vesSync.recordEvent({
      eventType: 'pos.checkout',
      aggregateType: 'order',
      aggregateId: 'ord-1',
      payload: { total: '10.00' },
    });

    const proof = await buildLiveStateProof({
      storeId: 'store:proof',
      vesSync,
      commerce: {
        orders: {
          list: async () => [
            { id: '1', currency: 'USD', totalAmountExact: '0.10' },
            { id: '2', currency: 'USD', totalAmountExact: '0.20' },
            { id: '3', currency: 'KWD', totalAmountExact: '1.255' },
          ],
        },
        inventory: {
          list: async () => [{ sku: 'REAL-SKU' }], // mirrors real InventoryItemOutput (no inline onHand)
          getStock: async () => ({ sku: 'REAL-SKU', totalOnHand: '17', totalAvailable: '15' }),
        },
        generalLedger: {
          getTrialBalance: async () => ({
            totalDebitsExact: '500.00',
            totalCreditsExact: '500.00',
            isBalanced: true,
          }),
        },
      },
    });

    const check = verifyStateProofOffline(proof);
    assert.equal(check.valid, true, check.errors.join(', '));
    assert.equal(proof.audit_chain_head, ev.chain_hash);
    assert.equal(proof.audit_chain_entries, 1);

    const ordersLeaf = proof.leaves.find((l) => l.domain === 'orders_ledger');
    assert.equal(ordersLeaf.summary.totals_by_currency.USD, '0.30');
    assert.equal(ordersLeaf.summary.totals_by_currency.KWD, '1.255');

    const invLeaf = proof.leaves.find((l) => l.domain === 'inventory_on_hand');
    assert.equal(invLeaf.summary.on_hand_by_sku['REAL-SKU'], '17');

    const glLeaf = proof.leaves.find((l) => l.domain === 'gl_trial_balance');
    assert.equal(glLeaf.summary.total_debits, '500.00');
    assert.equal(glLeaf.summary.total_credits, '500.00');
    vesDb.close();
  });

  it('does not poison local B2B federation thread when peer delivery fails', async () => {
    const db = openSqliteDatabase(':memory:');
    const node = createB2bFederationNode({
      db,
      orgId: 'org:buyer',
      orgName: 'Buyer Corp',
    });
    node.registerPeer('org:down', {
      url: 'http://127.0.0.1:1', // refused immediately
      sharedSecret: 'secret-key',
    });
    await assert.rejects(() =>
      node.sendToPeer({
        tradeId: 'trade:retry-1',
        eventType: 'po.issued',
        toOrgId: 'org:down',
        payload: { total: '100.00' },
      }),
    );
    // Thread must remain clean (0 persisted envelopes) so retry with po.issued succeeds.
    assert.equal(node.getThreadEnvelopes('trade:retry-1').length, 0);
    db.close();
  });
});
