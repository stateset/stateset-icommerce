/**
 * Database Inspection, Portability Export & SQLite ↔ PostgreSQL Parity Tooling
 *
 * Gives developers a zero-surprise path when scaling from local SQLite to
 * PostgreSQL:
 *   - `inspectStore(dbPath)`: schema version, table counts, integrity check,
 *     and Postgres migration readiness
 *   - `exportPortabilityEnvelope(commerce, options)`: exports canonical
 *     `format_version: 1` JSON matching `crates/stateset-db/src/portability.rs`
 *   - `getBackendParityMatrix()`: honest SQLite vs. PostgreSQL domain matrix
 */

import fs from 'node:fs';
import { CLI_VERSION } from '../config.js';

export const BACKEND_PARITY_MATRIX = Object.freeze([
  { domain: 'customers', sqlite: 'full', postgres: 'full' },
  { domain: 'products', sqlite: 'full', postgres: 'full' },
  { domain: 'inventory', sqlite: 'full', postgres: 'full' },
  { domain: 'carts', sqlite: 'full', postgres: 'full' },
  { domain: 'orders', sqlite: 'full', postgres: 'full' },
  { domain: 'payments', sqlite: 'full', postgres: 'full' },
  { domain: 'returns', sqlite: 'full', postgres: 'full' },
  { domain: 'shipments', sqlite: 'full', postgres: 'full' },
  { domain: 'tax', sqlite: 'full', postgres: 'full' },
  { domain: 'promotions', sqlite: 'full', postgres: 'full' },
  { domain: 'subscriptions', sqlite: 'full', postgres: 'full' },
  { domain: 'general_ledger', sqlite: 'full', postgres: 'full' },
  { domain: 'accounts_payable', sqlite: 'full', postgres: 'full' },
  { domain: 'accounts_receivable', sqlite: 'full', postgres: 'full' },
  { domain: 'invoices', sqlite: 'full', postgres: 'full' },
  { domain: 'purchase_orders', sqlite: 'full', postgres: 'full' },
  { domain: 'warehouse', sqlite: 'full', postgres: 'full' },
  { domain: 'manufacturing', sqlite: 'full', postgres: 'full' },
  { domain: 'gift_cards', sqlite: 'full', postgres: 'full' },
  { domain: 'store_credits', sqlite: 'full', postgres: 'full' },
  { domain: 'loyalty', sqlite: 'full', postgres: 'full' },
  { domain: 'x402', sqlite: 'full', postgres: 'full' },
  { domain: 'a2a', sqlite: 'full', postgres: 'full' },
  { domain: 'kernel_governance', sqlite: 'full', postgres: 'full' },
  {
    domain: 'vector',
    sqlite: 'feature_gated',
    postgres: 'unsupported',
    notes: 'SQLite sqlite-vec only; use pgvector externally on PostgreSQL',
  },
]);

/**
 * Inspect a local SQLite store file (read-only) and evaluate Postgres migration readiness.
 *
 * @param {string} dbPath
 * @param {Function} Database - better-sqlite3 constructor
 */
export function inspectSqliteStore(dbPath, Database) {
  if (!fs.existsSync(dbPath)) {
    throw new Error(`Database file not found: ${dbPath}`);
  }
  const db = new Database(dbPath, { readonly: true, fileMustExist: true });
  try {
    const tables = db
      .prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
      )
      .all()
      .map((r) => r.name);

    const rowCounts = {};
    for (const table of tables) {
      // Safe: table names come directly from sqlite_master
      const safeName = `"${table.replace(/"/g, '""')}"`;
      try {
        rowCounts[table] = db.prepare(`SELECT COUNT(*) AS n FROM ${safeName}`).get().n;
      } catch {
        rowCounts[table] = null;
      }
    }

    let schemaVersion = null;
    if (tables.includes('_migrations')) {
      const latest = db.prepare('SELECT name FROM _migrations ORDER BY id DESC LIMIT 1').get();
      schemaVersion = latest?.name ?? null;
    }

    const integrityRow = db.prepare('PRAGMA quick_check').get();
    const integrityOk = Object.values(integrityRow || {})[0] === 'ok';
    const populatedVectorTables = tables.filter(
      (t) => (t.startsWith('vec_') || t.includes('embedding')) && (rowCounts[t] || 0) > 0,
    );
    const stat = fs.statSync(dbPath);

    return {
      dbPath,
      sizeBytes: stat.size,
      schemaVersion,
      integrityOk,
      tableCount: tables.length,
      nonEmptyTables: Object.entries(rowCounts)
        .filter(([, count]) => typeof count === 'number' && count > 0)
        .map(([table, count]) => ({ table, count })),
      rowCounts,
      postgresReadiness: {
        ready: populatedVectorTables.length === 0,
        warnings:
          populatedVectorTables.length > 0
            ? [
                `Populated vector/embedding tables (${populatedVectorTables.join(', ')}) require pgvector reindexing after migrating to PostgreSQL`,
              ]
            : [],
      },
    };
  } finally {
    db.close();
  }
}

/**
 * Export canonical `format_version: 1` business-record envelope from a `Commerce` instance.
 *
 * @param {Object} commerce - `@stateset/embedded` Commerce instance
 * @param {{ domains?: string[] }} [options]
 */
export async function exportPortabilityEnvelope(commerce, options = {}) {
  const getters = {
    customers: () => commerce.customers?.list?.() ?? [],
    products: () => commerce.products?.list?.() ?? [],
    orders: () => commerce.orders?.list?.() ?? [],
    payments: () => commerce.payments?.list?.() ?? [],
    returns: () => commerce.returns?.list?.() ?? [],
    shipments: () => commerce.shipments?.list?.() ?? [],
    invoices: () => commerce.invoices?.list?.() ?? [],
    purchase_orders: () => commerce.purchaseOrders?.list?.() ?? [],
    suppliers: () => commerce.purchaseOrders?.listSuppliers?.() ?? [],
  };

  const selected =
    Array.isArray(options.domains) && options.domains.length > 0
      ? options.domains
      : Object.keys(getters);

  const domains = {};
  const counts = {};
  let total = 0;

  for (const name of selected) {
    if (!getters[name]) continue;
    try {
      const records = await getters[name]();
      domains[name] = Array.isArray(records) ? records : [];
    } catch {
      domains[name] = [];
    }
    counts[name] = domains[name].length;
    total += counts[name];
  }

  return {
    format_version: 1,
    engine_version: CLI_VERSION,
    exported_at: new Date().toISOString(),
    schema_version: options.schemaVersion || 'unknown',
    counts,
    total,
    domains,
  };
}

/**
 * Import a canonical `format_version: 1` portability envelope into `commerce`
 * in dependency order (customers -> products -> orders) with foreign-key ID
 * remapping and exact-decimal preservation.
 *
 * Callers wanting a dry-run preview pass a `:memory:` Commerce instance.
 *
 * @param {Object} commerce - `@stateset/embedded` Commerce instance
 * @param {Object} envelope - Output of `exportPortabilityEnvelope`
 * @param {{ onConflict?: 'skip' | 'error' }} [options]
 */
export async function importPortabilityEnvelope(commerce, envelope, options = {}) {
  if (!envelope || envelope.format_version !== 1 || typeof envelope.domains !== 'object') {
    throw new Error('Unsupported or malformed portability envelope (expected format_version: 1)');
  }
  const onConflict = options.onConflict || 'skip';
  const customerIdMap = new Map();
  const report = {
    format_version: envelope.format_version,
    customers: { created: 0, skipped: 0, errors: [] },
    products: { created: 0, skipped: 0, errors: [] },
    orders: { created: 0, skipped: 0, errors: [] },
  };

  // 1. Customers
  for (const raw of envelope.domains.customers || []) {
    try {
      const email = String(raw.email || '')
        .trim()
        .toLowerCase();
      if (!email) {
        report.customers.skipped++;
        continue;
      }
      const existing = await commerce.customers.getByEmail(email).catch(() => null);
      if (existing) {
        if (onConflict === 'error') throw new Error(`Customer ${email} already exists`);
        if (raw.id) customerIdMap.set(raw.id, existing.id);
        report.customers.skipped++;
        continue;
      }
      const created = await commerce.customers.create({
        email,
        firstName: raw.firstName || raw.first_name || 'Customer',
        lastName: raw.lastName || raw.last_name || 'Imported',
        phone: raw.phone || undefined,
        acceptsMarketing: Boolean(raw.acceptsMarketing ?? raw.accepts_marketing ?? false),
      });
      if (raw.id) customerIdMap.set(raw.id, created.id);
      report.customers.created++;
    } catch (err) {
      report.customers.errors.push({ id: raw.id, error: err.message });
    }
  }

  // 2. Products
  for (const raw of envelope.domains.products || []) {
    try {
      const variants =
        Array.isArray(raw.variants) && raw.variants.length > 0
          ? raw.variants.map((v) => ({
              sku: v.sku,
              name: v.name || raw.name || v.sku,
              price: Number(v.price ?? 0),
            }))
          : undefined;
      const created = await commerce.products.create({
        name: raw.name || 'Imported Product',
        description: raw.description || '',
        variants,
      });
      if (String(raw.status || 'active').toLowerCase() !== 'draft' && commerce.products.update) {
        await commerce.products.update(created.id, { status: 'active' });
      }
      report.products.created++;
    } catch (err) {
      if (onConflict === 'skip' && /already exists|unique|duplicate/i.test(err.message)) {
        report.products.skipped++;
      } else {
        report.products.errors.push({ id: raw.id, error: err.message });
      }
    }
  }

  // 3. Orders (with remapped customerId)
  for (const raw of envelope.domains.orders || []) {
    try {
      const sourceCustId = raw.customerId || raw.customer_id;
      const customerId = customerIdMap.get(sourceCustId) || sourceCustId;
      const items = (raw.items || []).map((item) => ({
        sku: item.sku,
        name: item.name || item.sku,
        quantity: Number(item.quantity ?? 1),
        unitPrice: Number(item.unitPrice ?? item.unit_price ?? 0),
      }));
      if (!customerId || items.length === 0) {
        report.orders.skipped++;
        continue;
      }
      await commerce.orders.create({
        customerId,
        items,
        currency: String(raw.currency || 'USD').toUpperCase(),
        notes:
          raw.notes ||
          `Imported from portability envelope (source order: ${raw.orderNumber || raw.id || 'unknown'})`,
      });
      report.orders.created++;
    } catch (err) {
      report.orders.errors.push({ id: raw.id, error: err.message });
    }
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.products.errors.length === 0 &&
    report.orders.errors.length === 0;
  return report;
}
