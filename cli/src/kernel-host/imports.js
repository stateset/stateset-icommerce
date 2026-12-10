import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { Readable } from 'node:stream';
import { z } from 'zod';
import { getAdapter } from '../adapters/index.js';
import { parseCsvFile } from '../adapters/shopify/csv-parser.js';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { decimal } from '../tools/providers/money.js';
import { buildShadowParitySummary } from '../tools/import.js';

const names = new Set([
  'import_csv',
  'import_json',
  'import_shopify_data',
  'import_shopify_shadow_data',
  'import_woocommerce_data',
]);
const ordered = ['customers', 'products', 'inventory', 'orders', 'fulfillments'];
export const supportsImport = (name) => names.has(name);

function importNamespace(scope, platform, source) {
  return 'import-' + hostEffectDigest([scope.tenant, scope.store, platform, source ?? 'file']);
}
function sourceFor(platform, settings) {
  if (platform === 'woocommerce') return settings.imports?.woocommerce?.siteUrl;
  if (platform.startsWith('shopify')) return settings.imports?.shopify?.shopDomain;
  return null;
}

export function createImportSession(commerce, kernel) {
  let latest = null;
  return {
    observe(platform, receipt) {
      if (!receipt.audit_hash || !receipt.result?.evidence) return;
      latest = {
        platform,
        timestamp: receipt.completed_at,
        result: {
          ...structuredClone(receipt.result.evidence.summary),
          success: receipt.status === 'succeeded',
          receiptId: receipt.receipt_id,
        },
      };
    },
    status: () => structuredClone(latest),
    async list({ platform, entityType }) {
      const scope = {
        tenant: kernel.principal.tenant_id ?? kernel.principal.tenantId,
        store: kernel.store_id ?? kernel.storeId,
      };
      const integration = importNamespace(
        scope,
        platform,
        sourceFor(platform, kernel.hostEffects ?? {}),
      );
      const list = await commerce.integrationMappings.list({
        integration,
        mappingGroup: entityType,
        fieldName: 'external_id',
        isActive: true,
        limit: 100,
      });
      return {
        success: true,
        platform,
        entityType: entityType ?? 'all',
        count: list.length,
        mappings: list.map((row) => ({
          externalIdDigest: row.externalValue,
          statesetId: row.internalValue,
          entityType: row.mappingGroup,
          importedAt: row.createdAt,
        })),
      };
    },
  };
}

function exact(value) {
  if (typeof value !== 'string' || !/^\d+(?:\.\d+)?$/.test(value))
    throw new Error('An exact decimal string is required');
  return value;
}
function integer(value) {
  const n = typeof value === 'string' && /^\d+$/.test(value) ? Number(value) : value;
  if (!Number.isSafeInteger(n) || n < 0) throw new Error('Invalid source quantity');
  return n;
}
function sourceId(value) {
  if ((typeof value === 'string' && value.trim()) || Number.isSafeInteger(value))
    return String(value);
  throw new Error('Missing or unsafe external record ID');
}
function envValue(name) {
  if (typeof name !== 'string' || !/^[A-Z][A-Z0-9_]*$/.test(name) || !process.env[name])
    throw new Error('Operator import credential unavailable');
  return process.env[name];
}
function remoteConfig(platform, args, imports) {
  if (platform === 'woocommerce') {
    const config = imports?.woocommerce;
    if (!config || config.siteUrl !== args.siteUrl)
      throw new Error('WooCommerce site is not bound');
    const url = new URL(config.siteUrl);
    if (url.protocol !== 'https:' || url.username || url.password || url.search || url.hash)
      throw new Error('A fixed HTTPS store is required');
    return {
      siteUrl: config.siteUrl,
      consumerKey: envValue(config.consumerKeyEnv),
      consumerSecret: envValue(config.consumerSecretEnv),
    };
  }
  const config = imports?.shopify;
  if (
    !config ||
    !/^[a-z0-9][a-z0-9-]*\.myshopify\.com$/i.test(config.shopDomain) ||
    !/^\d{4}-(01|04|07|10)$/.test(config.apiVersion)
  )
    throw new Error('A fixed Shopify store and API version are required');
  return {
    shopDomain: config.shopDomain,
    apiVersion: config.apiVersion,
    accessToken: envValue(config.accessTokenEnv),
  };
}

async function* rowsFor(type, format, platform, adapter, snapshot, args) {
  if (format === 'api') {
    for await (const batch of adapter.fetchBatches(
      type,
      args.locationId ? { locationId: args.locationId } : {},
    )) {
      if (!Array.isArray(batch.records)) throw new Error('Invalid source collection');
      yield* batch.records;
    }
    return;
  }
  if (format === 'json') {
    const rows = Array.isArray(snapshot) ? snapshot : snapshot?.[type];
    if (!Array.isArray(rows)) throw new Error('Missing source entity collection');
    yield* rows;
    return;
  }
  const stream = () => Readable.from([snapshot]);
  const generic = platform === 'generic' || type === 'inventory';
  let seen = false;
  for await (const batch of parseCsvFile(stream(), 50, { strict: true })) {
    for (const row of batch.records) {
      seen = true;
      if (generic) {
        yield row;
      } else if (
        type === 'products' &&
        (row['Variant SKU'] || row.sku) &&
        !(row['Variant Price'] || row.price)
      ) {
        throw new Error('Missing variant price');
      } else if (
        type === 'orders' &&
        (row['Lineitem name'] || row.lineitem_name) &&
        !(row['Lineitem price'] || row.lineitem_price)
      ) {
        throw new Error('Missing line price');
      } else if (
        (type === 'products' && !(row.Handle || row.handle)) ||
        (type === 'orders' && !(row.Name || row.name))
      ) {
        throw new Error('Missing source CSV group identifier');
      }
    }
  }
  if (!seen) throw new Error('Missing CSV records');
  if (!generic) {
    for await (const batch of adapter.parseBatchesFromFile(type, stream(), 'csv'))
      yield* batch.records;
  }
}

// A Shopify inventory item can have a level at each location. Import its
// opening balance once and retain each external location's observed level.
async function* sourceRows(type, format, platform, adapter, snapshot, args) {
  const rows = rowsFor(type, format, platform, adapter, snapshot, args);
  if (type !== 'inventory' || !platform.startsWith('shopify')) {
    yield* rows;
    return;
  }
  const items = new Map();
  for await (const row of rows) {
    const id = sourceId(row.inventory_item_id ?? row.id ?? row.sku ?? row.SKU);
    const location = sourceId(row.location_id ?? row.Location ?? 'default');
    let item = items.get(id);
    if (!item) {
      item = { ...row, available: 0, sourceLevels: new Map() };
      items.set(id, item);
    }
    if (item.sourceLevels.has(location) || item.sku !== row.sku)
      throw new Error('Conflicting inventory records');
    const quantity = integer(row.available ?? row.quantity ?? row.Available);
    item.available = integer(item.available + quantity);
    item.sourceLevels.set(location, quantity);
  }
  yield* items.values();
}

function sourceMappings(fields, internalId, row) {
  const items = [{ ...fields, internalValue: String(internalId) }];
  for (const key of [
    'status',
    'financial_status',
    'fulfillment_status',
    'shipment_status',
    'state',
  ]) {
    if (typeof row[key] === 'string' && /^[a-z_ -]{1,64}$/i.test(row[key]))
      items.push({ ...fields, fieldName: 'source_' + key, internalValue: row[key] });
  }
  for (const [location, quantity] of row.sourceLevels instanceof Map ? row.sourceLevels : []) {
    items.push({
      ...fields,
      fieldName: 'location_' + hostEffectDigest(location),
      internalValue: String(quantity),
    });
  }
  return items;
}

function arrayField(value) {
  const result = typeof value === 'string' ? JSON.parse(value) : value;
  if (!Array.isArray(result)) throw new Error('Expected source array');
  return result;
}
const present = (value) => value !== undefined && value !== null;
const optional = (o) =>
  Object.fromEntries(Object.entries(o).filter(([, v]) => present(v) && v !== ''));
function entityArgs(type, row, platform, customerId, orderId) {
  const woo = platform === 'woocommerce';
  const generic = platform === 'generic';
  if (type === 'customers')
    return [
      'create_customer',
      optional({
        email: row.email,
        firstName: row.firstName ?? row.first_name,
        lastName: row.lastName ?? row.last_name,
        phone: row.phone ?? row.billing?.phone,
        acceptsMarketing:
          row.acceptsMarketing === true ||
          row.accepts_marketing === true ||
          row.acceptsMarketing === 'true',
      }),
    ];
  if (type === 'products') {
    const source = present(row.variants) ? arrayField(row.variants) : [row];
    const variants = source.map((v) =>
      optional({
        sku: v.sku,
        name: v.title ?? v.name,
        price: exact(v.price),
        compareAtPrice: !present(v.compare_at_price ?? v.compareAtPrice)
          ? null
          : exact(v.compare_at_price ?? v.compareAtPrice),
      }),
    );
    if (woo && row.type && row.type !== 'simple' && !Array.isArray(row.variants))
      throw new Error('WooCommerce variables require variant data');
    return [
      'create_product',
      optional({
        name: row.title ?? row.name,
        description: row.description ?? row.body_html,
        variants,
      }),
    ];
  }
  if (type === 'inventory') {
    const sku =
      row.sku ??
      row.SKU ??
      (row.inventory_item_id ? 'SHOPIFY-INV-' + sourceId(row.inventory_item_id) : undefined);
    const q = row.available ?? row.stock_quantity ?? row.quantity ?? row.Available;
    return [
      'create_inventory_item',
      { sku, name: row.name || sku, initialQuantity: String(integer(q)) },
    ];
  }
  if (type === 'orders') {
    const items = arrayField(row.items ?? row.line_items).map((item) => {
      const quantity = integer(item.quantity);
      if (!quantity) throw new Error('Zero order quantity');
      let price = item.unitPrice ?? item.price;
      if (woo && typeof price !== 'string') {
        // WooCommerce can return a JSON number for price. Derive the amount
        // from its decimal-string line total and require exact reconstruction.
        const total = exact(item.total);
        price = decimal(total).div(quantity).toFixed();
        if (!decimal(price).times(quantity).eq(total)) throw new Error('Inexact WooCommerce price');
      }
      return { sku: item.sku, name: item.name ?? item.title, quantity, unitPrice: exact(price) };
    });
    const total = row.total_price ?? row.total ?? row.totalAmount;
    if (
      present(total) &&
      !items
        .reduce((s, i) => s.plus(decimal(i.unitPrice).times(i.quantity)), decimal('0'))
        .eq(exact(total))
    )
      throw new Error('Order total differs from supported imported line totals');
    return [
      'create_order',
      optional({
        customerId: generic ? (row.customerId ?? customerId) : customerId,
        currency: row.currency,
        items,
      }),
    ];
  }
  const address = row.destination ?? row.shipping_address ?? row.shippingAddress;
  const shippingAddress =
    typeof address === 'string'
      ? address
      : address?.address1
        ? [
            address.address1,
            address.address2,
            address.city,
            address.province,
            address.zip,
            address.country,
          ]
            .filter(Boolean)
            .join(', ')
        : null;
  const recipientName =
    row.recipientName ??
    address?.name ??
    [address?.first_name, address?.last_name].filter(Boolean).join(' ');
  if (!recipientName || !shippingAddress)
    throw new Error('Fulfillment requires a verified destination');
  return [
    'create_shipment',
    optional({
      orderId,
      recipientName,
      shippingAddress,
      carrier: row.tracking_company,
      trackingNumber: row.tracking_number ?? row.tracking_numbers?.[0],
      items: row.line_items?.map((i) => ({
        sku: i.sku,
        name: i.name ?? i.title,
        quantity: integer(i.quantity),
      })),
    }),
  ];
}

export async function prepareImport(name, args, ctx, _command, scope, settings = {}) {
  if (!supportsImport(name) || typeof ctx.executeKernelChild !== 'function')
    throw new Error('A governed child executor is required for import');
  const shadow = name === 'import_shopify_shadow_data';
  const platform =
    name === 'import_woocommerce_data'
      ? 'woocommerce'
      : name.startsWith('import_shopify')
        ? shadow
          ? 'shopify-shadow'
          : 'shopify'
        : (args.platform ?? 'shopify');
  if (!['shopify', 'shopify-shadow', 'woocommerce', 'generic'].includes(platform))
    throw new Error('Unsupported import platform');
  const format =
    name === 'import_woocommerce_data'
      ? 'api'
      : name === 'import_csv'
        ? 'csv'
        : name === 'import_json'
          ? 'json'
          : args.source;
  if (
    !['api', 'json', 'csv'].includes(format) ||
    (format !== 'api' && !args.filePath) ||
    (format === 'api' && args.filePath)
  )
    throw new Error('Invalid import source or shadow write setting');
  const selected = args.entityType ? [args.entityType] : args.entities;
  if (
    !Array.isArray(selected) ||
    !selected.length ||
    new Set(selected).size !== selected.length ||
    selected.some((t) => !ordered.includes(t)) ||
    (format === 'csv' && selected.length !== 1) ||
    (platform === 'woocommerce' && (format === 'csv' || selected.includes('fulfillments')))
  )
    throw new Error('Invalid import entity selection');
  const entities = ordered.filter((t) => selected.includes(t));
  const remote = format === 'api' ? remoteConfig(platform, args, settings.imports) : {};
  const adapter = platform === 'generic' ? null : await getAdapter(platform, remote);
  const source = sourceFor(platform, settings);
  const binding = {
    platform,
    format,
    entities,
    source: source ?? null,
    api_version: remote.apiVersion ?? null,
  };
  const integration = importNamespace(scope, platform, source);
  const previewOnly = args.dryRun === true || (shadow && args.applyWrites !== true);
  async function projectOrImport(actual, execution, checksums) {
    const preview = execution === null;
    if (!preview && previewOnly) throw new Error('Import requires an explicit apply');
    const started = Date.now();
    const planned = new Map();
    const progress = {
      totalCreated: 0,
      totalSkipped: 0,
      totalFailed: 0,
      entities: {},
      childCount: 0,
      childrenDigest: hostEffectDigest([]),
    };
    let dispatched = false;
    let currentEntity = null;
    const run = async (tool, params, recordKey, step) => {
      dispatched = true;
      let child;
      try {
        child = await ctx.executeKernelChild(tool, params, { ...execution, recordKey }, step);
      } catch (error) {
        if (error.outcomeUnknown === false && progress.childCount === 0) dispatched = false;
        throw error;
      }
      if (
        !child.receiptId ||
        child.result?.receipt?.status !== 'succeeded' ||
        !child.result.receipt.audit_hash
      )
        throw new Error('Missing governed child receipt');
      progress.childCount++;
      progress.childrenDigest = hostEffectDigest([progress.childrenDigest, child.receiptId]);
      return child.result.receipt;
    };
    const mapping = (type, id) => ({
      integration,
      mappingGroup: type,
      fieldName: 'external_id',
      externalValue: hostEffectDigest(sourceId(id)),
    });
    const lookup = async (type, id) =>
      planned.get(type + '/' + sourceId(id)) ??
      ctx.commerce.integrationMappings.resolve(mapping(type, id));
    try {
      let snapshot;
      if (format !== 'api') {
        const bytes = await readFile(actual.filePath);
        if (createHash('sha256').update(bytes).digest('hex') !== checksums?.filePath)
          throw new Error('Import content changed');
        snapshot = format === 'json' ? JSON.parse(bytes.toString('utf8')) : bytes.toString('utf8');
        if (Array.isArray(snapshot) && entities.length !== 1)
          throw new Error('An array import must select one entity');
      }
      for (const type of entities) {
        currentEntity = type;
        const stats = {
          entity: type,
          processed: 0,
          created: 0,
          skipped: 0,
          failed: 0,
          phase: 'fetching',
        };
        progress.entities[type] = stats;
        for await (const row of sourceRows(type, format, platform, adapter, snapshot, actual)) {
          if (!row || typeof row !== 'object' || Array.isArray(row))
            throw new Error('Invalid source row');
          stats.processed++;
          stats.phase = 'mapping';
          const emailId =
            typeof row.email === 'string' && row.email.trim()
              ? 'email:' + row.email.trim().toLowerCase()
              : undefined;
          const id = sourceId(
            row.inventory_item_id ??
              row.id ??
              (type === 'inventory' ? (row.sku ?? row.SKU) : type === 'customers' ? emailId : null),
          );
          const fields = mapping(type, id);
          if (actual.incremental !== false && (await lookup(type, id))) {
            stats.skipped++;
            progress.totalSkipped++;
            continue;
          }
          const recordKey = hostEffectDigest([
            integration,
            type,
            id,
            actual.incremental === false ? (execution?.commandId ?? null) : null,
          ]);
          const customer =
            type === 'orders' && !row.customerId
              ? await lookup('customers', row.customer?.id ?? row.customer_id ?? emailId)
              : null;
          const order = type === 'fulfillments' ? await lookup('orders', row.order_id) : null;
          const [tool, params] = entityArgs(type, row, platform, customer, order);
          if (!ctx.getKernelToolDefinition?.('bulk_upsert_integration_mappings'))
            throw new Error('Integration mapping tool unavailable');
          const definition = ctx.getKernelToolDefinition(tool);
          if (!definition || !z.strictObject(definition.inputSchema).safeParse(params).success)
            throw new Error('Source record does not match the governed entity schema');
          if (preview) {
            // A valid prospective UUID allows dependent records to be checked
            // without writing the entity or its source mapping.
            planned.set(type + '/' + id, '00000000-0000-4000-8000-000000000001');
            stats.created++;
            progress.totalCreated++;
            continue;
          }
          const created = await run(tool, params, recordKey, 0);
          const internalId = created.result?.id ?? created.aggregate_id;
          if (!internalId) throw new Error('Missing imported entity ID');
          await run(
            'bulk_upsert_integration_mappings',
            { items: sourceMappings(fields, internalId, row) },
            recordKey,
            1,
          );
          if (created.economic_context?.correlation_id === execution.commandId) {
            stats.created++;
            progress.totalCreated++;
          } else {
            // A competing import already created this entity. Its receipt
            // remains authoritative while either worker may finish the mapping.
            stats.skipped++;
            progress.totalSkipped++;
          }
        }
        stats.phase = 'complete';
      }
      const summary = {
        ...progress,
        dryRun: preview,
        durationMs: Date.now() - started,
        ...(shadow && {
          shadowMode: true,
          writesApplied: !preview,
          parity: await buildShadowParitySummary(ctx.commerce, entities, progress),
        }),
      };
      return { result: { success: true, ...summary }, summary };
    } catch {
      progress.totalFailed++;
      if (currentEntity) {
        progress.entities[currentEntity].failed++;
        progress.entities[currentEntity].phase = 'failed';
      }
      const summary = {
        ...progress,
        dryRun: preview,
        durationMs: Date.now() - started,
        reason: 'import_incomplete',
        ...(currentEntity && {
          failedEntity: currentEntity,
          failedRow: progress.entities[currentEntity].processed,
        }),
      };
      return {
        result: { success: false, ...summary },
        proof: { confirmed: false, failed: !dispatched, summary },
      };
    }
  }
  return {
    binding,
    previewOnly,
    observeReceipt: (receipt) => ctx.importSession?.observe(platform, receipt),
    execute: projectOrImport,
    async preview(actual, checksums) {
      const projected = await projectOrImport(actual, null, checksums);
      const result = projected.result;
      return {
        valid: result.success,
        dryRun: true,
        writesApplied: false,
        wouldCreate: result.totalCreated,
        wouldSkip: result.totalSkipped,
        failed: result.totalFailed,
        entities: result.entities,
        ...(shadow && { shadowMode: true, parity: result.parity ?? [] }),
      };
    },
  };
}
