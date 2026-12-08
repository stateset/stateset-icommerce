import assert from 'node:assert/strict';
import test from 'node:test';

import {
  calculateWholesaleQuote,
  computeDueDateIso,
  createIcommerceServer,
  renderWholesalePortalHtml,
  renderWholesaleQuoteDocumentHtml,
} from '../../src/server/index.js';

// ---------------------------------------------------------------------------
// Unit: Pure-BigInt B2B Wholesale Pricing, EU Reverse Charge & Pro-Forma HTML
// ---------------------------------------------------------------------------
test('Wave G unit: calculateWholesaleQuote pure-BigInt math, SKU tiers, JPY, EU reverse charge & CSP docs', () => {
  const customTiers = [
    { id: 't1', sku: null, minQty: 10, discountBps: 1000, label: '10+ (10%)' },
    { id: 't2', sku: null, minQty: 50, discountBps: 2000, label: '50+ (20%)' },
    { id: 't3', sku: 'SKU-PRO', minQty: 25, discountBps: 2500, label: 'PRO 25+ (25%)' },
  ];

  // 50 x $19.99 @ 20% off -> exact discountedUnit = $15.99 -> lineTotal = $799.50 (zero float drift)
  const quoteUsd = calculateWholesaleQuote({
    items: [
      { sku: 'SKU-STD', name: 'Standard Widget', quantity: 50, unitPrice: '19.99' },
      { sku: 'SKU-PRO', name: 'Pro Kit', quantity: 25, unitPrice: '40.00' },
    ],
    tiers: customTiers,
    currency: 'USD',
    taxRateBps: 800,
    pricesIncludeTax: false,
    paymentTerms: 'net_60',
    issuedAt: new Date('2026-01-01T00:00:00Z'),
  });
  assert.equal(quoteUsd.dueDate, '2026-03-02');
  assert.equal(quoteUsd.items[0].unitPrice, '15.99');
  assert.equal(quoteUsd.items[0].lineTotal, '799.50');
  assert.equal(quoteUsd.items[1].unitPrice, '30.00');
  assert.equal(quoteUsd.items[1].lineTotal, '750.00');
  assert.equal(quoteUsd.subtotal, '1999.50');
  assert.equal(quoteUsd.volumeDiscount, '450.00');
  assert.equal(quoteUsd.discountedSubtotal, '1549.50');
  assert.equal(quoteUsd.taxAmount, '123.96');
  assert.equal(quoteUsd.total, '1673.46');
  assert.match(quoteUsd.quoteDigest, /^sha256:[0-9a-f]{64}$/);

  // 0-decimal JPY
  const quoteJpy = calculateWholesaleQuote({
    items: [{ sku: 'TEA-JP', name: 'Matcha Tin', quantity: 100, unitPrice: '1200' }],
    currency: 'JPY',
    taxRateBps: 1000,
    pricesIncludeTax: true,
    paymentTerms: 'net_30',
  });
  assert.equal(quoteJpy.items[0].unitPrice, '840');
  assert.equal(quoteJpy.items[0].lineTotal, '84000');
  assert.equal(quoteJpy.volumeDiscount, '36000');
  assert.equal(quoteJpy.total, '84000');

  // EU B2B Reverse Charge: DE seller -> FR VAT buyer => 0% VAT
  const euRc = calculateWholesaleQuote({
    items: [{ sku: 'COFFEE', name: 'Roast', quantity: 10, unitPrice: '50.00' }],
    currency: 'EUR',
    taxRateBps: 1900,
    sellerCountry: 'DE',
    buyerCountry: 'FR',
    buyerTaxId: 'FR12345678901',
    paymentTerms: 'net_30',
  });
  assert.equal(euRc.reverseChargeApplied, true);
  assert.equal(euRc.taxAmount, '0.00');
  assert.equal(euRc.total, '450.00');
  assert.equal(computeDueDateIso('net_15', new Date('2026-06-01T00:00:00Z')), '2026-06-16');

  // Portal & Pro-Forma Document CSP + XSS escaping
  const portal = renderWholesalePortalHtml({
    storeName: 'Acme <B2B>',
    currency: 'EUR',
    allowApply: true,
  });
  assert.ok(portal.html.includes('Acme &lt;B2B&gt;'));
  assert.ok(portal.csp.includes("script-src 'nonce-"));

  const doc = renderWholesaleQuoteDocumentHtml({
    storeName: 'Acme B2B',
    quote: {
      ...euRc,
      quoteNumber: 'QT-TEST01',
      status: 'approved',
      companyName: '<script>bad</script> GmbH',
      contactEmail: 'buyer@example.fr',
      poNumber: 'PO-42',
      createdAt: '2026-12-08T10:00:00Z',
    },
  });
  assert.ok(doc.html.includes('PRO-FORMA QUOTE'));
  assert.ok(doc.html.includes('&lt;script&gt;bad&lt;/script&gt; GmbH'));
  assert.ok(!doc.html.includes('<script>bad</script>'));
  assert.ok(doc.csp.includes("default-src 'none'"));
});

// ---------------------------------------------------------------------------
// E2E Live HTTP: Multi-Location Stores, Atomic Transfers & B2B Quote->Order->E-Invoice
// ---------------------------------------------------------------------------
test('Wave G E2E HTTP: multi-location inventory, atomic transfers (shortfall/receive/cancel), B2B portal, EU reverse charge & 1-click order/e-invoice conversion', async () => {
  const adminToken = 'ss_srv_waveg_admin_token_54321';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: true,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Ops Lead', role: 'admin', token: adminToken }],
  });
  const info = await server.start();
  const authHeaders = {
    Authorization: `Bearer ${adminToken}`,
    'Content-Type': 'application/json',
  };

  try {
    // Configure DACH EU seller (Germany, EUR, 19% VAT, EU reverse charge enabled)
    server.store.updateStorefrontConfig({
      storeName: 'Berlin Roastery GmbH',
      currency: 'EUR',
      taxRateBps: 1900,
      pricesIncludeTax: false,
      compliance: {
        sellerCountry: 'DE',
        taxIdLabel: 'USt-IdNr.',
        taxIdNumber: 'DE123456789',
        enableEuReverseCharge: true,
      },
    });

    const prod = await server.commerce.products.create({
      name: 'Wholesale Espresso 1kg',
      description: 'Commercial roast',
      variants: [{ sku: 'ESPRESSO-1KG', name: '1kg Bag', price: 40.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'ESPRESSO-1KG',
      name: 'Wholesale Espresso 1kg',
      initialQuantity: 500,
    });

    // 1. Health advertises wholesale & locations capabilities
    const health = await (await fetch(`${info.url}/health`)).json();
    assert.equal(health.capabilities.wholesale, true);
    assert.equal(health.capabilities.locations, true);

    // 2. Multi-Location Retail Stores & Public Pickup Discovery
    const whRes = await fetch(`${info.url}/api/commerce/locations`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        code: 'wh-central',
        name: 'Central Berlin Warehouse',
        type: 'warehouse',
        countryCode: 'DE',
        currency: 'EUR',
        pickupEnabled: false,
      }),
    });
    assert.equal(whRes.status, 201);

    const storeRes = await fetch(`${info.url}/api/commerce/locations`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        code: 'store-mitte',
        name: 'Berlin Mitte Flagship',
        type: 'retail',
        address: 'Torstrasse 42, Berlin',
        countryCode: 'DE',
        currency: 'EUR',
        pickupEnabled: true,
      }),
    });
    assert.equal(storeRes.status, 201);

    // Duplicate location code rejected with 409
    const dupLocRes = await fetch(`${info.url}/api/commerce/locations`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ code: 'store-mitte', name: 'Duplicate' }),
    });
    assert.equal(dupLocRes.status, 409);

    // Public storefront locations only returns pickup-enabled retail store
    const pubLocs = await (await fetch(`${info.url}/api/storefront/locations`)).json();
    assert.equal(pubLocs.locations.length, 1);
    assert.equal(pubLocs.locations[0].code, 'store-mitte');

    // Seed warehouse stock (50 units, reorder point 15)
    const setInvRes = await fetch(`${info.url}/api/commerce/locations/wh-central/inventory`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ sku: 'ESPRESSO-1KG', quantity: 50, reorderPoint: 15 }),
    });
    assert.equal(setInvRes.status, 200);

    // Shortfall transfer (100 > 50) fails atomically with 409; warehouse stock unchanged
    const badXfrRes = await fetch(`${info.url}/api/commerce/transfers`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        fromLocation: 'wh-central',
        toLocation: 'store-mitte',
        items: [{ sku: 'ESPRESSO-1KG', quantity: 100 }],
      }),
    });
    assert.equal(badXfrRes.status, 409);

    // Valid transfer of 20 units: wh-central -> store-mitte
    const xfr1Res = await fetch(`${info.url}/api/commerce/transfers`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        fromLocation: 'wh-central',
        toLocation: 'store-mitte',
        items: [{ sku: 'ESPRESSO-1KG', quantity: 20 }],
        note: 'Weekly flagship replenishment',
      }),
    });
    assert.equal(xfr1Res.status, 201);
    const xfr1 = (await xfr1Res.json()).transfer;
    assert.equal(xfr1.status, 'in_transit');

    // Warehouse now has 30 in stock
    let whInv = await (
      await fetch(`${info.url}/api/commerce/locations/wh-central/inventory`, {
        headers: authHeaders,
      })
    ).json();
    assert.equal(whInv.items[0].quantity, 30);

    // Receive transfer -> store-mitte gets +20
    const recvRes = await fetch(`${info.url}/api/commerce/transfers/${xfr1.id}/receive`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({}),
    });
    assert.equal(recvRes.status, 200);
    assert.equal((await recvRes.json()).transfer.status, 'received');

    // Double receive rejected with 409
    const dupRecv = await fetch(`${info.url}/api/commerce/transfers/${xfr1.id}/receive`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({}),
    });
    assert.equal(dupRecv.status, 409);

    const storeInv = await (
      await fetch(`${info.url}/api/commerce/locations/store-mitte/inventory`, {
        headers: authHeaders,
      })
    ).json();
    assert.equal(storeInv.items[0].quantity, 20);

    // Second transfer of 10 units cancelled -> atomically restores wh-central back to 30
    const xfr2 = (
      await (
        await fetch(`${info.url}/api/commerce/transfers`, {
          method: 'POST',
          headers: authHeaders,
          body: JSON.stringify({
            fromLocation: 'wh-central',
            toLocation: 'store-mitte',
            items: [{ sku: 'ESPRESSO-1KG', quantity: 10 }],
          }),
        })
      ).json()
    ).transfer;
    const cancelRes = await fetch(`${info.url}/api/commerce/transfers/${xfr2.id}/cancel`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({}),
    });
    assert.equal(cancelRes.status, 200);
    whInv = await (
      await fetch(`${info.url}/api/commerce/locations/wh-central/inventory`, {
        headers: authHeaders,
      })
    ).json();
    assert.equal(whInv.items[0].quantity, 30);

    // 3. B2B Wholesale Portal, Custom SKU Tier, EU Reverse Charge & 1-Click Order/E-Invoice Conversion
    const portalRes = await fetch(`${info.url}/wholesale`);
    assert.equal(portalRes.status, 200);
    assert.ok(portalRes.headers.get('content-security-policy').includes("script-src 'nonce-"));
    assert.ok((await portalRes.text()).includes('B2B Wholesale'));

    // Add custom SKU tier: 25+ bags of ESPRESSO-1KG => 25% off
    const tierRes = await fetch(`${info.url}/api/wholesale/tiers`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        sku: 'ESPRESSO-1KG',
        minQty: 25,
        discountBps: 2500,
        label: 'Pallet 25+ (25% off)',
      }),
    });
    assert.equal(tierRes.status, 201);

    // Live quote preview for French B2B buyer: 30 x EUR 40.00 = 1200.00 - 300.00 (25%) = 900.00, 0% EU Reverse Charge VAT!
    const prevRes = await fetch(`${info.url}/api/wholesale/quote-preview`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'ESPRESSO-1KG', quantity: 30 }],
        buyerCountry: 'FR',
        buyerTaxId: 'FR99887766554',
        paymentTerms: 'net_60',
      }),
    });
    assert.equal(prevRes.status, 200);
    const prev = (await prevRes.json()).quote;
    assert.equal(prev.subtotal, '1200.00');
    assert.equal(prev.volumeDiscount, '300.00');
    assert.equal(prev.reverseChargeApplied, true);
    assert.equal(prev.taxAmount, '0.00');
    assert.equal(prev.total, '900.00');

    // Submit Wholesale PO Quote
    const subRes = await fetch(`${info.url}/api/wholesale/quotes`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        companyName: 'Paris Cafe Group SAS',
        contactEmail: 'purchasing@pariscafe.fr',
        poNumber: 'PO-2026-881',
        buyerCountry: 'FR',
        buyerTaxId: 'FR99887766554',
        paymentTerms: 'net_60',
        items: [{ sku: 'ESPRESSO-1KG', quantity: 30 }],
      }),
    });
    assert.equal(subRes.status, 201);
    const submitted = await subRes.json();
    const quoteNum = submitted.quote.quoteNumber;
    assert.equal(submitted.quote.total, '900.00');

    // IDOR check on public Pro-Forma Quote document
    const wrongEmailDoc = await fetch(
      `${info.url}/api/wholesale/quotes/${encodeURIComponent(quoteNum)}/document?email=intruder@evil.com`,
    );
    assert.equal(wrongEmailDoc.status, 404);

    const rightEmailDoc = await fetch(`${info.url}${submitted.documentUrl}`);
    assert.equal(rightEmailDoc.status, 200);
    const docHtml = await rightEmailDoc.text();
    assert.ok(docHtml.includes('PO-2026-881'));
    assert.ok(docHtml.includes(submitted.quote.quoteDigest));

    // Approve & 1-click convert B2B Quote -> Live Exact-Decimal Order + UBL E-Invoice
    const approveRes = await fetch(
      `${info.url}/api/wholesale/quotes/${encodeURIComponent(quoteNum)}/approve`,
      { method: 'POST', headers: authHeaders, body: JSON.stringify({}) },
    );
    assert.equal(approveRes.status, 200);
    assert.equal((await approveRes.json()).quote.status, 'approved');

    const convertRes = await fetch(
      `${info.url}/api/wholesale/quotes/${encodeURIComponent(quoteNum)}/convert`,
      { method: 'POST', headers: authHeaders, body: JSON.stringify({}) },
    );
    assert.equal(convertRes.status, 201);
    const converted = await convertRes.json();
    assert.equal(converted.quote.status, 'converted');
    assert.equal(converted.order.totalAmount, '900.00');
    assert.ok(converted.eInvoiceUrl.includes('/e-invoice'));

    // Duplicate conversion blocked with 409
    const dupConvert = await fetch(
      `${info.url}/api/wholesale/quotes/${encodeURIComponent(quoteNum)}/convert`,
      { method: 'POST', headers: authHeaders, body: JSON.stringify({}) },
    );
    assert.equal(dupConvert.status, 409);

    // Fetch generated UBL 2.1 E-Invoice for the converted B2B order
    const einvRes = await fetch(`${info.url}${converted.eInvoiceUrl}`, { headers: authHeaders });
    assert.equal(einvRes.status, 200);
    const einvXml = await einvRes.text();
    assert.ok(einvXml.includes('<Invoice ') && einvXml.includes('900.00'));
  } finally {
    await server.close();
  }
});
