import assert from 'node:assert/strict';
import test from 'node:test';

import {
  computeEan13CheckDigit,
  createIcommerceServer,
  encodeCode128B,
  renderBarcodeLabelSheetHtml,
  renderCode128Svg,
  renderEan13Svg,
  renderPosRefundReceiptHtml,
  renderPosRegister,
  renderPublicStorefront,
} from '../../src/server/index.js';

// ---------------------------------------------------------------------------
// Unit: Code 128B & EAN-13 Barcode Encoders, Label Sheets & Refund Credit Memo
// ---------------------------------------------------------------------------
test('Wave F unit: Code 128B (all 95 ASCII symbols), EAN-13 checksum, thermal/A4 label sheets & 80mm refund memo', () => {
  // Verify every single printable ASCII character (32..126) maps cleanly to 11-module symbols + 13-module stop
  let allAscii = '';
  for (let c = 32; c <= 126; c++) {
    allAscii += String.fromCharCode(c);
  }
  const fullEnc = encodeCode128B(allAscii);
  assert.equal(fullEnc.codes[0], 104); // Start B
  assert.equal(fullEnc.codes[fullEnc.codes.length - 1], 106); // Stop
  // 10 left quiet + 11 * (start + 95 chars + checksum) + 13 stop + 10 right quiet
  assert.equal(fullEnc.totalModules, 10 + 11 * 97 + 13 + 10);

  const svg128 = renderCode128Svg('SKU-COFFEE-01');
  assert.ok(svg128.startsWith('<svg ') && svg128.includes('<rect '));
  assert.ok(svg128.includes('SKU-COFFEE-01'));
  assert.throws(() => encodeCode128B(''), /non-empty/);

  // Real-world EAN-13 check digit verification
  assert.equal(computeEan13CheckDigit('400638133393'), '1');
  const svgEan = renderEan13Svg('4006381333931');
  assert.ok(svgEan.startsWith('<svg ') && svgEan.includes('4006381333931'));
  // Auto-computes check digit from 12 digits
  const svgEan12 = renderEan13Svg('400638133393');
  assert.ok(svgEan12.includes('4006381333931'));
  // Rejects bad check digit
  assert.throws(() => renderEan13Svg('4006381333939'), /Invalid EAN-13 check digit/);

  // Printable 50x30mm thermal + A4 barcode label sheets
  const thermalLabels = renderBarcodeLabelSheetHtml({
    storeName: 'Zurich <Roasters>',
    currency: 'CHF',
    pricesIncludeTax: true,
    layout: 'thermal',
    items: [
      { sku: 'BEAN-1', name: 'Alpine Blend', price: '24.50', quantity: 2 },
      {
        sku: 'EAN-TEST',
        barcode: '4006381333931',
        name: 'Tin Canister',
        price: '19.00',
        quantity: 1,
      },
    ],
  });
  assert.equal(thermalLabels.count, 3);
  assert.ok(thermalLabels.html.includes('@page{size:50mm 30mm'));
  assert.ok(thermalLabels.html.includes('incl. tax'));
  assert.ok(thermalLabels.html.includes('Zurich &lt;Roasters&gt;'));
  assert.ok(thermalLabels.csp.includes("default-src 'none'"));

  const a4Labels = renderBarcodeLabelSheetHtml({
    storeName: 'Zurich Roasters',
    currency: 'CHF',
    layout: 'a4',
    items: [{ sku: 'BEAN-1', name: 'Alpine Blend', price: '24.50', quantity: 1 }],
  });
  assert.ok(a4Labels.html.includes('@page{size:A4'));

  // 80mm thermal refund credit memo HTML
  const refMemo = renderPosRefundReceiptHtml({
    storeName: 'Flagship Store',
    layout: 'thermal',
    refund: {
      id: 'posref_001',
      orderNumber: 'ORD-900',
      shiftId: 'shift_01',
      refundMethod: 'cash',
      currency: 'USD',
      amount: '25.00',
      restocked: true,
      items: [{ sku: 'BEAN-1', name: 'Alpine Blend', quantity: 1 }],
      reason: '<script>xss</script>',
      cashier: 'Ada',
      refundDigest: 'sha256:abcdef1234',
      createdAt: '2026-12-08T14:00:00Z',
    },
  });
  assert.ok(refMemo.html.includes('@page{size:80mm auto'));
  assert.ok(refMemo.html.includes('REFUND CREDIT MEMO'));
  assert.ok(refMemo.html.includes('&lt;script&gt;xss&lt;/script&gt;'));
  assert.ok(!refMemo.html.includes('<script>xss</script>'));
  assert.ok(refMemo.csp.includes("default-src 'none'"));

  // UI hooks present in /pos and /shop
  const posHtml = renderPosRegister({ allowApply: true }).html;
  assert.ok(posHtml.includes('pos-ops-modal'));
  assert.ok(posHtml.includes('/api/pos/labels?layout=thermal'));

  const shopHtml = renderPublicStorefront({ storeName: 'Flagship' }).html;
  assert.ok(shopHtml.includes('id="fulfillment-select"'));
  assert.ok(shopHtml.includes('In-Store Pickup'));
});

// ---------------------------------------------------------------------------
// E2E Live HTTP: Click-and-Collect (BOPIS), Barcode Labels & Governed POS Refunds
// ---------------------------------------------------------------------------
test('Wave F E2E HTTP: BOPIS pickup QR + handoff, barcode labels, governed POS cash refunds with shift reconciliation & restock', async () => {
  const adminToken = 'ss_srv_wavef_admin_token_98765';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: true,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Store Manager', role: 'admin', token: adminToken }],
  });
  const info = await server.start();
  const authHeaders = {
    Authorization: `Bearer ${adminToken}`,
    'Content-Type': 'application/json',
  };

  try {
    server.store.updateStorefrontConfig({
      storeName: 'Wave F Flagship',
      currency: 'USD',
      taxRateBps: 0,
      pricesIncludeTax: false,
      shippingFlatRate: '9.99',
    });

    const prod = await server.commerce.products.create({
      name: 'Single-Origin Roast',
      description: '250g whole bean',
      variants: [{ sku: 'ROAST-25', name: '250g Bag', price: 25.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'ROAST-25',
      name: 'Single-Origin Roast',
      initialQuantity: 10,
    });

    // 1. Click-and-Collect (BOPIS) quote drops $9.99 shipping to exact $0.00
    const shipQuote = await (
      await fetch(`${info.url}/api/storefront/quote`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          items: [{ sku: 'ROAST-25', quantity: 1 }],
          fulfillmentMethod: 'shipping',
        }),
      })
    ).json();
    assert.equal(shipQuote.quote.shippingAmount, '9.99');
    assert.equal(shipQuote.quote.total, '34.99');

    const pickupQuote = await (
      await fetch(`${info.url}/api/storefront/quote`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          items: [{ sku: 'ROAST-25', quantity: 1 }],
          fulfillmentMethod: 'pickup',
        }),
      })
    ).json();
    assert.equal(pickupQuote.fulfillmentMethod, 'pickup');
    assert.equal(pickupQuote.quote.shippingAmount, '0.00');
    assert.equal(pickupQuote.quote.total, '25.00');

    // 2. Storefront checkout with fulfillmentMethod: 'pickup' creates PK-XXXXXX + scannable QR
    const bopisRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'shopper@example.com',
        firstName: 'Grace',
        lastName: 'Hopper',
        fulfillmentMethod: 'pickup',
        items: [{ sku: 'ROAST-25', quantity: 1 }],
      }),
    });
    assert.equal(bopisRes.status, 201);
    const bopis = await bopisRes.json();
    assert.equal(bopis.fulfillmentMethod, 'pickup');
    assert.equal(bopis.quote.shippingAmount, '0.00');
    assert.match(bopis.pickup.pickupCode, /^PK-[A-Z0-9]{6}$/);
    assert.ok(bopis.pickup.qrSvg.startsWith('<svg '));

    // Storefront receipt embeds Pickup Verification QR & code
    const rcptHtml = await (
      await fetch(
        `${info.url}/api/storefront/orders/${encodeURIComponent(bopis.order.orderNumber)}/receipt?email=shopper%40example.com`,
      )
    ).text();
    assert.ok(rcptHtml.includes(bopis.pickup.pickupCode));
    assert.ok(rcptHtml.includes('In-Store Pickup Code'));

    // Staff lists ready pickups, rejects wrong code (403), then completes via scanned QR payload (200)
    const readyList = await (
      await fetch(`${info.url}/api/pos/pickups?status=ready`, { headers: authHeaders })
    ).json();
    assert.equal(readyList.pickups.length, 1);
    assert.equal(readyList.pickups[0].orderNumber, bopis.order.orderNumber);

    const badCodeRes = await fetch(
      `${info.url}/api/pos/pickups/${encodeURIComponent(bopis.order.orderNumber)}/complete`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({ pickupCode: 'PK-WRONG1' }),
      },
    );
    assert.equal(badCodeRes.status, 403);

    const goodPickupRes = await fetch(
      `${info.url}/api/pos/pickups/${encodeURIComponent(bopis.order.orderNumber)}/complete`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({ pickupCode: bopis.pickup.pickupQrPayload }),
      },
    );
    assert.equal(goodPickupRes.status, 200);
    const completedPickup = await goodPickupRes.json();
    assert.equal(completedPickup.pickup.status, 'picked_up');

    // Duplicate handoff rejected with 409
    const dupPickupRes = await fetch(
      `${info.url}/api/pos/pickups/${encodeURIComponent(bopis.order.orderNumber)}/complete`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({ pickupCode: bopis.pickup.pickupCode }),
      },
    );
    assert.equal(dupPickupRes.status, 409);

    // 3. Printable 50x30mm thermal & A4 Barcode Labels
    const labelRes = await fetch(`${info.url}/api/pos/labels?skus=ROAST-25&qty=3&layout=thermal`, {
      headers: authHeaders,
    });
    assert.equal(labelRes.status, 200);
    assert.ok(labelRes.headers.get('content-security-policy').includes("default-src 'none'"));
    const labelHtml = await labelRes.text();
    assert.ok(labelHtml.includes('data-label-count="3"'));
    assert.ok(labelHtml.includes('@page{size:50mm 30mm'));
    assert.ok(labelHtml.includes('ROAST-25'));

    // 4. Governed POS Refund + Spend Cap + Restock + Cash Drawer Shift Z-Report Reconciliation
    const openShiftRes = await fetch(`${info.url}/api/pos/shifts/open`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ registerId: 'reg-b', openingFloat: '100.00' }),
    });
    assert.equal(openShiftRes.status, 201);
    const shiftId = (await openShiftRes.json()).shift.id;

    // Ring up POS cash sale of 2 bags ($50.00) on reg-b
    const posSaleRes = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        registerId: 'reg-b',
        items: [{ sku: 'ROAST-25', quantity: 2 }],
        paymentMethod: 'cash',
        tenderedAmount: '50.00',
      }),
    });
    assert.equal(posSaleRes.status, 201);
    const posSale = await posSaleRes.json();

    const stockBeforeRefund = (
      await (await fetch(`${info.url}/api/storefront/products`)).json()
    ).products.find((p) => p.sku === 'ROAST-25').availableQty;

    // Set operator refund spend cap to $30.00 -> $50.00 full refund MUST be blocked with 403!
    server.store.updateOperatorPolicy({ maxSingleRefundAmount: '30.00' }, 'admin');
    const cappedRes = await fetch(
      `${info.url}/api/pos/orders/${encodeURIComponent(posSale.order.orderNumber)}/refund`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({ registerId: 'reg-b', refundMethod: 'cash' }),
      },
    );
    assert.equal(cappedRes.status, 403);

    // Partial $25.00 cash refund of 1 bag with restock: true -> succeeds, restocks +1, deducts $25.00 from shift drawer!
    const ref1Res = await fetch(
      `${info.url}/api/pos/orders/${encodeURIComponent(posSale.order.orderNumber)}/refund`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({
          registerId: 'reg-b',
          refundMethod: 'cash',
          amount: '25.00',
          items: [{ sku: 'ROAST-25', quantity: 1 }],
          restock: true,
          reason: 'Customer changed mind',
        }),
      },
    );
    assert.equal(ref1Res.status, 201);
    const ref1 = await ref1Res.json();
    assert.equal(ref1.shiftId, shiftId);
    assert.equal(ref1.refund.amount, '25.00');
    assert.equal(ref1.restockedItems.length, 1);
    assert.equal(ref1.zReport.cashRefundsTotal, '25.00');
    assert.equal(ref1.zReport.expectedCash, '125.00'); // 100 float + 50 cash sale - 25 cash refund
    assert.match(ref1.refund.refundDigest, /^sha256:[0-9a-f]{64}$/);

    // Inventory immediately restocked by +1
    const stockAfterRefund = (
      await (await fetch(`${info.url}/api/storefront/products`)).json()
    ).products.find((p) => p.sku === 'ROAST-25').availableQty;
    assert.equal(stockAfterRefund, stockBeforeRefund + 1);

    // 80mm thermal Refund Credit Memo Receipt
    const memoRes = await fetch(`${info.url}${ref1.thermalReceiptUrl}`, { headers: authHeaders });
    assert.equal(memoRes.status, 200);
    const memoHtml = await memoRes.text();
    assert.ok(memoHtml.includes('@page{size:80mm auto'));
    assert.ok(memoHtml.includes(ref1.refund.refundDigest));

    // Remaining $25.00 refunded to card -> shift expectedCash stays $125.00
    const ref2Res = await fetch(
      `${info.url}/api/pos/orders/${encodeURIComponent(posSale.order.orderNumber)}/refund`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({
          registerId: 'reg-b',
          refundMethod: 'card',
          amount: '25.00',
          restock: false,
        }),
      },
    );
    assert.equal(ref2Res.status, 201);

    // Over-refunding ($1.00 more on $50.00 order already refunded $50.00) blocked with 409!
    const overRefRes = await fetch(
      `${info.url}/api/pos/orders/${encodeURIComponent(posSale.order.orderNumber)}/refund`,
      {
        method: 'POST',
        headers: authHeaders,
        body: JSON.stringify({ registerId: 'reg-b', refundMethod: 'cash', amount: '1.00' }),
      },
    );
    assert.equal(overRefRes.status, 409);

    // Close shift with countedCash '125.00' -> BALANCED with $25.00 cash refunds!
    const closeRes = await fetch(`${info.url}/api/pos/shifts/${shiftId}/close`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ countedCash: '125.00' }),
    });
    assert.equal(closeRes.status, 200);
    const closed = await closeRes.json();
    assert.equal(closed.zReport.cashRefundsTotal, '25.00');
    assert.equal(closed.zReport.expectedCash, '125.00');
    assert.equal(closed.zReport.cashVariance, '0.00');
    assert.equal(closed.zReport.cashVarianceStatus, 'balanced');
  } finally {
    await server.close();
  }
});
