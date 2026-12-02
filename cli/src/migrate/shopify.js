/**
 * Shopify → StateSet iCommerce migration.
 *
 * A deterministic, model-free migration: read a Shopify export (JSON/CSV
 * files or the Admin API), write customers, catalog, stock and open orders
 * into a StateSet store, then read the store back and reconcile it against
 * the source.
 *
 * What moves, and how:
 *   - customers  → native customers (matched by email, case-insensitively)
 *   - products   → native products + variants, set to their Shopify status
 *   - stock      → one inventory item per tracked variant. On-hand is
 *                  Shopify "available" plus the quantity still owed on the
 *                  open orders being migrated, so that once those orders are
 *                  created (and allocate stock) native "available" equals
 *                  Shopify "available".
 *   - open orders→ native orders for what is still left to ship.
 *
 * What does not move is listed in NOT_MIGRATED and repeated in every report.
 * The engine cannot create an order with a past date, its original number or
 * a terminal status, so closed and cancelled orders are archived to a JSONL
 * file instead of being replayed as new sales.
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';
import { mapCustomerToStateSet, mapProductToStateSet } from '../adapters/shopify/mapper.js';

const PLATFORM = 'shopify';
const VALID_SKU = /^[A-Za-z0-9_-]+$/;

export const NOT_MIGRATED = [
  'Closed, fulfilled and cancelled orders are archived to a file, not created as native orders (the engine cannot backdate an order or keep its Shopify number).',
  'Order-level tax, shipping charges and discounts on open orders: native totals are merchandise only; the difference from the Shopify total is listed per order.',
  'Payment transactions and refunds: the engine derives an order\'s payment status from its own payment records, so an order already paid on Shopify shows payment "pending" here. Those orders are listed and carry a note; do not collect payment for them again.',
  'Fulfillments and tracking for already-shipped items.',
  'Per-location stock: quantities are the Shopify total across locations.',
  'Customer addresses, discounts and coupon codes, gift cards, collections, metafields, product images, pages and themes.',
];

/** Entity files a Shopify export directory may contain, in preference order. */
const FILE_CANDIDATES = {
  customers: ['customers.json', 'customers_export.csv', 'customers.csv'],
  products: ['products.json', 'products_export.csv', 'products.csv'],
  orders: ['orders.json', 'orders_export.csv', 'orders.csv'],
};

/**
 * A migration source backed by a directory of Shopify export files.
 * @param {string} directory
 * @param {{ parseBatchesFromFile: Function }} adapter - a ShopifyAdapter
 */
export function fileSource(directory, adapter) {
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
      const format = file.endsWith('.csv') ? 'csv' : 'json';
      for await (const batch of adapter.parseBatchesFromFile(entity, file, format, 250)) {
        yield batch.records;
      }
    },
  };
}

/**
 * A migration source backed by the Shopify Admin API.
 * @param {{ fetchBatches: Function, config?: Object }} adapter - a configured ShopifyAdapter
 */
export function apiSource(adapter) {
  return {
    kind: 'api',
    description: adapter.config?.shopDomain || 'Shopify Admin API',
    files: {},
    has: () => true,
    async *batches(entity) {
      for await (const batch of adapter.fetchBatches(entity)) yield batch.records;
    },
  };
}

function sameAmount(a, b) {
  try {
    return decimal(a).minus(decimal(b)).isZero();
  } catch {
    return false;
  }
}

function isOpenOrder(o) {
  if (o.cancelled_at || o.closed_at) return false;
  if (o.fulfillment_status === 'fulfilled' || o.fulfillment_status === 'restocked') return false;
  return !['refunded', 'voided'].includes(o.financial_status);
}

function orderLabel(o) {
  return o.name || (o.order_number ? `#${o.order_number}` : String(o.id));
}

/**
 * Run a migration into `commerce`.
 *
 * The caller decides what `commerce` is: the real store when applying, a
 * throwaway in-memory store when rehearsing. This function always writes to
 * whatever it is given.
 *
 * @param {Object} params
 * @param {Object} params.commerce - a `Commerce` instance from @stateset/embedded
 * @param {Object} params.idMap - an IdMapStore (lookup/store)
 * @param {Object} params.source - from fileSource() or apiSource()
 * @param {'open'|'none'} [params.orders='open'] - which orders to create natively
 * @param {string|null} [params.archivePath] - JSONL file for every source order
 * @param {(line: string) => void} [params.log]
 */
export async function migrateShopify({
  commerce,
  idMap,
  source,
  orders: orderMode = 'open',
  archivePath = null,
  log = () => {},
}) {
  const issues = [];
  const skuChanges = [];
  const problem = (severity, entity, externalId, message) =>
    issues.push({ severity, entity, externalId: String(externalId), message });

  const counts = {
    customers: { source: 0, created: 0, merged: 0, skipped: 0, failed: 0 },
    products: { source: 0, created: 0, skipped: 0, failed: 0 },
    inventory: { tracked: 0, created: 0, skipped: 0, failed: 0 },
    orders: { source: 0, open: 0, created: 0, skipped: 0, failed: 0, notOpen: 0, archived: 0 },
  };

  // What the store should contain afterwards; verification reads these back.
  const expectCustomers = []; // { externalId, id, email }
  const expectVariants = []; // { sku, price, productId, status, product }
  const expectStock = new Map(); // sku -> { available, name }
  const expectOrders = []; // { externalId, label, id, total, shopifyTotal }
  const paidOnShopify = []; // { order, orderNumber, shopifyTotal }

  // ---------------------------------------------------------------- customers
  log('Customers…');
  const customerByEmail = new Map(); // lower-cased email -> native id
  for await (const batch of source.batches('customers')) {
    for (const record of batch) {
      counts.customers.source++;
      const email = String(record.email || '').trim();
      const emailKey = email.toLowerCase();
      // Exports without an ID column are keyed by email instead.
      const hasId = record.id !== null && record.id !== undefined && record.id !== '';
      const externalId = hasId
        ? String(record.id)
        : emailKey
          ? `email:${emailKey}`
          : `row:${counts.customers.source}`;
      try {
        const existing = idMap.lookup(PLATFORM, 'customers', externalId);
        if (existing) {
          counts.customers.skipped++;
          if (emailKey) customerByEmail.set(emailKey, existing.statesetId);
          expectCustomers.push({ externalId, id: existing.statesetId, email });
          continue;
        }
        if (!email) {
          counts.customers.failed++;
          problem(
            'error',
            'customers',
            externalId,
            'No email address; a native customer needs one.',
          );
          continue;
        }
        if (customerByEmail.has(emailKey)) {
          const id = customerByEmail.get(emailKey);
          idMap.store(PLATFORM, 'customers', externalId, id, record);
          counts.customers.merged++;
          problem(
            'warning',
            'customers',
            externalId,
            `Shares the email ${email} with another customer; merged into one.`,
          );
          expectCustomers.push({ externalId, id, email });
          continue;
        }
        const { data } = mapCustomerToStateSet(record);
        if (!data.firstName || !data.lastName) {
          problem(
            'warning',
            'customers',
            externalId,
            'Missing first or last name; stored as "Unknown".',
          );
        }
        const input = {
          ...data,
          email,
          firstName: data.firstName || 'Unknown',
          lastName: data.lastName || 'Unknown',
        };
        let customer;
        let merged = false;
        try {
          customer = await commerce.customers.create(input);
        } catch (error) {
          // The store may already hold this email (a re-run without the ID map,
          // or a customer created natively before the migration).
          customer = await commerce.customers.getByEmail(email);
          if (!customer) throw error;
          merged = true;
        }
        idMap.store(PLATFORM, 'customers', externalId, customer.id, record);
        customerByEmail.set(emailKey, customer.id);
        if (merged) {
          counts.customers.merged++;
          problem(
            'warning',
            'customers',
            externalId,
            `A customer with the email ${email} already existed in the store; linked to it.`,
          );
        } else {
          counts.customers.created++;
        }
        expectCustomers.push({ externalId, id: customer.id, email });
      } catch (error) {
        counts.customers.failed++;
        problem('error', 'customers', externalId, error.message);
      }
    }
  }

  // ----------------------------------------------------------------- products
  log('Products…');
  const usedSkus = new Set();
  const skuByVariantId = new Map(); // Shopify variant id -> native SKU
  const skuByShopifySku = new Map(); // Shopify SKU -> native SKU (first wins)

  const assignSku = (product, variant, index) => {
    const key = variant.id ? String(variant.id) : `${product.handle || product.id}#${index}`;
    const remembered = idMap.lookup(PLATFORM, 'variants', key);
    const original = String(variant.sku || '').trim();
    let sku = remembered?.statesetId || original;
    let reason = null;
    if (!remembered) {
      if (!original) {
        reason = 'blank SKU';
      } else if (!VALID_SKU.test(original)) {
        sku = original.replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '');
        reason = 'characters other than letters, digits, "-" and "_"';
      }
      if (!sku || usedSkus.has(sku)) {
        reason = reason || 'SKU already used by another variant';
        const base = variant.id
          ? `SHOPIFY-${variant.id}`
          : `${String(product.handle || product.id).replace(/[^A-Za-z0-9_-]+/g, '-')}-${index + 1}`;
        sku = base;
        for (let n = 2; usedSkus.has(sku); n++) sku = `${base}-${n}`;
      }
      if (reason) {
        skuChanges.push({
          product: product.title || product.handle,
          shopifySku: original,
          statesetSku: sku,
          reason,
        });
      }
    }
    usedSkus.add(sku);
    if (variant.id) skuByVariantId.set(String(variant.id), sku);
    if (original && !skuByShopifySku.has(original)) skuByShopifySku.set(original, sku);
    return { key, sku };
  };

  for await (const batch of source.batches('products')) {
    for (const record of batch) {
      counts.products.source++;
      const externalId = String(record.id);
      const title = record.title || record.handle || externalId;
      try {
        if (!record.variants?.length) throw new Error('Product has no variants.');
        const assigned = record.variants.map((v, i) => assignSku(record, v, i));
        const variants = record.variants.map((v, i) => ({ ...v, sku: assigned[i].sku }));
        const { data } = mapProductToStateSet({ ...record, variants });

        let productId;
        const existing = idMap.lookup(PLATFORM, 'products', externalId);
        if (existing) {
          productId = existing.statesetId;
          counts.products.skipped++;
        } else {
          const created = await commerce.products.create(data);
          productId = created.id;
          idMap.store(PLATFORM, 'products', externalId, productId, record);
          for (const a of assigned) idMap.store(PLATFORM, 'variants', a.key, a.sku);
          counts.products.created++;
          // products.create always yields a draft; move it to its Shopify status.
          try {
            if (data.status === 'active') await commerce.products.activate(productId);
            else if (data.status === 'archived') await commerce.products.archive(productId);
          } catch (error) {
            problem(
              'error',
              'products',
              externalId,
              `"${title}" was created but could not be set to ${data.status}: ${error.message}`,
            );
          }
        }

        data.variants.forEach((variant, i) => {
          const sourceVariant = record.variants[i];
          expectVariants.push({
            sku: variant.sku,
            price: variant.priceExact,
            productId,
            status: data.status,
            product: title,
          });
          const quantity = sourceVariant.inventory_quantity;
          const tracked =
            quantity !== null &&
            quantity !== undefined &&
            quantity !== '' &&
            sourceVariant.inventory_management !== null;
          if (!tracked) return;
          const available = Number.parseInt(quantity, 10);
          if (!Number.isSafeInteger(available)) {
            problem(
              'error',
              'inventory',
              variant.sku,
              `Stock quantity "${quantity}" is not a whole number.`,
            );
            return;
          }
          expectStock.set(variant.sku, { available, name: `${title} - ${variant.name}` });
        });
      } catch (error) {
        counts.products.failed++;
        problem('error', 'products', externalId, `"${title}": ${error.message}`);
      }
    }
  }
  counts.inventory.tracked = expectStock.size;

  // ------------------------------------------------------- orders: read + sort
  log('Orders…');
  const archive = archivePath ? fs.createWriteStream(archivePath, { flags: 'w' }) : null;
  const openOrders = []; // { record, items }
  const committed = new Map(); // sku -> units still owed on orders created in this run

  const resolveLines = (order) => {
    const items = [];
    for (const li of order.line_items || []) {
      const ordered = Number(li.quantity);
      const remaining =
        li.fulfillable_quantity === null || li.fulfillable_quantity === undefined
          ? ordered
          : Number(li.fulfillable_quantity);
      if (!Number.isSafeInteger(remaining) || remaining < 0) {
        throw new Error(`Line "${li.name || li.title}" has an invalid quantity.`);
      }
      if (remaining === 0) continue;
      const shopifySku = String(li.sku || '').trim();
      let sku =
        (li.variant_id && skuByVariantId.get(String(li.variant_id))) ||
        skuByShopifySku.get(shopifySku) ||
        (VALID_SKU.test(shopifySku) ? shopifySku : null);
      if (!sku) {
        sku = `SHOPIFY-LINE-${li.id || items.length + 1}`;
        problem(
          'warning',
          'orders',
          order.id,
          `${orderLabel(order)}: line "${li.name || li.title}" matches no migrated variant; kept as ${sku}.`,
        );
      }
      const unitPrice = decimal(li.price);
      if (unitPrice.isNegative())
        throw new Error(`Line "${li.name || li.title}" has a negative price.`);
      items.push({
        sku,
        name: li.name || li.title || sku,
        quantity: remaining,
        unitPrice: unitPrice.toFixed(),
      });
    }
    return items;
  };

  for await (const batch of source.batches('orders')) {
    for (const record of batch) {
      counts.orders.source++;
      if (archive) {
        archive.write(`${JSON.stringify(record)}\n`);
        counts.orders.archived++;
      }
      if (!isOpenOrder(record)) {
        counts.orders.notOpen++;
        continue;
      }
      counts.orders.open++;
      if (orderMode === 'none') continue;
      const externalId = String(record.id);
      const existing = idMap.lookup(PLATFORM, 'orders', externalId);
      if (existing) {
        counts.orders.skipped++;
        expectOrders.push({
          externalId,
          label: orderLabel(record),
          id: existing.statesetId,
          total: null,
          shopifyTotal: record.total_price,
        });
        continue;
      }
      try {
        const items = resolveLines(record);
        if (items.length === 0) throw new Error('Nothing left to ship on this order.');
        for (const item of items)
          committed.set(item.sku, (committed.get(item.sku) || 0) + item.quantity);
        openOrders.push({ record, items });
      } catch (error) {
        counts.orders.failed++;
        problem('error', 'orders', externalId, `${orderLabel(record)}: ${error.message}`);
      }
    }
  }
  if (archive) await new Promise((resolve) => archive.end(resolve));

  // ---------------------------------------------------------------- inventory
  log('Stock…');
  for (const [sku, { available, name }] of expectStock) {
    const owed = committed.get(sku) || 0;
    try {
      if (idMap.lookup(PLATFORM, 'inventory', sku)) {
        counts.inventory.skipped++;
        // A re-run that brings in new open orders: cover what they will allocate.
        if (owed > 0)
          await commerce.inventory.adjust(
            sku,
            owed,
            'Shopify migration: stock committed to newly migrated open orders',
          );
        continue;
      }
      if (available < 0) {
        problem(
          'warning',
          'inventory',
          sku,
          `Shopify shows ${available} available (oversold); migrated as 0.`,
        );
      }
      await commerce.inventory.createItem({
        sku,
        name,
        initialQuantity: Math.max(0, available) + owed,
      });
      idMap.store(PLATFORM, 'inventory', sku, sku);
      counts.inventory.created++;
    } catch (error) {
      counts.inventory.failed++;
      problem('error', 'inventory', sku, error.message);
    }
  }

  // ------------------------------------------------------------ orders: create
  for (const { record, items } of openOrders) {
    const externalId = String(record.id);
    const label = orderLabel(record);
    try {
      let customerId = null;
      if (record.customer?.id) {
        customerId =
          idMap.lookup(PLATFORM, 'customers', String(record.customer.id))?.statesetId || null;
      }
      const email = String(record.email || record.customer?.email || '').trim();
      if (!customerId && email) {
        customerId = customerByEmail.get(email.toLowerCase()) || null;
        if (!customerId) {
          const ship = record.shipping_address || {};
          const guest = await commerce.customers.findOrCreate({
            email,
            firstName: ship.first_name || 'Guest',
            lastName: ship.last_name || 'Customer',
          });
          customerId = guest.id;
          customerByEmail.set(email.toLowerCase(), customerId);
          problem(
            'warning',
            'orders',
            externalId,
            `${label}: no migrated customer; created or matched one from the order email ${email}.`,
          );
        }
      }
      if (!customerId) throw new Error('No customer and no email on the order.');

      const ship = record.shipping_address;
      const line1 = ship?.address1;
      const country = ship?.country_code || ship?.country;
      let shippingAddress;
      if (line1 && ship.city && ship.zip && country) {
        shippingAddress = {
          line1,
          line2: ship.address2 || undefined,
          city: ship.city,
          state: ship.province_code || ship.province || undefined,
          postalCode: ship.zip,
          country,
        };
      } else if (ship) {
        problem(
          'warning',
          'orders',
          externalId,
          `${label}: shipping address is incomplete and was not copied.`,
        );
      }

      const paid = ['paid', 'partially_refunded'].includes(record.financial_status);
      const order = await commerce.orders.createExact({
        customerId,
        currency: record.currency || 'USD',
        notes:
          `Migrated from Shopify order ${label}${record.created_at ? `, placed ${record.created_at}` : ''}.` +
          (paid ? ' Paid on Shopify: do not collect payment again.' : ''),
        items,
        shippingAddress,
      });
      idMap.store(PLATFORM, 'orders', externalId, order.id, record);
      counts.orders.created++;

      if (paid) {
        paidOnShopify.push({
          order: label,
          orderNumber: order.orderNumber,
          shopifyTotal: String(record.total_price ?? ''),
        });
      }

      const total = items
        .reduce(
          (sum, item) => sum.plus(decimal(item.unitPrice).times(String(item.quantity))),
          decimal('0'),
        )
        .toFixed();
      expectOrders.push({
        externalId,
        label,
        id: order.id,
        total,
        shopifyTotal: record.total_price,
      });
    } catch (error) {
      counts.orders.failed++;
      problem('error', 'orders', externalId, `${label}: ${error.message}`);
      // The stock set aside for this order was never allocated; give it back.
      for (const item of items) {
        if (!expectStock.has(item.sku)) continue;
        try {
          await commerce.inventory.adjust(
            item.sku,
            -item.quantity,
            `Shopify migration: order ${label} was not migrated`,
          );
        } catch (adjustError) {
          problem(
            'error',
            'inventory',
            item.sku,
            `Could not release stock set aside for ${label}: ${adjustError.message}`,
          );
        }
      }
    }
  }

  // ------------------------------------------------------------- verification
  log('Verifying…');
  const verification = await verifyMigration({
    commerce,
    expectCustomers,
    expectVariants,
    expectStock,
    expectOrders,
  });

  const errors = issues.filter((i) => i.severity === 'error').length;
  return {
    source: { kind: source.kind, description: source.description, files: source.files },
    orderMode,
    counts,
    skuChanges,
    paidOnShopify,
    issues,
    errors,
    warnings: issues.length - errors,
    verification,
    notMigrated: NOT_MIGRATED,
    ok: errors === 0 && verification.passed,
  };
}

/**
 * Read the store back and compare it with what the source said.
 * Each check lists every mismatch; `passed` is true only when there are none.
 */
async function verifyMigration({
  commerce,
  expectCustomers,
  expectVariants,
  expectStock,
  expectOrders,
}) {
  const checks = [];
  const check = async (name, expected, fn) => {
    const mismatches = [];
    for (const item of expected) {
      try {
        const message = await fn(item);
        if (message) mismatches.push(message);
      } catch (error) {
        mismatches.push(`${error.message}`);
      }
    }
    checks.push({ name, checked: expected.length, mismatches });
  };

  await check('Customers exist with the same email', expectCustomers, async (c) => {
    const native = await commerce.customers.get(c.id);
    if (!native) return `Shopify customer ${c.externalId} (${c.email}) is missing.`;
    if (c.email && native.email.toLowerCase() !== c.email.toLowerCase())
      return `Shopify customer ${c.externalId}: email is ${native.email}, expected ${c.email}.`;
    return null;
  });

  const statusById = new Map();
  await check(
    'Variants exist with the same price and product status',
    expectVariants,
    async (v) => {
      const native = await commerce.products.getVariantBySku(v.sku);
      if (!native) return `${v.sku} (${v.product}) is missing.`;
      if (!sameAmount(native.priceExact, v.price))
        return `${v.sku}: price is ${native.priceExact}, Shopify has ${v.price}.`;
      if (!statusById.has(v.productId)) {
        statusById.set(v.productId, (await commerce.products.get(v.productId))?.status);
      }
      const status = statusById.get(v.productId);
      if (status !== v.status)
        return `${v.sku}: product "${v.product}" is ${status}, Shopify has ${v.status}.`;
      return null;
    },
  );

  await check('Available stock matches Shopify', [...expectStock], async ([sku, { available }]) => {
    const stock = await commerce.inventory.getStock(sku);
    if (!stock) return `${sku}: no stock record.`;
    const want = Math.max(0, available);
    if (!sameAmount(stock.totalAvailable, String(want)))
      return `${sku}: ${stock.totalAvailable} available, Shopify has ${want}.`;
    return null;
  });

  const totalsDifferFromShopify = [];
  await check('Open orders exist with the expected merchandise total', expectOrders, async (o) => {
    const native = await commerce.orders.get(o.id);
    if (!native) return `${o.label} is missing.`;
    if (o.total !== null && !sameAmount(native.totalAmountExact, o.total))
      return `${o.label}: total is ${native.totalAmountExact}, expected ${o.total}.`;
    if (
      o.shopifyTotal !== null &&
      o.shopifyTotal !== undefined &&
      !sameAmount(native.totalAmountExact, o.shopifyTotal)
    ) {
      totalsDifferFromShopify.push({
        order: o.label,
        orderNumber: native.orderNumber,
        statesetTotal: native.totalAmountExact,
        shopifyTotal: String(o.shopifyTotal),
      });
    }
    return null;
  });

  return {
    passed: checks.every((c) => c.mismatches.length === 0),
    checks,
    // Informational, not a failure: tax, shipping, discounts and already-shipped
    // units are not carried onto migrated orders.
    totalsDifferFromShopify,
  };
}

/** Render a report as plain text for the terminal. */
export function formatReport(report, { applied }) {
  const c = report.counts;
  const lines = [];
  lines.push(
    applied
      ? 'Shopify migration: APPLIED'
      : 'Shopify migration: REHEARSAL (nothing was written to your store)',
  );
  lines.push(`Source: ${report.source.description}`);
  lines.push('');
  lines.push(
    `  Customers  ${c.customers.source} in Shopify → ${c.customers.created} created, ${c.customers.merged} merged, ${c.customers.skipped} already migrated, ${c.customers.failed} failed`,
  );
  lines.push(
    `  Products   ${c.products.source} in Shopify → ${c.products.created} created, ${c.products.skipped} already migrated, ${c.products.failed} failed`,
  );
  lines.push(
    `  Stock      ${c.inventory.tracked} tracked SKUs → ${c.inventory.created} created, ${c.inventory.skipped} already migrated, ${c.inventory.failed} failed`,
  );
  lines.push(
    report.orderMode === 'none'
      ? `  Orders     ${c.orders.source} in Shopify → none created (--orders none); ${c.orders.open} are open`
      : `  Orders     ${c.orders.source} in Shopify → ${c.orders.open} open: ${c.orders.created} created, ${c.orders.skipped} already migrated, ${c.orders.failed} failed; ${c.orders.notOpen} closed or cancelled, not created`,
  );
  if (c.orders.archived) lines.push(`             ${c.orders.archived} source orders archived`);

  lines.push('');
  lines.push(`Verification: ${report.verification.passed ? 'PASSED' : 'FAILED'}`);
  for (const check of report.verification.checks) {
    lines.push(
      `  ${check.mismatches.length === 0 ? 'ok  ' : 'FAIL'} ${check.name} (${check.checked} checked)`,
    );
    for (const m of check.mismatches.slice(0, 10)) lines.push(`         ${m}`);
    if (check.mismatches.length > 10)
      lines.push(`         … ${check.mismatches.length - 10} more in the report file`);
  }

  const section = (title, rows, render) => {
    if (rows.length === 0) return;
    lines.push('');
    lines.push(`${title} (${rows.length})`);
    for (const row of rows.slice(0, 10)) lines.push(`  ${render(row)}`);
    if (rows.length > 10) lines.push(`  … ${rows.length - 10} more in the report file`);
  };
  section(
    'Errors',
    report.issues.filter((i) => i.severity === 'error'),
    (i) => `${i.entity} ${i.externalId}: ${i.message}`,
  );
  section(
    'Warnings',
    report.issues.filter((i) => i.severity === 'warning'),
    (i) => `${i.entity} ${i.externalId}: ${i.message}`,
  );
  section(
    'SKUs changed',
    report.skuChanges,
    (s) => `${s.product}: "${s.shopifySku}" → ${s.statesetSku} (${s.reason})`,
  );
  section(
    'Already paid on Shopify, shown as payment pending here: do not collect again',
    report.paidOnShopify,
    (o) => `${o.order} → ${o.orderNumber} (${o.shopifyTotal} paid on Shopify)`,
  );
  section(
    'Order totals that differ from Shopify',
    report.verification.totalsDifferFromShopify,
    (t) => `${t.order} → ${t.orderNumber}: ${t.statesetTotal} here, ${t.shopifyTotal} on Shopify`,
  );

  lines.push('');
  lines.push('Not migrated:');
  for (const item of report.notMigrated) lines.push(`  - ${item}`);
  return lines.join('\n');
}
