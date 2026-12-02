/**
 * Generic CSV / JSON → StateSet iCommerce deterministic importer.
 *
 * Lets any merchant or developer bootstrap a local `store.db` from plain
 * spreadsheet exports (`customers.csv`, `products.csv`, `inventory.csv`,
 * `orders.csv`, or `.json` equivalents) with preview-by-default rehearsal,
 * exact-decimal money validation, and idempotent re-runs via `IdMapStore`.
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';

const PLATFORM = 'csv';

const ENTITY_FILES = {
  customers: ['customers.csv', 'customers.json'],
  products: ['products.csv', 'products.json'],
  inventory: ['inventory.csv', 'inventory.json'],
  orders: ['orders.csv', 'orders.json'],
};

/**
 * RFC 4180 CSV parser (handles quoted fields, escaped quotes, embedded newlines).
 * @param {string} text
 * @returns {Array<Record<string, string>>}
 */
export function parseCsv(text) {
  const rows = [];
  let row = [];
  let field = '';
  let inQuotes = false;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    const next = text[i + 1];
    if (inQuotes) {
      if (ch === '"' && next === '"') {
        field += '"';
        i++;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        field += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ',') {
      row.push(field.trim());
      field = '';
    } else if (ch === '\r' && next === '\n') {
      row.push(field.trim());
      rows.push(row);
      row = [];
      field = '';
      i++;
    } else if (ch === '\n' || ch === '\r') {
      row.push(field.trim());
      rows.push(row);
      row = [];
      field = '';
    } else {
      field += ch;
    }
  }
  if (field.length > 0 || row.length > 0) {
    row.push(field.trim());
    rows.push(row);
  }

  const nonEmpty = rows.filter((r) => r.some((cell) => cell !== ''));
  if (nonEmpty.length < 2) return [];
  const headers = nonEmpty[0].map((h) =>
    h
      .replace(/^\uFEFF/, '')
      .trim()
      .toLowerCase(),
  );
  return nonEmpty.slice(1).map((cells) => {
    const record = {};
    for (let i = 0; i < headers.length; i++) {
      if (headers[i]) record[headers[i]] = cells[i] ?? '';
    }
    return record;
  });
}

function loadEntityRecords(filePath) {
  const raw = fs.readFileSync(filePath, 'utf8');
  if (filePath.endsWith('.json')) {
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : parsed.records || parsed.data || [];
  }
  return parseCsv(raw);
}

/**
 * Discover CSV/JSON files inside `directory`.
 */
export function csvFileSource(directory) {
  const files = {};
  for (const [entity, candidates] of Object.entries(ENTITY_FILES)) {
    const found = candidates.map((n) => path.join(directory, n)).find((p) => fs.existsSync(p));
    if (found) files[entity] = found;
  }
  return {
    kind: 'files',
    description: directory,
    files,
    has: (entity) => Boolean(files[entity]),
    read: (entity) => (files[entity] ? loadEntityRecords(files[entity]) : []),
  };
}

/**
 * Deterministically import generic CSV/JSON store data into `commerce`.
 */
export async function migrateCsv({ commerce, idMap, source }) {
  const report = {
    platform: PLATFORM,
    source: source.description,
    customers: { created: 0, skipped: 0, errors: [] },
    products: { created: 0, skipped: 0, errors: [] },
    inventory: { created: 0, skipped: 0, errors: [] },
    orders: { created: 0, skipped: 0, errors: [] },
  };

  const customerIdByEmail = new Map();

  // 1. Customers
  for (const row of source.read('customers')) {
    try {
      const email = String(row.email || '')
        .trim()
        .toLowerCase();
      if (!email) {
        report.customers.skipped++;
        continue;
      }
      const extId = String(row.id || email);
      if (idMap.lookup(PLATFORM, 'customers', extId)) {
        report.customers.skipped++;
        continue;
      }
      const existing = await commerce.customers.getByEmail(email).catch(() => null);
      let cust = existing;
      if (!cust) {
        cust = await commerce.customers.create({
          email,
          firstName: row.first_name || row.firstname || row.name?.split(' ')[0] || 'Customer',
          lastName:
            row.last_name || row.lastname || row.name?.split(' ').slice(1).join(' ') || 'User',
          phone: row.phone || undefined,
          acceptsMarketing: ['true', '1', 'yes'].includes(
            String(row.accepts_marketing || '').toLowerCase(),
          ),
        });
        report.customers.created++;
      } else {
        report.customers.skipped++;
      }
      idMap.store(PLATFORM, 'customers', extId, cust.id, row);
      customerIdByEmail.set(email, cust.id);
    } catch (err) {
      report.customers.errors.push({ row, error: err.message });
    }
  }

  // 2. Products
  for (const row of source.read('products')) {
    try {
      const sku = String(row.sku || '').trim();
      const name = String(row.name || row.title || sku).trim();
      if (!sku || !name) {
        report.products.skipped++;
        continue;
      }
      const extId = String(row.id || sku);
      if (idMap.lookup(PLATFORM, 'products', extId)) {
        report.products.skipped++;
        continue;
      }
      const priceStr = decimal(row.price || '0').toFixed(2);
      const product = await commerce.products.create({
        name,
        description: row.description || '',
        variants: [{ sku, name: row.variant_name || name, price: Number(priceStr) }],
      });
      if (String(row.status || 'active').toLowerCase() !== 'draft' && commerce.products.update) {
        await commerce.products.update(product.id, { status: 'active' });
      }
      idMap.store(PLATFORM, 'products', extId, product.id, row);
      report.products.created++;

      // Inline quantity column convenience
      if (row.quantity !== undefined && row.quantity !== '') {
        const qty = Number.parseInt(String(row.quantity), 10);
        if (Number.isFinite(qty) && qty >= 0) {
          try {
            await commerce.inventory.createItem({ sku, name, initialQuantity: qty });
            report.inventory.created++;
          } catch {
            report.inventory.skipped++;
          }
        }
      }
    } catch (err) {
      report.products.errors.push({ row, error: err.message });
    }
  }

  // 3. Dedicated inventory file
  for (const row of source.read('inventory')) {
    try {
      const sku = String(row.sku || '').trim();
      if (!sku) {
        report.inventory.skipped++;
        continue;
      }
      const qty = Number.parseInt(String(row.quantity ?? row.on_hand ?? '0'), 10);
      if (!Number.isFinite(qty) || qty < 0) {
        throw new Error(`Invalid inventory quantity for ${sku}`);
      }
      await commerce.inventory.createItem({
        sku,
        name: row.name || sku,
        initialQuantity: qty,
      });
      report.inventory.created++;
    } catch (err) {
      report.inventory.errors.push({ row, error: err.message });
    }
  }

  // 4. Orders (grouped by order_id or one line per row)
  const orderGroups = new Map();
  for (const row of source.read('orders')) {
    const key = String(row.order_id || row.id || `row-${orderGroups.size + 1}`);
    if (!orderGroups.has(key)) orderGroups.set(key, []);
    orderGroups.get(key).push(row);
  }
  for (const [extOrderId, rows] of orderGroups.entries()) {
    try {
      if (idMap.lookup(PLATFORM, 'orders', extOrderId)) {
        report.orders.skipped++;
        continue;
      }
      const first = rows[0];
      const email = String(first.customer_email || first.email || '')
        .trim()
        .toLowerCase();
      let customerId = email ? customerIdByEmail.get(email) : null;
      if (!customerId && email) {
        const existing = await commerce.customers.getByEmail(email).catch(() => null);
        if (existing) {
          customerId = existing.id;
        } else {
          const created = await commerce.customers.create({
            email,
            firstName: first.first_name || 'Guest',
            lastName: first.last_name || 'Customer',
            acceptsMarketing: false,
          });
          customerId = created.id;
        }
        customerIdByEmail.set(email, customerId);
      }
      if (!customerId) {
        report.orders.skipped++;
        continue;
      }
      const items = rows.map((r) => ({
        sku: String(r.sku || '').trim(),
        name: r.item_name || r.name || r.sku,
        quantity: Math.max(1, Number.parseInt(String(r.quantity || '1'), 10) || 1),
        unitPrice: Number(decimal(r.unit_price || r.price || '0').toFixed(2)),
      }));
      const order = await commerce.orders.create({
        customerId,
        items,
        currency: String(first.currency || 'USD').toUpperCase(),
        notes: first.notes || `Imported from CSV order ${extOrderId}`,
      });
      idMap.store(PLATFORM, 'orders', extOrderId, order.id, { rows });
      report.orders.created++;
    } catch (err) {
      report.orders.errors.push({ orderId: extOrderId, error: err.message });
    }
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.products.errors.length === 0 &&
    report.inventory.errors.length === 0 &&
    report.orders.errors.length === 0;
  return report;
}

export function formatCsvReport(report) {
  return [
    `CSV/JSON Import Report (${report.source})`,
    `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped, ${report.customers.errors.length} errors`,
    `  Products:  ${report.products.created} created, ${report.products.skipped} skipped, ${report.products.errors.length} errors`,
    `  Inventory: ${report.inventory.created} created, ${report.inventory.skipped} skipped, ${report.inventory.errors.length} errors`,
    `  Orders:    ${report.orders.created} created, ${report.orders.skipped} skipped, ${report.orders.errors.length} errors`,
    `  Status:    ${report.ok ? 'CLEAN' : 'ERRORS'}`,
  ].join('\n');
}
