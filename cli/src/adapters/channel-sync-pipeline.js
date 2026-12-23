/**
 * Storefront Channel-Sync Pipeline
 *
 * Bridges external Shopify / WooCommerce storefront catalog and order payloads
 * into native StateSet iCommerce SQLite domains (`Channels`, `IntegrationMappings`,
 * `Purgatory`, `Customers`, and `Orders`).
 *
 * Safety invariants:
 * - Preview-by-default (`apply === true` required for every mutation).
 * - Zero dropped external orders: any order containing an unmapped external SKU
 *   is automatically staged in `Purgatory` for operator mapping & posting.
 * - Exact decimal money & quantities preserved end-to-end.
 */

import { decimal } from '../tools/providers/money.js';

/**
 * Idempotently locate or create a native sales channel for an external storefront.
 *
 * @param {Object} commerce
 * @param {{
 *   name: string,
 *   integration: string,
 *   channelType?: string,
 *   tags?: string[],
 *   apply?: boolean,
 * }} options
 */
export async function provisionChannel(commerce, options) {
  const {
    name,
    integration,
    channelType = 'sales_channel',
    tags = [integration],
    apply = false,
  } = options;

  const existing = await commerce.channels.list({ integration });
  const match = existing.find((c) => c.name === name);
  if (match) {
    return { status: 'existing', applied: false, channel: match };
  }

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      wouldCreate: { name, integration, channelType, tags },
    };
  }

  const channel = await commerce.channels.create({
    name,
    channelType,
    integration,
    tags,
  });
  return { status: 'created', applied: true, channel };
}

/**
 * Synchronize external storefront SKU mappings into both `Channels` product
 * mappings and `IntegrationMappings` lookup records.
 *
 * @param {Object} commerce
 * @param {{
 *   channelId: string,
 *   integration: string,
 *   mappings: Array<{ externalSku: string, productId: string, internalSku: string }>,
 *   apply?: boolean,
 * }} options
 */
export async function syncChannelCatalog(commerce, options) {
  const { channelId, integration, mappings = [], apply = false } = options;

  if (!channelId) throw new Error('channelId is required');
  if (!integration) throw new Error('integration is required');

  const channelItems = mappings.map((m) => ({
    channelSku: m.externalSku,
    productId: m.productId,
    internalSku: m.internalSku,
    delete: false,
  }));

  const integrationItems = mappings.map((m) => ({
    integration,
    mappingGroup: 'catalog',
    fieldName: 'sku',
    externalValue: m.externalSku,
    internalValue: m.internalSku,
  }));

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      channelId,
      integration,
      mappingCount: mappings.length,
      channelItems,
    };
  }

  const syncedCount = await commerce.channels.syncProducts(channelId, channelItems);
  const upsertedIntegrationCount = await commerce.integrationMappings.bulkUpsert(integrationItems);

  return {
    status: 'synced',
    applied: true,
    channelId,
    integration,
    syncedCount,
    upsertedIntegrationCount: Number(upsertedIntegrationCount),
  };
}

/**
 * Ingest a normalized external storefront order (Shopify, WooCommerce, etc.):
 * - If every external SKU resolves in the channel mapping table, creates a native
 *   Order (and customer if needed).
 * - If any SKU is unmapped, stages the order in native `Purgatory` so zero orders
 *   are silently lost and operators can map & post them later.
 *
 * @param {Object} commerce
 * @param {{
 *   channelId: string,
 *   integration: string,
 *   externalOrderId: string,
 *   externalStatus?: string,
 *   currency?: string,
 *   customer: { email: string, firstName?: string, lastName?: string },
 *   items: Array<{ externalSku: string, name?: string, quantity: number|string, unitPrice: number|string }>,
 *   apply?: boolean,
 * }} options
 */
export async function ingestExternalOrder(commerce, options) {
  const {
    channelId,
    integration,
    externalOrderId,
    externalStatus = 'paid',
    currency = 'USD',
    customer,
    items = [],
    apply = false,
  } = options;

  if (!channelId || !externalOrderId) {
    throw new Error('channelId and externalOrderId are required');
  }
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('External order must contain at least one line item');
  }

  const channelMappings = await commerce.channels.listProductMappings(channelId);
  const byExternalSku = new Map(channelMappings.map((m) => [m.channelSku, m]));

  const resolvedLines = [];
  const unresolvedLines = [];

  for (const item of items) {
    const mapped = byExternalSku.get(item.externalSku);
    const qty = Number(item.quantity);
    if (!Number.isInteger(qty) || qty <= 0) {
      throw new Error(
        `Invalid integer quantity for external SKU ${item.externalSku}: ${item.quantity}`,
      );
    }
    const unitPrice = decimal(item.unitPrice ?? '0');
    if (unitPrice.lt(0)) {
      throw new Error(`Negative unitPrice for external SKU ${item.externalSku}`);
    }

    if (mapped) {
      resolvedLines.push({
        externalSku: item.externalSku,
        productId: mapped.productId,
        internalSku: mapped.internalSku,
        name: item.name || mapped.internalSku,
        quantity: qty,
        unitPrice: unitPrice.toFixed(2),
      });
    } else {
      unresolvedLines.push({
        externalSku: item.externalSku,
        name: item.name || item.externalSku,
        quantity: String(qty),
        unitPrice: unitPrice.toFixed(2),
      });
    }
  }

  const route = unresolvedLines.length === 0 ? 'native_order' : 'purgatory';

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      route,
      externalOrderId,
      resolvedCount: resolvedLines.length,
      unresolvedCount: unresolvedLines.length,
      unresolvedSkus: unresolvedLines.map((l) => l.externalSku),
    };
  }

  if (route === 'purgatory') {
    const purgatoryOrder = await commerce.purgatory.ingest({
      channelId,
      externalOrderId,
      externalStatus,
      metadata: JSON.stringify({ integration, customerEmail: customer?.email ?? null }),
      items: items.map((item) => {
        const mapped = byExternalSku.get(item.externalSku);
        return {
          externalSku: item.externalSku,
          quantity: String(item.quantity),
          ...(mapped?.productId ? { productId: mapped.productId } : {}),
        };
      }),
    });

    return {
      status: 'staged_in_purgatory',
      applied: true,
      route,
      externalOrderId,
      purgatoryOrder,
      unresolvedSkus: unresolvedLines.map((l) => l.externalSku),
    };
  }

  // Resolve or create customer by email.
  let nativeCustomer = customer?.email ? await commerce.customers.getByEmail(customer.email) : null;
  if (!nativeCustomer) {
    nativeCustomer = await commerce.customers.create({
      email: customer?.email || `${integration}-${externalOrderId}@external.local`,
      firstName: customer?.firstName || 'Storefront',
      lastName: customer?.lastName || 'Customer',
    });
  }

  const order =
    typeof commerce.orders.createExact === 'function'
      ? await commerce.orders.createExact({
          customerId: nativeCustomer.id,
          currency,
          notes: `Imported from ${integration} (${externalOrderId})`,
          items: resolvedLines.map((line) => ({
            productId: line.productId,
            sku: line.internalSku,
            name: line.name,
            quantity: line.quantity,
            unitPrice: String(line.unitPrice),
          })),
        })
      : await commerce.orders.create({
          customerId: nativeCustomer.id,
          currency,
          notes: `Imported from ${integration} (${externalOrderId})`,
          items: resolvedLines.map((line) => ({
            productId: line.productId,
            sku: line.internalSku,
            name: line.name,
            quantity: line.quantity,
            unitPrice: Number(line.unitPrice),
          })),
        });

  return {
    status: 'order_created',
    applied: true,
    route,
    externalOrderId,
    customerId: nativeCustomer.id,
    order,
  };
}

/**
 * Map unresolved lines on a Purgatory order and post it once ready.
 *
 * @param {Object} commerce
 * @param {{
 *   purgatoryOrderId: string,
 *   skuToProductId: Record<string, string>,
 *   apply?: boolean,
 * }} options
 */
export async function resolvePurgatoryOrder(commerce, options) {
  const { purgatoryOrderId, skuToProductId = {}, apply = false } = options;
  const staged = await commerce.purgatory.get(purgatoryOrderId);
  if (!staged) {
    throw new Error(`Purgatory order not found: ${purgatoryOrderId}`);
  }

  const plannedMappings = staged.items
    .filter((line) => !line.isResolved && skuToProductId[line.externalSku])
    .map((line) => ({
      lineId: line.id,
      externalSku: line.externalSku,
      productId: skuToProductId[line.externalSku],
    }));

  const remainingUnresolved = staged.items.filter(
    (line) => !line.isResolved && !skuToProductId[line.externalSku],
  );

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      purgatoryOrderId,
      plannedMappings,
      wouldPost: remainingUnresolved.length === 0,
      remainingUnresolvedSkus: remainingUnresolved.map((l) => l.externalSku),
    };
  }

  let latest = staged;
  for (const m of plannedMappings) {
    latest = await commerce.purgatory.mapLine(purgatoryOrderId, m.lineId, {
      productId: m.productId,
    });
  }

  if (latest.isReadyToPost) {
    latest = await commerce.purgatory.post(purgatoryOrderId);
  }

  return {
    status: latest.isPosted ? 'posted' : 'partially_mapped',
    applied: true,
    purgatoryOrder: latest,
  };
}
