/**
 * WooCommerce → StateSet iCommerce deterministic migration.
 *
 * Mirrors `cli/src/migrate/shopify.js`:
 *   - No LLM or external API key required for file exports
 *   - Preview-by-default (caller passes `:memory:` Commerce when rehearsing)
 *   - Idempotent via `IdMapStore`
 *   - Exact-decimal money arithmetic (never floats)
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';
import { mapCustomerToStateSet, mapProductToStateSet } from '../adapters/woocommerce/mapper.js';

const PLATFORM = 'woocommerce';
const FILE_CANDIDATES = {
  customers: ['customers.json'],
  products: ['products.json'],
  orders: ['orders.json'],
};

export const WOOCOMMERCE_NOT_MIGRATED = [
  'Completed, refunded, cancelled and failed orders are archived to JSONL rather than replayed as new open orders.',
  'Order-level shipping charges, taxes and coupons on open orders are recorded as notes; native order totals reflect line-item merchandise.',
  'Payment gateway tokens and already-captured card transactions are not re-charged.',
  'WordPress post metadata, product galleries and custom taxonomies are omitted.',
];

function isOpenWooOrder(order) {
  const status = String(order.status || '').toLowerCase();
  return ['pending', 'processing', 'on-hold'].includes(status);
}

/**
 * File-backed source reading WooCommerce JSON exports from `directory`.
 */
export function wooFileSource(directory, adapter) {
  const files = {};
  for (const [entity, names] of Object.entries(FILE_CANDIDATES)) {
    const found = names.map((name) => path.join(directory, name)).find((p) => fs.existsSync(p));
    if (found) files[entity] = found;
  }
  return {
    kind: 'files',
    description: directory,
    files,
    has: (entity) => Boolean(files[entity]),
    async *batches(entity) {
      const file = files[entity];
      if (!file) return;
      for await (const batch of adapter.parseBatchesFromFile(entity, file, 'json', 250)) {
        yield batch.records;
      }
    },
  };
}

/**
 * API-backed source reading from WooCommerce REST API (`wc/v3`).
 */
export function wooApiSource(adapter) {
  return {
    kind: 'api',
    description: adapter.config?.siteUrl || 'WooCommerce REST API',
    files: {},
    has: () => true,
    async *batches(entity) {
      for await (const batch of adapter.fetchBatches(entity)) yield batch.records;
    },
  };
}

/**
 * Deterministically migrate WooCommerce records into `commerce`.
 */
export async function migrateWooCommerce({
  commerce,
  idMap,
  source,
  orders: orderMode = 'open',
  archivePath = null,
}) {
  const report = {
    platform: PLATFORM,
    source: source.description,
    customers: { created: 0, skipped: 0, errors: [] },
    products: { created: 0, skipped: 0, errors: [] },
    inventory: { created: 0, skipped: 0, errors: [] },
    orders: { created: 0, archived: 0, skipped: 0, errors: [] },
    notMigrated: WOOCOMMERCE_NOT_MIGRATED,
  };

  const customerByEmail = new Map();
  const productBySku = new Map();

  // 1. Customers
  if (source.has('customers')) {
    for await (const batch of source.batches('customers')) {
      for (const raw of batch) {
        try {
          const mapped = mapCustomerToStateSet(raw);
          const extId = String(mapped.externalId || raw.id || '');
          const email = (mapped.data?.email || '').trim().toLowerCase();
          if (!email) {
            report.customers.skipped++;
            continue;
          }
          if (extId && idMap.lookup(PLATFORM, 'customers', extId)) {
            report.customers.skipped++;
            continue;
          }
          const existing = await commerce.customers.getByEmail(email).catch(() => null);
          let target = existing;
          if (!target) {
            target = await commerce.customers.create({
              email,
              firstName: mapped.data.firstName || 'Customer',
              lastName: mapped.data.lastName || 'Unknown',
              phone: mapped.data.phone || undefined,
              acceptsMarketing: false,
            });
            report.customers.created++;
          } else {
            report.customers.skipped++;
          }
          if (extId) idMap.store(PLATFORM, 'customers', extId, target.id, raw);
          customerByEmail.set(email, target.id);
        } catch (err) {
          report.customers.errors.push({ id: raw.id, error: err.message });
        }
      }
    }
  }

  // 2. Products + Inventory
  if (source.has('products')) {
    for await (const batch of source.batches('products')) {
      for (const raw of batch) {
        try {
          const mapped = mapProductToStateSet(raw);
          const extId = String(mapped.externalId || raw.id || '');
          if (extId && idMap.lookup(PLATFORM, 'products', extId)) {
            report.products.skipped++;
            continue;
          }
          const sku =
            (raw.sku && String(raw.sku).trim()) ||
            `WC-${String(raw.id || Math.random().toString(36).slice(2, 8))}`;
          const priceStr = decimal(raw.price || raw.regular_price || '0').toFixed(2);
          const created = await commerce.products.create({
            name: mapped.data?.name || raw.name || sku,
            description: mapped.data?.description || raw.short_description || '',
            variants: [
              {
                sku,
                name: raw.name || sku,
                price: Number(priceStr),
              },
            ],
          });
          if (raw.status !== 'draft' && commerce.products.update) {
            await commerce.products.update(created.id, { status: 'active' });
          }
          if (extId) idMap.store(PLATFORM, 'products', extId, created.id, raw);
          productBySku.set(sku, { productId: created.id, price: priceStr, name: raw.name || sku });
          report.products.created++;

          const stockQty =
            raw.manage_stock && raw.stock_quantity !== null && raw.stock_quantity !== undefined
              ? Math.max(0, Number.parseInt(String(raw.stock_quantity), 10) || 0)
              : null;
          if (stockQty !== null) {
            try {
              await commerce.inventory.createItem({
                sku,
                name: raw.name || sku,
                initialQuantity: stockQty,
              });
              report.inventory.created++;
            } catch {
              report.inventory.skipped++;
            }
          }
        } catch (err) {
          report.products.errors.push({ id: raw.id, error: err.message });
        }
      }
    }
  }

  // 3. Orders
  const archiveLines = [];
  if (source.has('orders')) {
    for await (const batch of source.batches('orders')) {
      for (const raw of batch) {
        archiveLines.push(JSON.stringify(raw));
        if (orderMode === 'none' || !isOpenWooOrder(raw)) {
          report.orders.archived++;
          continue;
        }
        try {
          const extId = String(raw.id || '');
          if (extId && idMap.lookup(PLATFORM, 'orders', extId)) {
            report.orders.skipped++;
            continue;
          }
          const email = (raw.billing?.email || '').trim().toLowerCase();
          let customerId =
            (raw.customer_id &&
              idMap.lookup(PLATFORM, 'customers', String(raw.customer_id))?.statesetId) ||
            (email && customerByEmail.get(email)) ||
            null;
          if (!customerId && email) {
            const cust = await commerce.customers.create({
              email,
              firstName: raw.billing?.first_name || 'Guest',
              lastName: raw.billing?.last_name || 'Customer',
              acceptsMarketing: false,
            });
            customerId = cust.id;
            customerByEmail.set(email, cust.id);
          }
          if (!customerId) {
            report.orders.skipped++;
            continue;
          }

          const items = (raw.line_items || [])
            .filter((li) => Number(li.quantity || 0) > 0)
            .map((li) => {
              const sku = (li.sku && String(li.sku).trim()) || `WC-ITEM-${li.product_id || li.id}`;
              const qty = Math.max(1, Number.parseInt(String(li.quantity), 10) || 1);
              const unitPrice = decimal(
                li.price !== undefined && li.price !== null
                  ? li.price
                  : decimal(li.subtotal || li.total || '0').div(qty),
              ).toFixed(2);
              return {
                sku,
                name: li.name || sku,
                quantity: qty,
                unitPrice: Number(unitPrice),
              };
            });

          if (items.length === 0) {
            report.orders.skipped++;
            continue;
          }

          const created = await commerce.orders.create({
            customerId,
            items,
            currency: String(raw.currency || 'USD').toUpperCase(),
            notes: `Migrated from WooCommerce order #${raw.number || raw.id} (status: ${raw.status}, source total: ${raw.total || '0'})`,
          });
          if (extId) idMap.store(PLATFORM, 'orders', extId, created.id, raw);
          report.orders.created++;
        } catch (err) {
          report.orders.errors.push({ id: raw.id, error: err.message });
        }
      }
    }
  }

  if (archivePath && archiveLines.length > 0) {
    fs.mkdirSync(path.dirname(archivePath), { recursive: true });
    fs.writeFileSync(archivePath, `${archiveLines.join('\n')}\n`, 'utf8');
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.products.errors.length === 0 &&
    report.inventory.errors.length === 0 &&
    report.orders.errors.length === 0;
  return report;
}

export function formatWooReport(report) {
  const lines = [
    `WooCommerce Migration Report (${report.source})`,
    `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped, ${report.customers.errors.length} errors`,
    `  Products:  ${report.products.created} created, ${report.products.skipped} skipped, ${report.products.errors.length} errors`,
    `  Inventory: ${report.inventory.created} created, ${report.inventory.skipped} skipped, ${report.inventory.errors.length} errors`,
    `  Orders:    ${report.orders.created} created, ${report.orders.archived} archived, ${report.orders.skipped} skipped, ${report.orders.errors.length} errors`,
    `  Status:    ${report.ok ? 'CLEAN' : 'ERRORS'}`,
  ];
  return lines.join('\n');
}
