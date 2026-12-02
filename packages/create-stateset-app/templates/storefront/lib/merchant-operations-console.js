const DECIMAL_RE = /^\d+(?:\.\d{1,8})?$/;
const ISO_CURRENCY_RE = /^[A-Z]{3}$/;

async function defaultVerifyBundle(bundleJson) {
  const mod = await import('@stateset/embedded');
  const KernelAuditCtor = mod.KernelAudit || mod.default?.KernelAudit;
  if (!KernelAuditCtor || typeof KernelAuditCtor.verifyBundle !== 'function') {
    throw new Error('KernelAudit.verifyBundle is unavailable in @stateset/embedded.');
  }
  return KernelAuditCtor.verifyBundle(bundleJson);
}

function isPositiveDecimalString(value) {
  if (typeof value !== 'string' || !DECIMAL_RE.test(value.trim())) return false;
  return !/^0+(?:\.0+)?$/.test(value.trim());
}

function parseJsonResult(raw) {
  if (typeof raw === 'string') return JSON.parse(raw);
  return raw;
}

/**
 * Live engine health, RED latency metrics, recent orders (exact-decimal),
 * variant stock levels, and General Ledger summary for the Merchant Portal.
 */
export async function engineOverview(commerce) {
  const backend = typeof commerce.backend === 'function' ? commerce.backend() : 'sqlite';
  const [health, metrics, orders, products] = await Promise.all([
    typeof commerce.healthCheck === 'function'
      ? commerce.healthCheck()
      : Promise.resolve({ healthy: true, backend, databaseReachable: true }),
    typeof commerce.metricsSnapshot === 'function'
      ? commerce.metricsSnapshot()
      : Promise.resolve(null),
    commerce.orders.list(),
    commerce.products.list(),
  ]);

  const statusCounts = {};
  for (const order of orders) {
    const key = String(order.status || 'unknown');
    statusCounts[key] = (statusCounts[key] || 0) + 1;
  }

  const recentOrders = [...orders]
    .sort((a, b) => String(b.createdAt || '').localeCompare(String(a.createdAt || '')))
    .slice(0, 25)
    .map((order) => ({
      id: order.id,
      orderNumber: order.orderNumber,
      status: String(order.status),
      paymentStatus: String(order.paymentStatus),
      fulfillmentStatus: String(order.fulfillmentStatus),
      currency: String(order.currency || 'USD'),
      totalAmount: String(order.totalAmountExact ?? order.totalAmount ?? '0'),
      trackingNumber: order.trackingNumber || '',
      createdAt: String(order.createdAt || ''),
    }));

  const skuSet = new Set();
  for (const product of products) {
    const variants = await commerce.products.getVariants(product.id);
    for (const variant of variants) {
      if (variant?.sku) skuSet.add(variant.sku);
    }
  }

  const inventoryLevels = [];
  for (const sku of [...skuSet].sort()) {
    const stock = await commerce.inventory.getStock(sku);
    if (stock) {
      inventoryLevels.push({
        sku: stock.sku,
        name: stock.name,
        onHand: String(stock.totalOnHand),
        allocated: String(stock.totalAllocated),
        available: String(stock.totalAvailable),
      });
    }
  }

  let ledger = {
    accountCount: 0,
    isBalanced: true,
    totalDebits: '0',
    totalCredits: '0',
    asOfDate: new Date().toISOString().slice(0, 10),
  };
  if (commerce.generalLedger) {
    const accounts = await commerce.generalLedger.listAccounts();
    const asOfDate = new Date().toISOString().slice(0, 10);
    let trial = null;
    try {
      trial = await commerce.generalLedger.getTrialBalance(asOfDate);
    } catch {
      trial = null;
    }
    ledger = {
      accountCount: accounts.length,
      isBalanced: trial ? Boolean(trial.isBalanced) : true,
      totalDebits: String(trial?.totalDebitsExact ?? trial?.totalDebits ?? '0'),
      totalCredits: String(trial?.totalCreditsExact ?? trial?.totalCredits ?? '0'),
      asOfDate: String(trial?.asOfDate ?? asOfDate),
    };
  }

  return {
    backend,
    health: {
      healthy: Boolean(health?.healthy),
      databaseReachable: Boolean(health?.databaseReachable),
      checkedAt: String(health?.checkedAt || new Date().toISOString()),
    },
    metrics: metrics
      ? {
          ordersCreated: Number(metrics.ordersCreated || 0),
          customersCreated: Number(metrics.customersCreated || 0),
          paymentsCompleted: Number(metrics.paymentsCompleted || 0),
          redGlobal: metrics.redGlobal || null,
        }
      : null,
    orderCount: orders.length,
    statusCounts,
    recentOrders,
    inventoryLevels,
    ledger,
  };
}

/**
 * Recompute the governed receipt hash chain and mint a portable checkpoint
 * when the chain verifies cleanly.
 */
export async function auditOverview(commerce) {
  if (!commerce.kernelAudit) {
    return { supported: false, verification: null, checkpoint: null };
  }
  const verification = parseJsonResult(await commerce.kernelAudit.verifyChain());
  let checkpoint = null;
  if (verification?.valid) {
    checkpoint = parseJsonResult(await commerce.kernelAudit.checkpoint());
  }
  return { supported: true, verification, checkpoint };
}

/** Export the full portable receipt audit bundle as parsed JSON. */
export async function exportAuditBundle(commerce) {
  if (!commerce.kernelAudit) {
    throw new Error('Kernel receipt audit chain is not available on this backend.');
  }
  return parseJsonResult(await commerce.kernelAudit.exportBundle());
}

/**
 * Verify a portable receipt audit bundle completely offline without touching
 * the database. Accepts either a JSON string or a parsed bundle object.
 */
export async function verifyAuditBundleOffline(bundleInput, verifyFn = defaultVerifyBundle) {
  const bundleJson =
    typeof bundleInput === 'string' ? bundleInput.trim() : JSON.stringify(bundleInput);
  if (!bundleJson) {
    throw new Error('Supply a portable audit bundle JSON document to verify.');
  }
  try {
    JSON.parse(bundleJson);
  } catch {
    throw new Error('Audit bundle is not valid JSON.');
  }
  const verification = parseJsonResult(await verifyFn(bundleJson));
  return verification;
}

/** List operator-provisioned durable economic budgets with exact balances. */
export async function budgetsOverview(commerce, filter = {}) {
  if (typeof commerce.listEconomicBudgets !== 'function') {
    return { supported: false, budgets: [] };
  }
  const budgets = await commerce.listEconomicBudgets(filter);
  return {
    supported: true,
    budgets: budgets.map((entry) => ({
      budgetId: entry.budget.budget_id,
      principalId: entry.budget.principal_id,
      tenantId: entry.budget.tenant_id ?? null,
      storeId: entry.budget.store_id ?? null,
      currency: entry.budget.limit.currency,
      limit: entry.budget.limit.amount,
      committed: entry.committed.amount,
      available: entry.available.amount,
      validFrom: entry.budget.valid_from,
      expiresAt: entry.budget.expires_at,
    })),
  };
}

/** Inspect immutable debit commitments recorded against a single budget. */
export async function budgetCommitments(commerce, budgetId, limit = 50) {
  if (typeof budgetId !== 'string' || !budgetId.trim()) {
    throw new Error('Supply a budget ID.');
  }
  const status = await commerce.economicBudgetStatus(budgetId.trim());
  if (!status) {
    throw new Error(`Unknown economic budget: ${budgetId.trim()}`);
  }
  const commitments = await commerce.listEconomicBudgetCommitments(
    budgetId.trim(),
    Number.isInteger(limit) && limit > 0 ? Math.min(limit, 500) : 50,
  );
  return {
    budgetId: status.budget.budget_id,
    principalId: status.budget.principal_id,
    currency: status.budget.limit.currency,
    limit: status.budget.limit.amount,
    committed: status.committed.amount,
    available: status.available.amount,
    commitments: commitments.map((item) => ({
      commandId: item.command_id,
      idempotencyKey: item.idempotency_key,
      amount: item.amount.amount,
      currency: item.amount.currency,
      createdAt: item.created_at,
    })),
  };
}

/**
 * Provision an immutable durable economic budget. Preview-only unless
 * `apply === true`. Money must be provided as an exact decimal string.
 */
export async function provisionBudget(commerce, input, apply = false) {
  if (!input || typeof input !== 'object') {
    throw new Error('Supply a budget definition.');
  }
  const budgetId = String(input.budgetId || input.budget_id || '').trim();
  const principalId = String(input.principalId || input.principal_id || '').trim();
  const amount = String(input.amount ?? input.limit?.amount ?? '').trim();
  const currency = String(input.currency ?? input.limit?.currency ?? 'USD')
    .trim()
    .toUpperCase();
  const validFrom = String(
    input.validFrom || input.valid_from || new Date().toISOString(),
  ).trim();
  const expiresAt = String(
    input.expiresAt ||
      input.expires_at ||
      new Date(Date.now() + 30 * 24 * 60 * 60 * 1000).toISOString(),
  ).trim();

  if (!budgetId || !/^[a-zA-Z0-9:._-]{3,128}$/.test(budgetId)) {
    throw new Error('Budget ID must be 3-128 characters using letters, digits, :, ., _, or -.');
  }
  if (!principalId || principalId.length > 128) {
    throw new Error('Principal ID is required.');
  }
  if (!isPositiveDecimalString(amount)) {
    throw new Error('Budget limit must be a positive base-10 decimal string (e.g. "250.00").');
  }
  if (!ISO_CURRENCY_RE.test(currency)) {
    throw new Error('Currency must be a 3-letter ISO code (e.g. USD).');
  }
  const startMs = Date.parse(validFrom);
  const endMs = Date.parse(expiresAt);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs) {
    throw new Error('Budget expiresAt must be a valid ISO timestamp after validFrom.');
  }

  const budget = {
    budget_id: budgetId,
    principal_id: principalId,
    tenant_id: input.tenantId || input.tenant_id || null,
    store_id: input.storeId || input.store_id || null,
    limit: { amount, currency },
    valid_from: new Date(startMs).toISOString(),
    expires_at: new Date(endMs).toISOString(),
  };

  if (apply !== true) {
    return { mode: 'preview', budget };
  }

  const status = await commerce.provisionEconomicBudget(budget);
  return {
    mode: 'applied',
    budgetId: status.budget.budget_id,
    principalId: status.budget.principal_id,
    currency: status.budget.limit.currency,
    limit: status.budget.limit.amount,
    committed: status.committed.amount,
    available: status.available.amount,
    validFrom: status.budget.valid_from,
    expiresAt: status.budget.expires_at,
  };
}

/**
 * Execute an operator order transition (`ship` or `cancel`). Preview-only
 * unless `apply === true`.
 */
export async function operateOrder(commerce, orderId, action, opts = {}, apply = false) {
  if (typeof orderId !== 'string' || !orderId.trim()) {
    throw new Error('Supply an order ID.');
  }
  if (action !== 'ship' && action !== 'cancel') {
    throw new Error('Order action must be "ship" or "cancel".');
  }
  const existing = await commerce.orders.get(orderId.trim());
  if (!existing) {
    throw new Error(`Order ${orderId.trim()} was not found.`);
  }
  const trackingNumber =
    typeof opts?.trackingNumber === 'string' && opts.trackingNumber.trim()
      ? opts.trackingNumber.trim()
      : null;

  if (apply !== true) {
    return {
      mode: 'preview',
      action,
      orderId: existing.id,
      orderNumber: existing.orderNumber,
      currentStatus: String(existing.status),
      targetStatus: action === 'ship' ? 'shipped' : 'cancelled',
      trackingNumber,
    };
  }

  const updated =
    action === 'ship'
      ? await commerce.orders.ship(existing.id, trackingNumber)
      : await commerce.orders.cancel(existing.id);

  return {
    mode: 'applied',
    action,
    order: {
      id: updated.id,
      orderNumber: updated.orderNumber,
      status: String(updated.status),
      fulfillmentStatus: String(updated.fulfillmentStatus),
      trackingNumber: updated.trackingNumber || '',
      totalAmount: String(updated.totalAmountExact ?? updated.totalAmount ?? '0'),
      currency: String(updated.currency || 'USD'),
    },
  };
}

/**
 * Adjust stock for a SKU with an audit reason. Preview-only unless
 * `apply === true`.
 */
export async function operateInventory(commerce, sku, delta, reason, apply = false) {
  if (typeof sku !== 'string' || !sku.trim()) {
    throw new Error('Supply a SKU.');
  }
  const numericDelta = typeof delta === 'number' ? delta : Number(String(delta ?? '').trim());
  if (!Number.isInteger(numericDelta) || numericDelta === 0) {
    throw new Error('Inventory adjustment delta must be a non-zero whole integer.');
  }
  if (typeof reason !== 'string' || !reason.trim()) {
    throw new Error('Supply an audit reason for the stock adjustment.');
  }

  const normalizedSku = sku.trim();
  const normalizedReason = reason.trim();
  const before = await commerce.inventory.getStock(normalizedSku);
  if (!before) {
    throw new Error(`Inventory SKU ${normalizedSku} was not found.`);
  }

  if (apply !== true) {
    return {
      mode: 'preview',
      sku: normalizedSku,
      delta: numericDelta,
      reason: normalizedReason,
      currentOnHand: String(before.totalOnHand),
      currentAvailable: String(before.totalAvailable),
    };
  }

  await commerce.inventory.adjust(normalizedSku, numericDelta, normalizedReason);
  const after = await commerce.inventory.getStock(normalizedSku);
  return {
    mode: 'applied',
    sku: normalizedSku,
    delta: numericDelta,
    reason: normalizedReason,
    stock: after
      ? {
          sku: after.sku,
          name: after.name,
          onHand: String(after.totalOnHand),
          allocated: String(after.totalAllocated),
          available: String(after.totalAvailable),
        }
      : null,
  };
}

/** Aggregate all merchant control-plane sections in parallel. */
export async function operationsSnapshot(commerce) {
  const [engine, audit, budgets] = await Promise.all([
    engineOverview(commerce),
    auditOverview(commerce),
    budgetsOverview(commerce),
  ]);
  return { engine, audit, budgets };
}
