/**
 * Shared Durable Webhook Inbox + Double-Entry GL Reconciliation Primitives
 *
 * Used by CheckoutComLiveRail and AdyenLiveRail to enforce identical accounting
 * and idempotency invariants as StripeLiveRail:
 * - Zero floating-point arithmetic (isolated bignumber.js decimals only)
 * - Atomic SQLite (`node:sqlite`) webhook inbox with payload-hash conflict detection
 * - Outbound operation idempotency key reservation + parameter conflict rejection
 * - Balanced double-entry GL journal posting keyed by deterministic RFC 4122 UUIDs
 */

import crypto from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { currencyCode, decimal, formatMoney, paymentAmount } from '../tools/providers/money.js';

export function sha256Hex(value) {
  return crypto.createHash('sha256').update(String(value), 'utf-8').digest('hex');
}

export function stableHashObject(obj) {
  const canonical = JSON.stringify(obj, (_, v) => {
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      return Object.fromEntries(
        Object.keys(v)
          .sort()
          .map((k) => [k, v[k]]),
      );
    }
    return v;
  });
  return sha256Hex(canonical);
}

/**
 * Compute a deterministic RFC 4122 UUID (v5-shaped SHA-256) for idempotent GL posting.
 *
 * @param {string} provider - e.g. 'checkout_com' | 'adyen'
 * @param {string} eventKey
 * @param {string} [accountScope='default']
 * @returns {string}
 */
export function deterministicRailEventUuid(provider, eventKey, accountScope = 'default') {
  const digest = crypto
    .createHash('sha256')
    .update(`stateset:${provider}:gl:v1:${accountScope}:${eventKey}`, 'utf-8')
    .digest();
  const bytes = Buffer.from(digest.subarray(0, 16));
  bytes[6] = (bytes[6] & 0x0f) | 0x50;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = bytes.toString('hex');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20, 32)}`;
}

export function isoDateFromTimestamp(value, fallbackDate = null) {
  if (fallbackDate && /^\d{4}-\d{2}-\d{2}$/.test(fallbackDate)) {
    return fallbackDate;
  }
  if (typeof value === 'string' && value.trim()) {
    const parsed = Date.parse(value);
    if (Number.isFinite(parsed)) {
      return new Date(parsed).toISOString().slice(0, 10);
    }
  }
  if (typeof value === 'number' && Number.isFinite(value) && value > 0) {
    const ms = value > 1e12 ? value : value * 1000;
    return new Date(ms).toISOString().slice(0, 10);
  }
  return new Date().toISOString().slice(0, 10);
}

function monthBoundsForDate(isoDate) {
  const [yStr, mStr] = isoDate.split('-');
  const year = Number.parseInt(yStr, 10);
  const month = Number.parseInt(mStr, 10);
  const lastDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const mm = String(month).padStart(2, '0');
  const dd = String(lastDay).padStart(2, '0');
  return {
    fiscalYear: year,
    periodNumber: month,
    periodName: `${year}-${mm}`,
    startDate: `${year}-${mm}-01`,
    endDate: `${year}-${mm}-${dd}`,
  };
}

const VALID_PREFIX = /^[a-z][a-z0-9_]{1,31}$/;

/**
 * Durable SQLite inbox, operation idempotency log, and dispute tracker for a payment rail.
 */
export class BaseRailStore {
  /**
   * @param {string} tablePrefix - Safe SQL identifier prefix (e.g. 'checkout_com', 'adyen')
   * @param {string|DatabaseSync} [dbOrPath=':memory:']
   */
  constructor(tablePrefix, dbOrPath = ':memory:') {
    if (!VALID_PREFIX.test(tablePrefix)) {
      throw new Error(`Invalid rail store table prefix: ${tablePrefix}`);
    }
    this.prefix = tablePrefix;
    this.inboxTable = `${tablePrefix}_webhook_inbox`;
    this.opsTable = `${tablePrefix}_operations`;
    this.disputesTable = `${tablePrefix}_disputes`;

    if (typeof dbOrPath === 'string') {
      this.db = new DatabaseSync(dbOrPath);
      this._ownsDb = true;
    } else if (
      dbOrPath &&
      typeof dbOrPath.exec === 'function' &&
      typeof dbOrPath.prepare === 'function'
    ) {
      this.db = dbOrPath;
      this._ownsDb = false;
    } else {
      throw new Error('RailStore requires a SQLite path or DatabaseSync-compatible handle');
    }
    this._initSchema();
  }

  _initSchema() {
    this.db.exec(`
      CREATE TABLE IF NOT EXISTS ${this.inboxTable} (
        event_id TEXT PRIMARY KEY,
        event_type TEXT NOT NULL,
        account_scope TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL,
        payload_hash TEXT NOT NULL,
        result_json TEXT,
        error TEXT,
        received_at TEXT NOT NULL,
        processed_at TEXT
      );

      CREATE TABLE IF NOT EXISTS ${this.opsTable} (
        idempotency_key TEXT PRIMARY KEY,
        operation TEXT NOT NULL,
        request_hash TEXT NOT NULL,
        status TEXT NOT NULL,
        external_id TEXT,
        stateset_id TEXT,
        response_json TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      );

      CREATE TABLE IF NOT EXISTS ${this.disputesTable} (
        dispute_id TEXT PRIMARY KEY,
        payment_external_id TEXT,
        stateset_payment_id TEXT,
        amount TEXT NOT NULL,
        currency TEXT NOT NULL,
        status TEXT NOT NULL,
        reason TEXT,
        evidence_due_by TEXT,
        funds_withdrawn INTEGER NOT NULL DEFAULT 0,
        funds_reinstated INTEGER NOT NULL DEFAULT 0,
        outcome TEXT,
        updated_at TEXT NOT NULL,
        raw_json TEXT
      );
    `);
  }

  close() {
    if (this._ownsDb && typeof this.db.close === 'function') {
      this.db.close();
    }
  }

  claimWebhookEvent({ eventId, eventType, accountScope = '', payloadHash }) {
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      const existing = this.db
        .prepare(`SELECT * FROM ${this.inboxTable} WHERE event_id = ?`)
        .get(eventId);
      if (existing) {
        if (existing.payload_hash !== payloadHash) {
          throw new Error(
            `${this.prefix} webhook conflict: event ${eventId} received with a different payload digest`,
          );
        }
        if (existing.status === 'processed') {
          this.db.exec('COMMIT');
          return {
            claimed: false,
            duplicate: true,
            result: existing.result_json ? JSON.parse(existing.result_json) : null,
          };
        }
        this.db
          .prepare(
            `UPDATE ${this.inboxTable} SET status = 'processing', error = NULL WHERE event_id = ?`,
          )
          .run(eventId);
        this.db.exec('COMMIT');
        return { claimed: true, retry: true };
      }

      this.db
        .prepare(
          `INSERT INTO ${this.inboxTable}
           (event_id, event_type, account_scope, status, payload_hash, received_at)
           VALUES (?, ?, ?, 'processing', ?, ?)`,
        )
        .run(eventId, eventType, accountScope, payloadHash, now);
      this.db.exec('COMMIT');
      return { claimed: true, retry: false };
    } catch (error) {
      try {
        this.db.exec('ROLLBACK');
      } catch {
        // Ignore rollback failure when transaction already aborted
      }
      throw error;
    }
  }

  completeWebhookEvent(eventId, result) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE ${this.inboxTable}
         SET status = 'processed', result_json = ?, error = NULL, processed_at = ?
         WHERE event_id = ?`,
      )
      .run(JSON.stringify(result), now, eventId);
  }

  failWebhookEvent(eventId, errorMessage) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE ${this.inboxTable}
         SET status = 'failed', error = ?, processed_at = ?
         WHERE event_id = ?`,
      )
      .run(String(errorMessage), now, eventId);
  }

  getWebhookEvent(eventId) {
    return (
      this.db.prepare(`SELECT * FROM ${this.inboxTable} WHERE event_id = ?`).get(eventId) || null
    );
  }

  checkOrReserveOperation({ idempotencyKey, operation, requestHash }) {
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      const existing = this.db
        .prepare(`SELECT * FROM ${this.opsTable} WHERE idempotency_key = ?`)
        .get(idempotencyKey);
      if (existing) {
        if (existing.operation !== operation || existing.request_hash !== requestHash) {
          throw new Error(
            `Idempotency key conflict for "${idempotencyKey}": request parameters do not match original ${existing.operation}`,
          );
        }
        this.db.exec('COMMIT');
        if (existing.status === 'completed' && existing.response_json) {
          return { replay: true, response: JSON.parse(existing.response_json) };
        }
        return { replay: false, existing };
      }

      this.db
        .prepare(
          `INSERT INTO ${this.opsTable}
           (idempotency_key, operation, request_hash, status, created_at, updated_at)
           VALUES (?, ?, ?, 'pending', ?, ?)`,
        )
        .run(idempotencyKey, operation, requestHash, now, now);
      this.db.exec('COMMIT');
      return { replay: false, existing: null };
    } catch (error) {
      try {
        this.db.exec('ROLLBACK');
      } catch {
        // Ignore rollback failure
      }
      throw error;
    }
  }

  completeOperation(idempotencyKey, { externalId = null, statesetId = null, response }) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE ${this.opsTable}
         SET status = 'completed', external_id = ?, stateset_id = ?, response_json = ?, updated_at = ?
         WHERE idempotency_key = ?`,
      )
      .run(externalId, statesetId, JSON.stringify(response), now, idempotencyKey);
  }

  failOperation(idempotencyKey, errorMessage) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE ${this.opsTable}
         SET status = 'failed', response_json = ?, updated_at = ?
         WHERE idempotency_key = ?`,
      )
      .run(JSON.stringify({ error: String(errorMessage) }), now, idempotencyKey);
  }

  upsertDispute(dispute) {
    const now = new Date().toISOString();
    const existing = this.getDispute(dispute.disputeId);
    const fundsWithdrawn =
      dispute.fundsWithdrawn !== undefined
        ? dispute.fundsWithdrawn
          ? 1
          : 0
        : existing?.funds_withdrawn || 0;
    const fundsReinstated =
      dispute.fundsReinstated !== undefined
        ? dispute.fundsReinstated
          ? 1
          : 0
        : existing?.funds_reinstated || 0;

    this.db
      .prepare(
        `INSERT INTO ${this.disputesTable}
         (dispute_id, payment_external_id, stateset_payment_id, amount, currency,
          status, reason, evidence_due_by, funds_withdrawn, funds_reinstated, outcome, updated_at, raw_json)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(dispute_id) DO UPDATE SET
           payment_external_id = COALESCE(excluded.payment_external_id, ${this.disputesTable}.payment_external_id),
           stateset_payment_id = COALESCE(excluded.stateset_payment_id, ${this.disputesTable}.stateset_payment_id),
           amount = excluded.amount,
           currency = excluded.currency,
           status = excluded.status,
           reason = COALESCE(excluded.reason, ${this.disputesTable}.reason),
           evidence_due_by = COALESCE(excluded.evidence_due_by, ${this.disputesTable}.evidence_due_by),
           funds_withdrawn = ?,
           funds_reinstated = ?,
           outcome = COALESCE(excluded.outcome, ${this.disputesTable}.outcome),
           updated_at = excluded.updated_at,
           raw_json = excluded.raw_json`,
      )
      .run(
        dispute.disputeId,
        dispute.paymentExternalId || null,
        dispute.statesetPaymentId || null,
        dispute.amount,
        dispute.currency,
        dispute.status,
        dispute.reason || null,
        dispute.evidenceDueBy || null,
        fundsWithdrawn,
        fundsReinstated,
        dispute.outcome || null,
        now,
        JSON.stringify(dispute.raw || {}),
        fundsWithdrawn,
        fundsReinstated,
      );
    return this.getDispute(dispute.disputeId);
  }

  getDispute(disputeId) {
    return (
      this.db.prepare(`SELECT * FROM ${this.disputesTable} WHERE dispute_id = ?`).get(disputeId) ||
      null
    );
  }

  listDisputes() {
    return this.db.prepare(`SELECT * FROM ${this.disputesTable} ORDER BY updated_at ASC`).all();
  }
}

/**
 * Balanced double-entry General Ledger reconciler for any payment processor rail.
 */
export class BaseGlReconciler {
  /**
   * @param {Object} commerce - `@stateset/embedded` Commerce instance
   * @param {{ provider: string, label: string, glAccounts: Object, accountScope?: string, actor?: string }} options
   */
  constructor(commerce, options) {
    this.commerce = commerce;
    this.provider = options.provider;
    this.label = options.label;
    this.glAccounts = options.glAccounts;
    this.accountScope = options.accountScope || 'default';
    this.defaultActor = options.actor || `system:${options.provider}-rail`;
  }

  async ensureReady({ currency = 'USD', entryDate = new Date().toISOString().slice(0, 10) } = {}) {
    const code = currencyCode(currency);
    const gl = this.commerce.generalLedger;

    const existingAccounts = await gl.listAccounts();
    if (existingAccounts.length === 0) {
      await gl.initializeChartOfAccounts();
    }

    const accounts = {};
    for (const [key, spec] of Object.entries(this.glAccounts)) {
      let acc = await gl.getAccountByNumber(spec.number);
      if (!acc) {
        acc = await gl.createAccount({
          accountNumber: spec.number,
          name: spec.name,
          accountType: spec.type,
          currency: code,
        });
      }
      accounts[key] = acc;
    }

    let period = await gl.getPeriodForDate(entryDate);
    if (!period) {
      period = await gl.createPeriod(monthBoundsForDate(entryDate));
    }
    if (String(period.status).toLowerCase() === 'future') {
      period = await gl.openPeriod(period.id);
    }

    return { accounts, period };
  }

  async _postIdempotentEntry({ eventKey, entryDate, description, lines, actor, currency = 'USD' }) {
    const gl = this.commerce.generalLedger;
    const externalEventId = deterministicRailEventUuid(this.provider, eventKey, this.accountScope);

    const existing = await gl.listJournalEntries({
      sourceDocumentType: 'merchant_event',
      sourceDocumentId: externalEventId,
      limit: 1,
    });
    if (existing.length > 0) {
      return { posted: false, duplicate: true, externalEventId, journalEntry: existing[0] };
    }

    let totalDebits = decimal('0');
    let totalCredits = decimal('0');
    for (const line of lines) {
      totalDebits = totalDebits.plus(decimal(line.debitAmount || '0'));
      totalCredits = totalCredits.plus(decimal(line.creditAmount || '0'));
    }
    if (!totalDebits.eq(totalCredits) || totalDebits.lte(0)) {
      throw new Error(
        `Unbalanced ${this.label} GL entry (${eventKey}): debits=${totalDebits.toFixed()} credits=${totalCredits.toFixed()}`,
      );
    }

    await this.ensureReady({ currency, entryDate });

    const journalEntry = await gl.createJournalEntry(
      {
        externalEventId,
        entryDate,
        description,
        autoPost: true,
        lines,
      },
      actor || this.defaultActor,
    );

    return { posted: true, duplicate: false, externalEventId, journalEntry };
  }

  async postCapture({
    eventKey,
    entryDate,
    grossAmount,
    feeAmount = '0',
    currency = 'USD',
    description,
    actor,
  }) {
    const code = currencyCode(currency);
    const gross = decimal(paymentAmount(grossAmount, code));
    const fee = decimal(paymentAmount(feeAmount, code, { allowZero: true }));
    if (fee.gt(gross)) {
      throw new Error(
        `${this.label} fee (${fee.toFixed()}) cannot exceed gross capture (${gross.toFixed()})`,
      );
    }
    const net = gross.minus(fee);
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [];
    if (net.gt(0)) {
      lines.push({
        accountId: accounts.CLEARING.id,
        description: `Net ${this.label} clearing proceeds`,
        debitAmount: formatMoney(net, code),
        creditAmount: '0',
      });
    }
    if (fee.gt(0)) {
      lines.push({
        accountId: accounts.PROCESSING_FEES.id,
        description: `${this.label} payment processing fee`,
        debitAmount: formatMoney(fee, code),
        creditAmount: '0',
      });
    }
    lines.push({
      accountId: accounts.REVENUE.id,
      description: `Settled ${this.label} sales revenue`,
      debitAmount: '0',
      creditAmount: formatMoney(gross, code),
    });

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} capture ${eventKey}`,
      lines,
      actor,
    });
  }

  async postRefund({
    eventKey,
    entryDate,
    amount,
    feeRebate = '0',
    currency = 'USD',
    description,
    actor,
  }) {
    const code = currencyCode(currency);
    const refundAmt = decimal(paymentAmount(amount, code));
    const rebate = decimal(paymentAmount(feeRebate, code, { allowZero: true }));
    if (rebate.gt(refundAmt)) {
      throw new Error(`${this.label} fee rebate cannot exceed refund amount`);
    }
    const clearingCredit = refundAmt.minus(rebate);
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.REFUNDS.id,
        description: 'Customer refund contra-revenue',
        debitAmount: formatMoney(refundAmt, code),
        creditAmount: '0',
      },
    ];
    if (clearingCredit.gt(0)) {
      lines.push({
        accountId: accounts.CLEARING.id,
        description: `${this.label} clearing reduction for refund`,
        debitAmount: '0',
        creditAmount: formatMoney(clearingCredit, code),
      });
    }
    if (rebate.gt(0)) {
      lines.push({
        accountId: accounts.PROCESSING_FEES.id,
        description: `${this.label} fee rebate on refund`,
        debitAmount: '0',
        creditAmount: formatMoney(rebate, code),
      });
    }

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} refund ${eventKey}`,
      lines,
      actor,
    });
  }

  async postDisputeWithdrawn({
    eventKey,
    entryDate,
    amount,
    disputeFee = '0',
    currency = 'USD',
    description,
    actor,
  }) {
    const code = currencyCode(currency);
    const disputed = decimal(paymentAmount(amount, code));
    const fee = decimal(paymentAmount(disputeFee, code, { allowZero: true }));
    const totalOutflow = disputed.plus(fee);
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.DISPUTE_HOLD.id,
        description: `Disputed funds withheld by ${this.label}`,
        debitAmount: formatMoney(disputed, code),
        creditAmount: '0',
      },
    ];
    if (fee.gt(0)) {
      lines.push({
        accountId: accounts.CHARGEBACK_LOSS.id,
        description: `${this.label} dispute fee`,
        debitAmount: formatMoney(fee, code),
        creditAmount: '0',
      });
    }
    lines.push({
      accountId: accounts.CLEARING.id,
      description: `${this.label} clearing deduction for dispute`,
      debitAmount: '0',
      creditAmount: formatMoney(totalOutflow, code),
    });

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} dispute funds withdrawn ${eventKey}`,
      lines,
      actor,
    });
  }

  async postDisputeReinstated({
    eventKey,
    entryDate,
    amount,
    feeRebate = '0',
    currency = 'USD',
    description,
    actor,
  }) {
    const code = currencyCode(currency);
    const reinstated = decimal(paymentAmount(amount, code));
    const rebate = decimal(paymentAmount(feeRebate, code, { allowZero: true }));
    const totalInflow = reinstated.plus(rebate);
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.CLEARING.id,
        description: `Disputed funds reinstated to ${this.label} clearing`,
        debitAmount: formatMoney(totalInflow, code),
        creditAmount: '0',
      },
      {
        accountId: accounts.DISPUTE_HOLD.id,
        description: 'Release dispute hold on win',
        debitAmount: '0',
        creditAmount: formatMoney(reinstated, code),
      },
    ];
    if (rebate.gt(0)) {
      lines.push({
        accountId: accounts.CHARGEBACK_LOSS.id,
        description: `${this.label} dispute fee refund on win`,
        debitAmount: '0',
        creditAmount: formatMoney(rebate, code),
      });
    }

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} dispute reinstated ${eventKey}`,
      lines,
      actor,
    });
  }

  async postDisputeLost({ eventKey, entryDate, amount, currency = 'USD', description, actor }) {
    const code = currencyCode(currency);
    const lost = decimal(paymentAmount(amount, code));
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.CHARGEBACK_LOSS.id,
        description: 'Chargeback principal loss recognized',
        debitAmount: formatMoney(lost, code),
        creditAmount: '0',
      },
      {
        accountId: accounts.DISPUTE_HOLD.id,
        description: 'Clear dispute hold on loss',
        debitAmount: '0',
        creditAmount: formatMoney(lost, code),
      },
    ];

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} dispute lost ${eventKey}`,
      lines,
      actor,
    });
  }

  async postPayout({ eventKey, entryDate, amount, currency = 'USD', description, actor }) {
    const code = currencyCode(currency);
    const payoutAmt = decimal(paymentAmount(amount, code));
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.CASH.id,
        description: `${this.label} payout received in operating bank`,
        debitAmount: formatMoney(payoutAmt, code),
        creditAmount: '0',
      },
      {
        accountId: accounts.CLEARING.id,
        description: `Clear ${this.label} settlement balance`,
        debitAmount: '0',
        creditAmount: formatMoney(payoutAmt, code),
      },
    ];

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `${this.label} payout ${eventKey}`,
      lines,
      actor,
    });
  }

  async reconcileWithGeneralLedger({
    asOfDate = new Date().toISOString().slice(0, 10),
    currency = 'USD',
    disputes = [],
  } = {}) {
    const code = currencyCode(currency);
    const gl = this.commerce.generalLedger;
    const { accounts } = await this.ensureReady({ currency: code, entryDate: asOfDate });
    const trialBalance = await gl.getTrialBalance(asOfDate);

    const balances = {};
    for (const [key, acc] of Object.entries(accounts)) {
      const bal = await gl.getAccountBalance(acc.id, asOfDate);
      balances[key] = formatMoney(bal, code);
    }

    const payments = await this.commerce.payments.list();
    let subledgerSettledGross = decimal('0');
    let subledgerRefunded = decimal('0');
    const settledStatuses = new Set(['completed', 'partially_refunded', 'refunded', 'disputed']);

    for (const p of payments) {
      if (String(p.currency).toUpperCase() !== code) continue;
      if (settledStatuses.has(String(p.status).toLowerCase())) {
        subledgerSettledGross = subledgerSettledGross.plus(decimal(p.amountExact || p.amount));
      }
      const refundedAmt = decimal(p.amountRefundedExact || p.amountRefunded || '0');
      if (refundedAmt.gt(0)) {
        subledgerRefunded = subledgerRefunded.plus(refundedAmt);
      }
    }

    let openDisputeHoldExpected = decimal('0');
    for (const d of disputes) {
      if (String(d.currency).toUpperCase() !== code) continue;
      if (d.funds_withdrawn && !d.funds_reinstated && d.outcome !== 'lost') {
        openDisputeHoldExpected = openDisputeHoldExpected.plus(decimal(d.amount));
      }
    }

    const glRevenue = decimal(balances.REVENUE);
    const glRefunds = decimal(balances.REFUNDS).abs();
    const glDisputeHold = decimal(balances.DISPUTE_HOLD);

    const revenueVariance = glRevenue.minus(subledgerSettledGross);
    const refundVariance = glRefunds.minus(subledgerRefunded);
    const disputeHoldVariance = glDisputeHold.minus(openDisputeHoldExpected);

    const reconciled =
      trialBalance.isBalanced &&
      revenueVariance.isZero() &&
      refundVariance.isZero() &&
      disputeHoldVariance.isZero();

    return {
      provider: this.provider,
      asOfDate,
      currency: code,
      reconciled,
      trialBalance: {
        totalDebits: trialBalance.totalDebitsExact || trialBalance.totalDebits,
        totalCredits: trialBalance.totalCreditsExact || trialBalance.totalCredits,
        isBalanced: trialBalance.isBalanced,
      },
      glBalances: balances,
      subledger: {
        settledGross: formatMoney(subledgerSettledGross, code),
        refunded: formatMoney(subledgerRefunded, code),
        openDisputeHold: formatMoney(openDisputeHoldExpected, code),
      },
      variances: {
        revenue: formatMoney(revenueVariance, code),
        refunds: formatMoney(refundVariance, code),
        disputeHold: formatMoney(disputeHoldVariance, code),
      },
    };
  }
}
