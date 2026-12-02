/**
 * Unified Operator Recovery & Integrity Inspector.
 *
 * Bridges:
 *  1. Native Rust KernelAudit receipt bundles & offline integrity verification
 *     (`commerce.kernelAudit`),
 *  2. JavaScript PaymentAuthority & SqliteBudgetStore holds, aging alerts, and
 *     unresolved A2A payments, and
 *  3. Quarantined exact-money records (`money_status = 'reconciliation_required'`)
 *     plus disputed escrows and past-due subscriptions across `A2AStore`.
 */

import { compareDecimals, multiplyDecimals } from '../../utils/exact-decimal.js';

function safeQueryAll(db, sql, params = []) {
  try {
    return db.prepare(sql).all(...params);
  } catch {
    return [];
  }
}

function summarizeNativeAudit(bundle, verification, error) {
  const entries = Array.isArray(bundle?.entries)
    ? bundle.entries
    : Array.isArray(bundle?.receipts)
      ? bundle.receipts
      : [];
  const deniedCount = entries.filter((entry) => {
    const r = entry?.receipt ?? entry;
    const status = String(r?.decision || r?.status || '').toLowerCase();
    return status === 'denied' || status === 'rejected';
  }).length;
  const failedCount = entries.filter((entry) => {
    const r = entry?.receipt ?? entry;
    const status = String(r?.outcome || r?.status || '').toLowerCase();
    return status === 'failed';
  }).length;
  const lastEntry = entries[entries.length - 1];
  const valid = error ? false : verification ? Boolean(verification.valid) : true;
  return {
    available: true,
    valid,
    receiptCount: verification?.entries ?? verification?.receiptCount ?? entries.length,
    deniedCount,
    failedCount,
    latestHash:
      verification?.lastReceiptHash ??
      verification?.chainHead ??
      lastEntry?.entry_hash ??
      lastEntry?.receipt_hash ??
      lastEntry?.hash ??
      null,
    error,
  };
}

/**
 * Inspect native Rust kernel audit state synchronously (for sync stores/mocks).
 * @param {object|null|undefined} commerce
 * @returns {object|null}
 */
function inspectNativeKernelAudit(commerce) {
  const audit = commerce?.kernelAudit;
  if (!audit) return null;

  let bundleJson = null;
  let bundle = null;
  let verification = null;
  let error = null;

  try {
    if (typeof audit.exportBundle === 'function') {
      const exported = audit.exportBundle();
      if (exported && typeof exported.then === 'function') {
        throw new Error(
          'Async KernelAudit detected; call inspectUnifiedOperationsAsync() for @stateset/embedded',
        );
      }
      bundleJson = exported;
      bundle = typeof bundleJson === 'string' ? JSON.parse(bundleJson) : bundleJson;
    }
    if (bundleJson && typeof audit.verifyBundle === 'function') {
      const raw = audit.verifyBundle(
        typeof bundleJson === 'string' ? bundleJson : JSON.stringify(bundleJson),
      );
      verification = typeof raw === 'string' ? JSON.parse(raw) : raw;
    }
  } catch (err) {
    error = err?.message || String(err);
  }

  return summarizeNativeAudit(bundle, verification, error);
}

/**
 * Inspect native Rust kernel audit state asynchronously (supports `@stateset/embedded`).
 * @param {object|null|undefined} commerce
 * @param {object|null|undefined} [kernelAuditVerifier] - Optional KernelAudit static class with verifyBundle()
 * @returns {Promise<object|null>}
 */
async function inspectNativeKernelAuditAsync(commerce, kernelAuditVerifier = null) {
  const audit = commerce?.kernelAudit;
  if (!audit) return null;

  let bundleJson = null;
  let bundle = null;
  let verification = null;
  let error = null;

  try {
    if (typeof audit.exportBundle === 'function') {
      bundleJson = await audit.exportBundle();
      bundle = typeof bundleJson === 'string' ? JSON.parse(bundleJson) : bundleJson;
    }
    const serialized = typeof bundleJson === 'string' ? bundleJson : JSON.stringify(bundleJson);
    if (bundleJson && typeof audit.verifyBundle === 'function') {
      const raw = await audit.verifyBundle(serialized);
      verification = typeof raw === 'string' ? JSON.parse(raw) : raw;
    } else if (bundleJson && typeof kernelAuditVerifier?.verifyBundle === 'function') {
      const raw = await kernelAuditVerifier.verifyBundle(serialized);
      verification = typeof raw === 'string' ? JSON.parse(raw) : raw;
    } else if (typeof audit.verifyChain === 'function') {
      const raw = await audit.verifyChain();
      verification = typeof raw === 'string' ? JSON.parse(raw) : raw;
    }
  } catch (err) {
    error = err?.message || String(err);
  }

  return summarizeNativeAudit(bundle, verification, error);
}

/**
 * Scan A2A tables for records requiring operator reconciliation or attention:
 *  - quarantined legacy money rows (`money_status != 'exact'`)
 *  - disputed escrows
 *  - past-due subscriptions
 */
function inspectA2ARecoveryItems(db, limit = 100) {
  if (!db) {
    return {
      quarantined: [],
      disputedEscrows: [],
      pastDueSubscriptions: [],
    };
  }

  const quarantined = [];
  const tables = [
    { table: 'a2a_payments', type: 'payment', action: 'reconcile_legacy_payment_money' },
    {
      table: 'a2a_payment_requests',
      type: 'payment_request',
      action: 'reconcile_legacy_document_money',
    },
    { table: 'a2a_market_quotes', type: 'quote', action: 'reconcile_legacy_document_money' },
    { table: 'a2a_split_payments', type: 'split_payment', action: 'reconcile_legacy_split_money' },
    { table: 'a2a_escrows', type: 'escrow', action: 'reconcile_legacy_escrow_money' },
    {
      table: 'a2a_subscriptions',
      type: 'subscription',
      action: 'reconcile_legacy_subscription_money',
    },
  ];

  for (const { table, type, action } of tables) {
    const rows = safeQueryAll(
      db,
      `SELECT id, asset, money_status, updated_at FROM ${table}
       WHERE money_status IS NOT NULL AND money_status != 'exact'
       ORDER BY updated_at DESC LIMIT ?`,
      [limit],
    );
    for (const row of rows) {
      quarantined.push({
        recordType: type,
        table,
        id: row.id,
        asset: row.asset ?? null,
        moneyStatus: row.money_status,
        updatedAt: row.updated_at ?? null,
        recommendedActions: [action],
      });
    }
  }

  const disputedEscrows = safeQueryAll(
    db,
    `SELECT id, buyer_address, seller_address, amount_decimal, asset, dispute_id, disputed_at
     FROM a2a_escrows WHERE status = 'disputed' ORDER BY disputed_at DESC LIMIT ?`,
    [limit],
  ).map((row) => ({
    escrowId: row.id,
    buyerAddress: row.buyer_address,
    sellerAddress: row.seller_address,
    amountDecimal: row.amount_decimal,
    asset: row.asset,
    disputeId: row.dispute_id ?? null,
    disputedAt: row.disputed_at ?? null,
    recommendedActions: ['review_escrow_dispute'],
  }));

  const pastDueSubscriptions = safeQueryAll(
    db,
    `SELECT id, subscriber_address, provider_address, plan_name, amount_decimal, asset, past_due_since
     FROM a2a_subscriptions WHERE past_due_since IS NOT NULL AND status != 'cancelled'
     ORDER BY past_due_since ASC LIMIT ?`,
    [limit],
  ).map((row) => ({
    subscriptionId: row.id,
    subscriberAddress: row.subscriber_address,
    providerAddress: row.provider_address,
    planName: row.plan_name,
    amountDecimal: row.amount_decimal,
    asset: row.asset,
    pastDueSince: row.past_due_since,
    recommendedActions: ['retry_subscription_billing', 'cancel_past_due_subscription'],
  }));

  return { quarantined, disputedEscrows, pastDueSubscriptions };
}

/**
 * Inspect native Rust kernel economic budgets and their recent commitments
 * asynchronously (supports `@stateset/embedded`).
 * @param {object|null|undefined} commerce
 * @param {number} [limit=100]
 * @returns {Promise<object[]|null>}
 */
async function inspectNativeEconomicBudgetsAsync(commerce, limit = 100) {
  if (!commerce || typeof commerce.listEconomicBudgets !== 'function') return null;
  const rawBudgets = await commerce.listEconomicBudgets({ limit });
  const budgets = typeof rawBudgets === 'string' ? JSON.parse(rawBudgets) : rawBudgets;
  if (!Array.isArray(budgets)) return [];

  const results = [];
  for (const status of budgets) {
    const budgetId = status?.budget?.budget_id;
    let commitments = [];
    if (budgetId && typeof commerce.listEconomicBudgetCommitments === 'function') {
      const rawCommitments = await commerce.listEconomicBudgetCommitments(budgetId, 25);
      const parsed =
        typeof rawCommitments === 'string' ? JSON.parse(rawCommitments) : rawCommitments;
      if (Array.isArray(parsed)) commitments = parsed;
    }
    const limitStr = String(status?.budget?.limit?.amount ?? '0');
    const committedStr = String(status?.committed?.amount ?? '0');
    const availableStr = String(status?.available?.amount ?? '0');
    const limitPositive = compareDecimals(limitStr, '0') > 0;
    const availablePositive = compareDecimals(availableStr, '0') > 0;
    const limitNum = Number(limitStr);
    const committedNum = Number(committedStr);
    const utilizationPct =
      limitPositive && Number.isFinite(limitNum) && limitNum > 0
        ? Math.min(100, Math.round((committedNum / limitNum) * 10000) / 100)
        : 0;
    const ninetyPctLimit = limitPositive ? multiplyDecimals(limitStr, '0.90') : '0';
    const expired =
      status?.budget?.expires_at && Number.isFinite(Date.parse(status.budget.expires_at))
        ? Date.parse(status.budget.expires_at) <= Date.now()
        : false;
    results.push({
      budgetId,
      principalId: status?.budget?.principal_id ?? null,
      tenantId: status?.budget?.tenant_id ?? null,
      storeId: status?.budget?.store_id ?? null,
      currency: status?.budget?.limit?.currency ?? null,
      limit: limitStr,
      committed: committedStr,
      available: availableStr,
      utilizationPct,
      exhausted: limitPositive && !availablePositive,
      nearLimit:
        limitPositive && availablePositive && compareDecimals(committedStr, ninetyPctLimit) >= 0,
      expired,
      validFrom: status?.budget?.valid_from ?? null,
      expiresAt: status?.budget?.expires_at ?? null,
      commitments,
    });
  }
  return results;
}

/**
 * Produce one unified operator recovery snapshot spanning:
 *  - Native Rust `KernelAudit` verification
 *  - Shared `SqliteBudgetStore` & `PaymentAuthority` operations & aging alerts
 *  - Quarantined A2A exact-money rows, disputed escrows, and past-due subscriptions
 *
 * @param {object} options
 * @param {import('../store.js').A2AStore} [options.a2aStore]
 * @param {object} [options.commerce] - Native `@stateset/embedded` Commerce instance
 * @param {number} [options.maxHoldAgeMs=900000]
 * @param {boolean} [options.includeSettled=false]
 * @param {number} [options.limit=100]
 * @returns {object}
 */
export function inspectUnifiedOperations({
  a2aStore = null,
  commerce = null,
  maxHoldAgeMs = 15 * 60 * 1000,
  includeSettled = false,
  limit = 100,
} = {}) {
  if (a2aStore && typeof a2aStore.init === 'function') {
    a2aStore.init();
  }

  const nativeAudit = inspectNativeKernelAudit(commerce);
  return buildUnifiedReport({
    a2aStore,
    nativeAudit,
    nativeBudgets: null,
    maxHoldAgeMs,
    includeSettled,
    limit,
  });
}

/**
 * Async variant of `inspectUnifiedOperations` supporting `@stateset/embedded`
 * async `commerce.kernelAudit` and native `EconomicBudget` inspection handles
 * alongside SQLite A2A & Budget stores.
 */
export async function inspectUnifiedOperationsAsync({
  a2aStore = null,
  commerce = null,
  kernelAuditVerifier = null,
  maxHoldAgeMs = 15 * 60 * 1000,
  includeSettled = false,
  limit = 100,
} = {}) {
  if (a2aStore && typeof a2aStore.init === 'function') {
    a2aStore.init();
  }
  const [nativeAudit, nativeBudgets] = await Promise.all([
    inspectNativeKernelAuditAsync(commerce, kernelAuditVerifier),
    inspectNativeEconomicBudgetsAsync(commerce, limit),
  ]);
  return buildUnifiedReport({
    a2aStore,
    nativeAudit,
    nativeBudgets,
    maxHoldAgeMs,
    includeSettled,
    limit,
  });
}

function buildUnifiedReport({
  a2aStore,
  nativeAudit,
  nativeBudgets,
  maxHoldAgeMs,
  includeSettled,
  limit,
}) {
  const authority = a2aStore?.paymentAuthority || null;
  const evaluatedAt = new Date(authority?.clock ? authority.clock() : Date.now()).toISOString();

  const operations = authority
    ? authority.inspectOperations({ includeSettled, maxHoldAgeMs, limit })
    : [];
  const authorityAlerts = authority ? authority.alerts({ maxHoldAgeMs, limit }).alerts : [];
  const budgetSummary = authority ? authority.summary() : null;
  let tokenBudgetAudit = null;
  let unifiedLedger = null;
  if (authority?.budgets && typeof authority.budgets.unifiedLedger === 'function') {
    unifiedLedger = authority.budgets.unifiedLedger(authority.scope, nativeBudgets || []);
    tokenBudgetAudit = unifiedLedger.auditChain;
  }

  const { quarantined, disputedEscrows, pastDueSubscriptions } = inspectA2ARecoveryItems(
    a2aStore?.db || null,
    limit,
  );

  const alerts = [...authorityAlerts];

  if (nativeAudit && !nativeAudit.valid) {
    alerts.push({
      type: 'native_audit_chain_invalid',
      severity: 'critical',
      receiptCount: nativeAudit.receiptCount,
      error: nativeAudit.error || 'Kernel audit bundle verification failed',
      recommendedActions: ['halt_autonomous_writes', 'inspect_native_audit_bundle'],
    });
  }

  if (tokenBudgetAudit && !tokenBudgetAudit.valid) {
    alerts.push({
      type: 'token_budget_audit_invalid',
      severity: 'critical',
      receiptCount: tokenBudgetAudit.entries,
      firstTamperedSequence: tokenBudgetAudit.firstTamperedSequence,
      error: tokenBudgetAudit.error || 'Token budget audit chain verification failed',
      recommendedActions: ['halt_autonomous_writes', 'inspect_token_budget_audit_bundle'],
    });
  }

  for (const q of quarantined) {
    alerts.push({
      type: 'money_reconciliation_required',
      severity: 'high',
      recordType: q.recordType,
      recordId: q.id,
      asset: q.asset,
      recommendedActions: q.recommendedActions,
    });
  }

  for (const d of disputedEscrows) {
    alerts.push({
      type: 'escrow_disputed',
      severity: 'medium',
      escrowId: d.escrowId,
      disputeId: d.disputeId,
      amountDecimal: d.amountDecimal,
      asset: d.asset,
      recommendedActions: d.recommendedActions,
    });
  }

  for (const s of pastDueSubscriptions) {
    alerts.push({
      type: 'subscription_past_due',
      severity: 'medium',
      subscriptionId: s.subscriptionId,
      amountDecimal: s.amountDecimal,
      asset: s.asset,
      pastDueSince: s.pastDueSince,
      recommendedActions: s.recommendedActions,
    });
  }

  for (const b of nativeBudgets || []) {
    if (b.exhausted) {
      alerts.push({
        type: 'native_budget_exhausted',
        severity: 'high',
        budgetId: b.budgetId,
        principalId: b.principalId,
        currency: b.currency,
        committed: b.committed,
        limit: b.limit,
        recommendedActions: ['provision_replacement_budget', 'review_budget_commitments'],
      });
    } else if (b.nearLimit) {
      alerts.push({
        type: 'native_budget_near_limit',
        severity: 'medium',
        budgetId: b.budgetId,
        principalId: b.principalId,
        currency: b.currency,
        utilizationPct: b.utilizationPct,
        available: b.available,
        recommendedActions: ['monitor_budget_utilization'],
      });
    }
    if (b.expired) {
      alerts.push({
        type: 'native_budget_expired',
        severity: 'low',
        budgetId: b.budgetId,
        principalId: b.principalId,
        expiresAt: b.expiresAt,
        recommendedActions: ['provision_replacement_budget'],
      });
    }
  }

  return {
    evaluatedAt,
    healthy: alerts.length === 0,
    alertCount: alerts.length,
    alerts,
    nativeAudit,
    nativeBudgets,
    tokenBudgetAudit,
    unifiedLedger,
    budgetSummary,
    operations,
    quarantinedRecords: quarantined,
    disputedEscrows,
    pastDueSubscriptions,
  };
}
