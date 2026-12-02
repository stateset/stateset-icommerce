/**
 * A2A Store — split payments and split recipients.
 *
 * Extracted verbatim from `cli/src/a2a/store.js` (Aug 2026 decomposition).
 */

import { randomUUID } from 'node:crypto';
import { getKnownAssetDecimals, toSmallestUnitExact, fromSmallestUnitExact } from '../assets.js';
import { validateSplitAmounts } from '../split-money.js';
import { normalizePaymentMoney } from '../payment-money.js';

/**
 * A2A Store — split payments and split recipients.
 *
 * Methods are copied verbatim onto `A2AStore.prototype` by `applyStoreMixins()`
 * in `../store.js`; this class is never instantiated on its own.
 * Every method runs with `this` bound to the owning A2AStore (`this.db` is the
 * open better-sqlite3 handle).
 *
 * @this {import('../store.js').A2AStore}
 */
export class A2ASplitsMethods {
  // ===========================================================================
  // Split Payments
  // ===========================================================================

  /** A split becomes visible only after its complete allocation has committed. */
  createSplitPaymentWithRecipients(split, recipients) {
    this.init();
    validateSplitAmounts(split, recipients);
    return this.db
      .transaction(() => {
        const parent = this.createSplitPayment(split);
        for (const recipient of recipients) {
          if (recipient.split_payment_id !== parent.id)
            throw new Error('Split recipient belongs to another split');
          this.createSplitRecipient(recipient);
        }
        return this.getSplitPayment(parent.id);
      })
      .immediate();
  }

  createSplitPayment(split) {
    this.init();
    const id = split.id || randomUUID();
    const now = new Date().toISOString();

    this.db
      .prepare(
        `INSERT INTO a2a_split_payments (
        id, status, sender_address, total_amount, total_amount_decimal,
        asset, network, split_type, platform_fee_percent, platform_fee_amount,
        platform_fee_address, memo, reference_type, reference_id,
        metadata, created_at, updated_at, completed_at, asset_decimals
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        split.status || 'pending',
        split.sender_address,
        toSmallestUnitExact(split.total_amount, 0).toString(),
        fromSmallestUnitExact(
          toSmallestUnitExact(
            split.total_amount_decimal,
            getKnownAssetDecimals(split.asset || 'USDC'),
          ),
          getKnownAssetDecimals(split.asset || 'USDC'),
        ),
        split.asset || 'USDC',
        split.network || 'set_chain',
        split.split_type || 'percentage',
        split.platform_fee_percent === null || split.platform_fee_percent === undefined
          ? null
          : String(split.platform_fee_percent),
        split.platform_fee_amount === null || split.platform_fee_amount === undefined
          ? null
          : toSmallestUnitExact(split.platform_fee_amount, 0).toString(),
        split.platform_fee_address || null,
        split.memo || null,
        split.reference_type || null,
        split.reference_id || null,
        split.metadata || null,
        split.created_at || now,
        split.updated_at || now,
        split.completed_at || null,
        getKnownAssetDecimals(split.asset || 'USDC'),
      );

    return this.getSplitPayment(id);
  }

  getSplitPayment(id) {
    this.init();
    const row = this.db.prepare('SELECT * FROM a2a_split_payments WHERE id = ?').get(id);
    if (!row) return null;
    const recipients = this.listSplitRecipients(id);
    return { ...row, recipients };
  }

  /** Reconcile local durable payment evidence without issuing another transfer. */
  reconcileSplitPayment(id) {
    this.init();
    return this.db
      .transaction(() => {
        const split = this.getSplitPayment(id);
        if (!split) throw new Error('Split payment not found');
        if (split.status === 'pending') throw new Error('Split payment has not been executed');
        validateSplitAmounts(split);
        const statuses = [];
        for (const recipient of split.recipients) {
          if (BigInt(recipient.share_amount) === 0n) {
            this.updateSplitRecipient(recipient.id, { status: 'completed' });
            statuses.push('completed');
            continue;
          }
          const payment = this.getPaymentByIdempotencyKey(`a2a-split:${id}:${recipient.id}`);
          if (!payment) {
            // A custom adapter's acknowledged completion remains its evidence.
            // Missing local records never prove an interrupted transfer failed.
            const terminal = ['completed', 'failed'].includes(recipient.status);
            statuses.push(terminal ? recipient.status : 'unknown');
            if (!terminal) this.updateSplitRecipient(recipient.id, { status: 'unknown' });
            continue;
          }
          normalizePaymentMoney(payment);
          if (
            payment.sender_address !== split.sender_address ||
            payment.recipient_address !== recipient.recipient_address ||
            payment.asset !== split.asset.toUpperCase() ||
            payment.network !== split.network.toLowerCase() ||
            BigInt(payment.amount) !== BigInt(recipient.share_amount) ||
            (recipient.payment_id && recipient.payment_id !== payment.id)
          ) {
            throw new Error('Split payment evidence does not match its allocation');
          }
          const status = ['completed', 'failed'].includes(payment.status)
            ? payment.status
            : 'processing';
          this.updateSplitRecipient(recipient.id, { status, payment_id: payment.id });
          statuses.push(status);
        }
        const unresolved = statuses.some((status) => !['completed', 'failed'].includes(status));
        const status = unresolved
          ? 'processing'
          : statuses.every((status) => status === 'completed')
            ? 'completed'
            : statuses.every((status) => status === 'failed')
              ? 'failed'
              : 'partial';
        return this.updateSplitPayment(id, {
          status,
          completed_at:
            status === 'completed' ? split.completed_at || new Date().toISOString() : null,
        });
      })
      .immediate();
  }

  /** Claim once across service instances and database connections before paying. */
  claimSplitPayment(id) {
    this.init();
    return this.db
      .transaction(() => {
        const split = this.getSplitPayment(id);
        if (!split) throw new Error('Split payment not found');
        validateSplitAmounts(split);
        const claimed = this.db
          .prepare(
            `UPDATE a2a_split_payments SET status = 'processing', updated_at = ?
           WHERE id = ? AND status = 'pending'`,
          )
          .run(new Date().toISOString(), id);
        if (claimed.changes !== 1) {
          const current = this.getSplitPayment(id);
          if (!current) throw new Error('Split payment not found');
          throw new Error(
            `Cannot execute split payment in status: ${current.status}. Expected: pending`,
          );
        }
        return this.getSplitPayment(id);
      })
      .immediate();
  }

  updateSplitPayment(id, updates) {
    this.init();
    this._validateUpdateKeys('a2a_split_payments', Object.keys(updates));
    const fields = [];
    const values = [];

    for (const [key, value] of Object.entries(updates)) {
      if (value !== undefined) {
        fields.push(`${key} = ?`);
        values.push(value);
      }
    }

    if (fields.length === 0) return this.getSplitPayment(id);

    fields.push('updated_at = ?');
    values.push(new Date().toISOString());
    values.push(id);

    this.db
      .prepare(`UPDATE a2a_split_payments SET ${fields.join(', ')} WHERE id = ?`)
      .run(...values);
    return this.getSplitPayment(id);
  }

  listSplitPayments(filter = {}) {
    this.init();
    const conditions = [];
    const params = [];

    if (filter.sender_address) {
      conditions.push('sender_address = ?');
      params.push(filter.sender_address);
    }
    if (filter.status) {
      conditions.push('status = ?');
      params.push(filter.status);
    }

    const where = conditions.length > 0 ? `WHERE ${conditions.join(' AND ')}` : '';
    const limit = filter.limit || 50;
    const offset = filter.offset || 0;

    return this.db
      .prepare(
        `SELECT * FROM a2a_split_payments ${where} ORDER BY created_at DESC LIMIT ? OFFSET ?`,
      )
      .all(...params, limit, offset);
  }

  // ===========================================================================
  // Split Recipients
  // ===========================================================================

  createSplitRecipient(recipient) {
    this.init();
    const parent = this.getSplitPayment(recipient.split_payment_id);
    if (!parent || parent.status !== 'pending')
      throw new Error('Recipients can only be added to a pending split');
    const id = recipient.id || randomUUID();
    const now = new Date().toISOString();

    const inserted = this.db
      .prepare(
        `INSERT INTO a2a_split_recipients (
        id, split_payment_id, recipient_address, share_percent,
        share_amount, share_amount_decimal, payment_id, status,
        created_at, updated_at
      ) SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?
        WHERE EXISTS (SELECT 1 FROM a2a_split_payments WHERE id = ? AND status = 'pending')`,
      )
      .run(
        id,
        recipient.split_payment_id,
        recipient.recipient_address,
        recipient.share_percent === null || recipient.share_percent === undefined
          ? null
          : String(recipient.share_percent),
        recipient.share_amount === null || recipient.share_amount === undefined
          ? null
          : toSmallestUnitExact(recipient.share_amount, 0).toString(),
        recipient.share_amount_decimal === null || recipient.share_amount_decimal === undefined
          ? null
          : String(recipient.share_amount_decimal),
        recipient.payment_id || null,
        recipient.status || 'pending',
        recipient.created_at || now,
        recipient.updated_at || now,
        recipient.split_payment_id,
      );
    if (inserted.changes !== 1) throw new Error('Recipients can only be added to a pending split');

    return this.getSplitRecipient(id);
  }

  getSplitRecipient(id) {
    this.init();
    return this.db.prepare('SELECT * FROM a2a_split_recipients WHERE id = ?').get(id) || null;
  }

  updateSplitRecipient(id, updates) {
    this.init();
    this._validateUpdateKeys('a2a_split_recipients', Object.keys(updates));
    const fields = [];
    const values = [];

    for (const [key, value] of Object.entries(updates)) {
      if (value !== undefined) {
        fields.push(`${key} = ?`);
        values.push(value);
      }
    }

    if (fields.length === 0) return this.getSplitRecipient(id);

    const changesAllocation = Object.keys(updates).some((key) =>
      ['recipient_address', 'share_percent', 'share_amount', 'share_amount_decimal'].includes(key),
    );

    fields.push('updated_at = ?');
    values.push(new Date().toISOString());
    values.push(id);

    const guard = changesAllocation
      ? " AND split_payment_id IN (SELECT id FROM a2a_split_payments WHERE status = 'pending')"
      : '';
    const result = this.db
      .prepare(`UPDATE a2a_split_recipients SET ${fields.join(', ')} WHERE id = ?${guard}`)
      .run(...values);
    if (changesAllocation && result.changes !== 1)
      throw new Error('Claimed split allocation is immutable');
    return this.getSplitRecipient(id);
  }

  listSplitRecipients(splitPaymentId) {
    this.init();
    return this.db
      .prepare(
        'SELECT * FROM a2a_split_recipients WHERE split_payment_id = ? ORDER BY created_at ASC',
      )
      .all(splitPaymentId);
  }
}
