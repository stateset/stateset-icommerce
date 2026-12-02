import { createRequire } from 'node:module';
import { canonicalJson } from '@stateset/embedded/canonical-json';
import { paymentRequestFingerprint } from '../payment-money.js';
import { getKnownAssetDecimals } from '../assets.js';

const key = (symbol, network) => JSON.stringify([symbol.toUpperCase(), network.toLowerCase()]);
const require = createRequire(import.meta.url);

function budgetApi() {
  try {
    // Optional until explicitly configured: older published native packages
    // must still be able to start the CLI and use the core commerce surface.
    return require('@stateset/embedded/economic-budget');
  } catch (error) {
    if (['ERR_PACKAGE_PATH_NOT_EXPORTED', 'MODULE_NOT_FOUND'].includes(error.code)) {
      throw new Error(
        'Payment authority requires @stateset/embedded with the economic-budget entrypoint',
        { cause: error },
      );
    }
    throw error;
  }
}

/** Constructed only from host configuration. No authority or budget identifier
 * is taken from a payment argument, runtime strategy, or model tool input. */
export class PaymentAuthority {
  constructor(db, configuration) {
    const { SqliteBudgetStore, budgetScope, budgetUnits, requireBudgetText } = budgetApi();
    this.units = budgetUnits;
    const { authorize, clock = Date.now, ...options } = configuration;
    if (typeof authorize !== 'function' || typeof clock !== 'function')
      throw new Error('operator payment authorizer and clock must be functions');
    this.options = structuredClone(options);
    this.authorize = authorize;
    this.clock = clock;
    const { identity, policyVersion, walletAddress, capabilities, bindings } = this.options;
    this.scope = budgetScope(identity);
    requireBudgetText(identity.agentId, 'agentId');
    requireBudgetText(policyVersion, 'policyVersion');
    requireBudgetText(walletAddress, 'walletAddress');
    if (!Array.isArray(capabilities) || !capabilities.includes('a2a.pay'))
      throw new Error('operator must grant a2a.pay');
    if (!Array.isArray(bindings) || !bindings.length)
      throw new Error('operator asset bindings are required');
    this.bindings = new Map();
    for (const binding of bindings) {
      for (const field of ['symbol', 'network', 'asset', 'payer'])
        requireBudgetText(binding[field], field);
      binding.symbol = binding.symbol.toUpperCase();
      binding.network = binding.network.toLowerCase();
      if (binding.decimals !== getKnownAssetDecimals(binding.symbol))
        throw new Error('asset binding precision is unsupported by this A2A path');
      if (
        !Array.isArray(binding.budgetIds) ||
        !binding.budgetIds.length ||
        new Set(binding.budgetIds).size !== binding.budgetIds.length
      )
        throw new Error('operator budget bindings must be nonempty and unique');
      for (const id of binding.budgetIds) requireBudgetText(id, 'budgetId');
      if (binding.maxAmount !== undefined) budgetUnits(binding.maxAmount);
      const rail = key(binding.symbol, binding.network);
      if (this.bindings.has(rail)) throw new Error('duplicate operator asset binding');
      this.bindings.set(rail, binding);
    }
    this.db = db;
    this.budgets = new SqliteBudgetStore(db);
    db.exec(`CREATE TABLE IF NOT EXISTS _stateset_a2a_payment_authorizations (
      payment_id TEXT PRIMARY KEY, scope TEXT NOT NULL, data TEXT NOT NULL, created_at TEXT NOT NULL
    );
    CREATE TRIGGER IF NOT EXISTS _stateset_a2a_authorizations_no_update BEFORE UPDATE ON _stateset_a2a_payment_authorizations
      BEGIN SELECT RAISE(ABORT, 'Payment authorization is immutable'); END;
    CREATE TRIGGER IF NOT EXISTS _stateset_a2a_authorizations_no_delete BEFORE DELETE ON _stateset_a2a_payment_authorizations
      BEGIN SELECT RAISE(ABORT, 'Payment authorization is immutable'); END;`);
  }

  #decision(payment) {
    const { identity, walletAddress, policyVersion, allowApply } = this.options;
    if (allowApply !== true) throw new Error('Payment authority apply is disabled');
    if (typeof payment.idempotency_key !== 'string' || !payment.idempotency_key.trim())
      throw new Error('Governed payments require a stable idempotency key');
    if (payment.sender_address !== walletAddress || payment.sender_agent_id !== identity.agentId)
      throw new Error('Payment identity does not match operator authority');
    const binding = this.bindings.get(key(payment.asset, payment.network));
    if (!binding || payment.asset_decimals !== binding.decimals)
      throw new Error('Payment requires a configured asset and precision');
    if (
      binding.maxAmount !== undefined &&
      this.units(payment.amount_decimal) > this.units(binding.maxAmount)
    )
      throw new Error('Payment exceeds operator per-transaction limit');
    const decision = this.authorize(structuredClone({ payment, identity, policyVersion, binding }));
    if (decision?.then) {
      Promise.resolve(decision).catch(() => {});
      throw new Error('Payment authorizer must return a synchronous decision');
    }
    if (decision?.allowed !== true) throw new Error('Payment is not authorized');
    return {
      identity,
      walletAddress,
      policyVersion,
      binding,
      decision,
      scope: this.scope,
      fingerprint: paymentRequestFingerprint(payment),
    };
  }

  context(id) {
    const row = this.db
      .prepare('SELECT data FROM _stateset_a2a_payment_authorizations WHERE payment_id=?')
      .get(id);
    return row ? JSON.parse(row.data) : null;
  }

  summary() {
    return {
      scope: this.scope,
      identity: structuredClone(this.options.identity),
      policyVersion: this.options.policyVersion,
      bindings: [...this.bindings.values()].map((binding) => ({
        ...structuredClone(binding),
        budgets: binding.budgetIds.map((id) => this.budgets.budget(this.scope, id)),
      })),
    };
  }

  reserve(payment) {
    const authorization = this.#decision(payment);
    if (payment.status && payment.status !== 'pending')
      throw new Error('Authorized payments must start pending');
    for (const budgetId of authorization.binding.budgetIds) {
      this.budgets.reserve(
        {
          scope: this.scope,
          operationId: `a2a:${payment.id}`,
          budgetId,
          agentId: authorization.identity.agentId,
          fingerprint: authorization.fingerprint,
          amount: payment.amount_decimal,
          asset: authorization.binding.asset,
        },
        this.clock(),
      );
    }
    this.db
      .prepare(
        'INSERT INTO _stateset_a2a_payment_authorizations(payment_id,scope,data,created_at) VALUES(?,?,?,?)',
      )
      .run(
        payment.id,
        this.scope,
        canonicalJson(authorization),
        new Date(this.clock()).toISOString(),
      );
    return authorization;
  }

  verify(payment, { dispatch = false } = {}) {
    const current = this.#decision(payment);
    const original = this.context(payment.id);
    if (!original) throw new Error('Legacy payment requires authority reconciliation');
    for (const field of [
      'identity',
      'walletAddress',
      'policyVersion',
      'binding',
      'scope',
      'fingerprint',
    ]) {
      if (canonicalJson(current[field]) !== canonicalJson(original[field]))
        throw new Error('Payment authority changed; reconciliation required');
    }
    for (const budgetId of original.binding.budgetIds) {
      const hold = this.budgets.reservation(this.scope, `a2a:${payment.id}`, budgetId);
      if (
        !hold ||
        hold.fingerprint !== original.fingerprint ||
        hold.asset !== original.binding.asset ||
        this.units(hold.amount) !== this.units(payment.amount_decimal)
      )
        throw new Error('Payment budget reservation does not match');
      if (dispatch) {
        const budget = this.budgets.budget(this.scope, budgetId);
        if (hold.state !== 'reserved' || Date.parse(budget.expiresAt) <= this.clock())
          throw new Error('Payment budget reservation is unavailable or expired');
      }
    }
    return original;
  }

  dispatched(payment) {
    const authorization = this.context(payment.id);
    for (const budgetId of authorization.binding.budgetIds) {
      this.budgets.recordEvent(
        this.scope,
        `a2a:${payment.id}`,
        budgetId,
        'dispatch',
        { paymentId: payment.id, authorization },
        this.clock(),
      );
    }
  }

  outcome(payment, next) {
    // Reconciliation must remain possible after policy revocation/expiry. It
    // may account for the existing effect, but cannot issue a new transfer.
    if (this.options.allowApply !== true) throw new Error('Payment authority apply is disabled');
    const authorization = this.context(payment.id);
    if (
      !authorization ||
      authorization.scope !== this.scope ||
      authorization.identity.agentId !== this.options.identity.agentId ||
      paymentRequestFingerprint(payment) !== authorization.fingerprint
    )
      throw new Error('Payment outcome belongs to another authority or request');
    const status = next.status;
    if (['completed', 'failed'].includes(payment.status) && status !== payment.status)
      throw new Error('A finalized payment outcome cannot be changed');
    const metadata = next.metadata ? JSON.parse(next.metadata) : {};
    if (
      status === 'completed' &&
      ((!next.tx_hash && metadata.simulated !== true) ||
        (metadata.simulated === true && this.options.allowSimulation !== true))
    )
      throw new Error('Payment completion requires permitted settlement evidence');
    for (const budgetId of authorization.binding.budgetIds) {
      const evidence = {
        paymentId: payment.id,
        previousStatus: payment.status,
        status,
        intentId: next.intent_id,
        transactionId: next.tx_hash,
        metadata,
      };
      this.budgets.recordEvent(
        this.scope,
        `a2a:${payment.id}`,
        budgetId,
        'outcome',
        evidence,
        this.clock(),
      );
      if (['completed', 'failed'].includes(status))
        this.budgets.finalize(
          this.scope,
          `a2a:${payment.id}`,
          budgetId,
          status === 'completed' ? 'capture' : 'release',
          {
            paymentId: payment.id,
            previousStatus: payment.status,
            status,
            intentId: next.intent_id,
            transactionId: next.tx_hash,
            metadata,
          },
          this.clock(),
        );
    }
  }

  inspectOperations({ includeSettled = true, maxHoldAgeMs = 15 * 60 * 1000, limit = 100 } = {}) {
    if (!Number.isFinite(maxHoldAgeMs) || maxHoldAgeMs < 0)
      throw new Error('maxHoldAgeMs must be a nonnegative finite number');
    if (!Number.isSafeInteger(limit) || limit < 1 || limit > 1000)
      throw new Error('invalid inspection limit');
    const now = this.clock();
    const hasPaymentsTable = Boolean(
      this.db
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='a2a_payments'")
        .get(),
    );
    const authRows = this.db
      .prepare(
        `SELECT payment_id, data, created_at FROM _stateset_a2a_payment_authorizations
      WHERE scope=? ORDER BY created_at DESC, payment_id DESC`,
      )
      .all(this.scope);
    const paymentStmt = hasPaymentsTable
      ? this.db.prepare('SELECT * FROM a2a_payments WHERE id=?')
      : null;
    const operations = [];
    for (const row of authRows) {
      const authorization = JSON.parse(row.data);
      const operationId = `a2a:${row.payment_id}`;
      const ledger = this.budgets.inspectOperation(this.scope, operationId, { now });
      const payment = paymentStmt ? (paymentStmt.get(row.payment_id) ?? null) : null;
      const status = payment?.status ?? (ledger?.status === 'settled' ? 'completed' : 'unknown');
      const isSettled =
        ['completed', 'failed'].includes(status) && ledger?.status !== 'active_hold';
      if (!includeSettled && isSettled) continue;
      const activeHolds = (ledger?.holds ?? []).filter((hold) => hold.state === 'reserved');
      const maxAgeMs = activeHolds.reduce((max, hold) => Math.max(max, hold.ageMs), 0);
      const aging = activeHolds.some((hold) => hold.ageMs >= maxHoldAgeMs);
      const unresolved =
        !['completed', 'failed'].includes(status) ||
        activeHolds.length > 0 ||
        Boolean(payment?.reconciliation_required);
      const recommendedActions = [];
      if (payment?.reconciliation_required) recommendedActions.push('reconcile_legacy_or_mismatch');
      if (unresolved && status !== 'completed' && status !== 'failed')
        recommendedActions.push('reconcile_provider_outcome');
      if (aging) recommendedActions.push('inspect_aging_hold');
      if (!recommendedActions.length) recommendedActions.push('none');
      operations.push({
        paymentId: row.payment_id,
        operationId,
        createdAt: row.created_at,
        principal: structuredClone(authorization.identity),
        policyVersion: authorization.policyVersion,
        requestFingerprint: authorization.fingerprint,
        binding: structuredClone(authorization.binding),
        paymentStatus: status,
        settlementEvidence: payment
          ? {
              intentId: payment.intent_id ?? null,
              txHash: payment.tx_hash ?? null,
              amountDecimal: payment.amount_decimal ?? null,
              asset: payment.asset ?? null,
              network: payment.network ?? null,
            }
          : null,
        budgetStatus: ledger?.status ?? 'unknown',
        holds: ledger?.holds ?? [],
        receipts: ledger?.receipts ?? [],
        unresolved,
        aging,
        maxHoldAgeMs: maxAgeMs,
        recommendedActions,
      });
      if (operations.length >= limit) break;
    }
    return operations;
  }

  alerts({ maxHoldAgeMs = 15 * 60 * 1000, limit = 100 } = {}) {
    const now = this.clock();
    const operations = this.inspectOperations({ includeSettled: false, maxHoldAgeMs, limit });
    const alerts = [];
    for (const op of operations) {
      if (op.aging) {
        alerts.push({
          type: 'aging_budget_hold',
          severity: 'high',
          operationId: op.operationId,
          paymentId: op.paymentId,
          principal: op.principal,
          ageMs: op.maxHoldAgeMs,
          activeHoldCount: op.holds.filter((hold) => hold.state === 'reserved').length,
          recommendedActions: op.recommendedActions,
        });
      }
      if (op.unresolved) {
        alerts.push({
          type: 'unresolved_payment',
          severity: op.aging ? 'high' : 'medium',
          operationId: op.operationId,
          paymentId: op.paymentId,
          principal: op.principal,
          paymentStatus: op.paymentStatus,
          budgetStatus: op.budgetStatus,
          recommendedActions: op.recommendedActions,
        });
      }
    }
    const knownOps = new Set(operations.map((op) => op.operationId));
    for (const hold of this.budgets.agingHolds(this.scope, {
      maxAgeMs: maxHoldAgeMs,
      now,
      limit,
    })) {
      if (knownOps.has(hold.operationId)) continue;
      alerts.push({
        type: 'aging_budget_hold',
        severity: 'high',
        operationId: hold.operationId,
        budgetId: hold.budgetId,
        amount: hold.amount,
        asset: hold.asset,
        ageMs: hold.ageMs,
        recommendedActions: ['inspect_aging_hold'],
      });
    }
    return {
      scope: this.scope,
      evaluatedAt: new Date(now).toISOString(),
      maxHoldAgeMs,
      alertCount: alerts.length,
      alerts,
    };
  }
}
