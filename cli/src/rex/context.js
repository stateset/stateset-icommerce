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
  'approvals',
  'outbox',
  'returns',
  'customers',
  'audit',
]);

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
  const targetSet = only
    ? new Set(
        String(only)
          .split(',')
          .map((s) => s.trim().toLowerCase())
          .filter(Boolean),
      )
    : null;
  const shouldExport = (name) => !targetSet || targetSet.has(name) || targetSet.has('all');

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
    const rows = items.map((item) => ({
      id: item.id ?? '',
      sku: item.sku ?? '',
      name: item.name ?? '',
      on_hand: item.quantityOnHand ?? item.quantity_on_hand ?? item.onHand ?? '0',
      allocated: item.quantityAllocated ?? item.quantity_allocated ?? item.allocated ?? '0',
      available: item.quantityAvailable ?? item.quantity_available ?? item.available ?? '0',
      reorder_point: item.reorderPoint ?? item.reorder_point ?? '',
      is_active: item.isActive ?? item.is_active ?? true,
    }));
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
  const isDir = lower === 'dir' || lower === 'files' || lower === 'all' || lower === 'views';

  let itemPaths = [];
  let exported = null;

  if (isDataset || isDir) {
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
    } else if (lower === 'audit') {
      itemPaths = [exported?.files?.audit?.json || path.join(viewsDir, 'audit-summary.json')];
    } else {
      const dsFiles = exported?.files?.[lower];
      const preferred = format === 'json' ? dsFiles?.json : dsFiles?.csv;
      const fallbackName =
        lower === 'outbox'
          ? `outbox-dlq.${format === 'json' ? 'json' : 'csv'}`
          : `${lower}.${format === 'json' ? 'json' : 'csv'}`;
      itemPaths = [preferred || path.join(viewsDir, fallbackName)];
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
  const seen = new Set();

  const addBlock = (blk, windowMeta = null) => {
    if (!blk || typeof blk !== 'object') return;
    const id = blk.block_id || blk.id;
    if (!id || seen.has(id)) return;
    seen.add(id);
    blocks.push({
      blockId: String(id),
      label: blk.label || blk.title || null,
      creator: blk.creator || null,
      flavor: blk.flavor || null,
      focused: Boolean(blk.focused),
      windowId: windowMeta?.windowId || blk.window_id || null,
      windowTitle: windowMeta?.windowTitle || null,
    });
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
      if (win.layout) walkLayout(win.layout, meta);
      if (Array.isArray(win.blocks)) {
        for (const blk of win.blocks) addBlock(blk, meta);
      }
      if (Array.isArray(win.layers)) {
        for (const layer of win.layers) {
          if (layer.layout) walkLayout(layer.layout, meta);
        }
      }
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
  acc = { paths: new Set(), tokens: new Set(), rows: [] },
  depth = 0,
) {
  if (depth > 6 || value === null || value === undefined) return acc;
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if (!trimmed) return acc;
    if (/^(\/|[A-Za-z]:\\|~\/)/.test(trimmed) && trimmed.length <= 512) {
      acc.paths.add(trimmed);
    }
    for (const token of trimmed.split(/[\s,;|"'()[\]{}<>]+/)) {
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
        /^(id|sku|order_?id|order_?number|approval_?id|return_?number|email|customer_?id|event_?type)$/i.test(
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
      hydratedEntities: {
        orders: [],
        inventory: [],
        approvals: [],
        outboxDeadLetters: [],
        customers: [],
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
  const extracted = { paths: new Set(), tokens: new Set(), rows: [] };

  for (const blk of windowBlocks) {
    const isSelf = Boolean(selfBlockId && blk.blockId === selfBlockId);
    const descRes = await apiCall(
      'session.describe_block',
      { session_id: located.sessionId, block_id: blk.blockId },
      { bin, timeoutMs },
    );
    const desc = descRes.ok ? descRes.data || {} : {};
    const creator = desc.creator || blk.creator || 'unknown';
    const flavor = desc.flavor || blk.flavor || null;
    const isTerminal = creator === 'com.superlogical.terminal';
    const label = desc.label || blk.label || flavor || blk.blockId;

    const rawMethods = Array.isArray(desc?.api?.methods)
      ? desc.api.methods
      : Array.isArray(desc?.methods)
        ? desc.methods
        : [];
    const methodNames = rawMethods
      .map((m) => (typeof m === 'string' ? m : m?.name))
      .filter(Boolean);

    const state = {};

    if (!isSelf) {
      if (isTerminal) {
        for (const m of ['pwd', 'title', 'program_status']) {
          if (methodNames.length === 0 || methodNames.includes(m)) {
            const res = await apiCall(
              'block.method',
              { session_id: located.sessionId, block_id: blk.blockId, method: m, args: {} },
              { bin, timeoutMs },
            );
            if (res.ok && res.data) {
              state[m] = res.data;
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

  const hydratedEntities = commerce
    ? await hydrateCommerceEntitiesFromSelection(commerce, extracted)
    : { orders: [], inventory: [], approvals: [], outboxDeadLetters: [], customers: [] };

  return {
    available: true,
    sessionId: located.sessionId,
    selfBlockId,
    windowId: targetWindowId,
    blocks: inspectedBlocks,
    neighbors: inspectedBlocks.filter((b) => !b.isSelf),
    selectedFiles: [...extracted.paths],
    selectedRows: extracted.rows.slice(0, 20),
    hydratedEntities,
    error: null,
  };
}

/**
 * Resolve Commerce entities (orders, SKUs, approvals, dead-lettered outbox
 * events, customers) mentioned in neighboring non-terminal block selections
 * directly against the live embedded SQLite store.
 *
 * @param {any} commerce
 * @param {{ paths: Set<string>, tokens: Set<string>, rows: Array<Record<string, unknown>> }} extracted
 */
export async function hydrateCommerceEntitiesFromSelection(commerce, extracted) {
  const result = {
    orders: [],
    inventory: [],
    approvals: [],
    outboxDeadLetters: [],
    customers: [],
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
      if (key === 'email') rowEmails.add(str.toLowerCase());
      if (key === 'id' || key === 'order_id' || key === 'order_number' || key === 'approval_id') {
        rowIds.add(str.toLowerCase());
      }
    }
  }

  const matchesValue = (val, extraSet = null) => {
    if (!val) return false;
    const norm = String(val).trim().toLowerCase();
    return tokensLower.has(norm) || rowIds.has(norm) || (extraSet ? extraSet.has(norm) : false);
  };

  const [orders, inventory, approvalsRes, dlqRes, customers] = await Promise.all([
    safeList(() => commerce?.orders?.list?.()),
    safeList(() => commerce?.inventory?.list?.()),
    listRexApprovals(commerce, { status: 'all', limit: 100 }).catch(() => ({ approvals: [] })),
    listRexDeadLetters(commerce, { limit: 100 }).catch(() => ({ deadLetters: [] })),
    safeList(() => commerce?.customers?.list?.()),
  ]);

  for (const ord of orders) {
    if (matchesValue(ord.id) || matchesValue(ord.orderNumber) || matchesValue(ord.order_number)) {
      result.orders.push({
        id: ord.id,
        orderNumber: ord.orderNumber ?? ord.order_number ?? null,
        status: ord.status ?? null,
        totalAmount: ord.totalAmountExact ?? ord.totalAmount ?? ord.total_amount ?? null,
        currency: ord.currency ?? 'USD',
      });
    }
  }

  for (const item of inventory) {
    if (matchesValue(item.sku, rowSkus) || matchesValue(item.id)) {
      result.inventory.push({
        id: item.id,
        sku: item.sku,
        name: item.name ?? null,
        available: item.quantityAvailable ?? item.quantity_available ?? item.available ?? null,
        onHand: item.quantityOnHand ?? item.quantity_on_hand ?? item.onHand ?? null,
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
  const h = snapshot.hydratedEntities || {};
  const hasHydrated =
    (h.orders?.length || 0) +
      (h.inventory?.length || 0) +
      (h.approvals?.length || 0) +
      (h.outboxDeadLetters?.length || 0) +
      (h.customers?.length || 0) >
    0;

  if (!hasNonTerminal && !hasFiles && !hasRows && !hasHydrated && neighbors.length === 0) {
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

  if (hasHydrated) {
    lines.push('- Matched live store entities from neighboring selection:');
    for (const o of (h.orders || []).slice(0, 5)) {
      lines.push(
        `  * Order ${o.orderNumber || o.id} (id=${o.id}, status=${o.status}, total=${o.totalAmount} ${o.currency})`,
      );
    }
    for (const inv of (h.inventory || []).slice(0, 5)) {
      lines.push(
        `  * Inventory SKU ${inv.sku} (${inv.name || 'item'}): available=${inv.available}, on_hand=${inv.onHand}`,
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
    for (const c of (h.customers || []).slice(0, 5)) {
      lines.push(`  * Customer ${c.email} (id=${c.id}, name=${c.name || 'n/a'})`);
    }
  }

  lines.push('[/Rex Workspace Context]');
  return lines.join('\n');
}
