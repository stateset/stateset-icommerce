/**
 * Global Local Accounting & Statutory Tax Ledger Exports for StateSet iCommerce.
 *
 * Exports orders and general-ledger entries using pure BigInt exact-decimal
 * arithmetic (zero floats, balanced debits === credits, formula-injection-safe
 * CSV, and XML-escaped output) across major regional accounting standards:
 *
 * - `datev`:          Germany/Austria/Switzerland DATEV EXTF v700 Buchungsstapel CSV (SKR03 & SKR04)
 * - `gstr1-json`:     India GSTN GSTR-1 JSON (B2B/B2CS + CGST/SGST vs IGST + HSN summary)
 * - `gstr1-csv`:      India GSTR-1 Tax Register CSV
 * - `tally-xml`:      India Tally Prime Balanced Sales Voucher XML
 * - `quickbooks-iif`: US/UK/CA/AU QuickBooks IIF balanced journal export
 * - `xero-csv`:       US/UK/AU/NZ Xero Sales Invoice Import CSV
 * - `saft-xml`:       EU / OECD SAF-T v2.00 Standard Audit File for Tax XML
 */

import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';
import { computeIndiaGstBreakdown } from './regional-compliance.js';

export const ACCOUNTING_EXPORT_FORMATS = Object.freeze({
  datev: Object.freeze({
    id: 'datev',
    name: 'DATEV Buchungsstapel (EXTF v700)',
    regions: ['dach'],
    contentType: 'text/csv; charset=utf-8',
    extension: 'csv',
    description: 'German/Austrian/Swiss DATEV EXTF CSV supporting SKR03 and SKR04 charts.',
  }),
  'gstr1-json': Object.freeze({
    id: 'gstr1-json',
    name: 'India GSTR-1 JSON (GSTN)',
    regions: ['india'],
    contentType: 'application/json; charset=utf-8',
    extension: 'json',
    description: 'India GSTN GSTR-1 B2B/B2CS + HSN return JSON with exact CGST/SGST/IGST split.',
  }),
  'gstr1-csv': Object.freeze({
    id: 'gstr1-csv',
    name: 'India GSTR-1 Register CSV',
    regions: ['india'],
    contentType: 'text/csv; charset=utf-8',
    extension: 'csv',
    description: 'India GST invoice register CSV with CGST, SGST, and IGST columns.',
  }),
  'tally-xml': Object.freeze({
    id: 'tally-xml',
    name: 'India Tally Prime Voucher XML',
    regions: ['india'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
    description: 'Tally Prime importable Sales Voucher XML with balanced GST ledger entries.',
  }),
  'quickbooks-iif': Object.freeze({
    id: 'quickbooks-iif',
    name: 'QuickBooks IIF Journal',
    regions: ['us', 'australia', 'eu'],
    contentType: 'text/plain; charset=utf-8',
    extension: 'iif',
    description: 'QuickBooks Desktop/Online IIF balanced TRNS/SPL sales & tax ledger file.',
  }),
  'xero-csv': Object.freeze({
    id: 'xero-csv',
    name: 'Xero Sales Invoice CSV',
    regions: ['us', 'australia', 'eu'],
    contentType: 'text/csv; charset=utf-8',
    extension: 'csv',
    description: 'Xero Accounting Sales Invoice import CSV.',
  }),
  'saft-xml': Object.freeze({
    id: 'saft-xml',
    name: 'EU / OECD SAF-T v2.00 XML',
    regions: ['eu', 'dach'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
    description:
      'OECD / European Standard Audit File for Tax (SAF-T 2.00) with balanced GL entries.',
  }),
});

export function listAccountingExportFormats() {
  return Object.values(ACCOUNTING_EXPORT_FORMATS);
}

function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function csvSafeCell(value, delimiter = ',') {
  let str = String(value ?? '').replace(/\r?\n/g, ' ');
  if (/^[=+\-@\t\r]/.test(str)) {
    str = `'${str}`;
  }
  if (str.includes(delimiter) || str.includes('"') || str.includes('\n')) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}

function sanitizeTabCell(value) {
  let str = String(value ?? '').replace(/[\t\r\n]+/g, ' ');
  if (/^[=+\-@]/.test(str)) str = `'${str}`;
  return str;
}

function toIsoDate(value) {
  const s = String(value || '').trim();
  if (/^\d{4}-\d{2}-\d{2}/.test(s)) return s.slice(0, 10);
  return new Date().toISOString().slice(0, 10);
}

function filterOrdersByDateRange(orders, { from = null, to = null } = {}) {
  const list = Array.isArray(orders) ? orders : [];
  const cleanFrom =
    from && /^\d{4}-\d{2}-\d{2}$/.test(String(from).trim()) ? String(from).trim() : null;
  const cleanTo = to && /^\d{4}-\d{2}-\d{2}$/.test(String(to).trim()) ? String(to).trim() : null;
  return list.filter((ord) => {
    const status = String(ord?.status || '').toLowerCase();
    if (status === 'cancelled' || status === 'void') return false;
    const d = toIsoDate(ord?.createdAt);
    if (cleanFrom && d < cleanFrom) return false;
    if (cleanTo && d > cleanTo) return false;
    return true;
  });
}

/**
 * Pure BigInt gross/net/tax split for an order (guarantees net + tax === gross).
 */
export function computeAccountingOrderAmounts(
  order,
  { defaultCurrency = 'USD', taxRateBps = 0, pricesIncludeTax = true } = {},
) {
  const currency = String(order?.currency || defaultCurrency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(currency);
  const rawTotal = String(order?.totalAmountExact ?? order?.totalAmount ?? '0');
  const totalScaled = parseDecimalToScaled(rawTotal, 'orderTotal');
  const bps = Math.max(0, Math.min(5000, Number.parseInt(String(taxRateBps || 0), 10) || 0));

  let grossScaled;
  let taxScaled;
  let netScaled;
  if (bps > 0) {
    if (pricesIncludeTax) {
      grossScaled = totalScaled;
      taxScaled =
        (grossScaled * BigInt(bps) + (10_000n + BigInt(bps)) / 2n) / (10_000n + BigInt(bps));
      netScaled = grossScaled - taxScaled;
    } else {
      netScaled = totalScaled;
      taxScaled = (netScaled * BigInt(bps) + 5_000n) / 10_000n;
      grossScaled = netScaled + taxScaled;
    }
  } else {
    grossScaled = totalScaled;
    netScaled = totalScaled;
    taxScaled = 0n;
  }

  return {
    currency,
    decimals,
    taxRateBps: bps,
    taxRatePct: (bps / 100).toFixed(2),
    grossScaled,
    netScaled,
    taxScaled,
    gross: formatScaledDecimal(grossScaled, decimals),
    net: formatScaledDecimal(netScaled, decimals),
    tax: formatScaledDecimal(taxScaled, decimals),
  };
}

function formatGermanDecimal(decimalStr) {
  return String(decimalStr || '0.00').replace('.', ',');
}

function formatDatevDdmm(isoDate) {
  const parts = isoDate.split('-');
  return `${parts[2] || '01'}${parts[1] || '01'}`;
}

/**
 * DATEV EXTF v700 Buchungsstapel CSV (Germany / Austria / Switzerland — SKR03 & SKR04).
 */
export function exportDatevBuchungsstapelCsv(orders, opts = {}) {
  const chart = String(opts.chart || 'skr03').toLowerCase() === 'skr04' ? 'skr04' : 'skr03';
  const filtered = filterOrdersByDateRange(orders, opts);
  const defaultCurrency = String(opts.currency || 'EUR').toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 1900), 10) || 0;
  const pricesIncludeTax = opts.pricesIncludeTax !== false;
  const accounts =
    chart === 'skr04'
      ? { rev19: '4400', rev7: '4300', rev0: '4125', bank: '1800', receivables: '1200' }
      : { rev19: '8400', rev7: '8300', rev0: '8125', bank: '1200', receivables: '1400' };

  const nowStamp = new Date()
    .toISOString()
    .replace(/[-:T.Z]/g, '')
    .slice(0, 17);
  const fiscalYear = toIsoDate(opts.from || filtered[0]?.createdAt).slice(0, 4);
  const fromCompact = toIsoDate(opts.from || `${fiscalYear}-01-01`).replace(/-/g, '');
  const toCompact = toIsoDate(opts.to || `${fiscalYear}-12-31`).replace(/-/g, '');
  const consultantNo = String(opts.consultantNumber || '10001').replace(/[^0-9]/g, '') || '10001';
  const clientNo = String(opts.clientNumber || '20001').replace(/[^0-9]/g, '') || '20001';
  const chartCode = chart === 'skr04' ? '04' : '03';

  const extfMeta = [
    '"EXTF"',
    '700',
    '21',
    '"Buchungsstapel"',
    '12',
    nowStamp,
    '',
    '"SS"',
    '"StateSet"',
    '',
    consultantNo,
    clientNo,
    `${fiscalYear}0101`,
    '4',
    fromCompact,
    toCompact,
    `"StateSet ${chart.toUpperCase()}"`,
    '',
    '1',
    '0',
    '0',
    `"${defaultCurrency}"`,
    '',
    '',
    '',
    '',
    `"${chartCode}"`,
  ].join(';');

  const headerRow = [
    'Umsatz (ohne Soll/Haben-Kz)',
    'Soll/Haben-Kennzeichen',
    'WKZ Umsatz',
    'Kurs',
    'Basis-Umsatz',
    'WKZ Basis-Umsatz',
    'Konto',
    'Gegenkonto (ohne BU-Schlüssel)',
    'BU-Schlüssel',
    'Belegdatum',
    'Belegfeld 1',
    'Belegfeld 2',
    'Skonto',
    'Buchungstext',
    'EU-Land u. UStID',
  ].join(';');

  let totalGrossScaled = 0n;
  const rows = [extfMeta, headerRow];
  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency,
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    totalGrossScaled += amt.grossScaled;
    const buKey = amt.taxRateBps === 1900 ? '3' : amt.taxRateBps === 700 ? '2' : '0';
    const revAccount =
      amt.taxRateBps === 1900
        ? accounts.rev19
        : amt.taxRateBps === 700
          ? accounts.rev7
          : accounts.rev0;
    const isoDate = toIsoDate(ord.createdAt);
    const ref = String(ord.orderNumber || ord.id || 'ORD').slice(0, 36);
    const customerLabel = String(ord.customerName || ord.customerEmail || ref).slice(0, 60);
    const buyerVatId = String(ord.buyerTaxId || '').slice(0, 15);
    rows.push(
      [
        formatGermanDecimal(amt.gross),
        '"S"',
        `"${amt.currency}"`,
        '',
        '',
        '',
        accounts.bank,
        revAccount,
        buKey,
        formatDatevDdmm(isoDate),
        csvSafeCell(ref, ';'),
        '',
        '',
        csvSafeCell(`Order ${ref} ${customerLabel}`, ';'),
        csvSafeCell(buyerVatId, ';'),
      ].join(';'),
    );
  }

  return {
    format: 'datev',
    chart,
    contentType: ACCOUNTING_EXPORT_FORMATS.datev.contentType,
    filename: `EXTF_StateSet_DATEV_${chart.toUpperCase()}_${fromCompact}_${toCompact}.csv`,
    body: `${rows.join('\r\n')}\r\n`,
    summary: {
      chart,
      orderCount: rows.length - 2,
      currency: defaultCurrency,
      totalGross: formatScaledDecimal(totalGrossScaled, currencyMinorDecimals(defaultCurrency)),
    },
  };
}

/**
 * India GSTR-1 JSON (GSTN Portal schema) with exact BigInt CGST/SGST vs IGST split.
 */
export function exportIndiaGstr1Json(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const sellerGstin = String(opts.gstin || opts.sellerTaxId || '27AABCS1429B1Z5')
    .trim()
    .toUpperCase();
  const sellerState = String(opts.sellerState || 'MH')
    .trim()
    .toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 1800), 10) || 0;
  const pricesIncludeTax = opts.pricesIncludeTax !== false;
  const refDate = toIsoDate(opts.from || filtered[0]?.createdAt);
  const fp = `${refDate.slice(5, 7)}${refDate.slice(0, 4)}`;

  const b2bMap = new Map();
  const b2csMap = new Map();
  let sumTaxable = 0n;
  let sumCgst = 0n;
  let sumSgst = 0n;
  let sumIgst = 0n;
  let sumGross = 0n;

  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency: 'INR',
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    const buyerState = String(ord.buyerState || ord.shippingAddress?.state || sellerState)
      .trim()
      .toUpperCase();
    const gst = computeIndiaGstBreakdown({
      taxAmount: amt.tax,
      sellerState,
      buyerState,
      currency: 'INR',
    });
    const cgstScaled = parseDecimalToScaled(gst.cgstAmount, 'cgst');
    const sgstScaled = parseDecimalToScaled(gst.sgstAmount, 'sgst');
    const igstScaled = parseDecimalToScaled(gst.igstAmount, 'igst');

    sumTaxable += amt.netScaled;
    sumCgst += cgstScaled;
    sumSgst += sgstScaled;
    sumIgst += igstScaled;
    sumGross += amt.grossScaled;

    const buyerGstin = String(ord.buyerTaxId || '')
      .trim()
      .toUpperCase();
    const rateNum = Number((amt.taxRateBps / 100).toFixed(2));
    if (buyerGstin && /^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$/.test(buyerGstin)) {
      if (!b2bMap.has(buyerGstin)) b2bMap.set(buyerGstin, []);
      b2bMap.get(buyerGstin).push({
        inum: String(ord.orderNumber || ord.id).slice(0, 16),
        idt: toIsoDate(ord.createdAt).split('-').reverse().join('-'),
        val: amt.gross,
        pos: buyerState,
        rchrg: 'N',
        inv_typ: 'R',
        itms: [
          {
            num: 1,
            itm_det: {
              rt: rateNum,
              txval: amt.net,
              camt: gst.cgstAmount,
              samt: gst.sgstAmount,
              iamt: gst.igstAmount,
            },
          },
        ],
      });
    } else {
      const bucketKey = `${buyerState}:${gst.mode}:${rateNum}`;
      const existing = b2csMap.get(bucketKey) || {
        sply_ty: gst.mode === 'intra_state' ? 'INTRA' : 'INTER',
        pos: buyerState,
        typ: 'OE',
        rt: rateNum,
        txvalScaled: 0n,
        cgstScaled: 0n,
        sgstScaled: 0n,
        igstScaled: 0n,
      };
      existing.txvalScaled += amt.netScaled;
      existing.cgstScaled += cgstScaled;
      existing.sgstScaled += sgstScaled;
      existing.igstScaled += igstScaled;
      b2csMap.set(bucketKey, existing);
    }
  }

  const payload = {
    gstin: sellerGstin,
    fp,
    seller_state: sellerState,
    b2b: Array.from(b2bMap.entries()).map(([ctin, inv]) => ({ ctin, inv })),
    b2cs: Array.from(b2csMap.values()).map((b) => ({
      sply_ty: b.sply_ty,
      pos: b.pos,
      typ: b.typ,
      rt: b.rt,
      txval: formatScaledDecimal(b.txvalScaled, 2),
      camt: formatScaledDecimal(b.cgstScaled, 2),
      samt: formatScaledDecimal(b.sgstScaled, 2),
      iamt: formatScaledDecimal(b.igstScaled, 2),
    })),
    summary: {
      invoiceCount: filtered.length,
      currency: 'INR',
      taxableValue: formatScaledDecimal(sumTaxable, 2),
      cgst: formatScaledDecimal(sumCgst, 2),
      sgst: formatScaledDecimal(sumSgst, 2),
      igst: formatScaledDecimal(sumIgst, 2),
      invoiceTotal: formatScaledDecimal(sumGross, 2),
    },
  };

  return {
    format: 'gstr1-json',
    contentType: ACCOUNTING_EXPORT_FORMATS['gstr1-json'].contentType,
    filename: `stateset-gstr1-${fp}.json`,
    body: `${JSON.stringify(payload, null, 2)}\n`,
    summary: payload.summary,
  };
}

/**
 * India GSTR-1 Invoice Register CSV.
 */
export function exportIndiaGstr1Csv(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const sellerState = String(opts.sellerState || 'MH')
    .trim()
    .toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 1800), 10) || 0;
  const pricesIncludeTax = opts.pricesIncludeTax !== false;

  const header = [
    'Invoice Number',
    'Invoice Date',
    'Place of Supply',
    'Supply Type',
    'Buyer GSTIN',
    'Taxable Value',
    'GST Rate %',
    'CGST',
    'SGST',
    'IGST',
    'Invoice Total',
    'Currency',
  ].join(',');

  let sumGross = 0n;
  const lines = [header];
  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency: 'INR',
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    sumGross += amt.grossScaled;
    const buyerState = String(ord.buyerState || ord.shippingAddress?.state || sellerState)
      .trim()
      .toUpperCase();
    const gst = computeIndiaGstBreakdown({
      taxAmount: amt.tax,
      sellerState,
      buyerState,
      currency: 'INR',
    });
    lines.push(
      [
        csvSafeCell(ord.orderNumber || ord.id),
        csvSafeCell(toIsoDate(ord.createdAt)),
        csvSafeCell(buyerState),
        csvSafeCell(gst.mode === 'intra_state' ? 'INTRA' : 'INTER'),
        csvSafeCell(ord.buyerTaxId || ''),
        csvSafeCell(amt.net),
        csvSafeCell(amt.taxRatePct),
        csvSafeCell(gst.cgstAmount),
        csvSafeCell(gst.sgstAmount),
        csvSafeCell(gst.igstAmount),
        csvSafeCell(amt.gross),
        csvSafeCell(amt.currency),
      ].join(','),
    );
  }

  return {
    format: 'gstr1-csv',
    contentType: ACCOUNTING_EXPORT_FORMATS['gstr1-csv'].contentType,
    filename: 'stateset-gstr1-register.csv',
    body: `${lines.join('\n')}\n`,
    summary: {
      orderCount: lines.length - 1,
      currency: 'INR',
      invoiceTotal: formatScaledDecimal(sumGross, 2),
    },
  };
}

/**
 * India Tally Prime Sales Voucher XML (balanced Debit Party/Cash === Credit Sales + GST).
 */
export function exportTallyVoucherXml(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const companyName = String(opts.storeName || 'StateSet Store');
  const sellerState = String(opts.sellerState || 'MH')
    .trim()
    .toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 1800), 10) || 0;
  const pricesIncludeTax = opts.pricesIncludeTax !== false;

  let sumGross = 0n;
  const voucherBlocks = [];
  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency: 'INR',
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    sumGross += amt.grossScaled;
    const buyerState = String(ord.buyerState || ord.shippingAddress?.state || sellerState)
      .trim()
      .toUpperCase();
    const gst = computeIndiaGstBreakdown({
      taxAmount: amt.tax,
      sellerState,
      buyerState,
      currency: 'INR',
    });
    const ref = String(ord.orderNumber || ord.id);
    const tallyDate = toIsoDate(ord.createdAt).replace(/-/g, '');
    const partyName = String(ord.customerName || ord.customerEmail || 'Cash / Online Sales');

    const taxEntries = [];
    if (amt.taxScaled > 0n) {
      if (gst.mode === 'intra_state') {
        taxEntries.push(`          <ALLLEDGERENTRIES.LIST>
            <LEDGERNAME>Output CGST</LEDGERNAME>
            <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>
            <AMOUNT>${escapeXml(gst.cgstAmount)}</AMOUNT>
          </ALLLEDGERENTRIES.LIST>
          <ALLLEDGERENTRIES.LIST>
            <LEDGERNAME>Output SGST</LEDGERNAME>
            <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>
            <AMOUNT>${escapeXml(gst.sgstAmount)}</AMOUNT>
          </ALLLEDGERENTRIES.LIST>`);
      } else {
        taxEntries.push(`          <ALLLEDGERENTRIES.LIST>
            <LEDGERNAME>Output IGST</LEDGERNAME>
            <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>
            <AMOUNT>${escapeXml(gst.igstAmount)}</AMOUNT>
          </ALLLEDGERENTRIES.LIST>`);
      }
    }

    voucherBlocks.push(`      <TALLYMESSAGE xmlns:UDF="TallyUDF">
        <VOUCHER VCHTYPE="Sales" ACTION="Create">
          <DATE>${escapeXml(tallyDate)}</DATE>
          <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>
          <VOUCHERNUMBER>${escapeXml(ref)}</VOUCHERNUMBER>
          <PARTYLEDGERNAME>${escapeXml(partyName)}</PARTYLEDGERNAME>
          <NARRATION>StateSet iCommerce Order ${escapeXml(ref)}</NARRATION>
          <ALLLEDGERENTRIES.LIST>
            <LEDGERNAME>${escapeXml(partyName)}</LEDGERNAME>
            <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>
            <AMOUNT>-${escapeXml(amt.gross)}</AMOUNT>
          </ALLLEDGERENTRIES.LIST>
          <ALLLEDGERENTRIES.LIST>
            <LEDGERNAME>Sales</LEDGERNAME>
            <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>
            <AMOUNT>${escapeXml(amt.net)}</AMOUNT>
          </ALLLEDGERENTRIES.LIST>
${taxEntries.join('\n')}
        </VOUCHER>
      </TALLYMESSAGE>`);
  }

  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<ENVELOPE>
  <HEADER>
    <TALLYREQUEST>Import Data</TALLYREQUEST>
  </HEADER>
  <BODY>
    <IMPORTDATA>
      <REQUESTDESC>
        <REPORTNAME>Vouchers</REPORTNAME>
        <STATICVARIABLES>
          <SVCURRENTCOMPANY>${escapeXml(companyName)}</SVCURRENTCOMPANY>
        </STATICVARIABLES>
      </REQUESTDESC>
      <REQUESTDATA>
${voucherBlocks.join('\n')}
      </REQUESTDATA>
    </IMPORTDATA>
  </BODY>
</ENVELOPE>
`;

  return {
    format: 'tally-xml',
    contentType: ACCOUNTING_EXPORT_FORMATS['tally-xml'].contentType,
    filename: 'stateset-tally-vouchers.xml',
    body: xml,
    summary: {
      voucherCount: voucherBlocks.length,
      currency: 'INR',
      totalGross: formatScaledDecimal(sumGross, 2),
    },
  };
}

/**
 * QuickBooks IIF balanced journal export (`!TRNS` / `!SPL` / `!ENDTRNS`, debits + credits === 0).
 */
export function exportQuickBooksIif(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const defaultCurrency = String(opts.currency || 'USD').toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 0), 10) || 0;
  const pricesIncludeTax = Boolean(opts.pricesIncludeTax);

  const lines = [
    '!TRNS\tTRNSTYPE\tDATE\tACCNT\tNAME\tAMOUNT\tDOCNUM\tMEMO',
    '!SPL\tTRNSTYPE\tDATE\tACCNT\tNAME\tAMOUNT\tDOCNUM\tMEMO',
    '!ENDTRNS',
  ];

  let count = 0;
  let totalGrossScaled = 0n;
  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency,
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    count += 1;
    totalGrossScaled += amt.grossScaled;
    const isoDate = toIsoDate(ord.createdAt);
    const [yyyy, mm, dd] = isoDate.split('-');
    const qbDate = `${mm}/${dd}/${yyyy}`;
    const ref = sanitizeTabCell(ord.orderNumber || ord.id);
    const customerName = sanitizeTabCell(ord.customerName || ord.customerEmail || 'Customer');

    lines.push(
      `TRNS\tINVOICE\t${qbDate}\tAccounts Receivable\t${customerName}\t${amt.gross}\t${ref}\tStateSet Order ${ref} (${amt.currency})`,
    );
    lines.push(
      `SPL\tINVOICE\t${qbDate}\tSales Income\t${customerName}\t-${amt.net}\t${ref}\tProduct Revenue`,
    );
    if (amt.taxScaled > 0n) {
      lines.push(
        `SPL\tINVOICE\t${qbDate}\tSales Tax Payable\tTax Agency\t-${amt.tax}\t${ref}\tSales Tax (${amt.taxRatePct}%)`,
      );
    }
    lines.push('ENDTRNS');
  }

  return {
    format: 'quickbooks-iif',
    contentType: ACCOUNTING_EXPORT_FORMATS['quickbooks-iif'].contentType,
    filename: 'stateset-quickbooks.iif',
    body: `${lines.join('\r\n')}\r\n`,
    summary: {
      transactionCount: count,
      currency: defaultCurrency,
      totalGross: formatScaledDecimal(totalGrossScaled, currencyMinorDecimals(defaultCurrency)),
    },
  };
}

/**
 * Xero Accounting Sales Invoice Import CSV.
 */
export function exportXeroSalesCsv(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const defaultCurrency = String(opts.currency || 'USD').toUpperCase();
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 0), 10) || 0;
  const pricesIncludeTax = Boolean(opts.pricesIncludeTax);
  const accountCode = String(opts.accountCode || '200');

  const header = [
    '*ContactName',
    'EmailAddress',
    '*InvoiceNumber',
    '*InvoiceDate',
    '*DueDate',
    '*Description',
    '*Quantity',
    '*UnitAmount',
    '*AccountCode',
    '*TaxType',
    'TaxAmount',
    'Currency',
  ].join(',');

  let totalGrossScaled = 0n;
  const lines = [header];
  for (const ord of filtered) {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency,
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) continue;
    totalGrossScaled += amt.grossScaled;
    const isoDate = toIsoDate(ord.createdAt);
    const ref = String(ord.orderNumber || ord.id);
    const contactName = String(ord.customerName || ord.customerEmail || 'Storefront Customer');
    const taxType = amt.taxScaled > 0n ? 'Tax on Sales' : 'Tax Exempt';
    lines.push(
      [
        csvSafeCell(contactName),
        csvSafeCell(ord.customerEmail || ''),
        csvSafeCell(ref),
        csvSafeCell(isoDate),
        csvSafeCell(isoDate),
        csvSafeCell(`Order ${ref}`),
        '1',
        csvSafeCell(amt.net),
        csvSafeCell(accountCode),
        csvSafeCell(taxType),
        csvSafeCell(amt.tax),
        csvSafeCell(amt.currency),
      ].join(','),
    );
  }

  return {
    format: 'xero-csv',
    contentType: ACCOUNTING_EXPORT_FORMATS['xero-csv'].contentType,
    filename: 'stateset-xero-invoices.csv',
    body: `${lines.join('\n')}\n`,
    summary: {
      invoiceCount: lines.length - 1,
      currency: defaultCurrency,
      totalGross: formatScaledDecimal(totalGrossScaled, currencyMinorDecimals(defaultCurrency)),
    },
  };
}

/**
 * OECD / EU SAF-T v2.00 XML (Standard Audit File for Tax) with exact balanced GL totals.
 */
export function exportSaftXml(orders, opts = {}) {
  const filtered = filterOrdersByDateRange(orders, opts);
  const defaultCurrency = String(opts.currency || 'EUR').toUpperCase();
  const decimals = currencyMinorDecimals(defaultCurrency);
  const taxRateBps = Number.parseInt(String(opts.taxRateBps ?? 1900), 10) || 0;
  const pricesIncludeTax = opts.pricesIncludeTax !== false;
  const companyName = String(opts.storeName || 'StateSet Store');
  const taxId = String(opts.sellerTaxId || 'DE123456789');
  const country = String(opts.sellerCountry || 'DE').toUpperCase();
  const today = new Date().toISOString().slice(0, 10);
  const startDate = toIsoDate(opts.from || filtered[0]?.createdAt || today);
  const endDate = toIsoDate(opts.to || today);

  let totalDebitScaled = 0n;
  let totalCreditScaled = 0n;
  let totalNetScaled = 0n;
  const glTxXml = [];
  const invoiceXml = [];

  filtered.forEach((ord, idx) => {
    const amt = computeAccountingOrderAmounts(ord, {
      defaultCurrency,
      taxRateBps,
      pricesIncludeTax,
    });
    if (amt.grossScaled <= 0n) return;
    totalDebitScaled += amt.grossScaled;
    totalCreditScaled += amt.netScaled + amt.taxScaled;
    totalNetScaled += amt.netScaled;

    const ref = String(ord.orderNumber || ord.id);
    const isoDate = toIsoDate(ord.createdAt);
    const txId = `TX-${idx + 1}`;

    glTxXml.push(`        <Transaction>
          <TransactionID>${escapeXml(txId)}</TransactionID>
          <Period>${escapeXml(isoDate.slice(5, 7))}</Period>
          <TransactionDate>${escapeXml(isoDate)}</TransactionDate>
          <SourceID>StateSet</SourceID>
          <Description>Sales Invoice ${escapeXml(ref)}</Description>
          <Line>
            <RecordID>1</RecordID>
            <AccountID>1200</AccountID>
            <DebitAmount><Amount>${escapeXml(amt.gross)}</Amount></DebitAmount>
          </Line>
          <Line>
            <RecordID>2</RecordID>
            <AccountID>4000</AccountID>
            <CreditAmount><Amount>${escapeXml(amt.net)}</Amount></CreditAmount>
          </Line>${
            amt.taxScaled > 0n
              ? `
          <Line>
            <RecordID>3</RecordID>
            <AccountID>2200</AccountID>
            <CreditAmount><Amount>${escapeXml(amt.tax)}</Amount></CreditAmount>
          </Line>`
              : ''
          }
        </Transaction>`);

    invoiceXml.push(`      <Invoice>
        <InvoiceNo>${escapeXml(ref)}</InvoiceNo>
        <InvoiceDate>${escapeXml(isoDate)}</InvoiceDate>
        <DocumentTotals>
          <TaxPayable>${escapeXml(amt.tax)}</TaxPayable>
          <NetTotal>${escapeXml(amt.net)}</NetTotal>
          <GrossTotal>${escapeXml(amt.gross)}</GrossTotal>
        </DocumentTotals>
      </Invoice>`);
  });

  const totalDebitStr = formatScaledDecimal(totalDebitScaled, decimals);
  const totalCreditStr = formatScaledDecimal(totalCreditScaled, decimals);
  const totalNetStr = formatScaledDecimal(totalNetScaled, decimals);

  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<AuditFile xmlns="urn:OECD:StandardAuditFile-Tax:2.00">
  <Header>
    <AuditFileVersion>2.00</AuditFileVersion>
    <AuditFileCountry>${escapeXml(country)}</AuditFileCountry>
    <AuditFileDateCreated>${escapeXml(today)}</AuditFileDateCreated>
    <SoftwareCompanyName>StateSet</SoftwareCompanyName>
    <SoftwareID>StateSet iCommerce</SoftwareID>
    <SoftwareVersion>2.0.0</SoftwareVersion>
    <Company>
      <RegistrationNumber>${escapeXml(taxId)}</RegistrationNumber>
      <Name>${escapeXml(companyName)}</Name>
    </Company>
    <DefaultCurrencyCode>${escapeXml(defaultCurrency)}</DefaultCurrencyCode>
    <SelectionCriteria>
      <SelectionStartDate>${escapeXml(startDate)}</SelectionStartDate>
      <SelectionEndDate>${escapeXml(endDate)}</SelectionEndDate>
    </SelectionCriteria>
  </Header>
  <MasterFiles>
    <GeneralLedgerAccounts>
      <Account><AccountID>1200</AccountID><AccountDescription>Cash &amp; Receivables</AccountDescription></Account>
      <Account><AccountID>2200</AccountID><AccountDescription>Output VAT / Tax Payable</AccountDescription></Account>
      <Account><AccountID>4000</AccountID><AccountDescription>Sales Revenue</AccountDescription></Account>
    </GeneralLedgerAccounts>
  </MasterFiles>
  <GeneralLedgerEntries>
    <NumberOfEntries>${glTxXml.length}</NumberOfEntries>
    <TotalDebit>${escapeXml(totalDebitStr)}</TotalDebit>
    <TotalCredit>${escapeXml(totalCreditStr)}</TotalCredit>
    <Journal>
      <JournalID>SALES</JournalID>
      <Description>StateSet Sales Ledger</Description>
${glTxXml.join('\n')}
    </Journal>
  </GeneralLedgerEntries>
  <SourceDocuments>
    <SalesInvoices>
      <NumberOfEntries>${invoiceXml.length}</NumberOfEntries>
      <TotalDebit>0.00</TotalDebit>
      <TotalCredit>${escapeXml(totalNetStr)}</TotalCredit>
${invoiceXml.join('\n')}
    </SalesInvoices>
  </SourceDocuments>
</AuditFile>
`;

  return {
    format: 'saft-xml',
    contentType: ACCOUNTING_EXPORT_FORMATS['saft-xml'].contentType,
    filename: `stateset-saft-${startDate}_${endDate}.xml`,
    body: xml,
    summary: {
      entryCount: glTxXml.length,
      currency: defaultCurrency,
      totalDebit: totalDebitStr,
      totalCredit: totalCreditStr,
      balanced: totalDebitScaled === totalCreditScaled,
    },
  };
}

/**
 * Dispatch an accounting export in any supported regional format.
 */
export function renderAccountingExport(format, orders, opts = {}) {
  const key = String(format || '')
    .trim()
    .toLowerCase();
  if (key === 'datev') return exportDatevBuchungsstapelCsv(orders, opts);
  if (key === 'gstr1-json') return exportIndiaGstr1Json(orders, opts);
  if (key === 'gstr1-csv') return exportIndiaGstr1Csv(orders, opts);
  if (key === 'tally-xml') return exportTallyVoucherXml(orders, opts);
  if (key === 'quickbooks-iif') return exportQuickBooksIif(orders, opts);
  if (key === 'xero-csv') return exportXeroSalesCsv(orders, opts);
  if (key === 'saft-xml') return exportSaftXml(orders, opts);
  throw new Error(
    `Unsupported accounting export format "${format}". Expected one of: ${Object.keys(ACCOUNTING_EXPORT_FORMATS).join(', ')}.`,
  );
}
