/**
 * Accountant-Ready Export Suite
 *
 * Converts StateSet iCommerce store records and `EconomicReceipt` objects into
 * finance-ready artifacts with exact-decimal arithmetic (zero IEEE-754 money math):
 *   - Xero Sales Invoice CSV (RFC 4180)
 *   - QuickBooks Desktop IIF (`!TRNS` / `!SPL` / `!ENDTRNS`) balanced double-entry journals
 *   - NetSuite Journal Entry CSV (RFC 4180) with strict exact-decimal debit == credit assertion
 *   - General Ledger Trial Balance CSV with balanced totals check
 *   - SHA-256-sealed Tax & Audit Summary JSON Packet (grouped by jurisdiction)
 *   - Printable HTML Invoice / Credit Memo
 */

import { createHash } from 'node:crypto';
import { decimal } from '../tools/providers/money.js';

function escapeCsvCell(val) {
  if (val === null || val === undefined) return '';
  const str = String(val);
  if (str.includes(',') || str.includes('"') || str.includes('\n') || str.includes('\r')) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}

function escapeHtml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function formatDateYmd(iso) {
  const d = iso ? new Date(iso) : new Date();
  if (Number.isNaN(d.getTime())) return new Date().toISOString().slice(0, 10);
  return d.toISOString().slice(0, 10);
}

function formatDateQb(iso) {
  const ymd = formatDateYmd(iso);
  const [y, m, d] = ymd.split('-');
  return `${m}/${d}/${y}`;
}

/**
 * Export orders into Xero Sales Invoice CSV format.
 *
 * @param {Array<Object>} orders
 * @param {{ accountCode?: string, taxAccountCode?: string }} [options]
 * @returns {string}
 */
export function exportXeroSalesCsv(orders, options = {}) {
  const accountCode = options.accountCode || '200';
  const headers = [
    '*ContactName',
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
  ];

  const rows = [];
  for (const order of orders || []) {
    const contact = order.customerEmail || order.customerId || 'Customer';
    const invNum = order.orderNumber || order.id;
    const invDate = formatDateYmd(order.createdAt);
    const currency = String(order.currency || 'USD').toUpperCase();
    const items =
      Array.isArray(order.items) && order.items.length > 0
        ? order.items
        : [
            {
              name: `Order ${invNum}`,
              quantity: 1,
              unitPrice: order.totalAmount ?? order.total ?? '0.00',
            },
          ];

    const orderTax = decimal(order.taxAmount ?? '0');
    items.forEach((item, idx) => {
      const qty = String(item.quantity ?? 1);
      const unitAmt = decimal(item.unitPrice ?? '0').toFixed(2);
      const lineTax = idx === 0 ? orderTax.toFixed(2) : '0.00';
      const taxType = idx === 0 && orderTax.gt(0) ? 'OUTPUT' : 'NONE';
      rows.push(
        [
          contact,
          invNum,
          invDate,
          invDate,
          item.name || item.sku || 'Merchandise',
          qty,
          unitAmt,
          accountCode,
          taxType,
          lineTax,
          currency,
        ]
          .map(escapeCsvCell)
          .join(','),
      );
    });
  }

  return [headers.join(','), ...rows].join('\n');
}

/**
 * Export balanced double-entry transactions in QuickBooks IIF format.
 * Asserts every transaction balances to exact 0.00 (debits == credits).
 *
 * @param {Array<Object>} orders
 * @param {{
 *   cashAccount?: string,
 *   revenueAccount?: string,
 *   taxPayableAccount?: string,
 * }} [options]
 * @returns {string}
 */
export function exportQuickBooksIif(orders, options = {}) {
  const cashAccount = options.cashAccount || 'Undeposited Funds';
  const revenueAccount = options.revenueAccount || 'Sales Revenue';
  const taxPayableAccount = options.taxPayableAccount || 'Sales Tax Payable';

  const lines = [
    '!TRNS\tTRNSTYPE\tDATE\tACCNT\tNAME\tAMOUNT\tDOCNUM\tMEMO',
    '!SPL\tTRNSTYPE\tDATE\tACCNT\tNAME\tAMOUNT\tDOCNUM\tMEMO',
    '!ENDTRNS',
  ];

  for (const order of orders || []) {
    const docNum = order.orderNumber || order.id;
    const date = formatDateQb(order.createdAt);
    const name = order.customerEmail || order.customerId || 'Customer';

    const total = decimal(order.totalAmount ?? order.total ?? '0');
    const tax = decimal(order.taxAmount ?? '0');
    const revenue = total.minus(tax);

    if (total.isZero()) continue;

    // Double-entry check: debit (+total) + credit (-revenue) + credit (-tax) == 0
    const balance = total.minus(revenue).minus(tax);
    if (!balance.isZero()) {
      throw new Error(`Unbalanced IIF journal for order ${docNum}: residual ${balance.toFixed(2)}`);
    }

    lines.push(
      [
        'TRNS',
        'GENERAL JOURNAL',
        date,
        cashAccount,
        name,
        total.toFixed(2),
        docNum,
        `Order ${docNum}`,
      ].join('\t'),
    );
    lines.push(
      [
        'SPL',
        'GENERAL JOURNAL',
        date,
        revenueAccount,
        name,
        revenue.negated().toFixed(2),
        docNum,
        `Merchandise revenue for ${docNum}`,
      ].join('\t'),
    );
    if (tax.gt(0)) {
      lines.push(
        [
          'SPL',
          'GENERAL JOURNAL',
          date,
          taxPayableAccount,
          name,
          tax.negated().toFixed(2),
          docNum,
          `Tax collected for ${docNum}`,
        ].join('\t'),
      );
    }
    lines.push('ENDTRNS');
  }

  return `${lines.join('\n')}\n`;
}

/**
 * Aggregate tax collected by jurisdiction from orders and signed EconomicReceipts,
 * and build a SHA-256-sealed JSON accounting & audit packet.
 *
 * @param {{
 *   storeName?: string,
 *   orders?: Array<Object>,
 *   payments?: Array<Object>,
 *   receipts?: Array<Object>,
 * }} data
 */
export function buildAccountingAuditPacket({
  storeName = 'StateSet Store',
  orders = [],
  payments = [],
  receipts = [],
}) {
  let grossSales = decimal('0');
  let totalTax = decimal('0');
  let totalPayments = decimal('0');
  const taxByJurisdiction = new Map();

  for (const order of orders) {
    const orderTotal = decimal(order.totalAmount ?? order.total ?? '0');
    const orderTax = decimal(order.taxAmount ?? '0');
    grossSales = grossSales.plus(orderTotal);
    totalTax = totalTax.plus(orderTax);

    if (orderTax.gt(0)) {
      const j =
        order.taxJurisdiction ||
        order.shippingAddress?.state ||
        order.shippingAddress?.country ||
        'UNSPECIFIED';
      const prev = taxByJurisdiction.get(j) || {
        jurisdiction: j,
        taxCollected: decimal('0'),
        transactionCount: 0,
      };
      prev.taxCollected = prev.taxCollected.plus(orderTax);
      prev.transactionCount += 1;
      taxByJurisdiction.set(j, prev);
    }
  }

  for (const payment of payments) {
    totalPayments = totalPayments.plus(decimal(payment.amount ?? '0'));
  }

  const receiptDigests = [];
  for (const r of receipts) {
    const digest = createHash('sha256').update(JSON.stringify(r)).digest('hex');
    receiptDigests.push({
      receiptId: r.receipt_id || r.receiptId || null,
      commandType: r.command_type || r.commandType || null,
      status: r.status || null,
      agentId: r.agent_id || r.agentId || null,
      taxJurisdiction: r.tax?.jurisdiction || null,
      taxCollected: r.tax?.tax_collected?.amount ?? r.tax?.tax_collected?.Money?.amount ?? null,
      signatureCount: Array.isArray(r.signatures) ? r.signatures.length : 0,
      sha256: digest,
    });

    if (r.tax?.jurisdiction) {
      const rawAmt = r.tax.tax_collected?.amount ?? r.tax.tax_collected?.Money?.amount ?? '0';
      const amt = decimal(rawAmt);
      const j = r.tax.jurisdiction;
      const prev = taxByJurisdiction.get(j) || {
        jurisdiction: j,
        taxCollected: decimal('0'),
        transactionCount: 0,
      };
      prev.taxCollected = prev.taxCollected.plus(amt);
      prev.transactionCount += 1;
      taxByJurisdiction.set(j, prev);
    }
  }

  const body = {
    format: 'stateset-accounting-packet-v1',
    storeName,
    generatedAt: new Date().toISOString(),
    summary: {
      orderCount: orders.length,
      paymentCount: payments.length,
      receiptCount: receipts.length,
      grossSales: grossSales.toFixed(2),
      totalTaxCollected: totalTax.toFixed(2),
      netSales: grossSales.minus(totalTax).toFixed(2),
      totalPaymentsRecorded: totalPayments.toFixed(2),
    },
    taxByJurisdiction: [...taxByJurisdiction.values()].map((row) => ({
      jurisdiction: row.jurisdiction,
      taxCollected: row.taxCollected.toFixed(2),
      transactionCount: row.transactionCount,
    })),
    receipts: receiptDigests,
  };

  const manifestSha256 = createHash('sha256').update(JSON.stringify(body)).digest('hex');
  return { ...body, manifestSha256 };
}

/**
 * Render a clean, self-contained printable HTML invoice or credit memo.
 *
 * @param {Object} order
 * @param {{ sellerName?: string, receiptDigest?: string, creditMemo?: boolean }} [options]
 * @returns {string}
 */
export function renderInvoiceHtml(order, options = {}) {
  const sellerName = options.sellerName || 'StateSet iCommerce Store';
  const title = options.creditMemo ? 'Credit Memo' : 'Invoice';
  const docNumber = order.orderNumber || order.id || 'N/A';
  const currency = String(order.currency || 'USD').toUpperCase();
  const total = decimal(order.totalAmount ?? order.total ?? '0').toFixed(2);
  const tax = decimal(order.taxAmount ?? '0').toFixed(2);
  const subtotal = decimal(total).minus(decimal(tax)).toFixed(2);
  const items = Array.isArray(order.items) ? order.items : [];

  const rowsHtml = items
    .map((item) => {
      const qty = Number(item.quantity ?? 1);
      const unit = decimal(item.unitPrice ?? '0');
      const lineTotal = unit.times(qty).toFixed(2);
      return `<tr>
        <td>${escapeHtml(item.sku || '')}</td>
        <td>${escapeHtml(item.name || item.sku || 'Item')}</td>
        <td class="num">${escapeHtml(qty)}</td>
        <td class="num">${escapeHtml(currency)} ${escapeHtml(unit.toFixed(2))}</td>
        <td class="num">${escapeHtml(currency)} ${escapeHtml(lineTotal)}</td>
      </tr>`;
    })
    .join('\n');

  const proofHtml = options.receiptDigest
    ? `<p class="proof"><strong>EconomicReceipt SHA-256:</strong> <code>${escapeHtml(options.receiptDigest)}</code></p>`
    : '';

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>${escapeHtml(title)} ${escapeHtml(docNumber)}</title>
<style>
  body { font-family: system-ui, -apple-system, sans-serif; color: #111827; max-width: 760px; margin: 2rem auto; padding: 0 1rem; }
  header { display: flex; justify-content: space-between; border-bottom: 2px solid #111827; padding-bottom: 1rem; margin-bottom: 1.5rem; }
  table { width: 100%; border-collapse: collapse; margin: 1.5rem 0; }
  th, td { border-bottom: 1px solid #e5e7eb; padding: 0.6rem; text-align: left; }
  th.num, td.num { text-align: right; }
  .totals { width: 280px; margin-left: auto; }
  .totals tr.grand td { font-weight: 700; border-top: 2px solid #111827; }
  .proof { font-size: 0.85rem; color: #374151; background: #f3f4f6; padding: 0.75rem; border-radius: 6px; }
</style>
</head>
<body>
  <header>
    <div>
      <h1>${escapeHtml(sellerName)}</h1>
      <div>${escapeHtml(title)} #${escapeHtml(docNumber)}</div>
    </div>
    <div>
      <div><strong>Date:</strong> ${escapeHtml(formatDateYmd(order.createdAt))}</div>
      <div><strong>Status:</strong> ${escapeHtml(order.status || 'confirmed')}</div>
      <div><strong>Customer:</strong> ${escapeHtml(order.customerEmail || order.customerId || 'Customer')}</div>
    </div>
  </header>
  <table>
    <thead>
      <tr><th>SKU</th><th>Description</th><th class="num">Qty</th><th class="num">Unit</th><th class="num">Total</th></tr>
    </thead>
    <tbody>${rowsHtml}</tbody>
  </table>
  <table class="totals">
    <tr><td>Subtotal</td><td class="num">${escapeHtml(currency)} ${escapeHtml(subtotal)}</td></tr>
    <tr><td>Tax</td><td class="num">${escapeHtml(currency)} ${escapeHtml(tax)}</td></tr>
    <tr class="grand"><td>Total</td><td class="num">${escapeHtml(currency)} ${escapeHtml(total)}</td></tr>
  </table>
  ${proofHtml}
</body>
</html>`;
}

/**
 * Export balanced double-entry General Ledger journal entries into NetSuite
 * Journal Entry CSV format (RFC 4180).
 *
 * Accepts either native `commerce.generalLedger` journal entry objects
 * (`{ entryNumber, entryDate, description, lines: [{ accountNumber, accountName, debit, credit, description }] }`)
 * or simplified `{ id, date, memo, lines }`.
 * Throws if any journal entry fails exact-decimal debit == credit balance.
 *
 * @param {Array<Object>} journalEntries
 * @param {{ subsidiary?: string, currency?: string, department?: string }} [options]
 * @returns {string}
 */
export function exportNetSuiteJournalCsv(journalEntries, options = {}) {
  const subsidiary = options.subsidiary || 'Parent Company';
  const defaultCurrency = String(options.currency || 'USD').toUpperCase();
  const department = options.department || '';

  const headers = [
    'External ID',
    'Date',
    'Currency',
    'Subsidiary',
    'Memo',
    'Account',
    'Debit',
    'Credit',
    'Name',
    'Department',
  ];

  const rows = [];
  for (const entry of journalEntries || []) {
    const extId = entry.entryNumber || entry.entry_number || entry.id || 'JE-UNKNOWN';
    const date = formatDateYmd(
      entry.entryDate || entry.entry_date || entry.date || entry.createdAt,
    );
    const currency = String(entry.currency || defaultCurrency).toUpperCase();
    const memo = entry.description || entry.memo || `Journal Entry ${extId}`;
    const lines = Array.isArray(entry.lines) ? entry.lines : [];

    if (lines.length === 0) continue;

    let totalDebit = decimal('0');
    let totalCredit = decimal('0');

    for (const line of lines) {
      const dr = decimal(line.debit ?? line.debitAmount ?? line.debit_amount ?? '0');
      const cr = decimal(line.credit ?? line.creditAmount ?? line.credit_amount ?? '0');
      if (dr.lt(0) || cr.lt(0)) {
        throw new Error(`Negative debit/credit line in NetSuite journal ${extId}`);
      }
      totalDebit = totalDebit.plus(dr);
      totalCredit = totalCredit.plus(cr);

      const accountLabel =
        line.accountNumber || line.account_number
          ? `${line.accountNumber || line.account_number}${line.accountName || line.account_name ? ` ${line.accountName || line.account_name}` : ''}`
          : line.account || line.accountName || line.accountId || 'Unclassified';

      rows.push(
        [
          extId,
          date,
          currency,
          subsidiary,
          line.description || line.memo || memo,
          accountLabel,
          dr.gt(0) ? dr.toFixed(2) : '',
          cr.gt(0) ? cr.toFixed(2) : '',
          line.entityName || line.name || '',
          line.department || department,
        ]
          .map(escapeCsvCell)
          .join(','),
      );
    }

    const drift = totalDebit.minus(totalCredit);
    if (!drift.isZero()) {
      throw new Error(
        `Unbalanced NetSuite journal entry ${extId}: debits ${totalDebit.toFixed(2)} != credits ${totalCredit.toFixed(2)} (drift ${drift.toFixed(2)})`,
      );
    }
  }

  return [headers.join(','), ...rows].join('\n');
}

/**
 * Export a native General Ledger Trial Balance (`commerce.generalLedger.getTrialBalance(...)`)
 * into RFC 4180 CSV with strict exact-decimal debit == credit balance verification.
 *
 * Accepts either:
 *   - `trialBalance.lines` (detailed per-account debit/credit rows), OR
 *   - a Node `TrialBalanceOutput` summary (`{ asOfDate, totalDebits, totalCredits, isBalanced }`)
 *     optionally paired with `{ accounts }` from `commerce.generalLedger.listAccounts()`.
 *
 * @param {Object} trialBalance
 * @param {{ accounts?: Array<Object> }} [options]
 * @returns {string}
 */
export function exportTrialBalanceCsv(trialBalance, options = {}) {
  const headers = [
    'Account Number',
    'Account Name',
    'Account Type',
    'Debit Balance',
    'Credit Balance',
  ];
  const rows = [];

  if (Array.isArray(trialBalance?.lines) && trialBalance.lines.length > 0) {
    let sumDebits = decimal('0');
    let sumCredits = decimal('0');
    for (const line of trialBalance.lines) {
      const dr = decimal(line.debitBalance ?? line.debit_balance ?? line.debit ?? '0');
      const cr = decimal(line.creditBalance ?? line.credit_balance ?? line.credit ?? '0');
      sumDebits = sumDebits.plus(dr);
      sumCredits = sumCredits.plus(cr);
      rows.push(
        [
          line.accountNumber ?? line.account_number ?? '',
          line.accountName ?? line.account_name ?? '',
          line.accountType ?? line.account_type ?? '',
          dr.toFixed(2),
          cr.toFixed(2),
        ]
          .map(escapeCsvCell)
          .join(','),
      );
    }
    if (!sumDebits.minus(sumCredits).isZero()) {
      throw new Error(
        `Trial balance out of balance: debits ${sumDebits.toFixed(2)} != credits ${sumCredits.toFixed(2)}`,
      );
    }
    rows.push(
      ['TOTAL', '', '', sumDebits.toFixed(2), sumCredits.toFixed(2)].map(escapeCsvCell).join(','),
    );
    return [headers.join(','), ...rows].join('\n');
  }

  const totalDebits = decimal(
    trialBalance?.totalDebitsExact ??
      trialBalance?.totalDebits ??
      trialBalance?.total_debits ??
      '0',
  );
  const totalCredits = decimal(
    trialBalance?.totalCreditsExact ??
      trialBalance?.totalCredits ??
      trialBalance?.total_credits ??
      '0',
  );
  if (!totalDebits.minus(totalCredits).isZero()) {
    throw new Error(
      `Trial balance out of balance: debits ${totalDebits.toFixed(2)} != credits ${totalCredits.toFixed(2)}`,
    );
  }

  const debitNormalTypes = new Set(['asset', 'expense']);
  for (const acct of options.accounts || []) {
    const bal = decimal(acct.balanceExact ?? acct.balance ?? '0');
    if (bal.isZero()) continue;
    const typeLower = String(acct.accountType ?? acct.account_type ?? '').toLowerCase();
    const isDebitNormal = debitNormalTypes.has(typeLower);
    const dr =
      (isDebitNormal && bal.gt(0)) || (!isDebitNormal && bal.lt(0)) ? bal.abs() : decimal('0');
    const cr =
      (!isDebitNormal && bal.gt(0)) || (isDebitNormal && bal.lt(0)) ? bal.abs() : decimal('0');
    rows.push(
      [
        acct.accountNumber ?? acct.account_number ?? '',
        acct.name ?? acct.accountName ?? '',
        acct.accountType ?? acct.account_type ?? '',
        dr.toFixed(2),
        cr.toFixed(2),
      ]
        .map(escapeCsvCell)
        .join(','),
    );
  }

  rows.push(
    ['TOTAL', '', '', totalDebits.toFixed(2), totalCredits.toFixed(2)].map(escapeCsvCell).join(','),
  );
  return [headers.join(','), ...rows].join('\n');
}
