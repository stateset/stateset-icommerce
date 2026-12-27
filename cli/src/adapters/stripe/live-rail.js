/**
 * Live Stripe Payment Rail + Durable Webhook Inbox + Double-Entry GL Reconciliation
 *
 * Security & accounting invariants:
 * - Credentials come from operator-owned environment/config ONLY (never model tool arguments).
 * - Live keys (`sk_live_*` / `rk_live_*`) are refused unless `allowLive: true` is explicitly set.
 * - All money arithmetic uses isolated `bignumber.js` exact decimal primitives — zero floats.
 * - Webhook ingestion is strictly fail-closed on HMAC-SHA256 v1 signature + timestamp tolerance,
 *   persisted in a durable SQLite inbox (`node:sqlite`) with payload-hash conflict detection.
 * - Every settled capture, fee, refund, dispute hold/reversal/loss, and bank payout posts an
 *   idempotent, balanced double-entry journal entry into `commerce.generalLedger` keyed by a
 *   deterministic UUID derived from `stripe:<account>:<eventKey>`.
 */

import crypto from 'node:crypto';
import { openSqliteDatabase } from '../../server/sqlite.js';
import {
  currencyCode,
  decimal,
  formatMoney,
  fromMinorUnits,
  paymentAmount,
  toMinorUnits,
} from '../../tools/providers/money.js';
import { verifyStripeSignature } from './signature.js';
import { timestampToIso } from './mapper.js';
import { StripeAdapter } from './index.js';

export const STRIPE_GL_ACCOUNTS = Object.freeze({
  CASH: { number: '1010', name: 'Cash - Operating', type: 'asset' },
  CLEARING: { number: '1020', name: 'Stripe Clearing', type: 'asset' },
  DISPUTE_HOLD: { number: '1025', name: 'Stripe Dispute Hold', type: 'asset' },
  REVENUE: { number: '4010', name: 'Sales Revenue', type: 'revenue' },
  REFUNDS: { number: '4020', name: 'Sales Returns and Refunds', type: 'revenue' },
  PROCESSING_FEES: { number: '5200', name: 'Payment Processing Fees', type: 'expense' },
  CHARGEBACK_LOSS: { number: '5210', name: 'Chargeback and Dispute Losses', type: 'expense' },
});

/**
 * Load operator-owned Stripe configuration strictly from environment variables.
 * Refuses live keys (`sk_live_*`, `rk_live_*`) unless `allowLive: true` is passed.
 *
 * @param {Record<string, string|undefined>} [env=process.env]
 * @param {{ allowLive?: boolean, requireWebhookSecret?: boolean }} [options]
 */
export function loadStripeConfigFromEnv(
  env = process.env,
  { allowLive = false, requireWebhookSecret = false } = {},
) {
  const apiKey = (env.STRIPE_SECRET_KEY || '').trim();
  const webhookSecret = (env.STRIPE_WEBHOOK_SECRET || '').trim();
  const stripeAccountId = (env.STRIPE_ACCOUNT_ID || '').trim() || undefined;
  const apiVersion = (env.STRIPE_API_VERSION || '').trim() || undefined;

  if (!apiKey) {
    throw new Error('STRIPE_SECRET_KEY is required in operator environment');
  }
  const isLive = apiKey.startsWith('sk_live_') || apiKey.startsWith('rk_live_');
  const isTest = apiKey.startsWith('sk_test_') || apiKey.startsWith('rk_test_');
  if (!isLive && !isTest) {
    throw new Error('STRIPE_SECRET_KEY must start with sk_test_, rk_test_, sk_live_, or rk_live_');
  }
  if (isLive && !allowLive) {
    throw new Error(
      'Refusing live Stripe key without explicit allowLive: true operator authorization',
    );
  }
  if (requireWebhookSecret && !webhookSecret) {
    throw new Error('STRIPE_WEBHOOK_SECRET is required in operator environment');
  }
  if (webhookSecret && !webhookSecret.startsWith('whsec_')) {
    throw new Error('STRIPE_WEBHOOK_SECRET must start with whsec_');
  }
  if (stripeAccountId && !stripeAccountId.startsWith('acct_')) {
    throw new Error('STRIPE_ACCOUNT_ID must start with acct_');
  }

  return {
    apiKey,
    webhookSecret: webhookSecret || undefined,
    stripeAccountId,
    apiVersion,
    mode: isLive ? 'live' : 'test',
  };
}

/**
 * Compute a deterministic RFC 4122 UUID (v5-shaped SHA-256) from a Stripe event key
 * so `commerce.generalLedger.createJournalEntry({ externalEventId })` guarantees
 * one journal entry per Stripe economic event across retries and process restarts.
 *
 * @param {string} eventKey
 * @param {string} [stripeAccount='default']
 * @returns {string}
 */
export function deterministicStripeEventUuid(eventKey, stripeAccount = 'default') {
  const digest = crypto
    .createHash('sha256')
    .update(`stateset:stripe:gl:v1:${stripeAccount}:${eventKey}`, 'utf-8')
    .digest();
  const bytes = Buffer.from(digest.subarray(0, 16));
  bytes[6] = (bytes[6] & 0x0f) | 0x50;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = bytes.toString('hex');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20, 32)}`;
}

function sha256Hex(value) {
  return crypto.createHash('sha256').update(String(value), 'utf-8').digest('hex');
}

function stableHashObject(obj) {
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

// A delayed capture event must preserve any later refund or dispute.
const settledStatuses = new Set(['completed', 'partially_refunded', 'refunded', 'disputed']);

function isoDateFromUnix(unixSeconds, fallbackDate = null) {
  if (fallbackDate && /^\d{4}-\d{2}-\d{2}$/.test(fallbackDate)) {
    return fallbackDate;
  }
  if (typeof unixSeconds === 'number' && Number.isFinite(unixSeconds) && unixSeconds > 0) {
    return new Date(unixSeconds * 1000).toISOString().slice(0, 10);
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

// ---------------------------------------------------------------------------
// Durable SQLite state store (webhook inbox, operation idempotency, disputes)
// ---------------------------------------------------------------------------

export class StripeRailStore {
  /**
   * @param {string|DatabaseSync} [dbOrPath=':memory:']
   */
  constructor(dbOrPath = ':memory:') {
    if (typeof dbOrPath === 'string') {
      this.db = openSqliteDatabase(dbOrPath, { skipWalInit: true });
      this._ownsDb = true;
    } else if (
      dbOrPath &&
      typeof dbOrPath.exec === 'function' &&
      typeof dbOrPath.prepare === 'function'
    ) {
      this.db = dbOrPath;
      this._ownsDb = false;
    } else {
      throw new Error('StripeRailStore requires a SQLite path or DatabaseSync-compatible handle');
    }
    this._initSchema();
  }

  _initSchema() {
    this.db.exec(`
      CREATE TABLE IF NOT EXISTS stripe_webhook_inbox (
        event_id TEXT PRIMARY KEY,
        event_type TEXT NOT NULL,
        stripe_account TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL,
        payload_hash TEXT NOT NULL,
        result_json TEXT,
        error TEXT,
        received_at TEXT NOT NULL,
        processed_at TEXT
      );

      CREATE TABLE IF NOT EXISTS stripe_operations (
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

      CREATE INDEX IF NOT EXISTS stripe_operations_unresolved
        ON stripe_operations(external_id) WHERE status IN ('dispatching', 'provider_returned');

      CREATE TABLE IF NOT EXISTS stripe_disputes (
        dispute_id TEXT PRIMARY KEY,
        payment_intent_id TEXT,
        charge_id TEXT,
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

  /**
   * Atomically claim an incoming Stripe webhook event ID.
   * Returns `{ claimed: true }` on first receipt or `{ claimed: false, duplicate: true, record }`
   * on identical replay. Throws if the same event_id arrives with a different payload hash.
   */
  claimWebhookEvent({
    eventId,
    eventType,
    stripeAccount = '',
    payloadHash,
    retryIncomplete = true,
  }) {
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      const existing = this.db
        .prepare('SELECT * FROM stripe_webhook_inbox WHERE event_id = ?')
        .get(eventId);
      if (existing) {
        if (existing.payload_hash !== payloadHash) {
          throw new Error(
            `Stripe webhook conflict: event ${eventId} received with a different payload digest`,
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
        if (!retryIncomplete) throw new Error('Stripe webhook already has an outstanding claim');
        // Existing callers may retry a previously interrupted event.
        this.db
          .prepare(
            "UPDATE stripe_webhook_inbox SET status = 'processing', error = NULL WHERE event_id = ?",
          )
          .run(eventId);
        this.db.exec('COMMIT');
        return { claimed: true, retry: true };
      }

      this.db
        .prepare(
          `INSERT INTO stripe_webhook_inbox
           (event_id, event_type, stripe_account, status, payload_hash, received_at)
           VALUES (?, ?, ?, 'processing', ?, ?)`,
        )
        .run(eventId, eventType, stripeAccount, payloadHash, now);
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
        `UPDATE stripe_webhook_inbox
         SET status = 'processed', result_json = ?, error = NULL, processed_at = ?
         WHERE event_id = ?`,
      )
      .run(JSON.stringify(result), now, eventId);
  }

  failWebhookEvent(eventId, errorMessage) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE stripe_webhook_inbox
         SET status = 'failed', error = ?, processed_at = ?
         WHERE event_id = ?`,
      )
      .run(String(errorMessage), now, eventId);
  }

  getWebhookEvent(eventId) {
    return (
      this.db.prepare('SELECT * FROM stripe_webhook_inbox WHERE event_id = ?').get(eventId) || null
    );
  }

  /**
   * Look up or reserve an outbound Stripe operation by idempotency key.
   * Rejects parameter conflicts on the same key.
   */
  checkOrReserveOperation({ idempotencyKey, operation, requestHash, settlement = null }) {
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      const existing = this.db
        .prepare('SELECT * FROM stripe_operations WHERE idempotency_key = ?')
        .get(idempotencyKey);
      if (existing) {
        const completed = existing.status === 'completed';
        const response = completed ? JSON.parse(existing.response_json) : null;
        if (
          existing.operation !== operation ||
          (existing.request_hash !== requestHash &&
            !(settlement && completed && settlement.legacyHash(response) === existing.request_hash))
        ) {
          throw new Error(
            `Idempotency key conflict for "${idempotencyKey}": request parameters do not match original ${existing.operation}`,
          );
        }
        // A timeout or crash before recording Stripe's response leaves the
        // dispatch uncertain. Never issue another POST on that evidence alone.
        const recovery =
          settlement && existing.status === 'provider_returned'
            ? JSON.parse(existing.response_json)
            : null;
        if (settlement && existing.status === 'failed') {
          throw new Error('Previous Stripe operation failed. Use a new idempotency key.');
        }
        if (settlement && !completed && (!recovery?.provider?.id || !recovery.resolvedAmount)) {
          throw new Error('Stripe operation requires reconciliation before retry');
        }
        this.db.exec('COMMIT');
        if (completed) return { replay: true, response };
        return { replay: false, existing, ...recovery };
      }

      // A second key cannot claim the same payment while the provider or
      // local settlement is outstanding. This check and the claim share a writer lock.
      if (
        settlement &&
        this.db
          .prepare(
            "SELECT 1 FROM stripe_operations WHERE external_id = ? AND status IN ('dispatching', 'provider_returned')",
          )
          .get(settlement.paymentIntentId)
      ) {
        throw new Error('Unresolved Stripe settlement for this payment requires reconciliation');
      }
      const recovery = settlement ? { resolvedAmount: settlement.resolveAmount() } : null;
      this.db
        .prepare(
          `INSERT INTO stripe_operations
           (idempotency_key, operation, request_hash, status, external_id, response_json, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
        )
        .run(
          idempotencyKey,
          operation,
          requestHash,
          settlement ? 'dispatching' : 'pending',
          settlement?.paymentIntentId ?? null,
          recovery ? JSON.stringify(recovery) : null,
          now,
          now,
        );
      this.db.exec('COMMIT');
      return { replay: false, existing: null, ...recovery };
    } catch (error) {
      try {
        this.db.exec('ROLLBACK');
      } catch {
        // Ignore rollback failure
      }
      throw error;
    }
  }

  // Keep the original amount and provider object until all local work has
  // committed. A retry resumes the native write and deterministic GL posting.
  recordProviderResponse(idempotencyKey, resolvedAmount, provider, previous) {
    // An older GET must never overwrite a newer confirmation or completed result.
    const failed = ['failed', 'canceled'].includes(provider.status);
    const result = this.db
      .prepare(
        `UPDATE stripe_operations SET status = ?, response_json = ?, updated_at = ?
         WHERE idempotency_key = ? AND status = ? AND response_json = ?`,
      )
      .run(
        failed ? 'failed' : 'provider_returned',
        JSON.stringify({ resolvedAmount, provider }),
        new Date().toISOString(),
        idempotencyKey,
        previous?.status ?? 'dispatching',
        previous?.response_json ?? JSON.stringify({ resolvedAmount }),
      );
    if (result.changes !== 1) throw new Error('Stripe settlement claim is no longer active');
  }

  completeOperation(idempotencyKey, { externalId = null, statesetId = null, response }) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE stripe_operations
         SET status = 'completed', external_id = ?, stateset_id = ?, response_json = ?, updated_at = ?
         WHERE idempotency_key = ?`,
      )
      .run(externalId, statesetId, JSON.stringify(response), now, idempotencyKey);
  }

  failOperation(idempotencyKey, errorMessage) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE stripe_operations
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
        `INSERT INTO stripe_disputes
         (dispute_id, payment_intent_id, charge_id, stateset_payment_id, amount, currency,
          status, reason, evidence_due_by, funds_withdrawn, funds_reinstated, outcome, updated_at, raw_json)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(dispute_id) DO UPDATE SET
           payment_intent_id = COALESCE(excluded.payment_intent_id, stripe_disputes.payment_intent_id),
           charge_id = COALESCE(excluded.charge_id, stripe_disputes.charge_id),
           stateset_payment_id = COALESCE(excluded.stateset_payment_id, stripe_disputes.stateset_payment_id),
           amount = excluded.amount,
           currency = excluded.currency,
           status = excluded.status,
           reason = COALESCE(excluded.reason, stripe_disputes.reason),
           evidence_due_by = COALESCE(excluded.evidence_due_by, stripe_disputes.evidence_due_by),
           funds_withdrawn = ?,
           funds_reinstated = ?,
           outcome = COALESCE(excluded.outcome, stripe_disputes.outcome),
           updated_at = excluded.updated_at,
           raw_json = excluded.raw_json`,
      )
      .run(
        dispute.disputeId,
        dispute.paymentIntentId || null,
        dispute.chargeId || null,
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
      this.db.prepare('SELECT * FROM stripe_disputes WHERE dispute_id = ?').get(disputeId) || null
    );
  }

  listDisputes() {
    return this.db.prepare('SELECT * FROM stripe_disputes ORDER BY updated_at ASC').all();
  }
}

// ---------------------------------------------------------------------------
// Double-entry General Ledger Reconciler
// ---------------------------------------------------------------------------

export class StripeGlReconciler {
  /**
   * @param {Object} commerce - `@stateset/embedded` Commerce instance
   * @param {{ stripeAccountId?: string, actor?: string }} [options]
   */
  constructor(commerce, options = {}) {
    this.commerce = commerce;
    this.stripeAccountId = options.stripeAccountId || 'default';
    this.defaultActor = options.actor || 'system:stripe-rail';
  }

  /**
   * Ensure all Stripe clearing, fee, refund, dispute, and cash GL accounts exist,
   * and ensure an open accounting period covers `entryDate`.
   */
  async ensureReady({ currency = 'USD', entryDate = new Date().toISOString().slice(0, 10) } = {}) {
    const code = currencyCode(currency);
    const gl = this.commerce.generalLedger;

    const existingAccounts = await gl.listAccounts();
    if (existingAccounts.length === 0) {
      await gl.initializeChartOfAccounts();
    }

    const accounts = {};
    for (const [key, spec] of Object.entries(STRIPE_GL_ACCOUNTS)) {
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
      const bounds = monthBoundsForDate(entryDate);
      period = await gl.createPeriod(bounds);
    }
    if (String(period.status).toLowerCase() === 'future') {
      period = await gl.openPeriod(period.id);
    }

    return { accounts, period };
  }

  async _postIdempotentEntry({ eventKey, entryDate, description, lines, actor, currency = 'USD' }) {
    const gl = this.commerce.generalLedger;
    const externalEventId = deterministicStripeEventUuid(eventKey, this.stripeAccountId);

    const existing = await gl.listJournalEntries({
      sourceDocumentType: 'merchant_event',
      sourceDocumentId: externalEventId,
      limit: 1,
    });
    if (existing.length > 0) {
      return { posted: false, duplicate: true, externalEventId, journalEntry: existing[0] };
    }

    // Verify exact DR == CR invariant before calling engine
    let totalDebits = decimal('0');
    let totalCredits = decimal('0');
    for (const line of lines) {
      totalDebits = totalDebits.plus(decimal(line.debitAmount || '0'));
      totalCredits = totalCredits.plus(decimal(line.creditAmount || '0'));
    }
    if (!totalDebits.eq(totalCredits) || totalDebits.lte(0)) {
      throw new Error(
        `Unbalanced Stripe GL entry (${eventKey}): debits=${totalDebits.toFixed()} credits=${totalCredits.toFixed()}`,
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

  /**
   * Post a settled Stripe charge capture with optional processing fee split:
   *   DR 1020 Stripe Clearing         (gross - fee)
   *   DR 5200 Payment Processing Fees (fee, if > 0)
   *   CR 4010 Sales Revenue           (gross)
   */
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
        `Stripe fee (${fee.toFixed()}) cannot exceed gross capture (${gross.toFixed()})`,
      );
    }
    const net = gross.minus(fee);
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [];
    if (net.gt(0)) {
      lines.push({
        accountId: accounts.CLEARING.id,
        description: 'Net Stripe clearing proceeds',
        debitAmount: formatMoney(net, code),
        creditAmount: '0',
      });
    }
    if (fee.gt(0)) {
      lines.push({
        accountId: accounts.PROCESSING_FEES.id,
        description: 'Stripe payment processing fee',
        debitAmount: formatMoney(fee, code),
        creditAmount: '0',
      });
    }
    lines.push({
      accountId: accounts.REVENUE.id,
      description: 'Settled Stripe sales revenue',
      debitAmount: '0',
      creditAmount: formatMoney(gross, code),
    });

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `Stripe capture ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Post a settled Stripe refund:
   *   DR 4020 Sales Returns & Refunds (amount)
   *   CR 1020 Stripe Clearing         (amount - feeRebate)
   *   CR 5200 Payment Processing Fees (feeRebate, if > 0)
   */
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
      throw new Error('Stripe fee rebate cannot exceed refund amount');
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
        description: 'Stripe clearing reduction for refund',
        debitAmount: '0',
        creditAmount: formatMoney(clearingCredit, code),
      });
    }
    if (rebate.gt(0)) {
      lines.push({
        accountId: accounts.PROCESSING_FEES.id,
        description: 'Stripe fee rebate on refund',
        debitAmount: '0',
        creditAmount: formatMoney(rebate, code),
      });
    }

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `Stripe refund ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Post Stripe dispute funds withdrawal (escrow hold + optional dispute fee):
   *   DR 1025 Stripe Dispute Hold           (amount)
   *   DR 5210 Chargeback & Dispute Losses   (disputeFee, if > 0)
   *   CR 1020 Stripe Clearing               (amount + disputeFee)
   */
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
        description: 'Disputed funds withheld by Stripe',
        debitAmount: formatMoney(disputed, code),
        creditAmount: '0',
      },
    ];
    if (fee.gt(0)) {
      lines.push({
        accountId: accounts.CHARGEBACK_LOSS.id,
        description: 'Stripe dispute fee',
        debitAmount: formatMoney(fee, code),
        creditAmount: '0',
      });
    }
    lines.push({
      accountId: accounts.CLEARING.id,
      description: 'Stripe clearing deduction for dispute',
      debitAmount: '0',
      creditAmount: formatMoney(totalOutflow, code),
    });

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `Stripe dispute funds withdrawn ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Post Stripe dispute funds reinstatement (merchant won):
   *   DR 1020 Stripe Clearing             (amount + feeRebate)
   *   CR 1025 Stripe Dispute Hold         (amount)
   *   CR 5210 Chargeback & Dispute Losses (feeRebate, if > 0)
   */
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
        description: 'Disputed funds reinstated to Stripe clearing',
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
        description: 'Stripe dispute fee refund on win',
        debitAmount: '0',
        creditAmount: formatMoney(rebate, code),
      });
    }

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `Stripe dispute reinstated ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Recognize permanent chargeback loss when a withdrawn dispute closes as lost:
   *   DR 5210 Chargeback & Dispute Losses (amount)
   *   CR 1025 Stripe Dispute Hold         (amount)
   */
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
      description: description || `Stripe dispute lost ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Post a Stripe payout settled to the merchant's operating bank account:
   *   DR 1010 Cash - Operating (amount)
   *   CR 1020 Stripe Clearing  (amount)
   */
  async postPayout({ eventKey, entryDate, amount, currency = 'USD', description, actor }) {
    const code = currencyCode(currency);
    const payoutAmt = decimal(paymentAmount(amount, code));
    const { accounts } = await this.ensureReady({ currency: code, entryDate });

    const lines = [
      {
        accountId: accounts.CASH.id,
        description: 'Stripe payout received in operating bank',
        debitAmount: formatMoney(payoutAmt, code),
        creditAmount: '0',
      },
      {
        accountId: accounts.CLEARING.id,
        description: 'Clear Stripe settlement balance',
        debitAmount: '0',
        creditAmount: formatMoney(payoutAmt, code),
      },
    ];

    return this._postIdempotentEntry({
      eventKey,
      entryDate,
      currency: code,
      description: description || `Stripe payout ${eventKey}`,
      lines,
      actor,
    });
  }

  /**
   * Reconcile StateSet payment subledger + dispute store against General Ledger balances.
   */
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

// ---------------------------------------------------------------------------
// Live Stripe Payment Rail orchestrator
// ---------------------------------------------------------------------------

export class StripeLiveRail {
  /**
   * @param {Object} options
   * @param {Object} options.commerce - `@stateset/embedded` Commerce instance
   * @param {StripeAdapter} [options.adapter] - Preconfigured StripeAdapter
   * @param {Object} [options.config] - Operator-owned Stripe config (apiKey, webhookSecret, ...)
   * @param {StripeRailStore|string} [options.store=':memory:'] - Durable SQLite store or path
   * @param {boolean} [options.autoReconcileGl=true] - Post double-entry GL entries automatically
   * @param {string} [options.actor='system:stripe-rail']
   */
  constructor({
    commerce,
    adapter = null,
    config = {},
    store = ':memory:',
    autoReconcileGl = true,
    actor = 'system:stripe-rail',
  }) {
    if (!commerce) {
      throw new Error('StripeLiveRail requires a Commerce instance');
    }
    this.commerce = commerce;
    this.adapter = adapter || new StripeAdapter(config);
    this.store = store instanceof StripeRailStore ? store : new StripeRailStore(store);
    this._ownsStore = !(store instanceof StripeRailStore);
    this.autoReconcileGl = autoReconcileGl;
    this.actor = actor;
    this.reconciler = new StripeGlReconciler(commerce, {
      stripeAccountId: this.adapter.config.stripeAccountId || 'default',
      actor,
    });
  }

  close() {
    if (this._ownsStore) {
      this.store.close();
    }
  }

  async _resolveChargeFee(intentOrCharge, currency) {
    const charge =
      intentOrCharge?.object === 'charge'
        ? intentOrCharge
        : intentOrCharge?.latest_charge && typeof intentOrCharge.latest_charge === 'object'
          ? intentOrCharge.latest_charge
          : null;

    const bt = charge?.balance_transaction;
    if (bt && typeof bt === 'object' && Number.isInteger(bt.fee)) {
      return fromMinorUnits(bt.fee, currency);
    }
    if (typeof bt === 'string' && this.adapter.config.apiKey) {
      try {
        const fetched = await this.adapter.retrieveBalanceTransaction(bt);
        if (fetched && Number.isInteger(fetched.fee)) {
          return fromMinorUnits(fetched.fee, currency);
        }
      } catch {
        // Balance transaction lookup can lag capture; caller or payout reconciliation can follow up.
      }
    }
    return formatMoney('0', currency);
  }

  /**
   * Create (and optionally confirm) a live Stripe PaymentIntent and persist the StateSet payment.
   */
  async createCharge({
    amount,
    currency = 'USD',
    orderId = null,
    customerId = null,
    paymentMethod = null,
    captureMethod = 'automatic',
    confirm = false,
    description = null,
    metadata = {},
    idempotencyKey,
    feeAmount = null,
    entryDate = null,
    actor = this.actor,
  }) {
    if (!idempotencyKey || typeof idempotencyKey !== 'string') {
      throw new Error('idempotencyKey is required for live Stripe charge creation');
    }
    const code = currencyCode(currency);
    const normalizedAmount = paymentAmount(amount, code);
    const minorAmount = toMinorUnits(normalizedAmount, code);

    const requestHash = stableHashObject({
      amount: normalizedAmount,
      currency: code,
      orderId,
      customerId,
      paymentMethod,
      captureMethod,
      confirm: Boolean(confirm),
      description,
      metadata,
    });

    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'create_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const stripeParams = {
        amount: minorAmount,
        currency: code.toLowerCase(),
        capture_method: captureMethod,
        metadata: {
          ...metadata,
          ...(orderId ? { stateset_order_id: orderId } : {}),
          ...(customerId ? { stateset_customer_id: customerId } : {}),
        },
        expand: ['latest_charge.balance_transaction'],
      };
      if (description) stripeParams.description = description;
      if (paymentMethod) stripeParams.payment_method = paymentMethod;
      if (confirm) {
        stripeParams.confirm = true;
        stripeParams.automatic_payment_methods = { enabled: true, allow_redirects: 'never' };
      }

      const intent = await this.adapter.createPaymentIntent(stripeParams, { idempotencyKey });

      let payment = await this.commerce.payments.getByExternalId(intent.id);
      if (!payment) {
        payment = await this.commerce.payments.createExact({
          amount: normalizedAmount,
          currency: code,
          orderId: orderId || undefined,
          customerId: customerId || undefined,
          paymentMethod: 'credit_card',
          idempotencyKey,
          externalId: intent.id,
        });
      }

      let glResult = null;
      if (intent.status === 'succeeded' && payment.status !== 'completed') {
        payment = await this.commerce.payments.markCompleted(payment.id);
      } else if (intent.status === 'requires_capture' && payment.status === 'pending') {
        payment = await this.commerce.payments.update(payment.id, {
          status: 'processing',
          metadata: JSON.stringify({ stripe_status: 'requires_capture', authorized: true }),
        });
      } else if (intent.status === 'requires_action' && payment.status === 'pending') {
        payment = await this.commerce.payments.update(payment.id, {
          status: 'requires_action',
          metadata: JSON.stringify({ stripe_status: 'requires_action' }),
        });
      }

      if (intent.status === 'succeeded' && this.autoReconcileGl) {
        const fee =
          feeAmount !== null
            ? paymentAmount(feeAmount, code, { allowZero: true })
            : await this._resolveChargeFee(intent, code);
        glResult = await this.reconciler.postCapture({
          eventKey: `capture:${intent.id}`,
          entryDate: isoDateFromUnix(intent.created, entryDate),
          grossAmount: normalizedAmount,
          feeAmount: fee,
          currency: code,
          description: `Stripe charge ${intent.id}`,
          actor,
        });
      }

      const response = {
        paymentIntent: intent,
        payment,
        glEntry: glResult?.journalEntry || null,
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId: intent.id,
        statesetId: payment.id,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  // Hash the request as submitted, including whether the amount was omitted.
  // Resolve its value exactly once, before dispatch. Older completed rows
  // hashed the resolved amount, which the stored response still carries.
  async _settlement({
    paymentIntentId,
    localPayment,
    amount,
    idempotencyKey,
    operation,
    reason,
    fee,
    entryDate,
    dispatch,
  }) {
    const code = currencyCode(localPayment.currency);
    const refund = operation === 'refund_charge';
    const requested = amount === null ? null : paymentAmount(amount, code);
    const normalizedFee = fee === null ? null : paymentAmount(fee, code, { allowZero: true });
    const requestHash = stableHashObject({
      paymentIntentId,
      paymentId: localPayment.id,
      amount: requested,
      reason,
      currency: code,
      stripeAccount: this.adapter.config.stripeAccountId ?? 'default',
      fee: normalizedFee,
      entryDate,
      autoReconcileGl: this.autoReconcileGl,
    });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation,
      requestHash,
      settlement: {
        paymentIntentId,
        legacyHash: (response) => {
          let original = requested;
          if (original === null) {
            if (!refund) original = response.payment?.amountExact ?? response.payment?.amount;
            else if (response.refund?.amountExact)
              original = paymentAmount(response.refund.amountExact, code);
            else if (
              response.stripeRefund?.amount !== undefined &&
              response.stripeRefund.amount !== null
            )
              original = fromMinorUnits(response.stripeRefund.amount, code);
            else return null;
          }
          return stableHashObject({ paymentIntentId, amount: original, reason });
        },
        resolveAmount: () => {
          if (!refund && settledStatuses.has(localPayment.status)) {
            throw new Error('This Stripe payment was already captured');
          }
          const total = decimal(localPayment.amountExact ?? localPayment.amount);
          const remaining = refund
            ? total.minus(
                decimal(localPayment.amountRefundedExact ?? localPayment.amountRefunded ?? '0'),
              )
            : total;
          const resolved = requested ?? paymentAmount(remaining, code);
          if (decimal(resolved).gt(remaining))
            throw new Error('Stripe amount exceeds remaining balance');
          // markCompleted records the entire authorization. Do not create a
          // smaller provider capture that the local ledger cannot represent.
          if (!refund && !decimal(resolved).eq(total)) {
            throw new Error('Partial capture is unsupported by this payment mirror');
          }
          if (normalizedFee !== null && decimal(normalizedFee).gt(resolved)) {
            throw new Error('Stripe fee exceeds settlement amount');
          }
          toMinorUnits(resolved, code); // Fail invalid amounts before claiming dispatch.
          return resolved;
        },
      },
    });
    if (reservation.replay) return reservation;

    let provider = reservation.provider;
    if (!provider) {
      try {
        provider = await dispatch(reservation.resolvedAmount);
      } catch (error) {
        // A definite rejection lets the caller correct the request under a
        // fresh key. Network errors and ambiguous responses retain the claim.
        if (
          (error.status === 400 && error.stripeType === 'invalid_request_error') ||
          (error.status === 402 && error.stripeType === 'card_error')
        ) {
          this.store.failOperation(idempotencyKey, error.message);
        }
        throw error;
      }
    }
    const refresh = reservation.provider && reservation.provider.status !== 'succeeded';
    if (refresh) {
      const retrieve = refund ? this.adapter.retrieveRefund : this.adapter.retrievePaymentIntent;
      if (typeof retrieve !== 'function') {
        throw new Error('Pending Stripe settlement requires reconciliation before retry');
      }
      provider = refund
        ? await this.adapter.retrieveRefund(reservation.provider.id)
        : await this.adapter.retrievePaymentIntent(paymentIntentId, {
            expand: ['latest_charge.balance_transaction'],
          });
    }
    const reported = refund ? provider?.amount : provider?.amount_received;
    const expected = toMinorUnits(reservation.resolvedAmount, code);
    if (
      !provider?.id ||
      !provider.status ||
      (refresh && provider.id !== reservation.provider.id) ||
      (refund ? provider.payment_intent : provider.id) !== paymentIntentId ||
      !provider.currency ||
      currencyCode(provider.currency) !== code ||
      ((refund || provider.status === 'succeeded') && reported !== expected)
    ) {
      throw new Error('Stripe settlement response does not match the payment');
    }
    if (!reservation.provider || refresh) {
      this.store.recordProviderResponse(
        idempotencyKey,
        reservation.resolvedAmount,
        provider,
        reservation.existing,
      );
    }
    if (['failed', 'canceled'].includes(provider.status)) {
      throw new Error(`Stripe settlement ${provider.status}. Use a new idempotency key.`);
    }
    if (provider.status !== 'succeeded') {
      throw new Error('Pending Stripe settlement requires reconciliation before retry');
    }
    return { ...reservation, provider };
  }

  /**
   * Capture an authorized Stripe PaymentIntent, complete the StateSet payment, and post GL entry.
   */
  async captureCharge({
    paymentIntentId,
    amount = null,
    idempotencyKey,
    feeAmount = null,
    entryDate = null,
    actor = this.actor,
  }) {
    if (!paymentIntentId) throw new Error('paymentIntentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for captureCharge');

    const localPayment = await this.commerce.payments.getByExternalId(paymentIntentId);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${paymentIntentId}`);
    }
    const code = currencyCode(localPayment.currency);
    const reservation = await this._settlement({
      paymentIntentId,
      localPayment,
      amount,
      idempotencyKey,
      operation: 'capture_charge',
      fee: feeAmount,
      entryDate,
      dispatch: (resolved) =>
        this.adapter.capturePaymentIntent(
          paymentIntentId,
          {
            expand: ['latest_charge.balance_transaction'],
            ...(amount !== null ? { amount_to_capture: toMinorUnits(resolved, code) } : {}),
          },
          { idempotencyKey },
        ),
    });
    if (reservation.replay) return { ...reservation.response, replayed: true };
    const { provider: intent, resolvedAmount: captureAmount } = reservation;
    let payment = localPayment;
    if (!settledStatuses.has(payment.status)) {
      payment = await this.commerce.payments.markCompleted(payment.id);
    }

    let glResult = null;
    if (intent.status === 'succeeded' && this.autoReconcileGl) {
      const fee =
        feeAmount !== null
          ? paymentAmount(feeAmount, code, { allowZero: true })
          : await this._resolveChargeFee(intent, code);
      glResult = await this.reconciler.postCapture({
        eventKey: `capture:${intent.id}`,
        entryDate: isoDateFromUnix(intent.created, entryDate),
        grossAmount: captureAmount,
        feeAmount: fee,
        currency: code,
        description: `Stripe capture ${intent.id}`,
        actor,
      });
    }

    const response = {
      paymentIntent: intent,
      payment,
      glEntry: glResult?.journalEntry || null,
      replayed: false,
    };
    this.store.completeOperation(idempotencyKey, {
      externalId: intent.id,
      statesetId: payment.id,
      response,
    });
    return response;
  }

  /**
   * Cancel a pending or authorized Stripe PaymentIntent and cancel the local StateSet payment.
   */
  async cancelCharge({
    paymentIntentId,
    cancellationReason = 'requested_by_customer',
    idempotencyKey,
  }) {
    if (!paymentIntentId) throw new Error('paymentIntentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for cancelCharge');

    const requestHash = stableHashObject({ paymentIntentId, cancellationReason });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'cancel_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const intent = await this.adapter.cancelPaymentIntent(
        paymentIntentId,
        { cancellation_reason: cancellationReason },
        { idempotencyKey },
      );

      let payment = await this.commerce.payments.getByExternalId(paymentIntentId);
      if (payment && payment.status !== 'cancelled') {
        payment = await this.commerce.payments.cancel(payment.id);
      }

      const response = { paymentIntent: intent, payment, replayed: false };
      this.store.completeOperation(idempotencyKey, {
        externalId: intent.id,
        statesetId: payment?.id || null,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  /**
   * Issue a full or partial Stripe Refund, settle it in StateSet, and post the GL contra-revenue entry.
   */
  async refundCharge({
    paymentIntentId,
    amount = null,
    reason = 'requested_by_customer',
    idempotencyKey,
    feeRebate = '0',
    entryDate = null,
    actor = this.actor,
  }) {
    if (!paymentIntentId) throw new Error('paymentIntentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for refundCharge');

    const localPayment = await this.commerce.payments.getByExternalId(paymentIntentId);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${paymentIntentId}`);
    }
    const code = currencyCode(localPayment.currency);
    const reservation = await this._settlement({
      paymentIntentId,
      localPayment,
      amount,
      idempotencyKey,
      operation: 'refund_charge',
      reason,
      fee: feeRebate,
      entryDate,
      dispatch: (resolved) =>
        this.adapter.createRefund(
          {
            payment_intent: paymentIntentId,
            amount: toMinorUnits(resolved, code),
            reason,
          },
          { idempotencyKey },
        ),
    });
    if (reservation.replay) return { ...reservation.response, replayed: true };
    const { provider: stripeRefund, resolvedAmount: refundAmount } = reservation;
    let refund = await this.commerce.payments.createRefundExact({
      paymentId: localPayment.id,
      amount: refundAmount,
      reason,
      idempotencyKey: stripeRefund.id,
    });

    if (stripeRefund.status === 'succeeded' && refund.status !== 'completed') {
      refund = await this.commerce.payments.completeRefund(refund.id);
    }

    const updatedPayment = await this.commerce.payments.get(localPayment.id);

    let glResult = null;
    if (stripeRefund.status === 'succeeded' && this.autoReconcileGl) {
      glResult = await this.reconciler.postRefund({
        eventKey: `refund:${stripeRefund.id}`,
        entryDate: isoDateFromUnix(stripeRefund.created, entryDate),
        amount: refundAmount,
        feeRebate: paymentAmount(feeRebate, code, { allowZero: true }),
        currency: code,
        description: `Stripe refund ${stripeRefund.id} for ${paymentIntentId}`,
        actor,
      });
    }

    const response = {
      stripeRefund,
      refund,
      payment: updatedPayment,
      glEntry: glResult?.journalEntry || null,
      replayed: false,
    };
    this.store.completeOperation(idempotencyKey, {
      externalId: stripeRefund.id,
      statesetId: refund.id,
      response,
    });
    return response;
  }

  /**
   * Submit dispute evidence to Stripe and update durable dispute state.
   */
  async submitDisputeEvidence({ disputeId, evidence = {}, submit = true, idempotencyKey }) {
    if (!disputeId) throw new Error('disputeId is required');
    const stripeDispute = await this.adapter.submitDisputeEvidence(
      disputeId,
      { evidence, submit },
      idempotencyKey ? { idempotencyKey } : {},
    );
    const code = currencyCode(stripeDispute.currency || 'USD');
    const record = this.store.upsertDispute({
      disputeId: stripeDispute.id,
      paymentIntentId: stripeDispute.payment_intent || null,
      chargeId: stripeDispute.charge || null,
      amount: fromMinorUnits(stripeDispute.amount, code),
      currency: code,
      status: stripeDispute.status,
      reason: stripeDispute.reason || null,
      evidenceDueBy: timestampToIso(stripeDispute.evidence_details?.due_by),
      raw: stripeDispute,
    });
    return { stripeDispute, dispute: record };
  }

  /**
   * Verify and process a raw Stripe webhook HTTP body end-to-end with durable deduplication
   * and double-entry GL posting. Strictly fail-closed on signature verification.
   */
  async processWebhook(
    rawBody,
    signatureHeader,
    { toleranceSeconds = 300, actor = this.actor, retryIncomplete = true } = {},
  ) {
    const webhookSecret = this.adapter.config.webhookSecret;
    if (!webhookSecret) {
      const err = new Error('Stripe webhook secret is not configured (fail-closed)');
      err.statusCode = 401;
      throw err;
    }

    const verification = verifyStripeSignature(
      rawBody,
      signatureHeader,
      webhookSecret,
      toleranceSeconds,
    );
    if (!verification.valid) {
      const err = new Error(`Invalid Stripe webhook signature: ${verification.error}`);
      err.statusCode = 401;
      throw err;
    }

    let event;
    try {
      event = JSON.parse(rawBody);
    } catch {
      const err = new Error('Malformed Stripe webhook JSON payload');
      err.statusCode = 400;
      throw err;
    }

    if (!event?.id || !event?.type || !event?.data?.object) {
      const err = new Error('Stripe webhook missing required id, type, or data.object fields');
      err.statusCode = 400;
      throw err;
    }

    const payloadHash = sha256Hex(rawBody);
    const claim = this.store.claimWebhookEvent({
      eventId: event.id,
      eventType: event.type,
      stripeAccount: event.account || this.adapter.config.stripeAccountId || '',
      payloadHash,
      retryIncomplete,
    });
    if (!claim.claimed) {
      return {
        eventId: event.id,
        eventType: event.type,
        duplicate: true,
        result: claim.result,
      };
    }

    try {
      const result = await this._handleVerifiedEvent(event, actor);
      this.store.completeWebhookEvent(event.id, result);
      return { eventId: event.id, eventType: event.type, duplicate: false, result };
    } catch (error) {
      this.store.failWebhookEvent(event.id, error.message);
      throw error;
    }
  }

  async _handleVerifiedEvent(event, actor) {
    const obj = event.data.object;
    const entryDate = isoDateFromUnix(event.created || obj.created);

    switch (event.type) {
      case 'payment_intent.succeeded': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount_received ?? obj.amount, code);
        let payment = await this.commerce.payments.getByExternalId(obj.id);
        if (!payment) {
          payment = await this.commerce.payments.createExact({
            amount,
            currency: code,
            orderId: obj.metadata?.stateset_order_id || undefined,
            customerId: obj.metadata?.stateset_customer_id || undefined,
            paymentMethod: 'credit_card',
            idempotencyKey: `stripe:${obj.id}`,
            externalId: obj.id,
          });
        }
        if (
          currencyCode(payment.currency) !== code ||
          !decimal(payment.amountExact ?? payment.amount).eq(amount)
        ) {
          throw new Error('Stripe capture webhook does not match the payment');
        }
        if (!settledStatuses.has(payment.status)) {
          payment = await this.commerce.payments.markCompleted(payment.id);
        }
        let glResult = null;
        if (this.autoReconcileGl) {
          const fee = await this._resolveChargeFee(obj, code);
          glResult = await this.reconciler.postCapture({
            eventKey: `capture:${obj.id}`,
            entryDate,
            grossAmount: amount,
            feeAmount: fee,
            currency: code,
            description: `Stripe webhook capture ${obj.id}`,
            actor,
          });
        }
        return {
          action: 'payment_completed',
          paymentId: payment.id,
          externalId: obj.id,
          glEntryId: glResult?.journalEntry?.id || null,
        };
      }

      case 'payment_intent.payment_failed': {
        const payment = await this.commerce.payments.getByExternalId(obj.id);
        if (!payment) {
          return { action: 'ignored_unmatched_payment', externalId: obj.id };
        }
        if (settledStatuses.has(payment.status)) {
          return { action: 'ignored_stale_payment_event', externalId: obj.id };
        }
        const reason = obj.last_payment_error?.message || 'Stripe payment failed';
        const code = obj.last_payment_error?.code || undefined;
        const failed = await this.commerce.payments.markFailed(payment.id, reason, code);
        return { action: 'payment_failed', paymentId: failed.id, externalId: obj.id };
      }

      case 'payment_intent.canceled': {
        const payment = await this.commerce.payments.getByExternalId(obj.id);
        if (!payment) {
          return { action: 'ignored_unmatched_payment', externalId: obj.id };
        }
        if (settledStatuses.has(payment.status)) {
          return { action: 'ignored_stale_payment_event', externalId: obj.id };
        }
        const cancelled =
          payment.status === 'cancelled'
            ? payment
            : await this.commerce.payments.cancel(payment.id);
        return { action: 'payment_cancelled', paymentId: cancelled.id, externalId: obj.id };
      }

      case 'charge.refunded': {
        const piId = obj.payment_intent;
        const payment = piId ? await this.commerce.payments.getByExternalId(piId) : null;
        if (!payment) {
          return { action: 'ignored_unmatched_payment', externalId: piId || obj.id };
        }
        const code = currencyCode(obj.currency || payment.currency);
        const refunds = obj.refunds?.data || [];
        const processedRefunds = [];

        for (const r of refunds) {
          if (r.status !== 'succeeded') continue;
          const rAmt = fromMinorUnits(r.amount, code);
          let localRefund = await this.commerce.payments.createRefundExact({
            paymentId: payment.id,
            amount: rAmt,
            reason: r.reason || 'stripe_webhook_refund',
            idempotencyKey: r.id,
          });
          if (localRefund.status !== 'completed') {
            localRefund = await this.commerce.payments.completeRefund(localRefund.id);
          }
          let glEntryId = null;
          if (this.autoReconcileGl) {
            const glRes = await this.reconciler.postRefund({
              eventKey: `refund:${r.id}`,
              entryDate: isoDateFromUnix(r.created || event.created),
              amount: rAmt,
              currency: code,
              description: `Stripe webhook refund ${r.id}`,
              actor,
            });
            glEntryId = glRes.journalEntry?.id || null;
          }
          processedRefunds.push({ stripeRefundId: r.id, refundId: localRefund.id, glEntryId });
        }

        return {
          action: 'refunds_synced',
          paymentId: payment.id,
          refunds: processedRefunds,
        };
      }

      case 'charge.dispute.created':
      case 'charge.dispute.updated': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount, code);
        const payment = obj.payment_intent
          ? await this.commerce.payments.getByExternalId(obj.payment_intent)
          : null;
        if (payment && payment.status !== 'disputed') {
          await this.commerce.payments.update(payment.id, {
            status: 'disputed',
            metadata: JSON.stringify({
              stripe_dispute_id: obj.id,
              stripe_dispute_status: obj.status,
              stripe_dispute_reason: obj.reason || null,
            }),
          });
        }
        const dispute = this.store.upsertDispute({
          disputeId: obj.id,
          paymentIntentId: obj.payment_intent || null,
          chargeId: obj.charge || null,
          statesetPaymentId: payment?.id || null,
          amount,
          currency: code,
          status: obj.status,
          reason: obj.reason || null,
          evidenceDueBy: timestampToIso(obj.evidence_details?.due_by),
          raw: obj,
        });
        return {
          action: event.type === 'charge.dispute.created' ? 'dispute_opened' : 'dispute_updated',
          disputeId: dispute.dispute_id,
          paymentId: payment?.id || null,
          status: dispute.status,
        };
      }

      case 'charge.dispute.funds_withdrawn': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount, code);
        const feeMinor = (obj.balance_transactions || []).reduce(
          (acc, tx) => acc + (Number.isInteger(tx.fee) ? Math.abs(tx.fee) : 0),
          0,
        );
        const disputeFee = fromMinorUnits(feeMinor, code);
        const payment = obj.payment_intent
          ? await this.commerce.payments.getByExternalId(obj.payment_intent)
          : null;

        this.store.upsertDispute({
          disputeId: obj.id,
          paymentIntentId: obj.payment_intent || null,
          chargeId: obj.charge || null,
          statesetPaymentId: payment?.id || null,
          amount,
          currency: code,
          status: obj.status,
          reason: obj.reason || null,
          fundsWithdrawn: true,
          raw: obj,
        });

        let glEntryId = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeWithdrawn({
            eventKey: `dispute_withdrawn:${obj.id}`,
            entryDate,
            amount,
            disputeFee,
            currency: code,
            description: `Stripe dispute funds withdrawn ${obj.id}`,
            actor,
          });
          glEntryId = glRes.journalEntry?.id || null;
        }
        return {
          action: 'dispute_funds_withdrawn',
          disputeId: obj.id,
          amount,
          disputeFee,
          glEntryId,
        };
      }

      case 'charge.dispute.funds_reinstated': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount, code);
        const feeRebateMinor = (obj.balance_transactions || []).reduce(
          (acc, tx) => acc + (Number.isInteger(tx.fee) && tx.fee < 0 ? Math.abs(tx.fee) : 0),
          0,
        );
        const feeRebate = fromMinorUnits(feeRebateMinor, code);

        this.store.upsertDispute({
          disputeId: obj.id,
          paymentIntentId: obj.payment_intent || null,
          chargeId: obj.charge || null,
          amount,
          currency: code,
          status: obj.status,
          fundsReinstated: true,
          outcome: 'won',
          raw: obj,
        });

        let glEntryId = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeReinstated({
            eventKey: `dispute_reinstated:${obj.id}`,
            entryDate,
            amount,
            feeRebate,
            currency: code,
            description: `Stripe dispute funds reinstated ${obj.id}`,
            actor,
          });
          glEntryId = glRes.journalEntry?.id || null;
        }
        return {
          action: 'dispute_funds_reinstated',
          disputeId: obj.id,
          amount,
          feeRebate,
          glEntryId,
        };
      }

      case 'charge.dispute.closed': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount, code);
        const outcome = obj.status === 'won' ? 'won' : obj.status === 'lost' ? 'lost' : obj.status;
        const existingDispute = this.store.getDispute(obj.id);
        const payment = obj.payment_intent
          ? await this.commerce.payments.getByExternalId(obj.payment_intent)
          : null;

        this.store.upsertDispute({
          disputeId: obj.id,
          paymentIntentId: obj.payment_intent || null,
          chargeId: obj.charge || null,
          statesetPaymentId: payment?.id || null,
          amount,
          currency: code,
          status: obj.status,
          outcome,
          raw: obj,
        });

        if (outcome === 'won' && payment && payment.status === 'disputed') {
          await this.commerce.payments.update(payment.id, {
            status: 'completed',
            metadata: JSON.stringify({ stripe_dispute_id: obj.id, stripe_dispute_outcome: 'won' }),
          });
        }

        let glEntryId = null;
        if (outcome === 'lost' && this.autoReconcileGl && existingDispute?.funds_withdrawn) {
          const glRes = await this.reconciler.postDisputeLost({
            eventKey: `dispute_lost:${obj.id}`,
            entryDate,
            amount,
            currency: code,
            description: `Stripe dispute lost ${obj.id}`,
            actor,
          });
          glEntryId = glRes.journalEntry?.id || null;
        }

        return {
          action: 'dispute_closed',
          disputeId: obj.id,
          outcome,
          glEntryId,
        };
      }

      case 'payout.paid': {
        const code = currencyCode(obj.currency || 'USD');
        const amount = fromMinorUnits(obj.amount, code);
        let glEntryId = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postPayout({
            eventKey: `payout:${obj.id}`,
            entryDate: isoDateFromUnix(obj.arrival_date || event.created),
            amount,
            currency: code,
            description: `Stripe payout ${obj.id}`,
            actor,
          });
          glEntryId = glRes.journalEntry?.id || null;
        }
        return {
          action: 'payout_settled',
          payoutId: obj.id,
          amount,
          currency: code,
          glEntryId,
        };
      }

      default:
        return { action: 'ignored', eventType: event.type };
    }
  }

  /**
   * Reconcile Stripe payments and dispute holds against the StateSet General Ledger.
   */
  async reconcile({ asOfDate = new Date().toISOString().slice(0, 10), currency = 'USD' } = {}) {
    return this.reconciler.reconcileWithGeneralLedger({
      asOfDate,
      currency,
      disputes: this.store.listDisputes(),
    });
  }
}
