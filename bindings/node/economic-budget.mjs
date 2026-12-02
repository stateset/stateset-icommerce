/** Shared durable accounting for operator-owned purchase and transfer budgets.
 * All amounts are exact decimal strings. Reservation, outcome and receipt must
 * commit in the same SQLite transaction as the caller's operation record.
 */
import { createHash, randomUUID } from 'node:crypto';
import { canonicalJson } from './canonical-json.mjs';

const SCALE = 10n ** 18n;
export function budgetUnits(value) {
  if (typeof value !== 'string' || !/^(0|[1-9]\d{0,19})(\.\d{1,18})?$/.test(value)) {
    throw new Error('amount must be an exact nonnegative decimal string (up to 18 places)');
  }
  const [whole, fraction = ''] = value.split('.');
  return BigInt(whole) * SCALE + BigInt(fraction.padEnd(18, '0'));
}
export function budgetDecimal(value) {
  if (value < 0n) throw new Error('corrupt budget: negative balance');
  const fraction = (value % SCALE).toString().padStart(18, '0').replace(/0+$/, '');
  return `${value / SCALE}${fraction ? `.${fraction}` : ''}`;
}
export function requireBudgetText(value, name) {
  if (typeof value !== 'string' || !value.trim() || value.length > 512) {
    throw new Error(`${name} must be a nonempty string of at most 512 characters`);
  }
  return value;
}
export const budgetDigest = (value) =>
  createHash('sha256').update(canonicalJson(value)).digest('hex');
export function budgetScope(identity) {
  return budgetDigest(
    ['principalId', 'tenantId', 'storeId'].map((field) =>
      requireBudgetText(identity[field], field),
    ),
  );
}

export class SqliteBudgetStore {
  constructor(db) {
    if (typeof db?.transaction !== 'function' || typeof db?.prepare !== 'function') {
      throw new Error('a better-sqlite3-compatible database is required');
    }
    this.db = db;
    db.exec(`
      CREATE TABLE IF NOT EXISTS _stateset_purchase_budgets (
        scope TEXT NOT NULL, id TEXT NOT NULL, definition TEXT NOT NULL,
        reserved TEXT NOT NULL DEFAULT '0', spent TEXT NOT NULL DEFAULT '0',
        PRIMARY KEY(scope, id)
      );
      CREATE TABLE IF NOT EXISTS _stateset_budget_reservations (
        scope TEXT NOT NULL, operation_id TEXT NOT NULL, budget_id TEXT NOT NULL,
        request TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('reserved','spent','released')),
        amount TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
        PRIMARY KEY(scope, operation_id, budget_id)
      );
      CREATE INDEX IF NOT EXISTS _stateset_budget_reservations_balance
        ON _stateset_budget_reservations(scope,budget_id,state);
      CREATE TABLE IF NOT EXISTS _stateset_budget_receipts (
        sequence INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE,
        scope TEXT NOT NULL, budget_id TEXT NOT NULL, operation_id TEXT,
        action TEXT NOT NULL, data TEXT NOT NULL, created_at TEXT NOT NULL
      );
      CREATE TRIGGER IF NOT EXISTS _stateset_budget_receipts_no_update
        BEFORE UPDATE ON _stateset_budget_receipts BEGIN SELECT RAISE(ABORT, 'Budget receipts are immutable'); END;
      CREATE TRIGGER IF NOT EXISTS _stateset_budget_receipts_no_delete
        BEFORE DELETE ON _stateset_budget_receipts BEGIN SELECT RAISE(ABORT, 'Budget receipts are immutable'); END;
      CREATE TABLE IF NOT EXISTS _stateset_budget_receipt_chain (
        sequence INTEGER PRIMARY KEY,
        receipt_id TEXT NOT NULL UNIQUE,
        scope TEXT NOT NULL,
        budget_id TEXT NOT NULL,
        operation_id TEXT,
        action TEXT NOT NULL,
        data_hash TEXT NOT NULL,
        prev_hash TEXT NOT NULL,
        entry_hash TEXT NOT NULL,
        created_at TEXT NOT NULL
      );
      CREATE INDEX IF NOT EXISTS _stateset_budget_receipt_chain_scope
        ON _stateset_budget_receipt_chain(scope, sequence);
      CREATE TRIGGER IF NOT EXISTS _stateset_budget_receipt_chain_no_update
        BEFORE UPDATE ON _stateset_budget_receipt_chain BEGIN SELECT RAISE(ABORT, 'Budget receipt chain is immutable'); END;
      CREATE TRIGGER IF NOT EXISTS _stateset_budget_receipt_chain_no_delete
        BEFORE DELETE ON _stateset_budget_receipt_chain BEGIN SELECT RAISE(ABORT, 'Budget receipt chain is immutable'); END;
    `);
    this.#backfillReceiptChain();
    this.#importPurchases();
  }

  static #computeChainEntryHash({
    sequence,
    receiptId,
    scope,
    budgetId,
    operationId,
    action,
    dataHash,
    prevHash,
    createdAt,
  }) {
    return budgetDigest({
      sequence,
      receipt_id: receiptId,
      scope,
      budget_id: budgetId,
      operation_id: operationId ?? null,
      action,
      data_hash: dataHash,
      prev_hash: prevHash,
      created_at: createdAt,
    });
  }

  #appendChainEntry({
    sequence,
    receiptId,
    scope,
    budgetId,
    operationId,
    action,
    dataText,
    createdAt,
  }) {
    const prev = this.db
      .prepare(
        `SELECT entry_hash FROM _stateset_budget_receipt_chain
         WHERE scope=? AND sequence<? ORDER BY sequence DESC LIMIT 1`,
      )
      .get(scope, sequence);
    const prevHash = prev ? prev.entry_hash : 'GENESIS';
    const dataHash = createHash('sha256').update(dataText).digest('hex');
    const entryHash = SqliteBudgetStore.#computeChainEntryHash({
      sequence,
      receiptId,
      scope,
      budgetId,
      operationId: operationId ?? null,
      action,
      dataHash,
      prevHash,
      createdAt,
    });
    this.db
      .prepare(
        `INSERT INTO _stateset_budget_receipt_chain
          (sequence, receipt_id, scope, budget_id, operation_id, action, data_hash, prev_hash, entry_hash, created_at)
         VALUES (?,?,?,?,?,?,?,?,?,?)`,
      )
      .run(
        sequence,
        receiptId,
        scope,
        budgetId,
        operationId ?? null,
        action,
        dataHash,
        prevHash,
        entryHash,
        createdAt,
      );
    return { prevHash, dataHash, entryHash };
  }

  #backfillReceiptChain() {
    const missing = this.db
      .prepare(
        `SELECT r.sequence, r.id, r.scope, r.budget_id, r.operation_id, r.action, r.data, r.created_at
         FROM _stateset_budget_receipts r
         LEFT JOIN _stateset_budget_receipt_chain c ON c.sequence = r.sequence
         WHERE c.sequence IS NULL
         ORDER BY r.sequence ASC`,
      )
      .all();
    if (!missing.length) return;
    this.db
      .transaction(() => {
        for (const row of missing) {
          this.#appendChainEntry({
            sequence: row.sequence,
            receiptId: row.id,
            scope: row.scope,
            budgetId: row.budget_id,
            operationId: row.operation_id,
            action: row.action,
            dataText: row.data,
            createdAt: row.created_at,
          });
        }
      })
      .immediate();
  }

  #receipt(scope, budgetId, operationId, action, data, now) {
    const id = randomUUID();
    const dataText = canonicalJson(data);
    const createdAt = new Date(now).toISOString();
    const result = this.db
      .prepare(
        `INSERT INTO _stateset_budget_receipts
      (id,scope,budget_id,operation_id,action,data,created_at) VALUES (?,?,?,?,?,?,?)`,
      )
      .run(id, scope, budgetId, operationId, action, dataText, createdAt);
    const sequence = Number(result.lastInsertRowid);
    this.#appendChainEntry({
      sequence,
      receiptId: id,
      scope,
      budgetId,
      operationId,
      action,
      dataText,
      createdAt,
    });
    return id;
  }

  #importPurchases() {
    if (
      !this.db
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='_stateset_purchases'")
        .get()
    )
      return;
    this.db
      .transaction(() => {
        const rows = this.db
          .prepare(
            `SELECT p.data FROM _stateset_purchases p
        WHERE NOT EXISTS (SELECT 1 FROM _stateset_budget_reservations r
          WHERE r.scope=p.scope AND r.operation_id='purchase:'||p.id)`,
          )
          .all();
        for (const { data } of rows) {
          const op = JSON.parse(data);
          const request = this.#request({
            scope: op.scope,
            operationId: `purchase:${op.id}`,
            budgetId: op.request.budgetId,
            agentId: op.agent,
            fingerprint: op.fingerprint,
            amount: op.quote.amount,
            asset: op.quote.asset,
          });
          if (!['reserved', 'spent', 'released'].includes(op.budgetState))
            throw new Error('invalid legacy purchase budget state');
          const at = op.createdAt;
          if (!Number.isFinite(Date.parse(at)))
            throw new Error('invalid legacy purchase timestamp');
          this.db
            .prepare(
              `INSERT INTO _stateset_budget_reservations
          (scope,operation_id,budget_id,request,state,amount,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?)`,
            )
            .run(
              request.scope,
              request.operationId,
              request.budgetId,
              canonicalJson(request),
              op.budgetState,
              request.amount,
              at,
              at,
            );
          this.#receipt(
            op.scope,
            op.request.budgetId,
            request.operationId,
            'import',
            { originalOperation: data, state: op.budgetState },
            Date.now(),
          );
        }
        // Never reset an unexplained balance. Missing or corrupted historical
        // evidence requires reconciliation before this ledger can be used.
        for (const row of this.db.prepare('SELECT scope,id FROM _stateset_purchase_budgets').all())
          this.budget(row.scope, row.id);
      })
      .immediate();
  }

  #request(input) {
    const request = {};
    for (const field of ['scope', 'operationId', 'budgetId', 'agentId', 'fingerprint', 'asset'])
      request[field] = requireBudgetText(input[field], field);
    request.amount = budgetDecimal(budgetUnits(input.amount));
    return request;
  }

  provisionBudget(scope, definition, now = Date.now()) {
    requireBudgetText(scope, 'scope');
    const { id, asset, expiresAt } = definition;
    requireBudgetText(id, 'budget id');
    requireBudgetText(asset, 'asset');
    const limit = budgetDecimal(budgetUnits(definition.limit));
    if (!Number.isFinite(Date.parse(expiresAt))) throw new Error('invalid budget expiry');
    const encoded = canonicalJson({ id, asset, limit, expiresAt });
    return this.db
      .transaction(() => {
        const old = this.db
          .prepare('SELECT definition FROM _stateset_purchase_budgets WHERE scope=? AND id=?')
          .get(scope, id);
        if (old && old.definition !== encoded) throw new Error('budget definition is immutable');
        if (!old) {
          this.db
            .prepare('INSERT INTO _stateset_purchase_budgets(scope,id,definition) VALUES(?,?,?)')
            .run(scope, id, encoded);
          this.#receipt(scope, id, null, 'provision', JSON.parse(encoded), now);
        }
        return this.budget(scope, id);
      })
      .immediate();
  }

  budget(scope, id) {
    return this.db
      .transaction(() => {
        const row = this.db
          .prepare('SELECT * FROM _stateset_purchase_budgets WHERE scope=? AND id=?')
          .get(scope, id);
        if (!row) throw new Error('budget not found');
        const definition = JSON.parse(row.definition);
        let reserved = 0n;
        let spent = 0n;
        for (const hold of this.db
          .prepare(
            'SELECT amount,state FROM _stateset_budget_reservations WHERE scope=? AND budget_id=?',
          )
          .iterate(scope, id)) {
          if (hold.state === 'reserved') reserved += budgetUnits(hold.amount);
          if (hold.state === 'spent') spent += budgetUnits(hold.amount);
        }
        if (reserved !== budgetUnits(row.reserved) || spent !== budgetUnits(row.spent))
          throw new Error('budget balances require reconciliation');
        return {
          ...definition,
          reserved: row.reserved,
          spent: row.spent,
          available: budgetDecimal(budgetUnits(definition.limit) - reserved - spent),
        };
      })
      .deferred();
  }

  reservation(scope, operationId, budgetId) {
    const row = this.db
      .prepare(
        'SELECT * FROM _stateset_budget_reservations WHERE scope=? AND operation_id=? AND budget_id=?',
      )
      .get(scope, operationId, budgetId);
    return row
      ? {
          ...JSON.parse(row.request),
          state: row.state,
          createdAt: row.created_at,
          updatedAt: row.updated_at,
        }
      : null;
  }

  reserve(input, now = Date.now()) {
    const request = this.#request(input);
    const { scope, operationId, budgetId, amount, asset } = request;
    const encoded = canonicalJson(request);
    return this.db
      .transaction(() => {
        const old = this.db
          .prepare(
            'SELECT request FROM _stateset_budget_reservations WHERE scope=? AND operation_id=? AND budget_id=?',
          )
          .get(scope, operationId, budgetId);
        if (old) {
          if (old.request !== encoded) throw new Error('budget reservation idempotency conflict');
          return this.reservation(scope, operationId, budgetId);
        }
        const budget = this.budget(scope, budgetId);
        if (budget.asset !== asset || Date.parse(budget.expiresAt) <= now)
          throw new Error('budget asset mismatch or expired budget');
        if (budgetUnits(budget.available) < budgetUnits(amount)) throw new Error('budget exceeded');
        const reserved = budgetDecimal(budgetUnits(budget.reserved) + budgetUnits(amount));
        const at = new Date(now).toISOString();
        this.db
          .prepare('UPDATE _stateset_purchase_budgets SET reserved=? WHERE scope=? AND id=?')
          .run(reserved, scope, budgetId);
        this.db
          .prepare(
            `INSERT INTO _stateset_budget_reservations
        (scope,operation_id,budget_id,request,state,amount,created_at,updated_at) VALUES (?,?,?,?,'reserved',?,?,?)`,
          )
          .run(scope, operationId, budgetId, encoded, amount, at, at);
        this.#receipt(
          scope,
          budgetId,
          operationId,
          'reserve',
          { request, reserved, spent: budget.spent },
          now,
        );
        return this.reservation(scope, operationId, budgetId);
      })
      .immediate();
  }

  finalize(scope, operationId, budgetId, action, evidence, now = Date.now()) {
    if (!['capture', 'release'].includes(action)) throw new Error('invalid budget action');
    if (!evidence || typeof evidence !== 'object' || Array.isArray(evidence))
      throw new Error('budget outcome evidence is required');
    const state = action === 'capture' ? 'spent' : 'released';
    return this.db
      .transaction(() => {
        const hold = this.reservation(scope, operationId, budgetId);
        if (!hold) throw new Error('budget reservation not found');
        if (hold.state === state) return hold;
        if (hold.state !== 'reserved') throw new Error('budget reservation already finalized');
        const budget = this.budget(scope, budgetId);
        const reserved = budgetDecimal(budgetUnits(budget.reserved) - budgetUnits(hold.amount));
        const spent = budgetDecimal(
          budgetUnits(budget.spent) + (action === 'capture' ? budgetUnits(hold.amount) : 0n),
        );
        this.db
          .prepare(
            'UPDATE _stateset_purchase_budgets SET reserved=?,spent=? WHERE scope=? AND id=?',
          )
          .run(reserved, spent, scope, budgetId);
        this.db
          .prepare(
            'UPDATE _stateset_budget_reservations SET state=?,updated_at=? WHERE scope=? AND operation_id=? AND budget_id=?',
          )
          .run(state, new Date(now).toISOString(), scope, operationId, budgetId);
        this.#receipt(
          scope,
          budgetId,
          operationId,
          action,
          { request: hold, reserved, spent, evidence },
          now,
        );
        return this.reservation(scope, operationId, budgetId);
      })
      .immediate();
  }

  recordEvent(scope, operationId, budgetId, action, evidence, now = Date.now()) {
    if (!['dispatch', 'outcome'].includes(action)) throw new Error('invalid budget event');
    if (!evidence || typeof evidence !== 'object' || Array.isArray(evidence))
      throw new Error('budget event evidence is required');
    return this.db
      .transaction(() => {
        const reservation = this.reservation(scope, operationId, budgetId);
        if (!reservation) throw new Error('budget reservation not found');
        return this.#receipt(scope, budgetId, operationId, action, { reservation, evidence }, now);
      })
      .immediate();
  }

  receipts(scope, { operationId = null, after = 0, limit = 100 } = {}) {
    if (
      !Number.isSafeInteger(after) ||
      after < 0 ||
      !Number.isSafeInteger(limit) ||
      limit < 1 ||
      limit > 1000
    )
      throw new Error('invalid receipt pagination');
    return this.db
      .prepare(
        `SELECT * FROM _stateset_budget_receipts WHERE scope=? AND sequence>?
      AND (? IS NULL OR operation_id=?) ORDER BY sequence LIMIT ?`,
      )
      .all(scope, after, operationId, operationId, limit)
      .map((row) => ({ ...row, data: JSON.parse(row.data) }));
  }

  listReservations(
    scope,
    { state = null, budgetId = null, olderThanMs = null, now = Date.now(), limit = 100 } = {},
  ) {
    requireBudgetText(scope, 'scope');
    if (state !== null && !['reserved', 'spent', 'released'].includes(state))
      throw new Error('invalid reservation state filter');
    if (budgetId !== null) requireBudgetText(budgetId, 'budgetId');
    if (olderThanMs !== null && (!Number.isFinite(olderThanMs) || olderThanMs < 0))
      throw new Error('olderThanMs must be a nonnegative finite number');
    if (!Number.isSafeInteger(limit) || limit < 1 || limit > 1000)
      throw new Error('invalid reservation limit');
    const rows = this.db
      .prepare(
        `SELECT * FROM _stateset_budget_reservations
      WHERE scope=? AND (? IS NULL OR state=?) AND (? IS NULL OR budget_id=?)
      ORDER BY created_at ASC, operation_id ASC, budget_id ASC`,
      )
      .all(scope, state, state, budgetId, budgetId);
    const results = [];
    for (const row of rows) {
      const createdMs = Date.parse(row.created_at);
      const ageMs = Number.isFinite(createdMs) ? Math.max(0, now - createdMs) : 0;
      if (olderThanMs !== null && ageMs < olderThanMs) continue;
      results.push({
        ...JSON.parse(row.request),
        state: row.state,
        createdAt: row.created_at,
        updatedAt: row.updated_at,
        ageMs,
      });
      if (results.length >= limit) break;
    }
    return results;
  }

  agingHolds(scope, { maxAgeMs = 15 * 60 * 1000, now = Date.now(), limit = 100 } = {}) {
    if (!Number.isFinite(maxAgeMs) || maxAgeMs < 0)
      throw new Error('maxAgeMs must be a nonnegative finite number');
    return this.listReservations(scope, {
      state: 'reserved',
      olderThanMs: maxAgeMs,
      now,
      limit,
    });
  }

  inspectOperation(scope, operationId, { now = Date.now() } = {}) {
    requireBudgetText(scope, 'scope');
    requireBudgetText(operationId, 'operationId');
    const holds = this.db
      .prepare(
        `SELECT * FROM _stateset_budget_reservations
      WHERE scope=? AND operation_id=? ORDER BY budget_id ASC`,
      )
      .all(scope, operationId)
      .map((row) => {
        const createdMs = Date.parse(row.created_at);
        return {
          ...JSON.parse(row.request),
          state: row.state,
          createdAt: row.created_at,
          updatedAt: row.updated_at,
          ageMs: Number.isFinite(createdMs) ? Math.max(0, now - createdMs) : 0,
        };
      });
    const receipts = this.receipts(scope, { operationId, limit: 1000 });
    if (!holds.length && !receipts.length) return null;
    const states = new Set(holds.map((hold) => hold.state));
    const status =
      states.size === 0
        ? 'unknown'
        : states.size > 1
          ? 'mixed'
          : states.has('reserved')
            ? 'active_hold'
            : states.has('spent')
              ? 'settled'
              : 'released';
    const totalsByAsset = new Map();
    for (const hold of holds) {
      const entry = totalsByAsset.get(hold.asset) ?? { reserved: 0n, spent: 0n, released: 0n };
      entry[hold.state] += budgetUnits(hold.amount);
      totalsByAsset.set(hold.asset, entry);
    }
    const totals = {};
    for (const [asset, sums] of totalsByAsset.entries()) {
      totals[asset] = {
        reserved: budgetDecimal(sums.reserved),
        spent: budgetDecimal(sums.spent),
        released: budgetDecimal(sums.released),
      };
    }
    return {
      scope,
      operationId,
      status,
      holds,
      receipts,
      totalsByAsset: totals,
    };
  }

  listBudgets(scope) {
    requireBudgetText(scope, 'scope');
    const rows = this.db
      .prepare('SELECT id FROM _stateset_purchase_budgets WHERE scope=? ORDER BY id ASC')
      .all(scope);
    return rows.map(({ id }) => this.budget(scope, id));
  }

  exportAuditBundle(scope, { after = 0, limit = 1000 } = {}) {
    requireBudgetText(scope, 'scope');
    if (
      !Number.isSafeInteger(after) ||
      after < 0 ||
      !Number.isSafeInteger(limit) ||
      limit < 1 ||
      limit > 10_000
    ) {
      throw new Error('invalid audit bundle pagination');
    }
    const rows = this.db
      .prepare(
        `SELECT r.sequence, r.id, r.scope, r.budget_id, r.operation_id, r.action, r.data, r.created_at,
                c.data_hash, c.prev_hash, c.entry_hash
         FROM _stateset_budget_receipts r
         LEFT JOIN _stateset_budget_receipt_chain c ON c.sequence = r.sequence
         WHERE r.scope=? AND r.sequence>?
         ORDER BY r.sequence ASC LIMIT ?`,
      )
      .all(scope, after, limit);
    const entries = rows.map((row) => ({
      sequence: row.sequence,
      receipt_id: row.id,
      scope: row.scope,
      budget_id: row.budget_id,
      operation_id: row.operation_id ?? null,
      action: row.action,
      data: JSON.parse(row.data),
      data_hash: row.data_hash ?? null,
      prev_hash: row.prev_hash ?? null,
      entry_hash: row.entry_hash ?? null,
      created_at: row.created_at,
    }));
    const chainHead = entries.length ? entries[entries.length - 1].entry_hash : 'GENESIS';
    return {
      schemaVersion: '1.0',
      ledger: 'stateset-economic-budget',
      scope,
      exportedAt: new Date().toISOString(),
      entries,
      chainHead,
    };
  }

  static verifyAuditBundle(bundle) {
    if (!bundle || typeof bundle !== 'object' || !Array.isArray(bundle.entries)) {
      return {
        valid: false,
        entries: 0,
        chainHead: null,
        firstTamperedSequence: null,
        error: 'Audit bundle must contain an entries array',
      };
    }
    let expectedPrev = 'GENESIS';
    for (const entry of bundle.entries) {
      const seq = entry?.sequence ?? null;
      if (
        !entry ||
        typeof entry.receipt_id !== 'string' ||
        typeof entry.scope !== 'string' ||
        typeof entry.budget_id !== 'string' ||
        typeof entry.action !== 'string' ||
        typeof entry.created_at !== 'string' ||
        typeof entry.data_hash !== 'string' ||
        typeof entry.prev_hash !== 'string' ||
        typeof entry.entry_hash !== 'string'
      ) {
        return {
          valid: false,
          entries: bundle.entries.length,
          chainHead: bundle.chainHead ?? null,
          firstTamperedSequence: seq,
          error: `Audit entry at sequence ${seq} is missing required hash-chain fields`,
        };
      }
      if (bundle.scope && entry.scope !== bundle.scope) {
        return {
          valid: false,
          entries: bundle.entries.length,
          chainHead: bundle.chainHead ?? null,
          firstTamperedSequence: seq,
          error: `Audit entry at sequence ${seq} scope mismatch`,
        };
      }
      const recomputedDataHash = createHash('sha256')
        .update(canonicalJson(entry.data))
        .digest('hex');
      if (recomputedDataHash !== entry.data_hash) {
        return {
          valid: false,
          entries: bundle.entries.length,
          chainHead: bundle.chainHead ?? null,
          firstTamperedSequence: seq,
          error: `Data hash mismatch at sequence ${seq}`,
        };
      }
      if (entry.prev_hash !== expectedPrev) {
        return {
          valid: false,
          entries: bundle.entries.length,
          chainHead: bundle.chainHead ?? null,
          firstTamperedSequence: seq,
          error: `Chain prev_hash broken at sequence ${seq}`,
        };
      }
      const recomputedEntryHash = SqliteBudgetStore.#computeChainEntryHash({
        sequence: entry.sequence,
        receiptId: entry.receipt_id,
        scope: entry.scope,
        budgetId: entry.budget_id,
        operationId: entry.operation_id ?? null,
        action: entry.action,
        dataHash: entry.data_hash,
        prevHash: entry.prev_hash,
        createdAt: entry.created_at,
      });
      if (recomputedEntryHash !== entry.entry_hash) {
        return {
          valid: false,
          entries: bundle.entries.length,
          chainHead: bundle.chainHead ?? null,
          firstTamperedSequence: seq,
          error: `Entry hash mismatch at sequence ${seq}`,
        };
      }
      expectedPrev = entry.entry_hash;
    }
    if (bundle.chainHead !== undefined && bundle.chainHead !== expectedPrev) {
      return {
        valid: false,
        entries: bundle.entries.length,
        chainHead: bundle.chainHead,
        firstTamperedSequence: bundle.entries.length
          ? bundle.entries[bundle.entries.length - 1].sequence
          : null,
        error: 'Bundle chainHead does not match final entry_hash',
      };
    }
    return {
      valid: true,
      entries: bundle.entries.length,
      chainHead: expectedPrev,
      firstTamperedSequence: null,
      error: null,
    };
  }

  unifiedLedger(scope, nativeBudgets = []) {
    const tokenBudgets = this.listBudgets(scope).map((b) => ({
      ledger: 'js_token_budget',
      budgetId: b.id,
      asset: b.asset,
      limit: b.limit,
      reserved: b.reserved,
      committed: b.spent,
      available: b.available,
      expiresAt: b.expiresAt,
    }));
    const normalizedNative = (Array.isArray(nativeBudgets) ? nativeBudgets : []).map((b) => {
      const budgetObj = b?.budget ?? b;
      const limitAmt = budgetObj?.limit?.amount ?? b?.limit ?? '0';
      const committedAmt = b?.committed?.amount ?? b?.committed ?? '0';
      const availableAmt = b?.available?.amount ?? b?.available ?? '0';
      const currency = budgetObj?.limit?.currency ?? b?.currency ?? 'USD';
      return {
        ledger: 'native_rust_kernel',
        budgetId: budgetObj?.budget_id ?? b?.budgetId ?? 'unknown',
        asset: currency,
        limit: String(limitAmt),
        reserved: '0',
        committed: String(committedAmt),
        available: String(availableAmt),
        expiresAt: budgetObj?.expires_at ?? b?.expiresAt ?? null,
      };
    });

    const entries = [...normalizedNative, ...tokenBudgets];
    const accumulators = new Map();
    for (const entry of entries) {
      const current = accumulators.get(entry.asset) ?? {
        limit: 0n,
        reserved: 0n,
        committed: 0n,
        available: 0n,
        budgetCount: 0,
        ledgers: new Set(),
      };
      current.limit += budgetUnits(entry.limit);
      current.reserved += budgetUnits(entry.reserved);
      current.committed += budgetUnits(entry.committed);
      current.available += budgetUnits(entry.available);
      current.budgetCount += 1;
      current.ledgers.add(entry.ledger);
      accumulators.set(entry.asset, current);
    }

    const totalsByAsset = {};
    for (const [asset, agg] of accumulators.entries()) {
      totalsByAsset[asset] = {
        limit: budgetDecimal(agg.limit),
        reserved: budgetDecimal(agg.reserved),
        committed: budgetDecimal(agg.committed),
        available: budgetDecimal(agg.available),
        budgetCount: agg.budgetCount,
        ledgers: [...agg.ledgers].sort(),
      };
    }

    const auditBundle = this.exportAuditBundle(scope);
    const auditChain = SqliteBudgetStore.verifyAuditBundle(auditBundle);

    return {
      scope,
      entries,
      totalsByAsset,
      auditChain,
    };
  }
}
