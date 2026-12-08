import assert from 'node:assert/strict';
import test from 'node:test';

import {
  buildPwaManifest,
  computePosShiftZReport,
  createIcommerceServer,
  renderPosRegister,
  renderPosServiceWorkerJs,
  renderPosZReportHtml,
  renderPublicStorefront,
  renderPwaIconSvg,
} from '../../src/server/index.js';

// ---------------------------------------------------------------------------
// Unit: Pure-BigInt POS Shift Z-Report Math & Multi-Currency Precision
// ---------------------------------------------------------------------------
test('Wave E unit: computePosShiftZReport pure-BigInt math across USD & 0-decimal JPY', () => {
  const baseShift = {
    id: 'shift_001',
    registerId: 'reg-main',
    cashier: 'Ada Lovelace',
    status: 'closed',
    currency: 'USD',
    openingFloat: '200.00',
    countedCash: '179.99',
    openedAt: '2026-12-08T08:00:00Z',
    closedAt: '2026-12-08T18:00:00Z',
  };
  const events = [
    {
      type: 'sale',
      paymentMethod: 'cash',
      amount: '49.99',
      taxAmount: '4.12',
      cashDelta: '49.99',
    },
    {
      type: 'sale',
      paymentMethod: 'card',
      amount: '120.00',
      taxAmount: '9.90',
      cashDelta: '0.00',
    },
    {
      // Split sale: $50.00 total paid with $30 cash + $25 pix_qr -> $5 cash change -> net +$25.00 drawer cash
      type: 'sale',
      paymentMethod: 'split',
      amount: '50.00',
      taxAmount: '4.00',
      cashDelta: '25.00',
    },
    { type: 'cash_in', paymentMethod: 'cash', amount: '15.00', cashDelta: '15.00' },
    { type: 'cash_out', paymentMethod: 'cash', amount: '100.00', cashDelta: '-100.00' },
    { type: 'refund', paymentMethod: 'cash', amount: '10.00', cashDelta: '-10.00' },
  ];

  // Expected drawer cash: 200.00 + 49.99 + 25.00 + 15.00 - 100.00 - 10.00 = 179.99
  const balanced = computePosShiftZReport({ shift: baseShift, events });
  assert.equal(balanced.orderCount, 3);
  assert.equal(balanced.cashEventCount, 3);
  assert.equal(balanced.grossSalesTotal, '219.99');
  assert.equal(balanced.taxCollectedTotal, '18.02');
  assert.equal(balanced.openingFloat, '200.00');
  assert.equal(balanced.cashSalesTotal, '74.99');
  assert.equal(balanced.cashInTotal, '15.00');
  assert.equal(balanced.cashOutTotal, '100.00');
  assert.equal(balanced.cashRefundsTotal, '10.00');
  assert.equal(balanced.expectedCash, '179.99');
  assert.equal(balanced.countedCash, '179.99');
  assert.equal(balanced.cashVariance, '0.00');
  assert.equal(balanced.cashVarianceStatus, 'balanced');
  assert.deepEqual(balanced.byPaymentMethod, {
    card: { count: 1, total: '120.00' },
    cash: { count: 1, total: '49.99' },
    split: { count: 1, total: '50.00' },
  });
  assert.match(balanced.zReportDigest, /^sha256:[0-9a-f]{64}$/);

  // Over variance (+5.01)
  const over = computePosShiftZReport({
    shift: { ...baseShift, countedCash: '185.00' },
    events,
  });
  assert.equal(over.cashVariance, '+5.01');
  assert.equal(over.cashVarianceStatus, 'over');
  assert.notEqual(over.zReportDigest, balanced.zReportDigest);

  // Short variance (-9.99)
  const shortRep = computePosShiftZReport({
    shift: { ...baseShift, countedCash: '170.00' },
    events,
  });
  assert.equal(shortRep.cashVariance, '-9.99');
  assert.equal(shortRep.cashVarianceStatus, 'short');

  // 0-decimal currency (JPY)
  const jpy = computePosShiftZReport({
    shift: {
      id: 'shift_jpy',
      registerId: 'tokyo-1',
      cashier: 'Kenji',
      status: 'closed',
      currency: 'JPY',
      openingFloat: '20000',
      countedCash: '13500',
      openedAt: '2026-12-08T00:00:00Z',
      closedAt: '2026-12-08T12:00:00Z',
    },
    events: [
      { type: 'sale', paymentMethod: 'cash', amount: '3500', taxAmount: '318', cashDelta: '3500' },
      { type: 'cash_out', paymentMethod: 'cash', amount: '10000', cashDelta: '-10000' },
    ],
  });
  assert.equal(jpy.expectedCash, '13500');
  assert.equal(jpy.countedCash, '13500');
  assert.equal(jpy.cashVariance, '0');
  assert.equal(jpy.cashVarianceStatus, 'balanced');
});

// ---------------------------------------------------------------------------
// Unit: 80mm Thermal / A4 Z-Report HTML, PWA Assets & Strict CSP
// ---------------------------------------------------------------------------
test('Wave E unit: 80mm Z-report HTML, PWA manifests, SVG icons, SW & strict CSP headers', () => {
  const zReport = computePosShiftZReport({
    shift: {
      id: 'shift_xss',
      registerId: 'reg-1',
      cashier: '<script>alert(1)</script>',
      status: 'closed',
      currency: 'EUR',
      openingFloat: '100.00',
      countedCash: '100.00',
      openedAt: '2026-12-08T09:00:00Z',
      closedAt: '2026-12-08T17:00:00Z',
    },
    events: [],
  });

  const thermal = renderPosZReportHtml({
    storeName: 'Berlin <Shop>',
    zReport,
    layout: 'thermal',
    accentColor: '#10b981',
  });
  assert.ok(thermal.html.includes('@page{size:80mm auto'));
  assert.ok(thermal.html.includes('data-layout="thermal"'));
  assert.ok(thermal.html.includes(zReport.zReportDigest));
  assert.ok(!thermal.html.includes('<script>alert(1)</script>'));
  assert.ok(thermal.html.includes('&lt;script&gt;alert(1)&lt;/script&gt;'));
  assert.ok(thermal.csp.includes("default-src 'none'"));

  const a4 = renderPosZReportHtml({ storeName: 'Berlin Shop', zReport, layout: 'a4' });
  assert.ok(a4.html.includes('data-layout="a4"'));
  assert.ok(!a4.html.includes('@page{size:80mm auto'));

  const manifest = buildPwaManifest({ appName: 'Tokyo Flagship POS', themeColor: '#059669' });
  assert.equal(manifest.display, 'standalone');
  assert.equal(manifest.start_url, '/pos');
  assert.equal(manifest.icons[0].type, 'image/svg+xml');

  const iconSvg = renderPwaIconSvg({ accentColor: '#059669', label: 'POS' });
  assert.ok(iconSvg.startsWith('<svg ') && iconSvg.includes('POS'));

  const swJs = renderPosServiceWorkerJs();
  assert.ok(swJs.includes("req.method !== 'GET'"));
  assert.ok(swJs.includes('url.origin !== self.location.origin'));
  assert.ok(swJs.includes("url.pathname.startsWith('/api/auth/')"));

  const posPage = renderPosRegister({ serverName: 'Flagship', allowApply: true });
  assert.ok(posPage.html.includes('<link rel="manifest" href="/pos/manifest.webmanifest"'));
  assert.ok(posPage.html.includes("navigator.serviceWorker.register('/pos/sw.js'"));
  assert.ok(posPage.html.includes('pos-shift-modal'));
  assert.ok(posPage.csp.includes("worker-src 'self'"));
  assert.ok(posPage.csp.includes("manifest-src 'self'"));

  const shopPage = renderPublicStorefront({ storeName: 'Flagship' });
  assert.ok(shopPage.html.includes('<link rel="manifest" href="/shop/manifest.webmanifest"'));
  assert.ok(shopPage.csp.includes("manifest-src 'self'"));
});

// ---------------------------------------------------------------------------
// End-to-End Live HTTP Server Test: PWA Assets, Shifts, Checkout & 80mm Z-Report
// ---------------------------------------------------------------------------
test('Wave E E2E HTTP: PWA offline assets, preview-only guard, shift lifecycle, split/cash sales & 80mm Z-report', async () => {
  const adminToken = 'ss_srv_wavee_admin_token_12345';

  // 1. Preview-only server (allowApply: false) must enforce write guard (403) and auth (401)
  const previewServer = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: false,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Cashier', role: 'admin', token: adminToken }],
  });
  const previewInfo = await previewServer.start();
  try {
    const unauth = await fetch(`${previewInfo.url}/api/pos/shifts`);
    assert.equal(unauth.status, 401);

    const blocked = await fetch(`${previewInfo.url}/api/pos/shifts/open`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${adminToken}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ registerId: 'reg-1', openingFloat: '100.00' }),
    });
    assert.equal(blocked.status, 403);
  } finally {
    await previewServer.close();
  }

  // 2. Live register server (allowApply: true)
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: true,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Alice Cashier', role: 'admin', token: adminToken }],
  });
  const info = await server.start();
  const authHeaders = {
    Authorization: `Bearer ${adminToken}`,
    'Content-Type': 'application/json',
  };

  try {
    // Public PWA endpoints work without auth
    const posManifestRes = await fetch(`${info.url}/pos/manifest.webmanifest`);
    assert.equal(posManifestRes.status, 200);
    assert.ok(posManifestRes.headers.get('content-type').includes('application/manifest+json'));
    const posManifest = await posManifestRes.json();
    assert.equal(posManifest.start_url, '/pos');
    assert.equal(posManifest.display, 'standalone');

    const posIconRes = await fetch(`${info.url}/pos/icon.svg`);
    assert.equal(posIconRes.status, 200);
    assert.ok(posIconRes.headers.get('content-type').includes('image/svg+xml'));
    assert.ok((await posIconRes.text()).includes('<svg '));

    const swRes = await fetch(`${info.url}/pos/sw.js`);
    assert.equal(swRes.status, 200);
    assert.equal(swRes.headers.get('service-worker-allowed'), '/pos');
    assert.ok((await swRes.text()).includes('CACHE_NAME'));

    const shopManifestRes = await fetch(`${info.url}/shop/manifest.webmanifest`);
    assert.equal(shopManifestRes.status, 200);
    const shopManifest = await shopManifestRes.json();
    assert.equal(shopManifest.start_url, '/shop');

    const shopIconRes = await fetch(`${info.url}/shop/icon.svg`);
    assert.equal(shopIconRes.status, 200);

    // Seed a product with exact price 20.00 and zero tax for crystal-clear shift verification
    server.store.updateStorefrontConfig({
      storeName: 'Wave E Market',
      currency: 'USD',
      taxRateBps: 0,
      pricesIncludeTax: false,
    });
    const prod = await server.commerce.products.create({
      name: 'Espresso Beans',
      description: 'Single-origin roast',
      variants: [{ sku: 'COFFEE-20', name: '1lb Bag', price: 20.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'COFFEE-20',
      name: 'Espresso Beans',
      initialQuantity: 50,
    });

    // No open shift initially
    const emptyCur = await (
      await fetch(`${info.url}/api/pos/shifts/current?registerId=reg-a`, { headers: authHeaders })
    ).json();
    assert.equal(emptyCur.shift, null);

    // Open shift with $100.00 float
    const openRes = await fetch(`${info.url}/api/pos/shifts/open`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        registerId: 'reg-a',
        openingFloat: '100.00',
        notes: 'Morning shift',
      }),
    });
    assert.equal(openRes.status, 201);
    const opened = await openRes.json();
    const shiftId = opened.shift.id;
    assert.equal(opened.shift.openingFloat, '100.00');
    assert.equal(opened.zReport.expectedCash, '100.00');

    // Duplicate open shift on same register returns 409
    const dupOpen = await fetch(`${info.url}/api/pos/shifts/open`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ registerId: 'reg-a', openingFloat: '50.00' }),
    });
    assert.equal(dupOpen.status, 409);

    // Sale 1: Cash $20.00 (customer tenders $50.00, change due $30.00 -> net +$20.00 drawer cash)
    const sale1Res = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        registerId: 'reg-a',
        items: [{ sku: 'COFFEE-20', quantity: 1 }],
        paymentMethod: 'cash',
        tenderedAmount: '50.00',
      }),
    });
    assert.equal(sale1Res.status, 201);
    const sale1 = await sale1Res.json();
    assert.equal(sale1.shiftId, shiftId);
    assert.equal(sale1.cash.changeDue, '30.00');

    // Sale 2: Split tender on 2 bags ($40.00): $25.00 cash + $20.00 card -> $5.00 change -> net +$20.00 drawer cash
    const sale2Res = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        registerId: 'reg-a',
        items: [{ sku: 'COFFEE-20', quantity: 2 }],
        paymentMethod: 'split',
        splitPayments: [
          { method: 'cash', amount: '25.00' },
          { method: 'card', amount: '20.00' },
        ],
      }),
    });
    assert.equal(sale2Res.status, 201);
    const sale2 = await sale2Res.json();
    assert.equal(sale2.shiftId, shiftId);
    assert.equal(sale2.splitTender.changeDue, '5.00');

    // Sale 3: Pure Card $20.00 -> +$0.00 drawer cash
    const sale3Res = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        registerId: 'reg-a',
        items: [{ sku: 'COFFEE-20', quantity: 1 }],
        paymentMethod: 'card',
      }),
    });
    assert.equal(sale3Res.status, 201);

    // Cash In +$15.00, Cash Drop (cash_out) -$40.00
    const cashInRes = await fetch(`${info.url}/api/pos/shifts/${shiftId}/cash-event`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ type: 'cash_in', amount: '15.00', note: 'Extra change roll' }),
    });
    assert.equal(cashInRes.status, 201);

    const cashOutRes = await fetch(`${info.url}/api/pos/shifts/${shiftId}/cash-event`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ type: 'cash_out', amount: '40.00', note: 'Midday safe drop' }),
    });
    assert.equal(cashOutRes.status, 201);

    // Live X-Report check:
    // Opening 100.00 + Sale1 cash 20.00 + Sale2 net cash 20.00 + cash_in 15.00 - cash_out 40.00 = 115.00
    // Gross sales = 20.00 + 40.00 + 20.00 = 80.00
    const curShift = await (
      await fetch(`${info.url}/api/pos/shifts/current?registerId=reg-a`, { headers: authHeaders })
    ).json();
    assert.equal(curShift.shift.id, shiftId);
    assert.equal(curShift.zReport.orderCount, 3);
    assert.equal(curShift.zReport.cashEventCount, 2);
    assert.equal(curShift.zReport.grossSalesTotal, '80.00');
    assert.equal(curShift.zReport.cashSalesTotal, '40.00');
    assert.equal(curShift.zReport.expectedCash, '115.00');

    // Close shift with exact counted cash 115.00
    const closeRes = await fetch(`${info.url}/api/pos/shifts/${shiftId}/close`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ countedCash: '115.00', notes: 'Balanced to the cent' }),
    });
    assert.equal(closeRes.status, 200);
    const closed = await closeRes.json();
    assert.equal(closed.shift.status, 'closed');
    assert.equal(closed.zReport.cashVarianceStatus, 'balanced');
    assert.equal(closed.zReport.cashVariance, '0.00');
    assert.match(closed.zReport.zReportDigest, /^sha256:[0-9a-f]{64}$/);
    assert.ok(closed.thermalZReportUrl.includes('layout=thermal'));

    // Closed shift rejects further cash events & double close with 409
    const postCloseEv = await fetch(`${info.url}/api/pos/shifts/${shiftId}/cash-event`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ type: 'cash_in', amount: '5.00' }),
    });
    assert.equal(postCloseEv.status, 409);

    const doubleClose = await fetch(`${info.url}/api/pos/shifts/${shiftId}/close`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ countedCash: '115.00' }),
    });
    assert.equal(doubleClose.status, 409);

    // Fetch Z-Report in JSON, 80mm thermal HTML, and A4 HTML
    const zJson = await (
      await fetch(`${info.url}/api/pos/shifts/${shiftId}/z-report?format=json`, {
        headers: authHeaders,
      })
    ).json();
    assert.equal(zJson.zReport.zReportDigest, closed.zReport.zReportDigest);

    const zThermalRes = await fetch(
      `${info.url}/api/pos/shifts/${shiftId}/z-report?layout=thermal`,
      { headers: authHeaders },
    );
    assert.equal(zThermalRes.status, 200);
    assert.ok(zThermalRes.headers.get('content-security-policy').includes("default-src 'none'"));
    const zThermalHtml = await zThermalRes.text();
    assert.ok(zThermalHtml.includes('@page{size:80mm auto'));
    assert.ok(zThermalHtml.includes('Wave E Market'));
    assert.ok(zThermalHtml.includes(closed.zReport.zReportDigest));

    const zA4Res = await fetch(`${info.url}/api/pos/shifts/${shiftId}/z-report?layout=a4`, {
      headers: authHeaders,
    });
    assert.equal(zA4Res.status, 200);
    assert.ok((await zA4Res.text()).includes('data-layout="a4"'));

    // Shift history filter
    const listData = await (
      await fetch(`${info.url}/api/pos/shifts?registerId=reg-a&status=closed`, {
        headers: authHeaders,
      })
    ).json();
    assert.equal(listData.shifts.length, 1);
    assert.equal(listData.shifts[0].zReportDigest, closed.zReport.zReportDigest);
  } finally {
    await server.close();
  }
});
