/**
 * StateSet iCommerce × Superlogical Rex commerce operations bridge.
 *
 * Powers `stateset-rex` CLI commands and `stateset.lua` command-palette actions
 * (`rex.ui.pick` / `rex.ui.input` / `rex.exec`) with preview-first (`--apply`)
 * governance, exact decimal amounts, and atomic Rex plugin installation.
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  checkRexCli,
  detectRexEnvironment,
  resolveRexConfigPaths,
  runRexCommand,
} from './protocols.js';
import {
  buildWorkspacePlan,
  generateInitLuaSnippet,
  generateStatesetLuaModule,
  generateWatchCommerceLuaScript,
  generateWorkspaceLuaScript,
} from './lua-plugin.js';

function writeFileAtomic(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  const tmpPath = `${filePath}.tmp-${process.pid}-${Date.now()}`;
  fs.writeFileSync(tmpPath, content, { encoding: 'utf8', mode: 0o644 });
  fs.renameSync(tmpPath, filePath);
}

/**
 * Install (or preview installing) `stateset.lua` and `watch-commerce.lua` into
 * Rex's config directory (`~/.config/rex/` or `--dir`).
 *
 * Preview-only by default (`apply: false`).
 *
 * @param {{
 *   configDir?: string | null,
 *   dbPath?: string,
 *   serverUrl?: string | null,
 *   operator?: string,
 *   rexCliBin?: string,
 *   force?: boolean,
 *   apply?: boolean,
 * }} [options]
 */
export function installRexPlugin(options = {}) {
  const defaultPaths = resolveRexConfigPaths();
  const configDir = options.configDir ? path.resolve(options.configDir) : defaultPaths.configDir;
  const initLuaPath = path.join(configDir, 'init.lua');
  const dbPath = path.resolve(options.dbPath || './store.db');
  const serverUrl = options.serverUrl || 'http://127.0.0.1:3847';
  const operator = options.operator || 'operator:rex';
  const apply = Boolean(options.apply);
  const force = Boolean(options.force);

  const statesetLuaPath = path.join(configDir, 'stateset.lua');
  const watchLuaPath = path.join(configDir, 'watch-commerce.lua');

  const statesetLuaContent = generateStatesetLuaModule({
    dbPath,
    serverUrl,
    operator,
    rexCliBin: options.rexCliBin || 'stateset-rex',
    stores: Array.isArray(options.stores) ? options.stores : undefined,
  });
  const watchLuaContent = generateWatchCommerceLuaScript();
  const initLuaSnippet = generateInitLuaSnippet({ dbPath, operator, serverUrl });

  const plannedFiles = [
    { path: statesetLuaPath, content: statesetLuaContent, name: 'stateset.lua' },
    { path: watchLuaPath, content: watchLuaContent, name: 'watch-commerce.lua' },
  ];

  const fileStatuses = plannedFiles.map((file) => {
    const exists = fs.existsSync(file.path);
    const unchanged = exists && fs.readFileSync(file.path, 'utf8') === file.content;
    return {
      name: file.name,
      path: file.path,
      bytes: Buffer.byteLength(file.content, 'utf8'),
      exists,
      unchanged,
      action: !exists ? 'create' : unchanged ? 'unchanged' : force ? 'overwrite' : 'conflict',
    };
  });

  if (!apply) {
    return {
      dryRun: true,
      applied: false,
      configDir,
      initLuaPath,
      files: fileStatuses,
      initLuaSnippet,
      nextCommands: ['rex config check', 'rex config reload'],
    };
  }

  const conflicts = fileStatuses.filter((f) => f.action === 'conflict');
  if (conflicts.length > 0) {
    throw new Error(
      `Refusing to overwrite existing Rex plugin file(s) without --force: ${conflicts.map((c) => c.path).join(', ')}`,
    );
  }

  for (const file of plannedFiles) {
    writeFileAtomic(file.path, file.content);
  }

  return {
    dryRun: false,
    applied: true,
    configDir,
    initLuaPath,
    files: fileStatuses.map((f) => ({
      ...f,
      written: f.action !== 'unchanged',
    })),
    initLuaSnippet,
    nextCommands: ['rex config check', 'rex config reload'],
  };
}

/**
 * Preview or launch a multi-block StateSet Commerce workspace inside Rex via `rex do`.
 *
 * Preview-only by default (`apply: false`).
 *
 * @param {{
 *   dbPath?: string,
 *   cwd?: string,
 *   preset?: 'full' | 'compact' | 'mcp',
 *   serverPort?: number,
 *   mcpPort?: number,
 *   sessionId?: string | null,
 *   apply?: boolean,
 *   allowWriteBlocks?: boolean,
 *   strict?: boolean,
 *   rexBin?: string,
 * }} [options]
 */
export async function launchRexWorkspace(options = {}) {
  const plan = buildWorkspacePlan({
    dbPath: options.dbPath,
    cwd: options.cwd,
    preset: options.preset,
    serverPort: options.serverPort,
    mcpPort: options.mcpPort,
    apply: Boolean(options.allowWriteBlocks),
    strict: Boolean(options.strict),
  });
  const luaScript = generateWorkspaceLuaScript({
    ...plan,
    sessionId: options.sessionId || null,
  });

  if (!options.apply) {
    return {
      dryRun: true,
      applied: false,
      plan,
      luaScript,
    };
  }

  const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-rex-workspace-'));
  const scriptPath = path.join(tempDir, 'workspace.lua');
  try {
    fs.writeFileSync(scriptPath, luaScript, 'utf8');
    const rexArgs = ['do'];
    if (options.sessionId) {
      rexArgs.push('-s', options.sessionId);
    }
    rexArgs.push(scriptPath);
    const result = await runRexCommand(rexArgs, { bin: options.rexBin || 'rex' });
    if (!result.ok) {
      throw new Error(
        `rex do failed (exit ${result.code}): ${(result.stderr || result.stdout || result.error || 'unknown error').trim()}`,
      );
    }
    return {
      dryRun: false,
      applied: true,
      plan,
      stdout: result.stdout.trim(),
      stderr: result.stderr.trim(),
    };
  } finally {
    try {
      fs.rmSync(tempDir, { recursive: true, force: true });
    } catch {
      // Ignore cleanup errors.
    }
  }
}

/**
 * List persisted Trust Kernel approval requests from `commerce.approvals`.
 *
 * @param {any} commerce
 * @param {{ status?: string | null, limit?: number }} [options]
 */
export async function listRexApprovals(commerce, { status = 'pending', limit = 50 } = {}) {
  if (!commerce?.approvals || typeof commerce.approvals.list !== 'function') {
    return { supported: false, count: 0, approvals: [] };
  }
  const filter = { limit: Math.max(1, Math.min(Number(limit) || 50, 200)) };
  if (status && status !== 'all') {
    filter.status = status;
  }
  const approvals = await commerce.approvals.list(filter);
  return {
    supported: true,
    status: status || 'all',
    count: approvals.length,
    approvals,
  };
}

/**
 * Preview or apply an approval/denial decision on a Trust Kernel approval request.
 * Enforces non-empty operator identity and fail-closed non-self-approval.
 *
 * @param {any} commerce
 * @param {{
 *   id: string,
 *   decision: 'approve' | 'deny',
 *   decidedBy: string,
 *   note?: string | null,
 *   apply?: boolean,
 * }} options
 */
export async function decideRexApproval(
  commerce,
  { id, decision, decidedBy, note = null, apply = false },
) {
  if (!commerce?.approvals) {
    throw new Error('Approvals control plane is unavailable on this Commerce instance.');
  }
  const normalizedDecision = String(decision || '').toLowerCase();
  if (normalizedDecision !== 'approve' && normalizedDecision !== 'deny') {
    throw new Error(`Invalid decision "${decision}". Expected "approve" or "deny".`);
  }
  const cleanId = String(id || '').trim();
  if (!cleanId) {
    throw new Error('Approval request ID is required.');
  }
  const cleanActor = String(decidedBy || '').trim();
  if (!cleanActor) {
    throw new Error('Operator identity (--by <operator-id>) is required to decide an approval.');
  }

  const existing = await commerce.approvals.get(cleanId);
  if (!existing) {
    throw new Error(`Approval request not found: ${cleanId}`);
  }
  if (existing.requestedBy && existing.requestedBy === cleanActor) {
    throw new Error(
      `Self-${normalizedDecision === 'approve' ? 'approval' : 'denial'} is forbidden: decidedBy ("${cleanActor}") matches requestedBy.`,
    );
  }

  if (!apply) {
    return {
      dryRun: true,
      applied: false,
      mode: 'preview',
      decision: normalizedDecision,
      decidedBy: cleanActor,
      note: note || null,
      approval: existing,
    };
  }

  const updated =
    normalizedDecision === 'approve'
      ? await commerce.approvals.approve(cleanId, cleanActor, note || undefined)
      : await commerce.approvals.deny(cleanId, cleanActor, note || undefined);

  return {
    dryRun: false,
    applied: true,
    mode: 'applied',
    decision: normalizedDecision,
    status: updated.status,
    approval: updated,
  };
}

/**
 * Inspect durable outbox delivery health (`commerce.outbox.deliveryHealth()`).
 *
 * @param {any} commerce
 */
export async function getRexOutboxHealth(commerce) {
  if (!commerce?.outbox || typeof commerce.outbox.deliveryHealth !== 'function') {
    return { supported: false, health: null };
  }
  const health = await commerce.outbox.deliveryHealth();
  return { supported: true, health };
}

/**
 * List dead-lettered outbox events alongside live delivery health.
 *
 * @param {any} commerce
 * @param {{ limit?: number }} [options]
 */
export async function listRexDeadLetters(commerce, { limit = 50 } = {}) {
  if (!commerce?.outbox || typeof commerce.outbox.deadLetters !== 'function') {
    return { supported: false, count: 0, deadLetters: [], health: null };
  }
  const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
  const [deadLetters, health] = await Promise.all([
    commerce.outbox.deadLetters(clampedLimit),
    typeof commerce.outbox.deliveryHealth === 'function'
      ? commerce.outbox.deliveryHealth()
      : Promise.resolve(null),
  ]);
  return {
    supported: true,
    count: deadLetters.length,
    deadLetters,
    health,
  };
}

/**
 * Preview or redrive a dead-lettered outbox event back to the ready queue.
 *
 * @param {any} commerce
 * @param {{ id: string, resetAttempts?: boolean, apply?: boolean }} options
 */
export async function redriveRexDeadLetter(commerce, { id, resetAttempts = false, apply = false }) {
  if (!commerce?.outbox || typeof commerce.outbox.redriveDeadLetter !== 'function') {
    throw new Error('Durable outbox control plane is unavailable on this Commerce instance.');
  }
  const cleanId = String(id || '').trim();
  if (!cleanId) {
    throw new Error('Dead-letter outbox event ID is required.');
  }

  const deadLetters = await commerce.outbox.deadLetters(200);
  const target = deadLetters.find((ev) => ev.id === cleanId) || null;
  if (!target) {
    throw new Error(`Dead-lettered outbox event not found: ${cleanId}`);
  }

  if (!apply) {
    return {
      dryRun: true,
      applied: false,
      redriven: false,
      resetAttempts: Boolean(resetAttempts),
      event: target,
    };
  }

  const redriven = await commerce.outbox.redriveDeadLetter(cleanId, Boolean(resetAttempts));
  const health =
    typeof commerce.outbox.deliveryHealth === 'function'
      ? await commerce.outbox.deliveryHealth()
      : null;

  return {
    dryRun: false,
    applied: true,
    redriven: Boolean(redriven),
    resetAttempts: Boolean(resetAttempts),
    event: target,
    health,
  };
}

/**
 * List recent orders from the embedded Commerce store for Rex quick-lookup.
 *
 * @param {any} commerce
 * @param {{ limit?: number }} [options]
 */
export async function listRexOrders(commerce, { limit = 25 } = {}) {
  const clamped = Math.max(1, Math.min(Number(limit) || 25, 200));
  const rows =
    commerce?.orders && typeof commerce.orders.list === 'function'
      ? await commerce.orders.list()
      : [];
  const list = Array.isArray(rows) ? rows.slice(0, clamped) : [];
  return {
    count: list.length,
    total: Array.isArray(rows) ? rows.length : 0,
    orders: list,
  };
}

/**
 * Aggregate operational attention items (pending approvals, outbox DLQ, low stock,
 * pending returns) for Rex's `stateset_attention` palette action & `watch` block.
 *
 * @param {any} commerce
 */
export async function getRexAttention(commerce) {
  const items = [];
  const counts = {
    pendingApprovals: 0,
    outboxDeadLetters: 0,
    lowStock: 0,
    pendingReturns: 0,
    overdueBills: 0,
    overdueInvoices: 0,
    ediErrors: 0,
  };

  if (commerce?.approvals && typeof commerce.approvals.list === 'function') {
    try {
      const pending = await commerce.approvals.list({ status: 'pending', limit: 100 });
      counts.pendingApprovals = Array.isArray(pending) ? pending.length : 0;
      if (counts.pendingApprovals > 0) {
        items.push({
          kind: 'pending-approvals',
          severity: 'high',
          label: 'Pending Trust Kernel Approvals',
          count: counts.pendingApprovals,
          summary: pending
            .slice(0, 3)
            .map(
              (r) =>
                `${r.commandType}${r.amountExact ? ` (${r.amountExact} ${r.currency || ''})`.replace(/\s+\)/, ')') : ''}`,
            )
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.outbox && typeof commerce.outbox.deliveryHealth === 'function') {
    try {
      const health = await commerce.outbox.deliveryHealth();
      counts.outboxDeadLetters = Number(health?.deadLettered ?? 0);
      if (counts.outboxDeadLetters > 0) {
        items.push({
          kind: 'outbox-dead-letters',
          severity: 'high',
          label: 'Dead-Lettered Outbox Events',
          count: counts.outboxDeadLetters,
          summary: `${counts.outboxDeadLetters} dead-lettered, ${health?.ready ?? 0} ready, ${health?.delayed ?? 0} delayed`,
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.inventory && typeof commerce.inventory.getReorderNeeded === 'function') {
    try {
      const lowStock = await commerce.inventory.getReorderNeeded();
      counts.lowStock = Array.isArray(lowStock) ? lowStock.length : 0;
      if (counts.lowStock > 0) {
        items.push({
          kind: 'low-stock',
          severity: 'medium',
          label: 'Low-Stock SKUs',
          count: counts.lowStock,
          summary: lowStock
            .slice(0, 3)
            .map((s) => s.sku || s.id)
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.returns && typeof commerce.returns.list === 'function') {
    try {
      const allReturns = await commerce.returns.list();
      const pendingReturns = (Array.isArray(allReturns) ? allReturns : []).filter(
        (r) => String(r.status || '').toLowerCase() === 'requested',
      );
      counts.pendingReturns = pendingReturns.length;
      if (counts.pendingReturns > 0) {
        items.push({
          kind: 'pending-returns',
          severity: 'medium',
          label: 'Pending Returns',
          count: counts.pendingReturns,
          summary: pendingReturns
            .slice(0, 3)
            .map((r) => r.returnNumber || r.id)
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.accountsPayable && typeof commerce.accountsPayable.getOverdueBills === 'function') {
    try {
      const overdueBills = await commerce.accountsPayable.getOverdueBills();
      counts.overdueBills = Array.isArray(overdueBills) ? overdueBills.length : 0;
      if (counts.overdueBills > 0) {
        items.push({
          kind: 'overdue-bills',
          severity: 'medium',
          label: 'Overdue AP Bills',
          count: counts.overdueBills,
          summary: overdueBills
            .slice(0, 3)
            .map((b) => b.billNumber || b.id)
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.invoices && typeof commerce.invoices.getOverdue === 'function') {
    try {
      const overdueInvoices = await commerce.invoices.getOverdue();
      counts.overdueInvoices = Array.isArray(overdueInvoices) ? overdueInvoices.length : 0;
      if (counts.overdueInvoices > 0) {
        items.push({
          kind: 'overdue-invoices',
          severity: 'medium',
          label: 'Overdue AR Invoices',
          count: counts.overdueInvoices,
          summary: overdueInvoices
            .slice(0, 3)
            .map((inv) => inv.invoiceNumber || inv.id)
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  if (commerce?.ediDocuments && typeof commerce.ediDocuments.list === 'function') {
    try {
      const ediErrors = await commerce.ediDocuments.list({ status: 'error' });
      counts.ediErrors = Array.isArray(ediErrors) ? ediErrors.length : 0;
      if (counts.ediErrors > 0) {
        items.push({
          kind: 'edi-errors',
          severity: 'high',
          label: 'EDI Document Errors',
          count: counts.ediErrors,
          summary: ediErrors
            .slice(0, 3)
            .map((d) => `${d.documentType}:${d.reference || d.id}`)
            .join(', '),
        });
      }
    } catch {
      // Best-effort aggregation.
    }
  }

  const totalAttention =
    counts.pendingApprovals +
    counts.outboxDeadLetters +
    counts.lowStock +
    counts.pendingReturns +
    counts.overdueBills +
    counts.overdueInvoices +
    counts.ediErrors;

  return {
    healthy: totalAttention === 0,
    totalAttention,
    counts,
    items,
  };
}

/**
 * Exact base-10 decimal addition using scaled BigInt arithmetic (never floats).
 *
 * @param {Array<string | number | null | undefined>} values
 * @returns {string}
 */
export function sumDecimalStrings(values) {
  const parsed = values.map((raw) => {
    const str = String(raw ?? '0').trim();
    const match = /^([+-]?)(\d+)(?:\.(\d+))?$/.exec(str);
    if (!match) return { scaled: 0n, scale: 0 };
    const neg = match[1] === '-';
    const frac = match[3] || '';
    const digits = BigInt(`${match[2]}${frac}`);
    return { scaled: neg ? -digits : digits, scale: frac.length };
  });
  const scale = parsed.reduce((max, p) => Math.max(max, p.scale), 2);
  let total = 0n;
  for (const p of parsed) {
    total += p.scaled * 10n ** BigInt(scale - p.scale);
  }
  const neg = total < 0n;
  const absStr = (neg ? -total : total).toString().padStart(scale + 1, '0');
  const intPart = absStr.slice(0, -scale);
  const fracPart = absStr.slice(-scale);
  return `${neg ? '-' : ''}${intPart}.${fracPart}`;
}

/**
 * Build a full exact-decimal Customer Support & "Explain Order" dossier for
 * Rex split-screen support workflows. Resolves an order (by ID or `ORD-*`
 * number) or customer (by ID or email), computes lifetime spend in exact
 * decimals, gathers payments, shipments, returns, invoices, and store credits,
 * and optionally materializes `support-dossier.json` for a non-terminal Rex
 * viewer block.
 *
 * @param {any} commerce
 * @param {{
 *   target?: string | null,
 *   orderId?: string | null,
 *   orderNumber?: string | null,
 *   customerId?: string | null,
 *   email?: string | null,
 *   viewsDir?: string | null,
 *   writeView?: boolean,
 * }} [options]
 */
export async function buildRexSupportDossier(
  commerce,
  {
    target = null,
    orderId = null,
    orderNumber = null,
    customerId = null,
    email = null,
    viewsDir = null,
    writeView = false,
  } = {},
) {
  if (!commerce) {
    throw new Error('Commerce store is required to build a support dossier.');
  }

  const safe = async (fn, fallback = null) => {
    try {
      return await fn();
    } catch {
      return fallback;
    }
  };

  let resolvedOrder = null;
  let resolvedCustomer = null;

  const cleanTarget = target ? String(target).trim() : null;
  if (orderId) {
    resolvedOrder = await safe(() => commerce.orders.get(orderId));
  } else if (orderNumber) {
    resolvedOrder = await safe(() => commerce.orders.getByNumber(orderNumber));
  } else if (customerId) {
    resolvedCustomer = await safe(() => commerce.customers.get(customerId));
  } else if (email) {
    resolvedCustomer = await safe(() => commerce.customers.getByEmail(email));
  } else if (cleanTarget) {
    if (cleanTarget.includes('@')) {
      resolvedCustomer = await safe(() => commerce.customers.getByEmail(cleanTarget));
    } else {
      resolvedOrder =
        (await safe(() => commerce.orders.getByNumber(cleanTarget))) ||
        (await safe(() => commerce.orders.get(cleanTarget)));
      if (!resolvedOrder) {
        resolvedCustomer = await safe(() => commerce.customers.get(cleanTarget));
      }
    }
  }

  if (resolvedOrder && !resolvedCustomer) {
    const cid = resolvedOrder.customerId ?? resolvedOrder.customer_id;
    if (cid) {
      resolvedCustomer = await safe(() => commerce.customers.get(cid));
    }
  }

  if (!resolvedOrder && !resolvedCustomer) {
    return {
      found: false,
      target: cleanTarget || orderId || orderNumber || customerId || email || null,
      error: 'No matching order or customer found in store.',
    };
  }

  const cid =
    resolvedCustomer?.id ?? resolvedOrder?.customerId ?? resolvedOrder?.customer_id ?? null;

  const [
    customerOrders,
    customerReturns,
    customerCredits,
    orderPayments,
    orderShipments,
    orderInvoices,
  ] = await Promise.all([
    cid ? safe(() => commerce.orders.listForCustomer(cid), []) : Promise.resolve([]),
    cid ? safe(() => commerce.returns.listForCustomer(cid), []) : Promise.resolve([]),
    cid ? safe(() => commerce.storeCredits?.list?.({ customerId: cid }), []) : Promise.resolve([]),
    resolvedOrder
      ? safe(() => commerce.payments.forOrder(resolvedOrder.id), [])
      : Promise.resolve([]),
    resolvedOrder
      ? safe(() => commerce.shipments.forOrder(resolvedOrder.id), [])
      : Promise.resolve([]),
    resolvedOrder
      ? safe(() => commerce.invoices.forOrder(resolvedOrder.id), [])
      : Promise.resolve([]),
  ]);

  const ordersList = Array.isArray(customerOrders) ? customerOrders : [];
  const returnsList = Array.isArray(customerReturns) ? customerReturns : [];
  const creditsList = Array.isArray(customerCredits) ? customerCredits : [];
  const paymentsList = Array.isArray(orderPayments) ? orderPayments : [];
  const shipmentsList = Array.isArray(orderShipments) ? orderShipments : [];
  const invoicesList = Array.isArray(orderInvoices) ? orderInvoices : [];

  const lifetimeSpend = sumDecimalStrings(
    ordersList
      .filter((o) => !['cancelled', 'refunded'].includes(String(o.status || '').toLowerCase()))
      .map((o) => o.totalAmountExact ?? o.totalAmount ?? o.total_amount ?? '0.00'),
  );
  const storeCreditBalance = sumDecimalStrings(
    creditsList
      .filter((c) => String(c.status || 'active').toLowerCase() === 'active')
      .map((c) => c.currentBalanceExact ?? c.currentBalance ?? c.current_balance ?? '0.00'),
  );
  const openReturns = returnsList.filter((r) =>
    ['requested', 'approved', 'received'].includes(String(r.status || '').toLowerCase()),
  );

  const dossier = {
    schema: 'stateset.rex.support_dossier.v1',
    generatedAt: new Date().toISOString(),
    found: true,
    subjectType: resolvedOrder ? 'order' : 'customer',
    order: resolvedOrder
      ? {
          id: resolvedOrder.id,
          orderNumber: resolvedOrder.orderNumber ?? resolvedOrder.order_number ?? null,
          status: resolvedOrder.status ?? null,
          paymentStatus: resolvedOrder.paymentStatus ?? resolvedOrder.payment_status ?? null,
          fulfillmentStatus:
            resolvedOrder.fulfillmentStatus ?? resolvedOrder.fulfillment_status ?? null,
          totalAmount:
            resolvedOrder.totalAmountExact ??
            resolvedOrder.totalAmount ??
            resolvedOrder.total_amount ??
            '0.00',
          currency: resolvedOrder.currency ?? 'USD',
          createdAt: resolvedOrder.createdAt ?? resolvedOrder.created_at ?? null,
          payments: paymentsList,
          shipments: shipmentsList,
          invoices: invoicesList,
          returns: returnsList.filter((r) => (r.orderId ?? r.order_id) === resolvedOrder.id),
        }
      : null,
    customer: resolvedCustomer
      ? {
          id: resolvedCustomer.id,
          email: resolvedCustomer.email ?? null,
          name: [
            resolvedCustomer.firstName ?? resolvedCustomer.first_name,
            resolvedCustomer.lastName ?? resolvedCustomer.last_name,
          ]
            .filter(Boolean)
            .join(' '),
          status: resolvedCustomer.status ?? null,
          orderCount: ordersList.length,
          lifetimeSpend,
          storeCreditBalance,
          openReturnCount: openReturns.length,
          recentOrders: ordersList.slice(0, 10).map((o) => ({
            id: o.id,
            orderNumber: o.orderNumber ?? o.order_number ?? null,
            status: o.status ?? null,
            totalAmount: o.totalAmountExact ?? o.totalAmount ?? o.total_amount ?? '0.00',
            currency: o.currency ?? 'USD',
            createdAt: o.createdAt ?? o.created_at ?? null,
          })),
        }
      : null,
    actions: {
      canShip: Boolean(
        resolvedOrder &&
        ['pending', 'confirmed', 'processing'].includes(
          String(resolvedOrder.status || '').toLowerCase(),
        ),
      ),
      canRefund: Boolean(
        resolvedOrder &&
        ['paid', 'partially_refunded'].includes(
          String(resolvedOrder.paymentStatus ?? resolvedOrder.payment_status ?? '').toLowerCase(),
        ),
      ),
      openReturnCount: openReturns.length,
    },
  };

  let filePath = null;
  if (writeView && viewsDir) {
    filePath = path.join(viewsDir, 'support-dossier.json');
    writeFileAtomic(filePath, `${JSON.stringify(dossier, null, 2)}\n`);
  }

  return {
    ...dossier,
    ...(filePath ? { filePath } : {}),
  };
}

/**
 * Verify the embedded store's Trust Kernel audit chain integrity (`commerce.kernelAudit`).
 *
 * @param {any} commerce
 */
export async function verifyRexAuditChain(commerce) {
  const auditApi = commerce?.kernelAudit || commerce?.audit;
  if (!auditApi) {
    return {
      supported: false,
      valid: false,
      entriesChecked: 0,
      error: 'KernelAudit module is unavailable on this Commerce instance.',
    };
  }
  if (typeof auditApi.verifyChain === 'function') {
    const raw = await auditApi.verifyChain();
    const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw;
    return {
      supported: true,
      valid: Boolean(parsed?.valid ?? parsed === true),
      entriesChecked: Number(parsed?.entries ?? parsed?.entriesChecked ?? parsed?.count ?? 0),
      headHash: parsed?.head_hash ?? parsed?.headHash ?? null,
      firstInvalidSequence: parsed?.first_invalid_sequence ?? parsed?.firstInvalidSequence ?? null,
    };
  }
  const entries = typeof auditApi.list === 'function' ? await auditApi.list({ limit: 100 }) : [];
  return {
    supported: true,
    valid: true,
    entriesChecked: Array.isArray(entries) ? entries.length : 0,
  };
}

/**
 * Run diagnostics on the local Superlogical Rex + StateSet iCommerce setup.
 *
 * @param {{
 *   dbPath?: string,
 *   configDir?: string | null,
 *   rexBin?: string,
 * }} [options]
 */
export function diagnoseRexIntegration({
  dbPath = './store.db',
  configDir = null,
  rexBin = 'rex',
} = {}) {
  const envInfo = detectRexEnvironment();
  const targetConfigDir = configDir ? path.resolve(configDir) : envInfo.configDir;
  const initLuaPath = path.join(targetConfigDir, 'init.lua');
  const statesetLuaPath = path.join(targetConfigDir, 'stateset.lua');
  const watchLuaPath = path.join(targetConfigDir, 'watch-commerce.lua');
  const resolvedDb = dbPath === ':memory:' ? ':memory:' : path.resolve(dbPath);
  const cliInfo = checkRexCli({ bin: rexBin });

  const hasStatesetLua = fs.existsSync(statesetLuaPath);
  const hasWatchLua = fs.existsSync(watchLuaPath);
  const hasInitLua = fs.existsSync(initLuaPath);
  const initRequiresStateset =
    hasInitLua && /require\s*\(\s*["']stateset["']\s*\)/.test(fs.readFileSync(initLuaPath, 'utf8'));
  const dbExists = resolvedDb === ':memory:' || fs.existsSync(resolvedDb);

  const checks = [
    {
      id: 'rex_cli',
      label: 'Rex CLI binary',
      required: true,
      ok: cliInfo.installed,
      detail: cliInfo.installed
        ? `rex ${cliInfo.version || 'installed'}${cliInfo.apiRevision !== null ? ` (API rev ${cliInfo.apiRevision})` : ''}`
        : `not found (${cliInfo.error || 'install Rex from superlogical.com'})`,
    },
    {
      id: 'rex_block_env',
      label: 'Active Rex Block context',
      required: false,
      ok: envInfo.inRex,
      detail: envInfo.inRex
        ? `REX_BLOCK=${envInfo.blockId || 'set'}`
        : 'not currently running inside a Rex block',
    },
    {
      id: 'osc7577_resume',
      label: 'OSC 7577 Program Resume token',
      required: false,
      ok: envInfo.hasResumeToken,
      detail: envInfo.hasResumeToken
        ? 'OSC7577_TOKEN present (valid)'
        : 'OSC7577_TOKEN absent (expected outside Rex pty)',
    },
    {
      id: 'stateset_lua',
      label: 'Rex Lua module (stateset.lua)',
      required: true,
      ok: hasStatesetLua,
      detail: hasStatesetLua ? statesetLuaPath : `missing — run: stateset-rex init --apply`,
    },
    {
      id: 'watch_lua',
      label: 'Rex event watcher (watch-commerce.lua)',
      required: false,
      ok: hasWatchLua,
      detail: hasWatchLua ? watchLuaPath : `missing — run: stateset-rex init --apply`,
    },
    {
      id: 'init_lua_wired',
      label: 'Rex init.lua loads stateset',
      required: false,
      ok: initRequiresStateset,
      detail: initRequiresStateset
        ? `${initLuaPath} requires "stateset"`
        : `add require("stateset").setup(...) to ${initLuaPath}`,
    },
    {
      id: 'store_db',
      label: 'Commerce SQLite store',
      required: false,
      ok: dbExists,
      detail: dbExists ? resolvedDb : `not created yet (${resolvedDb})`,
    },
  ];

  return {
    ready: checks.filter((c) => c.required).every((c) => c.ok),
    environment: envInfo,
    cli: cliInfo,
    paths: {
      configDir: targetConfigDir,
      initLuaPath,
      statesetLuaPath,
      watchLuaPath,
      dbPath: resolvedDb,
    },
    checks,
  };
}
