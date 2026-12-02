import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { Commerce } from '@stateset/embedded';
import {
  exportNetSuiteJournalCsv,
  exportTrialBalanceCsv,
} from '../../src/compliance/accounting-export.js';
import {
  ingestExternalOrder,
  provisionChannel,
  resolvePurgatoryOrder,
  syncChannelCatalog,
} from '../../src/adapters/channel-sync-pipeline.js';
import {
  importCarrierRateCard,
  importTaxRatesCsv,
} from '../../src/adapters/tax-shipping-connectors.js';

describe('Real-world commerce ecosystem connectors (real native SQLite)', () => {
  it('exports balanced NetSuite Journal CSV & GL Trial Balance CSV and rejects unbalanced entries', async () => {
    const commerce = new Commerce(':memory:');
    await commerce.generalLedger.initializeChartOfAccounts();

    const accounts = await commerce.generalLedger.listAccounts({});
    const cash = accounts.find(
      (a) => a.isPosting && !a.isHeader && a.accountType.toLowerCase() === 'asset',
    );
    const revenue = accounts.find(
      (a) => a.isPosting && !a.isHeader && a.accountType.toLowerCase() === 'revenue',
    );
    assert.ok(cash && revenue, 'Default CoA must include posting Asset and Revenue accounts');

    const now = new Date();
    const y = now.getUTCFullYear();
    const m = String(now.getUTCMonth() + 1).padStart(2, '0');
    const lastDay = new Date(Date.UTC(y, now.getUTCMonth() + 1, 0)).getUTCDate();
    const entryDate = `${y}-${m}-15`;

    const period = await commerce.generalLedger.createPeriod({
      periodName: `${y}-${m}`,
      fiscalYear: y,
      periodNumber: now.getUTCMonth() + 1,
      startDate: `${y}-${m}-01`,
      endDate: `${y}-${m}-${String(lastDay).padStart(2, '0')}`,
    });
    if (period.status !== 'open' && typeof commerce.generalLedger.openPeriod === 'function') {
      await commerce.generalLedger.openPeriod(period.id);
    }

    const je = await commerce.generalLedger.createJournalEntry({
      entryDate,
      description: 'Shopify payout settlement #1001',
      autoPost: true,
      lines: [
        { accountId: cash.id, debitAmount: '249.50', description: 'Cash received' },
        { accountId: revenue.id, creditAmount: '249.50', description: 'Merchandise sales' },
      ],
    });

    const nsCsv = exportNetSuiteJournalCsv([je], {
      subsidiary: 'StateSet US LLC',
      currency: 'USD',
      department: 'Direct-to-Consumer',
    });
    assert.match(nsCsv, /^External ID,Date,Currency,Subsidiary,Memo,Account,Debit,Credit,Name,Department/m);
    assert.match(nsCsv, /249\.50/);
    assert.match(nsCsv, /StateSet US LLC/);

    // Deliberately unbalanced entry must fail closed
    assert.throws(
      () =>
        exportNetSuiteJournalCsv([
          {
            entryNumber: 'JE-BAD-1',
            entryDate,
            lines: [
              { accountNumber: '1000', debit: '100.00' },
              { accountNumber: '4000', credit: '99.99' },
            ],
          },
        ]),
      /Unbalanced NetSuite journal entry/,
    );

    const tb = await commerce.generalLedger.getTrialBalance(entryDate);
    assert.equal(tb.isBalanced, true);
    const updatedAccounts = await commerce.generalLedger.listAccounts({});
    const tbCsv = exportTrialBalanceCsv(tb, { accounts: updatedAccounts });
    assert.match(tbCsv, /^Account Number,Account Name,Account Type,Debit Balance,Credit Balance/m);
    assert.match(tbCsv, new RegExp(`${cash.accountNumber},.*249\\.50,0\\.00`));
    assert.match(tbCsv, new RegExp(`${revenue.accountNumber},.*0\\.00,249\\.50`));
    assert.match(tbCsv, /TOTAL,,,249\.50,249\.50/);
  });

  it('runs Shopify channel catalog sync, native order ingest, and Purgatory resolution end-to-end', async () => {
    const commerce = new Commerce(':memory:');
    const mappedProduct = await commerce.products.create({
      name: 'Espresso Machine Pro',
      description: 'Dual boiler espresso machine',
    });
    const secondProduct = await commerce.products.create({
      name: 'Burr Grinder',
      description: 'Precision flat-burr coffee grinder',
    });

    // 1. Preview-first channel provisioning -> apply
    const chPreview = await provisionChannel(commerce, {
      name: 'Shopify Flagship',
      integration: 'shopify',
    });
    assert.equal(chPreview.status, 'preview');
    assert.equal(chPreview.applied, false);

    const chCreated = await provisionChannel(commerce, {
      name: 'Shopify Flagship',
      integration: 'shopify',
      apply: true,
    });
    assert.equal(chCreated.status, 'created');
    const channelId = chCreated.channel.id;

    // 2. Sync only the first SKU into Channels + IntegrationMappings
    const synced = await syncChannelCatalog(commerce, {
      channelId,
      integration: 'shopify',
      mappings: [
        {
          externalSku: 'SHOP-ESP-01',
          productId: mappedProduct.id,
          internalSku: 'INT-ESP-01',
        },
      ],
      apply: true,
    });
    assert.equal(synced.status, 'synced');
    assert.equal(synced.syncedCount, 1);
    assert.equal(synced.upsertedIntegrationCount, 1);

    // 3. Fully mapped external order creates a native Order directly
    const mappedOrderRes = await ingestExternalOrder(commerce, {
      channelId,
      integration: 'shopify',
      externalOrderId: 'SHP-5001',
      customer: { email: 'buyer@shopify.test', firstName: 'Maya', lastName: 'Lin' },
      items: [{ externalSku: 'SHOP-ESP-01', name: 'Espresso Machine', quantity: 2, unitPrice: '499.95' }],
      apply: true,
    });
    assert.equal(mappedOrderRes.status, 'order_created');
    assert.equal(mappedOrderRes.route, 'native_order');
    assert.ok(mappedOrderRes.order.id);
    assert.equal(Number(mappedOrderRes.order.totalAmount), 999.9);

    // 4. Partially unmapped order routes cleanly into native Purgatory (zero dropped orders)
    const stagedRes = await ingestExternalOrder(commerce, {
      channelId,
      integration: 'shopify',
      externalOrderId: 'SHP-5002',
      customer: { email: 'buyer2@shopify.test' },
      items: [
        { externalSku: 'SHOP-ESP-01', quantity: 1, unitPrice: '499.95' },
        { externalSku: 'SHOP-GRIND-99', quantity: 1, unitPrice: '189.00' },
      ],
      apply: true,
    });
    assert.equal(stagedRes.status, 'staged_in_purgatory');
    assert.equal(stagedRes.route, 'purgatory');
    assert.deepEqual(stagedRes.unresolvedSkus, ['SHOP-GRIND-99']);
    assert.equal(stagedRes.purgatoryOrder.isReadyToPost, false);

    // 5. Operator maps unresolved line and posts the Purgatory order
    const resolved = await resolvePurgatoryOrder(commerce, {
      purgatoryOrderId: stagedRes.purgatoryOrder.id,
      skuToProductId: { 'SHOP-GRIND-99': secondProduct.id },
      apply: true,
    });
    assert.equal(resolved.status, 'posted');
    assert.equal(resolved.purgatoryOrder.isPosted, true);
  });

  it('imports jurisdiction tax CSV and multi-zone carrier rate cards into native SQLite engines', async () => {
    const commerce = new Commerce(':memory:');

    const taxCsv = [
      'country_code,state_code,jurisdiction_code,name,rate,tax_type,product_category',
      'US,CA,US-CA,California State Sales Tax,0.0725,sales_tax,standard',
      'JP,,JP,Japan Consumption Tax,0.10,vat,standard',
    ].join('\n');

    const taxPreview = await importTaxRatesCsv(commerce, taxCsv);
    assert.equal(taxPreview.status, 'preview');
    assert.equal(taxPreview.rowCount, 2);

    const taxImported = await importTaxRatesCsv(commerce, taxCsv, { apply: true });
    assert.equal(taxImported.status, 'imported');
    assert.equal(taxImported.jurisdictionsCreated + taxImported.jurisdictionsReused, 2);
    assert.equal(taxImported.ratesCreated + taxImported.ratesSkippedExisting, 2);

    const caRate = await commerce.tax.getEffectiveRate({ country: 'US', state: 'CA' }, 'standard');
    assert.equal(caRate, 0.0725);
    const jpRate = await commerce.tax.getEffectiveRate({ country: 'JP' }, 'standard');
    assert.equal(jpRate, 0.1);

    const rateCard = {
      zones: [
        {
          name: 'US Domestic',
          countries: ['US'],
          priority: 1,
          methods: [
            {
              name: 'UPS Ground',
              carrier: 'UPS',
              methodType: 'flat',
              baseRate: '12.50',
              currency: 'USD',
              minDeliveryDays: 3,
              maxDeliveryDays: 5,
            },
            {
              name: 'USPS Free Over $100',
              carrier: 'USPS',
              methodType: 'price_based',
              baseRate: '8.95',
              currency: 'USD',
              conditions: [{ minPrice: '100.00', rate: '0.00' }],
            },
          ],
        },
      ],
    };

    const shipPreview = await importCarrierRateCard(commerce, rateCard);
    assert.equal(shipPreview.status, 'preview');
    assert.equal(shipPreview.zoneCount, 1);
    assert.equal(shipPreview.methodCount, 2);

    const shipImported = await importCarrierRateCard(commerce, rateCard, { apply: true });
    assert.equal(shipImported.status, 'imported');
    assert.equal(shipImported.zonesCreated, 1);
    assert.equal(shipImported.methodsCreated, 2);

    const quotes = await commerce.shippingZones.calculateRates({
      country: 'US',
      region: 'CA',
      orderTotal: '150.00',
      currency: 'USD',
    });
    assert.equal(quotes.length, 2);
    assert.ok(quotes.some((q) => q.methodName === 'UPS Ground' && Number(q.rate) === 12.5));
    assert.ok(quotes.some((q) => q.methodName === 'USPS Free Over $100' && Number(q.rate) === 0));
  });
});
