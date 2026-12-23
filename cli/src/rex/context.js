/**
 * Non-terminal Rex Blocks & Cross-Block Selection Context Engine for StateSet iCommerce.
 *
 * Enables the "files, data, and agents side-by-side in one Rex window" workflow:
 *   1. Materializes live, exact-decimal CSV + JSON commerce views (`orders`,
 *      `inventory`, `approvals`, `outbox-dlq`, `returns`, `customers`, `audit`)
 *      for Rex non-terminal File / Table / Data Viewer blocks.
 *   2. Opens live store data or directories beside the active pane via Rex's
 *      `session.open_items` API (auto-selecting any registered non-terminal
 *      block creator from `block_creator.list`).
 *   3. Introspects sibling blocks in the active Rex window (`session.view` ->
 *      `session.describe_block` -> read-only `block.method` discovery), reads
 *      what the user currently has selected in neighboring non-terminal blocks
 *      (files, table rows, cells, paths) or terminal blocks, and hydrates
 *      matching live Commerce entities from `store.db` for AI agents.
 */

import fs from 'node:fs';
import path from 'node:path';
import { detectRexEnvironment, runRexCommand } from './protocols.js';
import {
  getRexOutboxHealth,
  listRexApprovals,
  listRexDeadLetters,
  listRexOrders,
  verifyRexAuditChain,
} from './bridge.js';

export const REX_DATA_DATASETS = Object.freeze([
  'orders',
  'inventory',
  'low-stock',
  'approvals',
  'outbox',
  'returns',
  'customers',
  'carts',
  'bills',
  'invoices',
  'trial-balance',
  'edi',
  'audit',
  'audit-receipts',
  'shipments',
  'payments',
  'purchase-orders',
  'work-orders',
  'products',
  'promotions',
  'subscriptions',
  'warranties',
  'credit-accounts',
  'fixed-assets',
]);

export const REX_DATA_GROUPS = Object.freeze({
  finance: Object.freeze(['bills', 'invoices', 'trial-balance']),
  ops: Object.freeze(['orders', 'inventory', 'low-stock', 'returns', 'approvals', 'outbox']),
  support: Object.freeze(['customers', 'orders', 'returns', 'carts']),
  forensics: Object.freeze(['audit', 'audit-receipts', 'outbox', 'approvals']),
  edi: Object.freeze(['edi', 'orders', 'bills']),
  catalog: Object.freeze(['products', 'promotions', 'carts']),
  manufacturing: Object.freeze(['work-orders', 'inventory', 'purchase-orders']),
  fulfillment: Object.freeze(['orders', 'shipments', 'inventory', 'low-stock']),
  billing: Object.freeze(['payments', 'invoices', 'subscriptions', 'credit-accounts']),
  assets: Object.freeze(['fixed-assets', 'trial-balance', 'bills']),
});

const DATASET_FILE_STEMS = Object.freeze({
  outbox: 'outbox-dlq',
  edi: 'edi-documents',
  audit: 'audit-summary',
});

/**
 * Exact decimal subtraction (`a - b`) using scaled BigInt arithmetic so
 * inventory deficits and monetary balances never suffer float drift.
 *
 * @param {string | number | null | undefined} a
 * @param {string | number | null | undefined} b
 * @returns {string}
 */
function subtractDecimalStrings(a, b) {
  const parse = (raw) => {
    const str = String(raw ?? '0').trim();
    const match = /^([+-]?)(\d+)(?:\.(\d+))?$/.exec(str);
    if (!match) return { scaled: 0n, scale: 0 };
    const neg = match[1] === '-';
    const frac = match[3] || '';
    const digits = BigInt(`${match[2]}${frac}`);
    return { scaled: neg ? -digits : digits, scale: frac.length };
  };
  const pa = parse(a);
  const pb = parse(b);
  const scale = Math.max(pa.scale, pb.scale);
  const av = pa.scaled * 10n ** BigInt(scale - pa.scale);
  const bv = pb.scaled * 10n ** BigInt(scale - pb.scale);
  const diff = av - bv;
  if (scale === 0) return diff.toString();
  const neg = diff < 0n;
  const absStr = (neg ? -diff : diff).toString().padStart(scale + 1, '0');
  const intPart = absStr.slice(0, -scale);
  const fracPart = absStr.slice(-scale).replace(/0+$/, '');
  const prefix = neg ? '-' : '';
  return fracPart ? `${prefix}${intPart}.${fracPart}` : `${prefix}${intPart}`;
}

function expandDatasetSelection(only) {
  if (!only) return null;
  const out = new Set();
  for (const raw of String(only).split(',')) {
    const key = raw.trim().toLowerCase();
    if (!key) continue;
    if (key === 'all') return null;
    if (Object.hasOwn(REX_DATA_GROUPS, key)) {
      for (const ds of REX_DATA_GROUPS[key]) out.add(ds);
    } else {
      out.add(key);
    }
  }
  return out.size > 0 ? out : null;
}

// Safe, strictly read-only block methods that non-terminal File, Table/Grid,
// Viewer, and Terminal blocks may expose via `session.describe_block`.
const READ_ONLY_SELECTION_METHODS = Object.freeze([
  'selection',
  'get_selection',
  'selected',
  'selected_items',
  'selected_rows',
  'selected_row',
  'selected_paths',
  'current_selection',
  'current_item',
  'current_row',
  'current_path',
  'active_file',
  'active_item',
  'open_files',
  'cwd',
  'pwd',
  'path',
  'title',
  'state',
  'info',
  'summary',
  'metadata',
  'program_status',
]);

const MAX_METHOD_PROBES_PER_BLOCK = 6;
const MAX_SNIPPET_CHARS = 1200;

function writeFileAtomic(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  const tmpPath = `${filePath}.tmp-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
  fs.writeFileSync(tmpPath, content, { encoding: 'utf8', mode: 0o644 });
  fs.renameSync(tmpPath, filePath);
}

/**
 * RFC-4180 CSV serialization preserving exact decimal strings (never converting
 * money fields to floats).
 *
 * @param {string[]} headers
 * @param {Array<Record<string, unknown>>} rows
 * @returns {string}
 */
export function serializeCsv(headers, rows) {
  const escapeCell = (val) => {
    if (val === null || val === undefined) return '';
    const s = String(val);
    if (/[",\r\n]/.test(s)) {
      return `"${s.replace(/"/g, '""')}"`;
    }
    return s;
  };
  const lines = [headers.map(escapeCell).join(',')];
  for (const row of rows) {
    lines.push(headers.map((h) => escapeCell(row[h])).join(','));
  }
  return `${lines.join('\n')}\n`;
}

/**
 * Resolve the directory where live StateSet Rex data views are materialized.
 *
 * @param {string} dbPath
 * @param {string | null} [outDir]
 * @returns {string}
 */
export function resolveRexViewsDir(dbPath, outDir = null) {
  if (outDir) return path.resolve(outDir);
  if (!dbPath || dbPath === ':memory:') {
    return path.resolve('.stateset-rex', 'views');
  }
  const absDb = path.resolve(dbPath);
  return path.join(path.dirname(absDb), '.stateset-rex', 'views');
}

async function safeList(fn) {
  try {
    const out = await fn();
    return Array.isArray(out) ? out : [];
  } catch {
    return [];
  }
}

/**
 * Materialize live structured CSV & JSON commerce views from an embedded
 * SQLite Commerce store so non-terminal Rex File / Table / Viewer blocks can
 * render them natively alongside AI agents.
 *
 * @param {any} commerce
 * @param {{
 *   dbPath?: string,
 *   outDir?: string | null,
 *   only?: string | null,
 *   limit?: number,
 * }} [options]
 */
export async function exportRexDataViews(
  commerce,
  { dbPath = './store.db', outDir = null, only = null, limit = 200 } = {},
) {
  const viewsDir = resolveRexViewsDir(dbPath, outDir);
  fs.mkdirSync(viewsDir, { recursive: true });
  const clampedLimit = Math.max(1, Math.min(Number(limit) || 200, 1000));
  const targetSet = expandDatasetSelection(only);
  const shouldExport = (name) => !targetSet || targetSet.has(name);

  const exportedAt = new Date().toISOString();
  const files = {};
  const counts = {};

  if (shouldExport('orders')) {
    const res = await listRexOrders(commerce, { limit: clampedLimit });
    const rows = res.orders.map((o) => ({
      id: o.id ?? '',
      order_number: o.orderNumber ?? o.order_number ?? '',
      status: o.status ?? '',
      payment_status: o.paymentStatus ?? o.payment_status ?? '',
      fulfillment_status: o.fulfillmentStatus ?? o.fulfillment_status ?? '',
      total_amount: o.totalAmountExact ?? o.totalAmount ?? o.total_amount ?? '0.00',
      currency: o.currency ?? 'USD',
      customer_id: o.customerId ?? o.customer_id ?? '',
      created_at: o.createdAt ?? o.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'orders.csv');
    const jsonPath = path.join(viewsDir, 'orders.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'order_number',
          'status',
          'payment_status',
          'fulfillment_status',
          'total_amount',
          'currency',
          'customer_id',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, orders: rows }, null, 2)}\n`,
    );
    files.orders = { csv: csvPath, json: jsonPath };
    counts.orders = rows.length;
  }

  if (shouldExport('inventory')) {
    const rawItems = await safeList(() => commerce?.inventory?.list?.());
    const items = rawItems.slice(0, clampedLimit);
    const rows = await Promise.all(
      items.map(async (item) => {
        let stock = null;
        if (
          item.quantityOnHand === undefined &&
          item.totalOnHand === undefined &&
          typeof commerce?.inventory?.getStock === 'function' &&
          item.sku
        ) {
          try {
            stock = await commerce.inventory.getStock(item.sku);
          } catch {
            stock = null;
          }
        }
        return {
          id: item.id ?? '',
          sku: item.sku ?? '',
          name: item.name ?? '',
          on_hand:
            item.totalOnHand ??
            item.quantityOnHand ??
            item.quantity_on_hand ??
            item.onHand ??
            stock?.totalOnHand ??
            '0',
          allocated:
            item.totalAllocated ??
            item.quantityAllocated ??
            item.quantity_allocated ??
            item.allocated ??
            stock?.totalAllocated ??
            '0',
          available:
            item.totalAvailable ??
            item.quantityAvailable ??
            item.quantity_available ??
            item.available ??
            stock?.totalAvailable ??
            '0',
          reorder_point: item.reorderPoint ?? item.reorder_point ?? '',
          is_active: item.isActive ?? item.is_active ?? true,
        };
      }),
    );
    const csvPath = path.join(viewsDir, 'inventory.csv');
    const jsonPath = path.join(viewsDir, 'inventory.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        ['id', 'sku', 'name', 'on_hand', 'allocated', 'available', 'reorder_point', 'is_active'],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, inventory: rows }, null, 2)}\n`,
    );
    files.inventory = { csv: csvPath, json: jsonPath };
    counts.inventory = rows.length;
  }

  if (shouldExport('approvals')) {
    const res = await listRexApprovals(commerce, { status: 'all', limit: clampedLimit });
    const rows = res.approvals.map((a) => ({
      id: a.id ?? '',
      status: a.status ?? '',
      command_type: a.commandType ?? '',
      amount: a.amountExact ?? '',
      currency: a.currency ?? '',
      requested_by: a.requestedBy ?? '',
      decided_by: a.decidedBy ?? '',
      scope: a.scope ?? '',
      reason: a.reason ?? '',
      created_at: a.createdAt ?? '',
    }));
    const csvPath = path.join(viewsDir, 'approvals.csv');
    const jsonPath = path.join(viewsDir, 'approvals.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'status',
          'command_type',
          'amount',
          'currency',
          'requested_by',
          'decided_by',
          'scope',
          'reason',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, approvals: rows }, null, 2)}\n`,
    );
    files.approvals = { csv: csvPath, json: jsonPath };
    counts.approvals = rows.length;
  }

  if (shouldExport('outbox')) {
    const [dlqRes, healthRes] = await Promise.all([
      listRexDeadLetters(commerce, { limit: clampedLimit }),
      getRexOutboxHealth(commerce),
    ]);
    const rows = dlqRes.deadLetters.map((ev) => ({
      id: ev.id ?? '',
      event_type: ev.eventType ?? '',
      aggregate_type: ev.aggregateType ?? '',
      aggregate_id: ev.aggregateId ?? '',
      attempts: ev.attempts ?? 0,
      last_error: ev.lastError ?? '',
      dead_lettered_at: ev.deadLetteredAt ?? '',
      tier: ev.tier ?? '',
    }));
    const csvPath = path.join(viewsDir, 'outbox-dlq.csv');
    const jsonPath = path.join(viewsDir, 'outbox-dlq.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'event_type',
          'aggregate_type',
          'aggregate_id',
          'attempts',
          'last_error',
          'dead_lettered_at',
          'tier',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify(
        { exportedAt, health: healthRes.health, count: rows.length, deadLetters: rows },
        null,
        2,
      )}\n`,
    );
    files.outbox = { csv: csvPath, json: jsonPath };
    counts.outboxDeadLetters = rows.length;
  }

  if (shouldExport('returns')) {
    const rawReturns = await safeList(() => commerce?.returns?.list?.());
    const returns = rawReturns.slice(0, clampedLimit);
    const rows = returns.map((r) => ({
      id: r.id ?? '',
      return_number: r.returnNumber ?? r.return_number ?? '',
      order_id: r.orderId ?? r.order_id ?? '',
      status: r.status ?? '',
      reason: r.reason ?? '',
      refund_amount: r.refundAmountExact ?? r.refundAmount ?? r.refund_amount ?? '',
      created_at: r.createdAt ?? r.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'returns.csv');
    const jsonPath = path.join(viewsDir, 'returns.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        ['id', 'return_number', 'order_id', 'status', 'reason', 'refund_amount', 'created_at'],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, returns: rows }, null, 2)}\n`,
    );
    files.returns = { csv: csvPath, json: jsonPath };
    counts.returns = rows.length;
  }

  if (shouldExport('customers')) {
    const rawCustomers = await safeList(() => commerce?.customers?.list?.());
    const customers = rawCustomers.slice(0, clampedLimit);
    const rows = customers.map((c) => ({
      id: c.id ?? '',
      email: c.email ?? '',
      first_name: c.firstName ?? c.first_name ?? '',
      last_name: c.lastName ?? c.last_name ?? '',
      status: c.status ?? '',
      created_at: c.createdAt ?? c.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'customers.csv');
    const jsonPath = path.join(viewsDir, 'customers.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(['id', 'email', 'first_name', 'last_name', 'status', 'created_at'], rows),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, customers: rows }, null, 2)}\n`,
    );
    files.customers = { csv: csvPath, json: jsonPath };
    counts.customers = rows.length;
  }

  if (shouldExport('audit')) {
    const audit = await verifyRexAuditChain(commerce);
    const jsonPath = path.join(viewsDir, 'audit-summary.json');
    writeFileAtomic(jsonPath, `${JSON.stringify({ exportedAt, ...audit }, null, 2)}\n`);
    files.audit = { json: jsonPath };
    counts.auditEntries = audit.entriesChecked ?? 0;
  }

  if (shouldExport('low-stock')) {
    const rawLow = await safeList(() => commerce?.inventory?.getReorderNeeded?.());
    const items = rawLow.slice(0, clampedLimit);
    const rows = items.map((item) => {
      const available =
        item.totalAvailable ??
        item.quantityAvailable ??
        item.quantity_available ??
        item.available ??
        '0';
      const reorderPoint = item.reorderPoint ?? item.reorder_point ?? '';
      const deficit =
        reorderPoint !== ''
          ? (() => {
              const d = subtractDecimalStrings(reorderPoint, available);
              return d.startsWith('-') ? '0' : d;
            })()
          : '';
      return {
        id: item.id ?? '',
        sku: item.sku ?? '',
        name: item.name ?? '',
        on_hand:
          item.totalOnHand ?? item.quantityOnHand ?? item.quantity_on_hand ?? item.onHand ?? '0',
        allocated:
          item.totalAllocated ??
          item.quantityAllocated ??
          item.quantity_allocated ??
          item.allocated ??
          '0',
        available,
        reorder_point: reorderPoint,
        deficit,
      };
    });
    const csvPath = path.join(viewsDir, 'low-stock.csv');
    const jsonPath = path.join(viewsDir, 'low-stock.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        ['id', 'sku', 'name', 'on_hand', 'allocated', 'available', 'reorder_point', 'deficit'],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, lowStock: rows }, null, 2)}\n`,
    );
    files['low-stock'] = { csv: csvPath, json: jsonPath };
    counts.lowStock = rows.length;
  }

  if (shouldExport('carts')) {
    const rawCarts = await safeList(() => commerce?.carts?.list?.());
    const carts = rawCarts.slice(0, clampedLimit);
    const rows = carts.map((c) => ({
      id: c.id ?? '',
      cart_number: c.cartNumber ?? c.cart_number ?? '',
      status: c.status ?? '',
      customer_id: c.customerId ?? c.customer_id ?? '',
      customer_email: c.customerEmail ?? c.customer_email ?? '',
      subtotal: c.subtotalExact ?? c.subtotal ?? '0.00',
      tax_amount: c.taxAmountExact ?? c.taxAmount ?? '0.00',
      shipping_amount: c.shippingAmountExact ?? c.shippingAmount ?? '0.00',
      discount_amount: c.discountAmountExact ?? c.discountAmount ?? '0.00',
      grand_total: c.grandTotalExact ?? c.grandTotal ?? '0.00',
      currency: c.currency ?? 'USD',
      created_at: c.createdAt ?? c.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'carts.csv');
    const jsonPath = path.join(viewsDir, 'carts.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'cart_number',
          'status',
          'customer_id',
          'customer_email',
          'subtotal',
          'tax_amount',
          'shipping_amount',
          'discount_amount',
          'grand_total',
          'currency',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, carts: rows }, null, 2)}\n`,
    );
    files.carts = { csv: csvPath, json: jsonPath };
    counts.carts = rows.length;
  }

  if (shouldExport('bills')) {
    const rawBills = await safeList(() => commerce?.accountsPayable?.listBills?.());
    const bills = rawBills.slice(0, clampedLimit);
    const rows = bills.map((b) => ({
      id: b.id ?? '',
      bill_number: b.billNumber ?? b.bill_number ?? '',
      supplier_id: b.supplierId ?? b.supplier_id ?? '',
      status: b.status ?? '',
      total_amount: b.totalAmountExact ?? b.totalAmount ?? b.total_amount ?? '0.00',
      amount_paid: b.amountPaidExact ?? b.amountPaid ?? b.amount_paid ?? '0.00',
      amount_due: b.amountDueExact ?? b.amountDue ?? b.amount_due ?? '0.00',
      currency: b.currency ?? 'USD',
      due_date: b.dueDate ?? b.due_date ?? '',
      created_at: b.createdAt ?? b.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'bills.csv');
    const jsonPath = path.join(viewsDir, 'bills.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'bill_number',
          'supplier_id',
          'status',
          'total_amount',
          'amount_paid',
          'amount_due',
          'currency',
          'due_date',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, bills: rows }, null, 2)}\n`,
    );
    files.bills = { csv: csvPath, json: jsonPath };
    counts.bills = rows.length;
  }

  if (shouldExport('invoices')) {
    const rawInvoices = await safeList(() => commerce?.invoices?.list?.());
    const invoices = rawInvoices.slice(0, clampedLimit);
    const rows = invoices.map((inv) => ({
      id: inv.id ?? '',
      invoice_number: inv.invoiceNumber ?? inv.invoice_number ?? '',
      customer_id: inv.customerId ?? inv.customer_id ?? '',
      order_id: inv.orderId ?? inv.order_id ?? '',
      status: inv.status ?? '',
      total: inv.totalExact ?? inv.total ?? '0.00',
      amount_paid: inv.amountPaidExact ?? inv.amountPaid ?? inv.amount_paid ?? '0.00',
      balance_due: inv.balanceDueExact ?? inv.balanceDue ?? inv.balance_due ?? '0.00',
      currency: inv.currency ?? 'USD',
      due_date: inv.dueDate ?? inv.due_date ?? '',
      created_at: inv.createdAt ?? inv.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'invoices.csv');
    const jsonPath = path.join(viewsDir, 'invoices.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'invoice_number',
          'customer_id',
          'order_id',
          'status',
          'total',
          'amount_paid',
          'balance_due',
          'currency',
          'due_date',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, invoices: rows }, null, 2)}\n`,
    );
    files.invoices = { csv: csvPath, json: jsonPath };
    counts.invoices = rows.length;
  }

  if (shouldExport('trial-balance')) {
    const asOfDate = exportedAt.slice(0, 10);
    const [rawAccounts, trialSummary] = await Promise.all([
      safeList(() => commerce?.generalLedger?.listAccounts?.()),
      (async () => {
        try {
          if (typeof commerce?.generalLedger?.getTrialBalance === 'function') {
            return await commerce.generalLedger.getTrialBalance(asOfDate);
          }
        } catch {
          // Trial balance is optional on stores without a chart of accounts yet.
        }
        return null;
      })(),
    ]);
    const accounts = rawAccounts.slice(0, clampedLimit);
    const rows = accounts.map((acct) => ({
      id: acct.id ?? '',
      account_number: acct.accountNumber ?? acct.account_number ?? '',
      name: acct.name ?? '',
      account_type: acct.accountType ?? acct.account_type ?? '',
      balance: acct.balanceExact ?? acct.balance ?? '0.00',
      currency: acct.currency ?? 'USD',
      status: acct.status ?? '',
      is_posting: acct.isPosting ?? acct.is_posting ?? true,
    }));
    const csvPath = path.join(viewsDir, 'trial-balance.csv');
    const jsonPath = path.join(viewsDir, 'trial-balance.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'account_number',
          'name',
          'account_type',
          'balance',
          'currency',
          'status',
          'is_posting',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify(
        {
          exportedAt,
          asOfDate,
          summary: trialSummary
            ? {
                totalDebits: trialSummary.totalDebitsExact ?? trialSummary.totalDebits ?? '0',
                totalCredits: trialSummary.totalCreditsExact ?? trialSummary.totalCredits ?? '0',
                isBalanced: Boolean(trialSummary.isBalanced),
              }
            : null,
          count: rows.length,
          accounts: rows,
        },
        null,
        2,
      )}\n`,
    );
    files['trial-balance'] = { csv: csvPath, json: jsonPath };
    counts.glAccounts = rows.length;
  }

  if (shouldExport('edi')) {
    const rawEdi = await safeList(() => commerce?.ediDocuments?.list?.());
    const docs = rawEdi.slice(0, clampedLimit);
    const rows = docs.map((d) => ({
      id: d.id ?? '',
      document_type: d.documentType ?? d.document_type ?? '',
      direction: d.direction ?? '',
      status: d.status ?? '',
      partner: d.partner ?? '',
      reference: d.reference ?? '',
      error_message: d.errorMessage ?? d.error_message ?? '',
      created_at: d.createdAt ?? d.created_at ?? '',
      updated_at: d.updatedAt ?? d.updated_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'edi-documents.csv');
    const jsonPath = path.join(viewsDir, 'edi-documents.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'document_type',
          'direction',
          'status',
          'partner',
          'reference',
          'error_message',
          'created_at',
          'updated_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, documents: rows }, null, 2)}\n`,
    );
    files.edi = { csv: csvPath, json: jsonPath };
    counts.ediDocuments = rows.length;
  }

  if (shouldExport('audit-receipts')) {
    let bundle = null;
    try {
      if (typeof commerce?.kernelAudit?.exportBundle === 'function') {
        const rawBundle = await commerce.kernelAudit.exportBundle();
        bundle = typeof rawBundle === 'string' ? JSON.parse(rawBundle) : rawBundle;
      }
    } catch {
      // Store may not support bundle export or chain may be empty/unavailable.
    }
    const rawEntries = Array.isArray(bundle?.entries) ? bundle.entries : [];
    const entries = rawEntries.slice(-clampedLimit).reverse();
    const rows = entries.map((entry) => {
      const receipt = entry?.receipt && typeof entry.receipt === 'object' ? entry.receipt : {};
      const principal =
        receipt.principal && typeof receipt.principal === 'object' ? receipt.principal : {};
      const policy =
        receipt.policy_decision && typeof receipt.policy_decision === 'object'
          ? receipt.policy_decision
          : {};
      return {
        sequence: entry?.sequence ?? '',
        receipt_id: receipt.receipt_id ?? '',
        command_type: receipt.command_type ?? '',
        status: receipt.status ?? '',
        principal_id: principal.id ?? receipt.principal_id ?? '',
        aggregate_type: receipt.aggregate_type ?? '',
        aggregate_id: receipt.aggregate_id ?? '',
        policy_allowed: policy.allowed ?? '',
        audit_hash: entry?.audit_hash ?? '',
        previous_audit_hash: entry?.previous_audit_hash ?? '',
        completed_at: receipt.completed_at ?? receipt.started_at ?? '',
      };
    });
    const csvPath = path.join(viewsDir, 'audit-receipts.csv');
    const jsonPath = path.join(viewsDir, 'audit-receipts.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'sequence',
          'receipt_id',
          'command_type',
          'status',
          'principal_id',
          'aggregate_type',
          'aggregate_id',
          'policy_allowed',
          'audit_hash',
          'previous_audit_hash',
          'completed_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify(
        {
          exportedAt,
          contractVersion: bundle?.contract_version ?? null,
          algorithm: bundle?.algorithm ?? null,
          checkpoint: bundle?.checkpoint ?? null,
          count: rows.length,
          receipts: rows,
        },
        null,
        2,
      )}\n`,
    );
    files['audit-receipts'] = { csv: csvPath, json: jsonPath };
    counts.auditReceipts = rows.length;
  }

  if (shouldExport('shipments')) {
    const raw = await safeList(() => commerce?.shipments?.list?.());
    const rows = raw.slice(0, clampedLimit).map((s) => ({
      id: s.id ?? '',
      shipment_number: s.shipmentNumber ?? s.shipment_number ?? '',
      order_id: s.orderId ?? s.order_id ?? '',
      status: s.status ?? '',
      carrier: s.carrier ?? '',
      shipping_method: s.shippingMethod ?? s.shipping_method ?? '',
      tracking_number: s.trackingNumber ?? s.tracking_number ?? '',
      recipient_name: s.recipientName ?? s.recipient_name ?? '',
      shipped_at: s.shippedAt ?? s.shipped_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'shipments.csv');
    const jsonPath = path.join(viewsDir, 'shipments.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'shipment_number',
          'order_id',
          'status',
          'carrier',
          'shipping_method',
          'tracking_number',
          'recipient_name',
          'shipped_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, shipments: rows }, null, 2)}\n`,
    );
    files.shipments = { csv: csvPath, json: jsonPath };
    counts.shipments = rows.length;
  }

  if (shouldExport('payments')) {
    const raw = await safeList(() => commerce?.payments?.list?.());
    const rows = raw.slice(0, clampedLimit).map((p) => ({
      id: p.id ?? '',
      payment_number: p.paymentNumber ?? p.payment_number ?? '',
      order_id: p.orderId ?? p.order_id ?? '',
      invoice_id: p.invoiceId ?? p.invoice_id ?? '',
      customer_id: p.customerId ?? p.customer_id ?? '',
      status: p.status ?? '',
      amount: p.amountExact ?? p.amount ?? '0.00',
      amount_refunded: p.amountRefundedExact ?? p.amountRefunded ?? '0.00',
      currency: p.currency ?? 'USD',
      created_at: p.createdAt ?? p.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'payments.csv');
    const jsonPath = path.join(viewsDir, 'payments.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'payment_number',
          'order_id',
          'invoice_id',
          'customer_id',
          'status',
          'amount',
          'amount_refunded',
          'currency',
          'created_at',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, payments: rows }, null, 2)}\n`,
    );
    files.payments = { csv: csvPath, json: jsonPath };
    counts.payments = rows.length;
  }

  if (shouldExport('purchase-orders')) {
    const raw = await safeList(() => commerce?.purchaseOrders?.list?.());
    const rows = raw.slice(0, clampedLimit).map((po) => ({
      id: po.id ?? '',
      po_number: po.poNumber ?? po.po_number ?? '',
      supplier_id: po.supplierId ?? po.supplier_id ?? '',
      status: po.status ?? '',
      subtotal: po.subtotalExact ?? po.subtotal ?? '0.00',
      total: po.totalExact ?? po.total ?? '0.00',
      currency: po.currency ?? 'USD',
      created_at: po.createdAt ?? po.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'purchase-orders.csv');
    const jsonPath = path.join(viewsDir, 'purchase-orders.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        ['id', 'po_number', 'supplier_id', 'status', 'subtotal', 'total', 'currency', 'created_at'],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, purchaseOrders: rows }, null, 2)}\n`,
    );
    files['purchase-orders'] = { csv: csvPath, json: jsonPath };
    counts.purchaseOrders = rows.length;
  }

  if (shouldExport('work-orders')) {
    const raw = await safeList(() => commerce?.workOrders?.list?.());
    const rows = raw.slice(0, clampedLimit).map((wo) => ({
      id: wo.id ?? '',
      work_order_number: wo.workOrderNumber ?? wo.work_order_number ?? '',
      product_id: wo.productId ?? wo.product_id ?? '',
      bom_id: wo.bomId ?? wo.bom_id ?? '',
      status: wo.status ?? '',
      priority: wo.priority ?? '',
      quantity_to_build: wo.quantityToBuildExact ?? wo.quantityToBuild ?? '0',
      quantity_completed: wo.quantityCompletedExact ?? wo.quantityCompleted ?? '0',
      scheduled_start: wo.scheduledStart ?? wo.scheduled_start ?? '',
    }));
    const csvPath = path.join(viewsDir, 'work-orders.csv');
    const jsonPath = path.join(viewsDir, 'work-orders.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'work_order_number',
          'product_id',
          'bom_id',
          'status',
          'priority',
          'quantity_to_build',
          'quantity_completed',
          'scheduled_start',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, workOrders: rows }, null, 2)}\n`,
    );
    files['work-orders'] = { csv: csvPath, json: jsonPath };
    counts.workOrders = rows.length;
  }

  if (shouldExport('products')) {
    const raw = await safeList(() => commerce?.products?.list?.());
    const rows = raw.slice(0, clampedLimit).map((p) => ({
      id: p.id ?? '',
      name: p.name ?? '',
      slug: p.slug ?? '',
      category: p.category ?? '',
      status: p.status ?? '',
      created_at: p.createdAt ?? p.created_at ?? '',
    }));
    const csvPath = path.join(viewsDir, 'products.csv');
    const jsonPath = path.join(viewsDir, 'products.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(['id', 'name', 'slug', 'category', 'status', 'created_at'], rows),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, products: rows }, null, 2)}\n`,
    );
    files.products = { csv: csvPath, json: jsonPath };
    counts.products = rows.length;
  }

  if (shouldExport('promotions')) {
    const raw = await safeList(() => commerce?.promotions?.list?.());
    const rows = raw.slice(0, clampedLimit).map((p) => ({
      id: p.id ?? '',
      code: p.code ?? '',
      name: p.name ?? '',
      promotion_type: p.promotionType ?? p.promotion_type ?? '',
      status: p.status ?? '',
      percentage_off: p.percentageOff ?? p.percentage_off ?? '',
      fixed_amount_off: p.fixedAmountOffExact ?? p.fixedAmountOff ?? '',
    }));
    const csvPath = path.join(viewsDir, 'promotions.csv');
    const jsonPath = path.join(viewsDir, 'promotions.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        ['id', 'code', 'name', 'promotion_type', 'status', 'percentage_off', 'fixed_amount_off'],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, promotions: rows }, null, 2)}\n`,
    );
    files.promotions = { csv: csvPath, json: jsonPath };
    counts.promotions = rows.length;
  }

  if (shouldExport('subscriptions')) {
    const raw = await safeList(() => commerce?.subscriptions?.list?.());
    const rows = raw.slice(0, clampedLimit).map((s) => ({
      id: s.id ?? '',
      subscription_number: s.subscriptionNumber ?? s.subscription_number ?? '',
      customer_id: s.customerId ?? s.customer_id ?? '',
      plan_name: s.planName ?? s.plan_name ?? '',
      status: s.status ?? '',
      billing_interval: s.billingInterval ?? s.billing_interval ?? '',
      price: s.priceExact ?? s.price ?? '0.00',
      currency: s.currency ?? 'USD',
    }));
    const csvPath = path.join(viewsDir, 'subscriptions.csv');
    const jsonPath = path.join(viewsDir, 'subscriptions.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'subscription_number',
          'customer_id',
          'plan_name',
          'status',
          'billing_interval',
          'price',
          'currency',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, subscriptions: rows }, null, 2)}\n`,
    );
    files.subscriptions = { csv: csvPath, json: jsonPath };
    counts.subscriptions = rows.length;
  }

  if (shouldExport('warranties')) {
    const raw = await safeList(() => commerce?.warranties?.list?.());
    const rows = raw.slice(0, clampedLimit).map((w) => ({
      id: w.id ?? '',
      warranty_number: w.warrantyNumber ?? w.warranty_number ?? '',
      customer_id: w.customerId ?? w.customer_id ?? '',
      order_id: w.orderId ?? w.order_id ?? '',
      status: w.status ?? '',
      warranty_type: w.warrantyType ?? w.warranty_type ?? '',
      start_date: w.startDate ?? w.start_date ?? '',
      end_date: w.endDate ?? w.end_date ?? '',
    }));
    const csvPath = path.join(viewsDir, 'warranties.csv');
    const jsonPath = path.join(viewsDir, 'warranties.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'warranty_number',
          'customer_id',
          'order_id',
          'status',
          'warranty_type',
          'start_date',
          'end_date',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, warranties: rows }, null, 2)}\n`,
    );
    files.warranties = { csv: csvPath, json: jsonPath };
    counts.warranties = rows.length;
  }

  if (shouldExport('credit-accounts')) {
    const raw = await safeList(() => commerce?.credit?.listCreditAccounts?.());
    const rows = raw.slice(0, clampedLimit).map((ca) => ({
      id: ca.id ?? '',
      customer_id: ca.customerId ?? ca.customer_id ?? '',
      status: ca.status ?? '',
      credit_limit: ca.creditLimitExact ?? ca.creditLimit ?? '0.00',
      credit_used: ca.creditUsedExact ?? ca.creditUsed ?? '0.00',
      credit_available: ca.creditAvailableExact ?? ca.creditAvailable ?? '0.00',
      payment_terms: ca.paymentTerms ?? ca.payment_terms ?? '',
    }));
    const csvPath = path.join(viewsDir, 'credit-accounts.csv');
    const jsonPath = path.join(viewsDir, 'credit-accounts.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'customer_id',
          'status',
          'credit_limit',
          'credit_used',
          'credit_available',
          'payment_terms',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, creditAccounts: rows }, null, 2)}\n`,
    );
    files['credit-accounts'] = { csv: csvPath, json: jsonPath };
    counts.creditAccounts = rows.length;
  }

  if (shouldExport('fixed-assets')) {
    const raw = await safeList(() => commerce?.fixedAssets?.list?.());
    const rows = raw.slice(0, clampedLimit).map((a) => ({
      id: a.id ?? '',
      asset_number: a.assetNumber ?? a.asset_number ?? '',
      name: a.name ?? '',
      category: a.category ?? '',
      acquisition_date: a.acquisitionDate ?? a.acquisition_date ?? '',
      acquisition_cost: a.acquisitionCost ?? a.acquisition_cost ?? '0.00',
      salvage_value: a.salvageValue ?? a.salvage_value ?? '0.00',
      useful_life_months: a.usefulLifeMonths ?? a.useful_life_months ?? '',
      depreciation_method: a.depreciationMethod ?? a.depreciation_method ?? '',
    }));
    const csvPath = path.join(viewsDir, 'fixed-assets.csv');
    const jsonPath = path.join(viewsDir, 'fixed-assets.json');
    writeFileAtomic(
      csvPath,
      serializeCsv(
        [
          'id',
          'asset_number',
          'name',
          'category',
          'acquisition_date',
          'acquisition_cost',
          'salvage_value',
          'useful_life_months',
          'depreciation_method',
        ],
        rows,
      ),
    );
    writeFileAtomic(
      jsonPath,
      `${JSON.stringify({ exportedAt, count: rows.length, fixedAssets: rows }, null, 2)}\n`,
    );
    files['fixed-assets'] = { csv: csvPath, json: jsonPath };
    counts.fixedAssets = rows.length;
  }

  const manifestPath = path.join(viewsDir, 'manifest.json');
  const manifest = {
    schema: 'stateset.rex.views.v1',
    exportedAt,
    dbPath: dbPath === ':memory:' ? ':memory:' : path.resolve(dbPath),
    viewsDir,
    counts,
    files,
  };
  writeFileAtomic(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);

  return {
    ...manifest,
    manifestPath,
  };
}

// ---------------------------------------------------------------------------
// Rex Server Control API Helpers (`rex api call ...`)
// ---------------------------------------------------------------------------

/**
 * Default Rex control API caller wrapping `rex api call <method> <json>`.
 *
 * @param {string} method
 * @param {Record<string, unknown>} [params]
 * @param {{ bin?: string, timeoutMs?: number }} [opts]
 */
export async function callRexApi(method, params = {}, { bin = 'rex', timeoutMs = 4000 } = {}) {
  const args = ['api', 'call', method];
  if (params && Object.keys(params).length > 0) {
    args.push(JSON.stringify(params));
  }
  const res = await runRexCommand(args, { bin, timeoutMs });
  if (!res.ok) {
    return {
      ok: false,
      data: null,
      error: (res.stderr || res.stdout || res.error || `rex api call ${method} failed`).trim(),
    };
  }
  try {
    const parsed = res.stdout.trim() ? JSON.parse(res.stdout) : {};
    return { ok: true, data: parsed, error: null };
  } catch (err) {
    return {
      ok: false,
      data: null,
      error: `Invalid JSON from rex api call ${method}: ${err instanceof Error ? err.message : String(err)}`,
    };
  }
}

/**
 * List every block creator & flavor registered on the Rex server via
 * `block_creator.list`, separating built-in terminals from non-terminal blocks
 * (files, tables, data viewers, custom block plugins).
 *
 * @param {{ apiCall?: typeof callRexApi, bin?: string, timeoutMs?: number }} [options]
 */
export async function listRexBlockCreators({
  apiCall = callRexApi,
  bin = 'rex',
  timeoutMs = 4000,
} = {}) {
  const res = await apiCall('block_creator.list', {}, { bin, timeoutMs });
  if (!res.ok) {
    return {
      ok: false,
      creators: [],
      nonTerminalCreators: [],
      openableFlavors: [],
      error: res.error,
    };
  }
  const creators = Array.isArray(res.data?.creators)
    ? res.data.creators
    : Array.isArray(res.data)
      ? res.data
      : [];

  const nonTerminalCreators = creators.filter(
    (c) => String(c?.name || c?.creator || '') !== 'com.superlogical.terminal',
  );
  const openableFlavors = [];
  for (const creator of creators) {
    const flavors = Array.isArray(creator?.flavors) ? creator.flavors : [];
    for (const fl of flavors) {
      if (fl?.open || fl?.opens || fl?.mime_types) {
        openableFlavors.push({
          creator: creator.name || creator.creator || '',
          flavor: fl.flavor || fl.name || '',
          plugin: creator.plugin || null,
          availability: creator.availability || 'available',
          open: fl.open || fl.opens || fl.mime_types,
        });
      }
    }
  }

  return {
    ok: true,
    generation: res.data?.generation ?? null,
    creators,
    nonTerminalCreators,
    openableFlavors,
    error: null,
  };
}

/**
 * Open a materialized StateSet dataset (or files directory / arbitrary file)
 * beside the current pane using Rex's native `session.open_items` API so Rex
 * renders it in the matching non-terminal block (Files, Table/Grid, Viewer).
 *
 * Preview-only by default (`apply: false`).
 *
 * @param {{
 *   commerce?: any,
 *   dbPath?: string,
 *   target?: string,
 *   format?: 'csv' | 'json',
 *   outDir?: string | null,
 *   sessionId?: string | null,
 *   openerBlockId?: string | null,
 *   withFlavor?: string | null,
 *   direction?: 'horizontal' | 'vertical' | null,
 *   apply?: boolean,
 *   apiCall?: typeof callRexApi,
 *   bin?: string,
 * }} options
 */
export async function openInRexBlock({
  commerce = null,
  dbPath = './store.db',
  target = 'dir',
  format = 'csv',
  outDir = null,
  sessionId = null,
  openerBlockId = null,
  withFlavor = null,
  direction = 'horizontal',
  apply = false,
  apiCall = callRexApi,
  bin = 'rex',
} = {}) {
  const normalizedTarget = String(target || 'dir').trim();
  const lower = normalizedTarget.toLowerCase();
  const isDataset = REX_DATA_DATASETS.includes(lower);
  const isGroup = Object.hasOwn(REX_DATA_GROUPS, lower);
  const isDir = lower === 'dir' || lower === 'files' || lower === 'all' || lower === 'views';

  let itemPaths = [];
  let exported = null;

  const resolveDatasetPath = (dsName, viewsDir) => {
    if (dsName === 'audit') {
      return exported?.files?.audit?.json || path.join(viewsDir, 'audit-summary.json');
    }
    const dsFiles = exported?.files?.[dsName];
    const preferred = format === 'json' ? dsFiles?.json : dsFiles?.csv;
    const stem = DATASET_FILE_STEMS[dsName] || dsName;
    const ext = format === 'json' ? 'json' : 'csv';
    return preferred || path.join(viewsDir, `${stem}.${ext}`);
  };

  if (isDataset || isGroup || isDir) {
    if (commerce) {
      exported = await exportRexDataViews(commerce, {
        dbPath,
        outDir,
        only: isDir ? null : lower,
      });
    }
    const viewsDir = exported?.viewsDir || resolveRexViewsDir(dbPath, outDir);
    if (isDir) {
      itemPaths = [viewsDir];
    } else if (isGroup) {
      itemPaths = REX_DATA_GROUPS[lower].map((dsName) => resolveDatasetPath(dsName, viewsDir));
    } else {
      itemPaths = [resolveDatasetPath(lower, viewsDir)];
    }
  } else {
    itemPaths = [path.resolve(normalizedTarget)];
  }

  const envInfo = detectRexEnvironment();
  let resolvedSessionId = sessionId || null;
  if (!resolvedSessionId && apply) {
    const located = await resolveActiveRexSession({
      blockId: openerBlockId || envInfo.blockId,
      apiCall,
      bin,
    });
    resolvedSessionId = located?.sessionId || null;
  }

  const requestPayload = {
    ...(resolvedSessionId ? { session_id: resolvedSessionId } : {}),
    items: itemPaths,
    index: 0,
    ...(openerBlockId || envInfo.blockId ? { opener: openerBlockId || envInfo.blockId } : {}),
    ...(direction ? { direction } : {}),
    ...(withFlavor ? { with: withFlavor } : {}),
  };

  if (!apply) {
    return {
      dryRun: true,
      applied: false,
      target: normalizedTarget,
      items: itemPaths,
      exported,
      request: {
        method: 'session.open_items',
        params: requestPayload,
      },
    };
  }

  if (!requestPayload.session_id) {
    throw new Error(
      'Unable to determine Rex session_id for session.open_items. Run inside a Rex block or pass --session <id>.',
    );
  }

  const callRes = await apiCall('session.open_items', requestPayload, { bin, timeoutMs: 10_000 });
  if (!callRes.ok) {
    throw new Error(`Rex session.open_items failed: ${callRes.error}`);
  }

  return {
    dryRun: false,
    applied: true,
    target: normalizedTarget,
    items: itemPaths,
    exported,
    request: {
      method: 'session.open_items',
      params: requestPayload,
    },
    result: callRes.data,
  };
}

// ---------------------------------------------------------------------------
// Cross-Block Selection & Context Introspection
// ---------------------------------------------------------------------------

function extractBlocksFromView(viewData) {
  const blocks = [];
  const byId = new Map();

  const addBlock = (blk, windowMeta = null) => {
    if (!blk || typeof blk !== 'object') return;
    const id = blk.block_id || blk.id;
    if (!id) return;
    const key = String(id);
    const creator = blk.creator_name || blk.creator || null;
    const existing = byId.get(key);
    if (existing) {
      if (!existing.label && (blk.label || blk.title)) existing.label = blk.label || blk.title;
      if (!existing.creator && creator) existing.creator = creator;
      if (!existing.flavor && blk.flavor) existing.flavor = blk.flavor;
      if (blk.focused) existing.focused = true;
      if (!existing.windowId && (windowMeta?.windowId || blk.window_id)) {
        existing.windowId = windowMeta?.windowId || blk.window_id;
      }
      return;
    }
    const entry = {
      blockId: key,
      label: blk.label || blk.title || null,
      creator,
      flavor: blk.flavor || null,
      focused: Boolean(blk.focused),
      windowId: windowMeta?.windowId || blk.window_id || null,
      windowTitle: windowMeta?.windowTitle || null,
    };
    byId.set(key, entry);
    blocks.push(entry);
  };

  const walkLayout = (node, windowMeta) => {
    if (!node || typeof node !== 'object') return;
    if (node.block) addBlock(node.block, windowMeta);
    if (node.block_id) addBlock(node, windowMeta);
    if (node.split) {
      walkLayout(node.split.before, windowMeta);
      walkLayout(node.split.after, windowMeta);
    }
    if (node.before) walkLayout(node.before, windowMeta);
    if (node.after) walkLayout(node.after, windowMeta);
    if (Array.isArray(node.children)) {
      for (const child of node.children) walkLayout(child, windowMeta);
    }
  };

  if (Array.isArray(viewData?.windows)) {
    for (const win of viewData.windows) {
      const meta = {
        windowId: win.window_id || win.id || null,
        windowTitle: win.label || win.title || null,
      };
      if (Array.isArray(win.blocks)) {
        for (const blk of win.blocks) addBlock(blk, meta);
      }
      if (Array.isArray(win.layers)) {
        for (const layer of win.layers) {
          if (Array.isArray(layer.blocks)) {
            for (const blk of layer.blocks) addBlock(blk, meta);
          }
          if (layer.layout) walkLayout(layer.layout, meta);
        }
      }
      if (win.layout) walkLayout(win.layout, meta);
    }
  }
  if (Array.isArray(viewData?.blocks)) {
    for (const blk of viewData.blocks) addBlock(blk, null);
  }

  return blocks;
}

/**
 * Locate the active Rex session ID (either from explicit `sessionId`, by
 * finding the session owning `blockId`, or the first active session).
 */
export async function resolveActiveRexSession({
  sessionId = null,
  blockId = null,
  apiCall = callRexApi,
  bin = 'rex',
  timeoutMs = 2000,
} = {}) {
  if (sessionId) {
    const viewRes = await apiCall('session.view', { session_id: sessionId }, { bin, timeoutMs });
    return {
      sessionId,
      view: viewRes.ok ? viewRes.data : null,
      error: viewRes.ok ? null : viewRes.error,
    };
  }

  const listRes = await apiCall('session.list', {}, { bin, timeoutMs });
  if (!listRes.ok) {
    return { sessionId: null, view: null, error: listRes.error };
  }
  const sessions = Array.isArray(listRes.data?.sessions)
    ? listRes.data.sessions
    : Array.isArray(listRes.data)
      ? listRes.data
      : [];

  if (sessions.length === 0) {
    return { sessionId: null, view: null, error: 'No active Rex sessions found.' };
  }

  for (const sess of sessions) {
    const sid = sess.session_id || sess.id;
    if (!sid) continue;
    const viewRes = await apiCall('session.view', { session_id: sid }, { bin, timeoutMs });
    if (!viewRes.ok) continue;
    const blocks = extractBlocksFromView(viewRes.data);
    if (!blockId || blocks.some((b) => b.blockId === blockId)) {
      return { sessionId: sid, view: viewRes.data, error: null };
    }
  }

  const fallbackSid = sessions[0]?.session_id || sessions[0]?.id || null;
  if (!fallbackSid) return { sessionId: null, view: null, error: 'No valid session ID.' };
  const fallbackView = await apiCall(
    'session.view',
    { session_id: fallbackSid },
    { bin, timeoutMs },
  );
  return {
    sessionId: fallbackSid,
    view: fallbackView.ok ? fallbackView.data : null,
    error: fallbackView.ok ? null : fallbackView.error,
  };
}

function collectStringsAndObjects(
  value,
  acc = { paths: new Set(), tokens: new Set(), rawTexts: [], rows: [] },
  depth = 0,
) {
  if (depth > 6 || value === null || value === undefined) return acc;
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if (!trimmed) return acc;
    if (acc.rawTexts.length < 30 && trimmed.length <= 16_384) {
      acc.rawTexts.push(trimmed);
    }
    if (/^(\/|[A-Za-z]:\\|~\/)/.test(trimmed) && trimmed.length <= 512) {
      acc.paths.add(trimmed);
    }
    for (const token of trimmed.split(/[\s,;|"'()[\]{}<>~*]+/)) {
      if (token.length >= 3 && token.length <= 128) {
        acc.tokens.add(token);
      }
    }
    return acc;
  }
  if (Array.isArray(value)) {
    for (const item of value.slice(0, 50)) {
      if (item && typeof item === 'object' && !Array.isArray(item)) {
        acc.rows.push(item);
      }
      collectStringsAndObjects(item, acc, depth + 1);
    }
    return acc;
  }
  if (typeof value === 'object') {
    // Capture row-like flat records (e.g. selected CSV/table row from a non-terminal data block)
    const keys = Object.keys(value);
    if (
      keys.some((k) =>
        /^(id|sku|order_?id|order_?number|approval_?id|return_?number|email|customer_?id|event_?type|bill_?number|invoice_?number|cart_?number|po_?number|receipt_?id|audit_?hash|reference|document_?type)$/i.test(
          k,
        ),
      )
    ) {
      acc.rows.push(value);
    }
    for (const key of keys.slice(0, 40)) {
      collectStringsAndObjects(value[key], acc, depth + 1);
    }
  }
  return acc;
}

const X12_FILE_EXT_RE = /\.(edi|x12|850|855|856|810|997|820|846)$/i;
const MAX_X12_FILE_BYTES = 65_536;

/**
 * Parse X12 EDI segments (`ISA`, `ST`, `BEG`, `BIG`, `BSN`, `PRF`, `PO1`, `IT1`)
 * from neighboring Rex editor/file block text selections or selected `.edi`/`.x12`
 * files so an agent can immediately reconcile EDI documents against iCommerce
 * purchase orders, orders, AP bills, and AR invoices.
 *
 * @param {{ paths?: Iterable<string>, rawTexts?: string[], tokens?: Set<string> }} extracted
 */
export function parseX12SelectionReferences(extracted = {}) {
  const transactionSets = new Set();
  const controlNumbers = new Set();
  const poNumbers = new Set();
  const invoiceNumbers = new Set();
  const shipmentIds = new Set();
  const skus = new Set();
  const files = [];

  const scanText = (text) => {
    if (!text || typeof text !== 'string') return;
    if (!/(^|[~\r\n])(ISA|ST|BEG|BIG|BSN|PRF|PO1|IT1)\*/.test(text)) return;
    const segments = text
      .split(/[~\r\n]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    for (const seg of segments) {
      const parts = seg.split('*');
      const tag = parts[0];
      if (tag === 'ISA' && parts[13]) {
        controlNumbers.add(parts[13].trim());
      } else if (tag === 'ST' && parts[1]) {
        transactionSets.add(parts[1].trim());
        if (parts[2]) controlNumbers.add(parts[2].trim());
      } else if (tag === 'BEG' && parts[3]) {
        poNumbers.add(parts[3].trim());
      } else if (tag === 'BIG') {
        if (parts[2]) invoiceNumbers.add(parts[2].trim());
        if (parts[4]) poNumbers.add(parts[4].trim());
      } else if (tag === 'BSN' && parts[2]) {
        shipmentIds.add(parts[2].trim());
      } else if (tag === 'PRF' && parts[1]) {
        poNumbers.add(parts[1].trim());
      } else if (tag === 'PO1' || tag === 'IT1') {
        for (let i = 6; i < parts.length - 1; i += 2) {
          const qual = parts[i]?.trim();
          const val = parts[i + 1]?.trim();
          if (val && /^(VP|BP|SK|UP|IN|MG|PN)$/i.test(qual || '')) {
            skus.add(val);
          }
        }
      }
    }
  };

  for (const raw of extracted.rawTexts || []) {
    scanText(raw);
  }

  for (const filePath of extracted.paths || []) {
    if (!X12_FILE_EXT_RE.test(filePath)) continue;
    try {
      const stat = fs.statSync(filePath);
      if (!stat.isFile() || stat.size > MAX_X12_FILE_BYTES) continue;
      const content = fs.readFileSync(filePath, 'utf8');
      scanText(content);
      files.push(filePath);
    } catch {
      // Ignore unreadable or non-existent selected paths.
    }
  }

  if (extracted.tokens instanceof Set) {
    for (const s of [...controlNumbers, ...poNumbers, ...invoiceNumbers, ...shipmentIds, ...skus]) {
      if (s) extracted.tokens.add(s);
    }
  }

  const detected =
    transactionSets.size > 0 ||
    poNumbers.size > 0 ||
    invoiceNumbers.size > 0 ||
    shipmentIds.size > 0 ||
    files.length > 0;

  return {
    detected,
    files,
    transactionSets: [...transactionSets],
    controlNumbers: [...controlNumbers],
    poNumbers: [...poNumbers],
    invoiceNumbers: [...invoiceNumbers],
    shipmentIds: [...shipmentIds],
    skus: [...skus],
  };
}

function methodAcceptsEmptyArgs(methodDesc) {
  const schema = methodDesc?.args_schema || methodDesc?.input_schema;
  if (!schema || typeof schema !== 'object') return true;
  if (Array.isArray(schema.required) && schema.required.length > 0) return false;
  return true;
}

/**
 * Inspect sibling blocks in the active Rex window, dynamically probing
 * read-only selection/state methods on non-terminal blocks (files, tables,
 * viewers) and terminal blocks, then optionally hydrating matching StateSet
 * Commerce entities from `store.db`.
 *
 * @param {{
 *   sessionId?: string | null,
 *   currentBlockId?: string | null,
 *   commerce?: any,
 *   apiCall?: typeof callRexApi,
 *   bin?: string,
 *   timeoutMs?: number,
 * }} [options]
 */
export async function inspectRexNeighborBlocks({
  sessionId = null,
  currentBlockId = null,
  commerce = null,
  apiCall = callRexApi,
  bin = 'rex',
  timeoutMs = 2000,
} = {}) {
  const envInfo = detectRexEnvironment();
  const selfBlockId = currentBlockId || envInfo.blockId || null;

  const located = await resolveActiveRexSession({
    sessionId,
    blockId: selfBlockId,
    apiCall,
    bin,
    timeoutMs,
  });

  if (!located.sessionId || !located.view) {
    return {
      available: false,
      sessionId: located.sessionId,
      selfBlockId,
      windowId: null,
      blocks: [],
      neighbors: [],
      selectedFiles: [],
      selectedRows: [],
      ediContext: {
        detected: false,
        files: [],
        transactionSets: [],
        controlNumbers: [],
        poNumbers: [],
        invoiceNumbers: [],
        shipmentIds: [],
        skus: [],
      },
      hydratedEntities: {
        orders: [],
        returns: [],
        inventory: [],
        approvals: [],
        outboxDeadLetters: [],
        customers: [],
        bills: [],
        invoices: [],
        carts: [],
        ediDocuments: [],
        purchaseOrders: [],
        auditReceipts: [],
      },
      error: located.error || 'Rex session unavailable',
    };
  }

  const allBlocks = extractBlocksFromView(located.view);
  const selfBlock = selfBlockId ? allBlocks.find((b) => b.blockId === selfBlockId) : null;
  const targetWindowId =
    selfBlock?.windowId || located.view?.active_window_id || allBlocks[0]?.windowId || null;

  const windowBlocks = targetWindowId
    ? allBlocks.filter((b) => !b.windowId || b.windowId === targetWindowId)
    : allBlocks;

  const inspectedBlocks = [];
  const extracted = { paths: new Set(), tokens: new Set(), rawTexts: [], rows: [] };

  for (const blk of windowBlocks) {
    const isSelf = Boolean(selfBlockId && blk.blockId === selfBlockId);
    const descRes = await apiCall(
      'session.describe_block',
      { session_id: located.sessionId, block_id: blk.blockId },
      { bin, timeoutMs },
    );
    const desc = descRes.ok ? descRes.data || {} : {};
    const blockMeta = desc.block && typeof desc.block === 'object' ? desc.block : desc;
    const creator = blockMeta.creator_name || blockMeta.creator || blk.creator || 'unknown';
    const flavor = blockMeta.flavor || blk.flavor || null;
    const isTerminal = creator === 'com.superlogical.terminal';
    const label = blockMeta.label || blockMeta.title || blk.label || flavor || blk.blockId;

    const rawMethodsSource = desc?.api?.methods ?? desc?.methods ?? [];
    const rawMethods = Array.isArray(rawMethodsSource)
      ? rawMethodsSource
      : rawMethodsSource && typeof rawMethodsSource === 'object'
        ? Object.entries(rawMethodsSource).map(([name, meta]) => ({
            name,
            ...(meta && typeof meta === 'object' ? meta : {}),
          }))
        : [];
    const methodNames = rawMethods
      .map((m) => (typeof m === 'string' ? m : m?.name))
      .filter(Boolean);

    const state = {};

    if (!isSelf) {
      if (isTerminal) {
        for (const m of ['pwd', 'title', 'program_status', 'ports']) {
          if (methodNames.length === 0 || methodNames.includes(m)) {
            const res = await apiCall(
              'block.method',
              { session_id: located.sessionId, block_id: blk.blockId, method: m, args: {} },
              { bin, timeoutMs },
            );
            if (res.ok && res.data) {
              state[m] = res.data;
              if (m === 'program_status') {
                collectStringsAndObjects(res.data, extracted);
              }
            }
          }
        }
      } else {
        // Non-terminal block (Files, Table/Grid, Data Viewer, Custom Block Plugin):
        // Probe safe read-only selection/state methods declared in `describe_block`.
        const candidates = [];
        for (const known of READ_ONLY_SELECTION_METHODS) {
          const match = rawMethods.find((m) => (typeof m === 'string' ? m : m?.name) === known);
          if (match && (typeof match === 'string' || methodAcceptsEmptyArgs(match))) {
            candidates.push(known);
          }
        }
        for (const methodName of candidates.slice(0, MAX_METHOD_PROBES_PER_BLOCK)) {
          const res = await apiCall(
            'block.method',
            { session_id: located.sessionId, block_id: blk.blockId, method: methodName, args: {} },
            { bin, timeoutMs },
          );
          if (res.ok && res.data !== null && res.data !== undefined) {
            state[methodName] = res.data;
            collectStringsAndObjects(res.data, extracted);
          }
        }
      }
    }

    inspectedBlocks.push({
      blockId: blk.blockId,
      label,
      creator,
      flavor,
      isSelf,
      isTerminal,
      isNonTerminal: !isTerminal,
      windowId: blk.windowId || targetWindowId,
      methods: methodNames,
      state,
    });
  }

  const ediContext = parseX12SelectionReferences(extracted);
  const hydratedEntities = commerce
    ? await hydrateCommerceEntitiesFromSelection(commerce, extracted)
    : {
        orders: [],
        returns: [],
        inventory: [],
        approvals: [],
        outboxDeadLetters: [],
        customers: [],
        bills: [],
        invoices: [],
        carts: [],
        ediDocuments: [],
        purchaseOrders: [],
        auditReceipts: [],
      };

  return {
    available: true,
    sessionId: located.sessionId,
    selfBlockId,
    windowId: targetWindowId,
    blocks: inspectedBlocks,
    neighbors: inspectedBlocks.filter((b) => !b.isSelf),
    selectedFiles: [...extracted.paths],
    selectedRows: extracted.rows.slice(0, 20),
    ediContext,
    hydratedEntities,
    error: null,
  };
}

/**
 * Resolve Commerce entities (orders, returns, SKUs, approvals, dead-lettered
 * outbox events, customers, AP bills, AR invoices, carts, EDI documents, POs,
 * and kernel audit receipts) mentioned in neighboring non-terminal block
 * selections directly against the live embedded SQLite store.
 *
 * @param {any} commerce
 * @param {{ paths: Set<string>, tokens: Set<string>, rows: Array<Record<string, unknown>> }} extracted
 */
export async function hydrateCommerceEntitiesFromSelection(commerce, extracted) {
  const result = {
    orders: [],
    returns: [],
    inventory: [],
    approvals: [],
    outboxDeadLetters: [],
    customers: [],
    bills: [],
    invoices: [],
    carts: [],
    ediDocuments: [],
    purchaseOrders: [],
    auditReceipts: [],
  };
  if (!commerce) return result;

  const tokensLower = new Set([...extracted.tokens].map((t) => t.toLowerCase()));
  const rowIds = new Set();
  const rowSkus = new Set();
  const rowEmails = new Set();

  for (const row of extracted.rows) {
    for (const [k, v] of Object.entries(row)) {
      if (v === null || v === undefined || v === '') continue;
      const str = String(v).trim();
      const key = k.toLowerCase();
      if (key === 'sku') rowSkus.add(str.toLowerCase());
      if (key === 'email' || key === 'customer_email') rowEmails.add(str.toLowerCase());
      if (
        /^(id|order_?id|order_?number|approval_?id|return_?number|bill_?number|invoice_?number|cart_?number|po_?number|receipt_?id|audit_?hash|reference)$/.test(
          key,
        )
      ) {
        rowIds.add(str.toLowerCase());
      }
    }
  }

  const matchesValue = (val, extraSet = null) => {
    if (!val) return false;
    const norm = String(val).trim().toLowerCase();
    return tokensLower.has(norm) || rowIds.has(norm) || (extraSet ? extraSet.has(norm) : false);
  };

  const [
    orders,
    returnsList,
    inventory,
    lowStockList,
    approvalsRes,
    dlqRes,
    customers,
    bills,
    invoices,
    carts,
    ediDocs,
    purchaseOrders,
    auditBundle,
  ] = await Promise.all([
    safeList(() => commerce?.orders?.list?.()),
    safeList(() => commerce?.returns?.list?.()),
    safeList(() => commerce?.inventory?.list?.()),
    safeList(() => commerce?.inventory?.getReorderNeeded?.()),
    listRexApprovals(commerce, { status: 'all', limit: 100 }).catch(() => ({ approvals: [] })),
    listRexDeadLetters(commerce, { limit: 100 }).catch(() => ({ deadLetters: [] })),
    safeList(() => commerce?.customers?.list?.()),
    safeList(() => commerce?.accountsPayable?.listBills?.()),
    safeList(() => commerce?.invoices?.list?.()),
    safeList(() => commerce?.carts?.list?.()),
    safeList(() => commerce?.ediDocuments?.list?.()),
    safeList(() => commerce?.purchaseOrders?.list?.()),
    (async () => {
      try {
        if (typeof commerce?.kernelAudit?.exportBundle === 'function') {
          const raw = await commerce.kernelAudit.exportBundle();
          return typeof raw === 'string' ? JSON.parse(raw) : raw;
        }
      } catch {
        // Ignore unavailable audit bundles.
      }
      return null;
    })(),
  ]);

  const lowStockBySku = new Map(lowStockList.map((i) => [String(i.sku || '').toLowerCase(), i]));
  const returnsByOrder = new Map();
  for (const ret of returnsList) {
    const oid = ret.orderId ?? ret.order_id;
    if (oid) {
      returnsByOrder.set(oid, (returnsByOrder.get(oid) || 0) + 1);
    }
  }

  for (const ord of orders) {
    if (matchesValue(ord.id) || matchesValue(ord.orderNumber) || matchesValue(ord.order_number)) {
      result.orders.push({
        id: ord.id,
        orderNumber: ord.orderNumber ?? ord.order_number ?? null,
        status: ord.status ?? null,
        paymentStatus: ord.paymentStatus ?? ord.payment_status ?? null,
        fulfillmentStatus: ord.fulfillmentStatus ?? ord.fulfillment_status ?? null,
        totalAmount: ord.totalAmountExact ?? ord.totalAmount ?? ord.total_amount ?? null,
        currency: ord.currency ?? 'USD',
        customerId: ord.customerId ?? ord.customer_id ?? null,
        returnCount: returnsByOrder.get(ord.id) || 0,
      });
    }
  }

  for (const ret of returnsList) {
    if (
      matchesValue(ret.id) ||
      matchesValue(ret.returnNumber) ||
      matchesValue(ret.return_number) ||
      matchesValue(ret.orderId) ||
      matchesValue(ret.order_id)
    ) {
      result.returns.push({
        id: ret.id,
        returnNumber: ret.returnNumber ?? ret.return_number ?? null,
        orderId: ret.orderId ?? ret.order_id ?? null,
        status: ret.status ?? null,
        reason: ret.reason ?? null,
        refundAmount: ret.refundAmountExact ?? ret.refundAmount ?? ret.refund_amount ?? null,
      });
    }
  }

  for (const item of inventory) {
    if (matchesValue(item.sku, rowSkus) || matchesValue(item.id)) {
      const lowEntry = lowStockBySku.get(String(item.sku || '').toLowerCase()) || null;
      let stock = lowEntry;
      if (
        !stock &&
        item.totalAvailable === undefined &&
        item.quantityAvailable === undefined &&
        typeof commerce?.inventory?.getStock === 'function' &&
        item.sku
      ) {
        try {
          stock = await commerce.inventory.getStock(item.sku);
        } catch {
          stock = null;
        }
      }
      const available =
        item.totalAvailable ??
        item.quantityAvailable ??
        item.quantity_available ??
        item.available ??
        stock?.totalAvailable ??
        null;
      const reorderPoint = item.reorderPoint ?? item.reorder_point ?? null;
      result.inventory.push({
        id: item.id,
        sku: item.sku,
        name: item.name ?? null,
        available,
        onHand:
          item.totalOnHand ??
          item.quantityOnHand ??
          item.quantity_on_hand ??
          item.onHand ??
          stock?.totalOnHand ??
          null,
        reorderPoint,
        lowStock: Boolean(lowEntry),
      });
    }
  }

  for (const appr of approvalsRes.approvals || []) {
    if (matchesValue(appr.id) || matchesValue(appr.idempotencyKey)) {
      result.approvals.push({
        id: appr.id,
        commandType: appr.commandType,
        status: appr.status,
        amountExact: appr.amountExact ?? null,
        currency: appr.currency ?? null,
        requestedBy: appr.requestedBy,
      });
    }
  }

  for (const ev of dlqRes.deadLetters || []) {
    if (matchesValue(ev.id) || matchesValue(ev.aggregateId)) {
      result.outboxDeadLetters.push({
        id: ev.id,
        eventType: ev.eventType,
        aggregateType: ev.aggregateType,
        aggregateId: ev.aggregateId,
        attempts: ev.attempts,
        lastError: ev.lastError ?? null,
      });
    }
  }

  for (const cust of customers) {
    if (matchesValue(cust.id) || matchesValue(cust.email, rowEmails)) {
      result.customers.push({
        id: cust.id,
        email: cust.email,
        name: [cust.firstName ?? cust.first_name, cust.lastName ?? cust.last_name]
          .filter(Boolean)
          .join(' '),
      });
    }
  }

  for (const bill of bills) {
    if (
      matchesValue(bill.id) ||
      matchesValue(bill.billNumber) ||
      matchesValue(bill.bill_number) ||
      matchesValue(bill.referenceNumber)
    ) {
      result.bills.push({
        id: bill.id,
        billNumber: bill.billNumber ?? bill.bill_number ?? null,
        supplierId: bill.supplierId ?? bill.supplier_id ?? null,
        status: bill.status ?? null,
        totalAmount: bill.totalAmountExact ?? bill.totalAmount ?? bill.total_amount ?? null,
        amountDue: bill.amountDueExact ?? bill.amountDue ?? bill.amount_due ?? null,
        currency: bill.currency ?? 'USD',
      });
    }
  }

  for (const inv of invoices) {
    if (
      matchesValue(inv.id) ||
      matchesValue(inv.invoiceNumber) ||
      matchesValue(inv.invoice_number)
    ) {
      result.invoices.push({
        id: inv.id,
        invoiceNumber: inv.invoiceNumber ?? inv.invoice_number ?? null,
        customerId: inv.customerId ?? inv.customer_id ?? null,
        status: inv.status ?? null,
        total: inv.totalExact ?? inv.total ?? null,
        balanceDue: inv.balanceDueExact ?? inv.balanceDue ?? inv.balance_due ?? null,
        currency: inv.currency ?? 'USD',
      });
    }
  }

  for (const cart of carts) {
    if (
      matchesValue(cart.id) ||
      matchesValue(cart.cartNumber) ||
      matchesValue(cart.cart_number) ||
      matchesValue(cart.customerEmail, rowEmails)
    ) {
      result.carts.push({
        id: cart.id,
        cartNumber: cart.cartNumber ?? cart.cart_number ?? null,
        status: cart.status ?? null,
        customerEmail: cart.customerEmail ?? cart.customer_email ?? null,
        grandTotal: cart.grandTotalExact ?? cart.grandTotal ?? null,
        currency: cart.currency ?? 'USD',
      });
    }
  }

  for (const doc of ediDocs) {
    if (matchesValue(doc.id) || matchesValue(doc.reference)) {
      result.ediDocuments.push({
        id: doc.id,
        documentType: doc.documentType ?? doc.document_type ?? null,
        direction: doc.direction ?? null,
        status: doc.status ?? null,
        partner: doc.partner ?? null,
        reference: doc.reference ?? null,
      });
    }
  }

  for (const po of purchaseOrders) {
    if (matchesValue(po.id) || matchesValue(po.poNumber) || matchesValue(po.po_number)) {
      result.purchaseOrders.push({
        id: po.id,
        poNumber: po.poNumber ?? po.po_number ?? null,
        supplierId: po.supplierId ?? po.supplier_id ?? null,
        status: po.status ?? null,
        totalAmount: po.totalAmountExact ?? po.totalAmount ?? po.total_amount ?? null,
        currency: po.currency ?? 'USD',
      });
    }
  }

  for (const entry of auditBundle?.entries || []) {
    const receipt = entry?.receipt || {};
    if (
      matchesValue(entry?.audit_hash) ||
      matchesValue(receipt?.receipt_id) ||
      matchesValue(receipt?.aggregate_id)
    ) {
      result.auditReceipts.push({
        sequence: entry?.sequence ?? null,
        receiptId: receipt?.receipt_id ?? null,
        commandType: receipt?.command_type ?? null,
        status: receipt?.status ?? null,
        aggregateType: receipt?.aggregate_type ?? null,
        aggregateId: receipt?.aggregate_id ?? null,
        auditHash: entry?.audit_hash ?? null,
      });
    }
  }

  return result;
}

/**
 * Format an inspected Rex neighbor-block snapshot into a concise context block
 * suitable for prepending to an AI agent prompt (`stateset-chat` or external
 * agents). Returns `null` if no meaningful neighbor context is present.
 *
 * @param {Awaited<ReturnType<typeof inspectRexNeighborBlocks>>} snapshot
 * @returns {string | null}
 */
export function formatRexContextPrompt(snapshot) {
  if (!snapshot?.available) return null;
  const neighbors = snapshot.neighbors || [];
  const hasNonTerminal = neighbors.some(
    (b) => b.isNonTerminal && Object.keys(b.state || {}).length > 0,
  );
  const hasFiles = (snapshot.selectedFiles || []).length > 0;
  const hasRows = (snapshot.selectedRows || []).length > 0;
  const edi = snapshot.ediContext || null;
  const hasEdi = Boolean(edi?.detected);
  const h = snapshot.hydratedEntities || {};
  const hasHydrated =
    (h.orders?.length || 0) +
      (h.returns?.length || 0) +
      (h.inventory?.length || 0) +
      (h.approvals?.length || 0) +
      (h.outboxDeadLetters?.length || 0) +
      (h.customers?.length || 0) +
      (h.bills?.length || 0) +
      (h.invoices?.length || 0) +
      (h.carts?.length || 0) +
      (h.ediDocuments?.length || 0) +
      (h.purchaseOrders?.length || 0) +
      (h.auditReceipts?.length || 0) >
    0;

  if (
    !hasNonTerminal &&
    !hasFiles &&
    !hasRows &&
    !hasEdi &&
    !hasHydrated &&
    neighbors.length === 0
  ) {
    return null;
  }

  const lines = ['[Rex Workspace Context — neighboring blocks in this window]'];

  for (const blk of neighbors) {
    const kind = blk.isNonTerminal ? `non-terminal (${blk.flavor || blk.creator})` : 'terminal';
    const stateSummary =
      blk.state && Object.keys(blk.state).length > 0
        ? JSON.stringify(blk.state).slice(0, MAX_SNIPPET_CHARS)
        : '';
    lines.push(`- Block "${blk.label}" [${kind}]${stateSummary ? `: ${stateSummary}` : ''}`);
  }

  if (hasFiles) {
    lines.push(`- Selected paths: ${snapshot.selectedFiles.slice(0, 10).join(', ')}`);
  }

  if (hasEdi) {
    const ediParts = [];
    if (edi.transactionSets?.length) ediParts.push(`sets=${edi.transactionSets.join(',')}`);
    if (edi.poNumbers?.length) ediParts.push(`POs=${edi.poNumbers.join(',')}`);
    if (edi.invoiceNumbers?.length) ediParts.push(`invoices=${edi.invoiceNumbers.join(',')}`);
    if (edi.shipmentIds?.length) ediParts.push(`shipments=${edi.shipmentIds.join(',')}`);
    if (edi.skus?.length) ediParts.push(`SKUs=${edi.skus.join(',')}`);
    lines.push(`- Detected X12 EDI selection: ${ediParts.join(' | ') || edi.files.join(', ')}`);
  }

  if (hasHydrated) {
    lines.push('- Matched live store entities from neighboring selection:');
    for (const o of (h.orders || []).slice(0, 5)) {
      const retNote = o.returnCount ? `, returns=${o.returnCount}` : '';
      lines.push(
        `  * Order ${o.orderNumber || o.id} (id=${o.id}, status=${o.status}, total=${o.totalAmount} ${o.currency}${retNote})`,
      );
    }
    for (const r of (h.returns || []).slice(0, 5)) {
      lines.push(
        `  * Return ${r.returnNumber || r.id} (id=${r.id}, order=${r.orderId || 'n/a'}, status=${r.status}, refund=${r.refundAmount || 'n/a'})`,
      );
    }
    for (const inv of (h.inventory || []).slice(0, 5)) {
      const alert = inv.lowStock ? ' [LOW STOCK]' : '';
      lines.push(
        `  * Inventory SKU ${inv.sku} (${inv.name || 'item'}): available=${inv.available}, on_hand=${inv.onHand}${inv.reorderPoint ? `, reorder_point=${inv.reorderPoint}` : ''}${alert}`,
      );
    }
    for (const b of (h.bills || []).slice(0, 5)) {
      lines.push(
        `  * AP Bill ${b.billNumber || b.id} (id=${b.id}, status=${b.status}, total=${b.totalAmount} ${b.currency}, due=${b.amountDue})`,
      );
    }
    for (const i of (h.invoices || []).slice(0, 5)) {
      lines.push(
        `  * AR Invoice ${i.invoiceNumber || i.id} (id=${i.id}, status=${i.status}, total=${i.total} ${i.currency}, balance_due=${i.balanceDue})`,
      );
    }
    for (const po of (h.purchaseOrders || []).slice(0, 5)) {
      lines.push(
        `  * Purchase Order ${po.poNumber || po.id} (id=${po.id}, status=${po.status}, total=${po.totalAmount} ${po.currency})`,
      );
    }
    for (const doc of (h.ediDocuments || []).slice(0, 5)) {
      lines.push(
        `  * EDI ${doc.documentType} [${doc.direction}/${doc.status}] ref=${doc.reference || doc.id} partner=${doc.partner || 'n/a'}`,
      );
    }
    for (const cart of (h.carts || []).slice(0, 5)) {
      lines.push(
        `  * Cart ${cart.cartNumber || cart.id} (status=${cart.status}, total=${cart.grandTotal} ${cart.currency}, email=${cart.customerEmail || 'guest'})`,
      );
    }
    for (const a of (h.approvals || []).slice(0, 5)) {
      lines.push(
        `  * Approval ${a.id} [${a.status}]: ${a.commandType} ${a.amountExact || ''} ${a.currency || ''} by ${a.requestedBy}`.trim(),
      );
    }
    for (const ev of (h.outboxDeadLetters || []).slice(0, 5)) {
      lines.push(
        `  * Outbox DLQ ${ev.id}: ${ev.eventType} (${ev.aggregateType}:${ev.aggregateId}, attempts=${ev.attempts})`,
      );
    }
    for (const rec of (h.auditReceipts || []).slice(0, 5)) {
      lines.push(
        `  * Audit Receipt #${rec.sequence} ${rec.commandType} [${rec.status}] (${rec.aggregateType}:${rec.aggregateId}, hash=${String(rec.auditHash || '').slice(0, 12)})`,
      );
    }
    for (const c of (h.customers || []).slice(0, 5)) {
      lines.push(`  * Customer ${c.email} (id=${c.id}, name=${c.name || 'n/a'})`);
    }
  }

  lines.push('[/Rex Workspace Context]');
  return lines.join('\n');
}
