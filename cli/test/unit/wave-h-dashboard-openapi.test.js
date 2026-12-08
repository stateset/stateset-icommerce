import assert from 'node:assert/strict';
import test from 'node:test';

import { createIcommerceServer, renderOperatorDashboard } from '../../src/server/index.js';
import {
  buildStorefrontOpenApiSpec,
  renderStorefrontApiDocsHtml,
} from '../../src/server/storefront-openapi.js';

// ---------------------------------------------------------------------------
// Unit: Operator Dashboard Omnichannel Control Tower & OpenAPI 3.1.0 Parity
// ---------------------------------------------------------------------------
test('Wave H unit: Operator Dashboard Control Tower panels (LTR & Arabic RTL) and OpenAPI 3.1.0 parity', () => {
  const dashEn = renderOperatorDashboard({ serverName: 'Global HQ', allowApply: true, lang: 'en' });
  assert.ok(dashEn.csp.includes("script-src 'nonce-"));
  assert.ok(dashEn.html.includes('id="wholesale-btn"'));
  assert.ok(dashEn.html.includes('id="labels-btn"'));
  assert.ok(dashEn.html.includes('id="apidocs-btn"'));
  assert.ok(dashEn.html.includes('id="order-einvoice-fmt"'));
  for (const fmt of ['ubl', 'xrechnung', 'fatturapa', 'cfdi', 'nfe', 'india-irn', 'zatca-phase2']) {
    assert.ok(dashEn.html.includes(`value="${fmt}"`), `Dashboard exposes e-invoice format ${fmt}`);
  }
  assert.ok(dashEn.html.includes('id="pos-control-card"'));
  assert.ok(dashEn.html.includes('id="locations-card"'));
  assert.ok(dashEn.html.includes('id="wholesale-card"'));
  assert.ok(dashEn.html.includes('/api/pos/shifts?limit=8'));
  assert.ok(dashEn.html.includes('/api/commerce/transfers?limit=8'));
  assert.ok(dashEn.html.includes('/api/wholesale/quotes?limit=10'));

  // Arabic RTL layout preserves Control Tower cleanly
  const dashAr = renderOperatorDashboard({ serverName: 'Riyadh HQ', allowApply: true, lang: 'ar' });
  assert.ok(dashAr.html.includes('dir="rtl"'));
  assert.ok(dashAr.html.includes('id="wholesale-card"'));

  // OpenAPI 3.1.0 spec covers BOPIS, pickup locations, B2B wholesale & PWA manifests
  const spec = buildStorefrontOpenApiSpec({
    storeName: 'Global HQ',
    currency: 'EUR',
    version: '2.1.0',
  });
  assert.equal(spec.openapi, '3.1.0');
  assert.deepEqual(spec.components.schemas.QuoteRequest.properties.fulfillmentMethod.enum, [
    'shipping',
    'pickup',
  ]);
  assert.deepEqual(spec.components.schemas.CheckoutRequest.properties.fulfillmentMethod.enum, [
    'shipping',
    'pickup',
  ]);
  for (const ep of [
    '/api/storefront/locations',
    '/api/wholesale/tiers',
    '/api/wholesale/quote-preview',
    '/api/wholesale/quotes',
    '/api/wholesale/quotes/{ref}/document',
    '/shop/manifest.webmanifest',
    '/pos/manifest.webmanifest',
  ]) {
    assert.ok(spec.paths[ep], `OpenAPI spec documents ${ep}`);
  }

  const docs = renderStorefrontApiDocsHtml({ storeName: 'Global HQ', currency: 'EUR' });
  assert.ok(docs.html.includes('href="/wholesale"'));
  assert.ok(docs.html.includes('href="/pos"'));
  assert.ok(docs.csp.includes("script-src 'nonce-"));
});

// ---------------------------------------------------------------------------
// E2E Live HTTP: Dashboard, OpenAPI JSON & Interactive Explorer
// ---------------------------------------------------------------------------
test('Wave H E2E HTTP: live Dashboard Control Tower, OpenAPI 3.1.0 spec & Interactive Explorer', async () => {
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: true,
    enableMcp: false,
    enableSchedulerTicker: false,
  });
  const info = await server.start();
  try {
    const dashRes = await fetch(`${info.url}/?lang=de`);
    assert.equal(dashRes.status, 200);
    assert.ok(dashRes.headers.get('content-security-policy').includes("script-src 'nonce-"));
    const dashHtml = await dashRes.text();
    assert.ok(dashHtml.includes('id="pos-control-card"'));
    assert.ok(dashHtml.includes('id="locations-card"'));
    assert.ok(dashHtml.includes('id="wholesale-card"'));

    const oaRes = await fetch(`${info.url}/api/storefront/openapi.json`);
    assert.equal(oaRes.status, 200);
    const spec = await oaRes.json();
    assert.equal(spec.openapi, '3.1.0');
    assert.ok(spec.paths['/api/storefront/locations']);
    assert.ok(spec.paths['/api/wholesale/quotes']);
    assert.ok(spec.paths['/pos/manifest.webmanifest']);

    const docsRes = await fetch(`${info.url}/api/storefront/docs`);
    assert.equal(docsRes.status, 200);
    const docsHtml = await docsRes.text();
    assert.ok(docsHtml.includes('href="/wholesale"'));
    assert.ok(docsHtml.includes('/api/wholesale/quote-preview'));
  } finally {
    await server.close();
  }
});
