import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  ACCOUNTING_EXPORT_FORMATS,
  EINVOICE_FORMATS,
  SUPPORTED_DASHBOARD_LANGS,
  buildIndiaEInvoiceIrnJson,
  calculateSplitTender,
  createAdyenCheckoutSession,
  createAlipayGlobalPayment,
  createIcommerceServer,
  createKlarnaPaymentSession,
  createWeChatPayNativeOrder,
  exportDatevBuchungsstapelCsv,
  exportIndiaGstr1Csv,
  exportIndiaGstr1Json,
  exportQuickBooksIif,
  exportSaftXml,
  exportTallyVoucherXml,
  getQuickCashDenominations,
  listAccountingExportFormats,
  listEInvoiceFormats,
  listRegionalPaymentAdapters,
  parseReconcilablePaymentEvent,
  renderBrazilNfe400Xml,
  renderItalyFatturaPaXml,
  renderMexicoCfdi40Xml,
  renderOperatorDashboard,
  renderPosRegister,
  renderQrSvg,
  renderRegionalEInvoice,
  renderZatcaPhase2UblXml,
  resolveDashboardLanguage,
  verifyInboundWebhookSignature,
} from '../../src/server/index.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '../../..');

// ---------------------------------------------------------------------------
// Track 1: Zero-Dep QR SVG, Split Tender, Quick-Cash, Global POS & 80mm Receipts
// ---------------------------------------------------------------------------
test('Track 1 unit: renderQrSvg, calculateSplitTender (BigInt), and localized quick-cash', () => {
  const svg = renderQrSvg('upi://pay?pa=stateset@upi&am=499.00&cu=INR', {
    size: 200,
    fg: '#111111',
    bg: '#ffffff',
    label: 'UPI QR',
  });
  assert.ok(svg && svg.startsWith('<svg ') && svg.includes('<path d="M'), 'valid inline SVG QR');
  assert.ok(svg.includes('aria-label="UPI QR"'));
  assert.equal(renderQrSvg(''), null);

  // Exact BigInt split tender: 20.00 cash + 29.99 Pix for 49.99 total
  const exact = calculateSplitTender(
    '49.99',
    [
      { method: 'cash', amount: '20.00' },
      { method: 'pix_qr', amount: '29.99' },
    ],
    'BRL',
  );
  assert.equal(exact.sufficient, true);
  assert.equal(exact.changeDue, '0.00');
  assert.equal(exact.legs.length, 2);

  // Cash leg overpayment produces exact changeDue
  const withChange = calculateSplitTender(
    '49.99',
    [
      { method: 'cash', amount: '30.00' },
      { method: 'card', amount: '29.99' },
    ],
    'USD',
  );
  assert.equal(withChange.sufficient, true);
  assert.equal(withChange.changeDue, '10.00');

  // Underpayment returns exact shortfall
  const short = calculateSplitTender(
    '100.00',
    [
      { method: 'cash', amount: '40.00' },
      { method: 'upi_qr', amount: '50.00' },
    ],
    'INR',
  );
  assert.equal(short.sufficient, false);
  assert.equal(short.shortfall, '10.00');

  // Non-cash overpayment rejected
  assert.throws(
    () =>
      calculateSplitTender(
        '50.00',
        [
          { method: 'card', amount: '30.00' },
          { method: 'sepa_qr', amount: '30.00' },
        ],
        'EUR',
      ),
    /exceed amount due/,
  );

  // Zero-decimal currency quick-cash & split tender
  assert.deepEqual(getQuickCashDenominations('JPY'), ['1000', '2000', '5000', '10000']);
  assert.deepEqual(getQuickCashDenominations('INR'), ['100', '200', '500', '2000']);
  assert.deepEqual(getQuickCashDenominations('KRW'), ['5000', '10000', '50000', '100000']);

  const jpySplit = calculateSplitTender(
    '3500',
    [
      { method: 'cash', amount: '2000' },
      { method: 'card', amount: '1500' },
    ],
    'JPY',
  );
  assert.equal(jpySplit.sufficient, true);
  assert.equal(jpySplit.total, '3500');
  assert.equal(jpySplit.changeDue, '0');

  // POS HTML renders RTL for Arabic + customer QR modal
  const rtlPos = renderPosRegister({
    serverName: 'Riyadh Shop',
    currency: 'SAR',
    locale: 'ar-SA',
    allowApply: true,
    pricesIncludeTax: true,
    bankPaymentConfig: { pixKey: 'demo@stateset.com.br' },
  });
  assert.ok(rtlPos.html.includes('<html lang="ar" dir="rtl">'));
  assert.ok(rtlPos.html.includes('id="pos-qr-modal"'));
  assert.ok(rtlPos.html.includes('id="pos-split-box"'));
  assert.ok(rtlPos.html.includes('data-cash="500"'));
});

// ---------------------------------------------------------------------------
// Track 2: Global Accounting Exports (DATEV, GSTR-1, Tally, QuickBooks, Xero, SAF-T)
// ---------------------------------------------------------------------------
test('Track 2 unit: DATEV SKR03/04, India GSTR-1 & Tally, QuickBooks IIF, Xero CSV, EU SAF-T XML', () => {
  assert.equal(listAccountingExportFormats().length, 7);
  assert.ok(ACCOUNTING_EXPORT_FORMATS.datev);
  assert.ok(ACCOUNTING_EXPORT_FORMATS['saft-xml']);

  const sampleOrders = [
    {
      id: 'ord-1',
      orderNumber: 'ORD-1001',
      status: 'completed',
      currency: 'EUR',
      totalAmountExact: '119.00',
      customerName: '=CMD() Evil Corp',
      customerEmail: 'buyer@example.de',
      buyerTaxId: 'DE987654321',
      createdAt: '2026-12-08T10:00:00Z',
    },
    {
      id: 'ord-2',
      orderNumber: 'ORD-1002',
      status: 'cancelled',
      currency: 'EUR',
      totalAmountExact: '500.00',
      createdAt: '2026-12-08T11:00:00Z',
    },
  ];

  // DATEV SKR03
  const datev03 = exportDatevBuchungsstapelCsv(sampleOrders, {
    chart: 'skr03',
    currency: 'EUR',
    taxRateBps: 1900,
    pricesIncludeTax: true,
  });
  assert.ok(datev03.body.startsWith('"EXTF";700;21;"Buchungsstapel"'));
  assert.ok(datev03.body.includes('119,00;"S";"EUR";;;;1200;8400;3;0812;ORD-1001'));
  assert.equal(datev03.summary.orderCount, 1); // cancelled excluded
  assert.equal(datev03.summary.totalGross, '119.00');
  assert.ok(!datev03.body.includes(';ORD-1001;=CMD'));

  // DATEV SKR04
  const datev04 = exportDatevBuchungsstapelCsv(sampleOrders, {
    chart: 'skr04',
    currency: 'EUR',
    taxRateBps: 1900,
    pricesIncludeTax: true,
  });
  assert.ok(datev04.body.includes('119,00;"S";"EUR";;;;1800;4400;3;0812;ORD-1001'));

  // India GSTR-1 JSON & CSV + Tally Prime XML
  const indiaOrders = [
    {
      id: 'in-1',
      orderNumber: 'INV-IN-1',
      status: 'completed',
      currency: 'INR',
      totalAmountExact: '1180.00',
      buyerState: 'MH',
      buyerTaxId: '27AAACB1234D1Z9',
      createdAt: '2026-12-08T10:00:00Z',
    },
    {
      id: 'in-2',
      orderNumber: 'INV-IN-2',
      status: 'completed',
      currency: 'INR',
      totalAmountExact: '2360.00',
      buyerState: 'KA',
      createdAt: '2026-12-08T11:00:00Z',
    },
  ];
  const gstr1Json = exportIndiaGstr1Json(indiaOrders, {
    gstin: '27AABCS1429B1Z5',
    sellerState: 'MH',
    taxRateBps: 1800,
    pricesIncludeTax: true,
  });
  const parsedGstr1 = JSON.parse(gstr1Json.body);
  assert.equal(parsedGstr1.gstin, '27AABCS1429B1Z5');
  assert.equal(parsedGstr1.b2b.length, 1);
  assert.equal(parsedGstr1.b2cs.length, 1);
  assert.equal(parsedGstr1.summary.taxableValue, '3000.00');
  assert.equal(parsedGstr1.summary.cgst, '90.00');
  assert.equal(parsedGstr1.summary.sgst, '90.00');
  assert.equal(parsedGstr1.summary.igst, '360.00');
  assert.equal(parsedGstr1.summary.invoiceTotal, '3540.00');

  const gstr1Csv = exportIndiaGstr1Csv(indiaOrders, {
    sellerState: 'MH',
    taxRateBps: 1800,
    pricesIncludeTax: true,
  });
  assert.ok(gstr1Csv.body.includes('INTRA') && gstr1Csv.body.includes('INTER'));

  const tallyXml = exportTallyVoucherXml(indiaOrders, {
    storeName: 'Mumbai Goods',
    sellerState: 'MH',
    taxRateBps: 1800,
    pricesIncludeTax: true,
  });
  assert.ok(tallyXml.body.includes('<TALLYREQUEST>Import Data</TALLYREQUEST>'));
  assert.ok(tallyXml.body.includes('<LEDGERNAME>Output CGST</LEDGERNAME>'));
  assert.ok(tallyXml.body.includes('<LEDGERNAME>Output SGST</LEDGERNAME>'));
  assert.ok(tallyXml.body.includes('<LEDGERNAME>Output IGST</LEDGERNAME>'));

  // QuickBooks IIF balanced journal
  const qb = exportQuickBooksIif(
    [
      {
        id: 'us-1',
        orderNumber: 'ORD-US-1',
        status: 'completed',
        currency: 'USD',
        totalAmountExact: '100.00',
        customerName: 'Ada Lovelace',
        createdAt: '2026-12-08T10:00:00Z',
      },
    ],
    { currency: 'USD', taxRateBps: 825, pricesIncludeTax: false },
  );
  assert.ok(qb.body.includes('!TRNS\tTRNSTYPE\tDATE'));
  assert.ok(qb.body.includes('\t108.25\tORD-US-1'));
  assert.ok(qb.body.includes('\t-100.00\tORD-US-1'));
  assert.ok(qb.body.includes('\t-8.25\tORD-US-1'));

  // EU SAF-T XML balanced GL
  const saft = exportSaftXml(sampleOrders, {
    storeName: 'Berlin GmbH',
    sellerTaxId: 'DE123456789',
    sellerCountry: 'DE',
    currency: 'EUR',
    taxRateBps: 1900,
    pricesIncludeTax: true,
  });
  assert.equal(saft.summary.balanced, true);
  assert.equal(saft.summary.totalDebit, '119.00');
  assert.equal(saft.summary.totalCredit, '119.00');
  assert.ok(saft.body.includes('urn:OECD:StandardAuditFile-Tax:2.00'));
  assert.ok(saft.body.includes('<NetTotal>100.00</NetTotal>'));
  assert.ok(saft.body.includes('<TaxPayable>19.00</TaxPayable>'));
});

// ---------------------------------------------------------------------------
// Track 3: 18-Language + Arabic RTL Merchant Dashboard UI
// ---------------------------------------------------------------------------
test('Track 3 unit: 18-language Dashboard i18n + Arabic RTL + Accounting Export UI', () => {
  assert.equal(SUPPORTED_DASHBOARD_LANGS.length, 18);
  for (const code of SUPPORTED_DASHBOARD_LANGS) {
    const resolved = resolveDashboardLanguage({ lang: code });
    assert.equal(resolved.lang, code);
    assert.ok(resolved.labels.langName.length > 0);
    assert.equal(resolved.dir, code === 'ar' ? 'rtl' : 'ltr');
  }
  const arDash = renderOperatorDashboard({
    serverName: 'Riyadh HQ',
    serverId: 'srv-ar',
    version: '2.0.0',
    allowApply: true,
    kernelEnabled: true,
    lang: 'ar',
  });
  assert.ok(arDash.html.includes('<html lang="ar" dir="rtl">'));
  assert.ok(arDash.html.includes('لوحة تحكم iCommerce'));
  assert.ok(arDash.html.includes('id="dash-lang-select"'));
  assert.ok(arDash.html.includes('id="accounting-export-bar"'));
  assert.ok(arDash.html.includes('data-acct-fmt="datev&chart=skr03"'));

  const jaDash = renderOperatorDashboard({
    serverName: 'Tokyo HQ',
    serverId: 'srv-jp',
    version: '2.0.0',
    allowApply: false,
    kernelEnabled: false,
    locale: 'ja-JP',
  });
  assert.ok(jaDash.html.includes('<html lang="ja" dir="ltr">'));
  assert.ok(jaDash.html.includes('iCommerce 管理コンソール'));
});

// ---------------------------------------------------------------------------
// Track 4: Deploy Templates & MCP Registry Manifests Validation
// ---------------------------------------------------------------------------
test('Track 4 unit: MCP registry manifests & 1-click cloud deploy configs are valid', () => {
  const { version } = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'cli/package.json'), 'utf8'));
  const serverJson = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'server.json'), 'utf8'));
  assert.equal(serverJson.version, version);
  assert.equal(serverJson.packages.length, 2);
  assert.ok(serverJson.packages.some((p) => p.transport?.type === 'stdio'));
  assert.ok(serverJson.packages.some((p) => p.transport?.type === 'streamable-http'));

  const glamaJson = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'glama.json'), 'utf8'));
  assert.equal(glamaJson.version, version);
  assert.ok(glamaJson.transports.includes('streamable-http'));

  const railwayJson = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, 'deploy/icommerce-server/railway.json'), 'utf8'),
  );
  assert.equal(railwayJson.deploy.healthcheckPath, '/health');

  const renderYaml = fs.readFileSync(
    path.join(REPO_ROOT, 'deploy/icommerce-server/render.yaml'),
    'utf8',
  );
  assert.ok(renderYaml.includes('STATESET_REGION'));
  assert.ok(renderYaml.includes('STATESET_DEMO_GLOBAL'));

  const entrypoint = fs.readFileSync(
    path.join(REPO_ROOT, 'deploy/icommerce-server/entrypoint.sh'),
    'utf8',
  );
  assert.ok(entrypoint.includes('--region "${STATESET_REGION}"'));
  assert.ok(entrypoint.includes('--demo-global'));
});

// ---------------------------------------------------------------------------
// Track 5: 4 New Global PSPs (Alipay, WeChat Pay, Adyen, Klarna) + 7 E-Invoices
// ---------------------------------------------------------------------------
test('Track 5 unit: 10 Global PSP adapters, cryptographic webhooks, and 7 fiscal e-invoicing standards', async () => {
  assert.equal(listRegionalPaymentAdapters().length, 10);
  assert.equal(listEInvoiceFormats().length, 7);
  assert.ok(EINVOICE_FORMATS.fatturapa && EINVOICE_FORMATS.cfdi && EINVOICE_FORMATS.nfe);
  assert.ok(EINVOICE_FORMATS['india-irn'] && EINVOICE_FORMATS['zatca-phase2']);

  // Mock fetch helpers for Alipay, WeChat Pay v3, Adyen, Klarna
  const order = { id: 'ord-500', orderNumber: 'ORD-500' };
  const quoteCny = { amountDue: '199.50', currency: 'CNY' };
  const quoteEur = { amountDue: '89.99', currency: 'EUR' };

  let capturedBody = null;
  const alipayRes = await createAlipayGlobalPayment({
    clientId: 'cli_test',
    secretKey: 'sec_test',
    order,
    quote: quoteCny,
    redirectUrl: 'https://shop.example/ok',
    fetchImpl: async (_u, opts) => {
      capturedBody = JSON.parse(opts.body);
      return new Response(
        JSON.stringify({ paymentId: 'ali_123', normalUrl: 'https://alipay.example/pay/123' }),
        { status: 200 },
      );
    },
  });
  assert.equal(alipayRes.provider, 'alipay');
  assert.equal(alipayRes.amountMinor, 19950);
  assert.equal(capturedBody.paymentAmount.value, '19950');

  const wxRes = await createWeChatPayNativeOrder({
    mchId: '1900000109',
    appId: 'wx123456',
    apiToken: 'tok_v3',
    order,
    quote: quoteCny,
    notifyUrl: 'https://shop.example/api/webhooks/wechat',
    fetchImpl: async (_u, opts) => {
      capturedBody = JSON.parse(opts.body);
      return new Response(JSON.stringify({ code_url: 'weixin://wxpay/bizpayurl?pr=abc123' }), {
        status: 200,
      });
    },
  });
  assert.equal(wxRes.provider, 'wechat_pay');
  assert.equal(wxRes.qrPayload, 'weixin://wxpay/bizpayurl?pr=abc123');
  assert.equal(capturedBody.amount.total, 19950);

  const adyenRes = await createAdyenCheckoutSession({
    apiKey: 'AQEyhmfx_test',
    merchantAccount: 'StateSetEU',
    order,
    quote: quoteEur,
    returnUrl: 'https://shop.example/return',
    fetchImpl: async (_u, opts) => {
      capturedBody = JSON.parse(opts.body);
      return new Response(
        JSON.stringify({
          id: 'CS_999',
          sessionData: 'Ab02b4c...',
          url: 'https://adyen.example/CS_999',
        }),
        { status: 200 },
      );
    },
  });
  assert.equal(adyenRes.provider, 'adyen');
  assert.equal(adyenRes.amountMinor, 8999);
  assert.equal(capturedBody.amount.value, 8999);

  const klarnaRes = await createKlarnaPaymentSession({
    username: 'PK_test',
    password: 'shared_password',
    order,
    quote: quoteEur,
    fetchImpl: async (_u, opts) => {
      capturedBody = JSON.parse(opts.body);
      return new Response(JSON.stringify({ session_id: 'kl_888', client_token: 'eyJhbGci...' }), {
        status: 200,
      });
    },
  });
  assert.equal(klarnaRes.provider, 'klarna');
  assert.equal(klarnaRes.amountMinor, 8999);
  assert.equal(capturedBody.order_amount, 8999);

  // Inbound cryptographic webhook verification + reconciliation parsing
  const secret = 'super-webhook-secret';
  const adyenPayload = {
    notificationItems: [
      {
        NotificationRequestItem: {
          eventCode: 'AUTHORISATION',
          success: 'true',
          merchantReference: 'ord-500',
          pspReference: 'PSP-777',
          paymentMethod: 'ideal',
          amount: { currency: 'EUR', value: 8999 },
        },
      },
    ],
  };
  const adyenRaw = Buffer.from(JSON.stringify(adyenPayload));
  const adyenSig = crypto.createHmac('sha256', secret).update(adyenRaw).digest('base64');
  assert.deepEqual(
    verifyInboundWebhookSignature(adyenRaw, { 'x-adyen-hmac-signature': adyenSig }, secret),
    { ok: true, scheme: 'adyen-header' },
  );
  assert.equal(
    verifyInboundWebhookSignature(adyenRaw, { 'x-adyen-hmac-signature': 'tampered' }, secret).ok,
    false,
  );
  const parsedAdyen = parseReconcilablePaymentEvent({ payload: adyenPayload });
  assert.equal(parsedAdyen.kind, 'payment_completed');
  assert.equal(parsedAdyen.orderId, 'ord-500');
  assert.equal(parsedAdyen.amount, '89.99');

  // WeChat Pay v3 ts/nonce/body signature + TRANSACTION.SUCCESS
  const wxPayload = {
    event_type: 'TRANSACTION.SUCCESS',
    resource: {
      out_trade_no: 'ORD-500',
      attach: JSON.stringify({ order_id: 'ord-500' }),
      transaction_id: '4200000999',
      amount: { total: 19950, currency: 'CNY' },
    },
  };
  const wxRaw = Buffer.from(JSON.stringify(wxPayload));
  const wxTs = '1733660000';
  const wxNonce = 'nonce-xyz';
  const wxSig = crypto
    .createHmac('sha256', secret)
    .update(`${wxTs}\n${wxNonce}\n${wxRaw.toString('utf8')}\n`)
    .digest('base64');
  assert.deepEqual(
    verifyInboundWebhookSignature(
      wxRaw,
      { 'wechatpay-signature': wxSig, 'wechatpay-timestamp': wxTs, 'wechatpay-nonce': wxNonce },
      secret,
    ),
    { ok: true, scheme: 'wechat-pay' },
  );
  const parsedWx = parseReconcilablePaymentEvent({
    eventType: 'TRANSACTION.SUCCESS',
    payload: wxPayload,
  });
  assert.equal(parsedWx.kind, 'payment_completed');
  assert.equal(parsedWx.amount, '199.50');
  assert.equal(parsedWx.currency, 'CNY');

  // Alipay & Klarna webhook verification + parsing
  const aliPayload = {
    result: { resultStatus: 'S' },
    paymentId: 'ali_999',
    order: { referenceOrderId: 'ord-500' },
    paymentAmount: { currency: 'CNY', value: '19950' },
  };
  const aliRaw = Buffer.from(JSON.stringify(aliPayload));
  const aliSig = crypto.createHmac('sha256', secret).update(aliRaw).digest('hex');
  assert.deepEqual(
    verifyInboundWebhookSignature(aliRaw, { 'x-alipay-signature': aliSig }, secret),
    { ok: true, scheme: 'alipay' },
  );
  const parsedAli = parseReconcilablePaymentEvent({
    eventType: 'payment.result',
    payload: aliPayload,
  });
  assert.equal(parsedAli.amount, '199.50');

  const klPayload = {
    event: 'klarna.order.captured',
    data: {
      order_id: 'kl_ord_1',
      merchant_reference1: 'ord-500',
      purchase_currency: 'EUR',
      captured_amount: 8999,
    },
  };
  const klRaw = Buffer.from(JSON.stringify(klPayload));
  const klSig = crypto.createHmac('sha256', secret).update(klRaw).digest('hex');
  assert.deepEqual(verifyInboundWebhookSignature(klRaw, { 'klarna-signature': klSig }, secret), {
    ok: true,
    scheme: 'klarna',
  });
  const parsedKl = parseReconcilablePaymentEvent({ payload: klPayload });
  assert.equal(parsedKl.amount, '89.99');

  // All 5 new fiscal e-invoicing standards
  const fiscalOrder = {
    id: '00000000-0000-4000-8000-000000000500',
    orderNumber: 'ORD-500',
    currency: 'EUR',
    totalAmountExact: '122.00',
    items: [{ sku: 'SKU-1', name: 'Widget', quantity: 1, unitPriceExact: '122.00' }],
    createdAt: '2026-12-08T12:00:00Z',
  };

  const fattura = renderItalyFatturaPaXml({
    storeName: 'Milano SRL',
    sellerTaxId: 'IT01234567890',
    order: fiscalOrder,
    taxRateBps: 2200,
    pricesIncludeTax: true,
  });
  assert.ok(fattura.includes('versione="FPR12"'));
  assert.ok(fattura.includes('<ImponibileImporto>100.00</ImponibileImporto>'));
  assert.ok(fattura.includes('<Imposta>22.00</Imposta>'));

  const cfdi = renderMexicoCfdi40Xml({
    storeName: 'CDMX SA',
    sellerTaxId: 'XAXX010101000',
    order: { ...fiscalOrder, currency: 'MXN', totalAmountExact: '116.00' },
    taxRateBps: 1600,
    pricesIncludeTax: true,
  });
  assert.ok(cfdi.includes('cfdi:Comprobante'));
  assert.ok(cfdi.includes('Version="4.0"'));
  assert.ok(cfdi.includes('SubTotal="100.00"'));
  assert.ok(cfdi.includes('TotalImpuestosTrasladados="16.00"'));

  const nfe = renderBrazilNfe400Xml({
    storeName: 'Sao Paulo LTDA',
    sellerTaxId: '12.345.678/0001-95',
    order: { ...fiscalOrder, currency: 'BRL', totalAmountExact: '118.00' },
    taxRateBps: 1800,
    pricesIncludeTax: true,
  });
  assert.ok(nfe.includes('versao="4.00"'));
  assert.ok(nfe.includes('<CNPJ>12345678000195</CNPJ>'));
  assert.ok(nfe.includes('<vBC>100.00</vBC>'));
  assert.ok(nfe.includes('<vICMS>18.00</vICMS>'));

  const irn = buildIndiaEInvoiceIrnJson({
    storeName: 'Bengaluru Pvt Ltd',
    sellerTaxId: '29AABCS1429B1Z5',
    sellerState: 'KA',
    buyerState: 'KA',
    order: { ...fiscalOrder, currency: 'INR', totalAmountExact: '1180.00' },
    taxRateBps: 1800,
    pricesIncludeTax: true,
  });
  assert.equal(irn.Version, '1.1');
  assert.equal(irn.Irn.length, 64);
  assert.equal(irn.ValDtls.AssVal, '1000.00');
  assert.equal(irn.ValDtls.CgstVal, '90.00');
  assert.equal(irn.ValDtls.SgstVal, '90.00');
  assert.equal(irn.ValDtls.IgstVal, '0.00');

  const zatca2 = renderZatcaPhase2UblXml({
    storeName: 'Riyadh Trading Co',
    sellerTaxId: '300000000000003',
    order: { ...fiscalOrder, currency: 'SAR', totalAmountExact: '115.00' },
    taxRateBps: 1500,
    pricesIncludeTax: true,
    icv: 42,
    signingKey: 'demo-csid-key',
  });
  assert.ok(zatca2.includes('<ext:UBLExtensions'));
  assert.ok(zatca2.includes('<ds:DigestValue>'));
  assert.ok(zatca2.includes('<ds:SignatureValue>'));
  assert.ok(zatca2.includes('<cbc:ID>ICV</cbc:ID>'));
  assert.ok(zatca2.includes('<cbc:UUID>42</cbc:UUID>'));
  assert.ok(zatca2.includes('<cbc:ID>PIH</cbc:ID>'));
  assert.ok(zatca2.includes('<cbc:ID>QR</cbc:ID>'));

  // Dispatcher rejects unknown formats cleanly
  assert.throws(() => renderRegionalEInvoice('invalid', { order: fiscalOrder }), /Unsupported/);
});

// ---------------------------------------------------------------------------
// End-to-End Live HTTP Server Test across All 5 Wave D Tracks
// ---------------------------------------------------------------------------
test('Wave D E2E HTTP: --demo-global sandbox, live POS QR + split + 80mm receipt, accounting exports, 18-lang RTL dashboard & 7 e-invoices', async () => {
  const adminToken = 'ss_srv_waved_admin_token_12345';

  // 1. Default server (demoGlobal: false) MUST fail closed on /api/demo/*
  const prodServer = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: false,
    demoGlobal: false,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });
  const prodInfo = await prodServer.start();
  try {
    const demo404 = await fetch(`${prodInfo.url}/api/demo/status`);
    assert.equal(demo404.status, 404);
    const switch404 = await fetch(`${prodInfo.url}/api/demo/switch-region`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ region: 'dach' }),
    });
    assert.equal(switch404.status, 404);
    const shopHtml = await (await fetch(`${prodInfo.url}/shop`)).text();
    assert.ok(!shopHtml.includes('id="demo-region-bar"'));
  } finally {
    await prodServer.close();
  }

  // 2. Global Demo + Full Live HTTP verification server
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    dbPath: ':memory:',
    stateDbPath: ':memory:',
    allowApply: true,
    region: 'latam',
    demoGlobal: true,
    enableMcp: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });
  const info = await server.start();
  const authHeaders = { Authorization: `Bearer ${adminToken}` };

  try {
    // Health advertises demoGlobal capability
    const health = await (await fetch(`${info.url}/health`)).json();
    assert.equal(health.capabilities.demoGlobal, true);

    // Demo status + 12-region switcher on /shop
    const demoStatus = await (await fetch(`${info.url}/api/demo/status`)).json();
    assert.equal(demoStatus.activeRegion, 'latam');
    assert.equal(demoStatus.regions.length, 12);

    const shopLatamHtml = await (await fetch(`${info.url}/shop`)).text();
    assert.ok(shopLatamHtml.includes('id="demo-region-bar"'));

    // Find a seeded SKU
    const prodsRes = await (await fetch(`${info.url}/api/storefront/products?limit=10`)).json();
    const firstProd = prodsRes.products.find((p) => p.inStock);
    assert.ok(firstProd, 'demoGlobal auto-seeds in-stock products');

    // Track 1: Live POS Pix QR preview + Pix QR checkout + 80mm thermal receipt
    const qrPrevRes = await fetch(`${info.url}/api/pos/qr-preview`, {
      method: 'POST',
      headers: { ...authHeaders, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: firstProd.sku, quantity: 1 }],
        paymentMethod: 'pix_qr',
      }),
    });
    assert.equal(qrPrevRes.status, 200);
    const qrPrev = await qrPrevRes.json();
    assert.equal(qrPrev.instruction.provider, 'pix_qr');
    assert.ok(qrPrev.instruction.qrPayload.includes('br.gov.bcb.pix'));
    assert.ok(qrPrev.qrSvg.startsWith('<svg '));

    const posCheckoutRes = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: {
        ...authHeaders,
        'Content-Type': 'application/json',
        'Idempotency-Key': 'waved-pos-pix-1',
      },
      body: JSON.stringify({
        items: [{ sku: firstProd.sku, quantity: 1 }],
        paymentMethod: 'pix_qr',
      }),
    });
    assert.equal(posCheckoutRes.status, 201);
    const posSale = await posCheckoutRes.json();
    assert.equal(posSale.paymentMethod, 'pix_qr');
    assert.ok(posSale.paymentQrSvg.startsWith('<svg '));
    assert.ok(posSale.thermalReceiptUrl.includes('layout=thermal'));

    // Switch sandbox to MENA (Saudi Arabia ZATCA RTL) and verify 80mm thermal receipt includes scannable ZATCA SVG QR!
    const switchMena = await fetch(`${info.url}/api/demo/switch-region`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ region: 'mena' }),
    });
    assert.equal(switchMena.status, 200);
    const menaBody = await switchMena.json();
    assert.equal(menaBody.storefront.currency, 'SAR');
    assert.equal(menaBody.storefront.locale, 'ar-SA');

    const thermalHtml = await (
      await fetch(`${info.url}${posSale.thermalReceiptUrl}`, { headers: authHeaders })
    ).text();
    assert.ok(thermalHtml.includes('data-layout="thermal"'));
    assert.ok(thermalHtml.includes('size:80mm auto'));
    assert.ok(thermalHtml.includes('ZATCA Phase 1 Tax QR'));
    assert.ok(thermalHtml.includes('<svg '));

    // Track 3: Dashboard auto-follows ar-SA RTL + explicit ?lang=de German
    const arDashHtml = await (await fetch(`${info.url}/`)).text();
    assert.ok(arDashHtml.includes('<html lang="ar" dir="rtl">'));
    const deDashHtml = await (await fetch(`${info.url}/?lang=de`)).text();
    assert.ok(deDashHtml.includes('<html lang="de" dir="ltr">'));
    assert.ok(deDashHtml.includes('DATEV &amp; Globale Buchhaltungsexporte'));

    // Track 2: Accounting exports HTTP endpoints (all 7 formats + unauth 401 + bad format 400)
    const unauthAcct = await fetch(`${info.url}/api/commerce/accounting/export?format=datev`);
    assert.equal(unauthAcct.status, 401);

    const fmtListRes = await (
      await fetch(`${info.url}/api/commerce/accounting/formats`, { headers: authHeaders })
    ).json();
    assert.equal(fmtListRes.formats.length, 7);

    for (const fmt of [
      'datev',
      'gstr1-json',
      'gstr1-csv',
      'tally-xml',
      'quickbooks-iif',
      'xero-csv',
      'saft-xml',
    ]) {
      const r = await fetch(`${info.url}/api/commerce/accounting/export?format=${fmt}`, {
        headers: authHeaders,
      });
      assert.equal(r.status, 200, `accounting export ${fmt} returned HTTP 200`);
      const text = await r.text();
      assert.ok(text.length > 40, `accounting export ${fmt} returned non-empty body`);
    }
    const badAcct = await fetch(`${info.url}/api/commerce/accounting/export?format=unknown`, {
      headers: authHeaders,
    });
    assert.equal(badAcct.status, 400);

    // Track 5: All 7 E-Invoice formats on live order endpoint
    const orderId = posSale.order.id;
    for (const fmt of [
      'ubl',
      'xrechnung',
      'fatturapa',
      'cfdi',
      'nfe',
      'india-irn',
      'zatca-phase2',
    ]) {
      const r = await fetch(
        `${info.url}/api/commerce/orders/${encodeURIComponent(orderId)}/e-invoice?format=${fmt}`,
        { headers: authHeaders },
      );
      assert.equal(r.status, 200, `e-invoice ${fmt} returned HTTP 200`);
      const text = await r.text();
      if (fmt === 'india-irn') {
        const parsed = JSON.parse(text);
        assert.equal(parsed.Version, '1.1');
      } else {
        assert.ok(text.startsWith('<?xml '), `e-invoice ${fmt} returned valid XML`);
      }
    }
    const badEinv = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(orderId)}/e-invoice?format=bogus`,
      { headers: authHeaders },
    );
    assert.equal(badEinv.status, 400);
  } finally {
    await server.close();
  }
});
