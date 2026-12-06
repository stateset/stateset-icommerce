/**
 * Live Checkout.com Payment Rail + Durable Webhook Inbox + Double-Entry GL Reconciliation
 *
 * Security & accounting invariants:
 * - Credentials come from operator-owned environment/config ONLY (never model tool arguments).
 * - Live keys/mode are refused unless `allowLive: true` is explicitly set.
 * - All money arithmetic uses exact decimal primitives — zero floats.
 * - Webhook ingestion is strictly fail-closed on `Cko-Signature` HMAC-SHA256 verification,
 *   persisted in a durable SQLite inbox with payload-hash conflict detection.
 * - Settled captures, fees, refunds, disputes, and payouts post idempotent, balanced
 *   double-entry journal entries into `commerce.generalLedger`.
 */

import {
  currencyCode,
  decimal,
  formatMoney,
  fromMinorUnits,
  paymentAmount,
  toMinorUnits,
} from '../../tools/providers/money.js';
import {
  BaseGlReconciler,
  BaseRailStore,
  deterministicRailEventUuid,
  isoDateFromTimestamp,
  sha256Hex,
  stableHashObject,
} from '../live-rail-base.js';
import { verifyCheckoutComSignature } from './signature.js';
import { CheckoutComAdapter } from './index.js';

export const CHECKOUT_COM_GL_ACCOUNTS = Object.freeze({
  CASH: { number: '1010', name: 'Cash - Operating', type: 'asset' },
  CLEARING: { number: '1021', name: 'Checkout.com Clearing', type: 'asset' },
  DISPUTE_HOLD: { number: '1026', name: 'Checkout.com Dispute Hold', type: 'asset' },
  REVENUE: { number: '4010', name: 'Sales Revenue', type: 'revenue' },
  REFUNDS: { number: '4020', name: 'Sales Returns and Refunds', type: 'revenue' },
  PROCESSING_FEES: { number: '5200', name: 'Payment Processing Fees', type: 'expense' },
  CHARGEBACK_LOSS: { number: '5210', name: 'Chargeback and Dispute Losses', type: 'expense' },
});

/**
 * Load operator-owned Checkout.com configuration strictly from environment variables.
 * Refuses live mode unless `allowLive: true` is explicitly supplied.
 *
 * @param {Record<string, string|undefined>} [env=process.env]
 * @param {{ allowLive?: boolean, requireWebhookSecret?: boolean }} [options]
 */
export function loadCheckoutComConfigFromEnv(
  env = process.env,
  { allowLive = false, requireWebhookSecret = false } = {},
) {
  const secretKey = (env.CHECKOUT_COM_SECRET_KEY || '').trim();
  const webhookSecret = (env.CHECKOUT_COM_WEBHOOK_SECRET || '').trim();
  const authorizationKey = (env.CHECKOUT_COM_WEBHOOK_AUTH_KEY || '').trim() || undefined;
  const processingChannelId = (env.CHECKOUT_COM_PROCESSING_CHANNEL_ID || '').trim() || undefined;
  const sandboxEnv = (env.CHECKOUT_COM_SANDBOX || '').trim().toLowerCase();

  if (!secretKey) {
    throw new Error('CHECKOUT_COM_SECRET_KEY is required in operator environment');
  }
  const isExplicitLive = sandboxEnv === 'false' || sandboxEnv === '0' || sandboxEnv === 'live';
  const isSandboxKey = secretKey.startsWith('sk_sbox_') || secretKey.startsWith('sk_test_');
  const sandbox = isExplicitLive ? false : sandboxEnv === 'true' ? true : isSandboxKey;

  if (!sandbox && !allowLive) {
    throw new Error(
      'Refusing live Checkout.com credentials without explicit allowLive: true operator authorization',
    );
  }
  if (requireWebhookSecret && !webhookSecret) {
    throw new Error('CHECKOUT_COM_WEBHOOK_SECRET is required in operator environment');
  }

  return {
    secretKey,
    webhookSecret: webhookSecret || undefined,
    authorizationKey,
    processingChannelId,
    sandbox,
    mode: sandbox ? 'sandbox' : 'live',
  };
}

export function deterministicCheckoutComEventUuid(eventKey, channelId = 'default') {
  return deterministicRailEventUuid('checkout_com', eventKey, channelId);
}

export class CheckoutComRailStore extends BaseRailStore {
  constructor(dbOrPath = ':memory:') {
    super('checkout_com', dbOrPath);
  }
}

export class CheckoutComGlReconciler extends BaseGlReconciler {
  constructor(commerce, options = {}) {
    super(commerce, {
      provider: 'checkout_com',
      label: 'Checkout.com',
      glAccounts: CHECKOUT_COM_GL_ACCOUNTS,
      accountScope: options.processingChannelId || 'default',
      actor: options.actor || 'system:checkout-com-rail',
    });
  }
}

export class CheckoutComLiveRail {
  /**
   * @param {Object} options
   * @param {Object} options.commerce - `@stateset/embedded` Commerce instance
   * @param {Object} [options.config] - CheckoutComAdapter config
   * @param {CheckoutComAdapter} [options.adapter]
   * @param {CheckoutComRailStore|string} [options.store=':memory:']
   * @param {boolean} [options.autoReconcileGl=true]
   * @param {string} [options.actor='system:checkout-com-rail']
   */
  constructor({
    commerce,
    config = {},
    adapter = null,
    store = ':memory:',
    autoReconcileGl = true,
    actor = 'system:checkout-com-rail',
  }) {
    if (!commerce || !commerce.payments) {
      throw new Error('CheckoutComLiveRail requires a Commerce instance with payments');
    }
    this.commerce = commerce;
    this.config = config;
    this.adapter = adapter || new CheckoutComAdapter(config);
    this.store = store instanceof CheckoutComRailStore ? store : new CheckoutComRailStore(store);
    this.autoReconcileGl = autoReconcileGl;
    this.actor = actor;
    this.reconciler = new CheckoutComGlReconciler(commerce, {
      processingChannelId: config.processingChannelId || 'default',
      actor,
    });
  }

  close() {
    this.store.close();
  }

  /**
   * Authorize (or capture immediately when `capture: true`) via Checkout.com,
   * record the native StateSet payment, and post GL when settled immediately.
   */
  async createCharge({
    amount,
    currency = 'USD',
    token = null,
    source = null,
    capture = false,
    orderId = null,
    customerId = null,
    description = null,
    idempotencyKey,
    feeAmount = '0',
    entryDate = null,
    actor = this.actor,
  }) {
    if (!idempotencyKey) throw new Error('idempotencyKey is required for createCharge');
    const code = currencyCode(currency);
    const normalizedAmount = paymentAmount(amount, code);
    const resolvedSource =
      source ||
      (token
        ? String(token).startsWith('src_')
          ? { type: 'id', id: String(token) }
          : { type: 'token', token: String(token) }
        : null);
    if (!resolvedSource) {
      throw new Error('token or source is required for Checkout.com createCharge');
    }

    const requestHash = stableHashObject({
      amount: normalizedAmount,
      currency: code,
      capture,
      orderId,
      customerId,
      source: resolvedSource,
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
      const ckoPayment = await this.adapter.requestPayment(
        {
          source: resolvedSource,
          amount: toMinorUnits(normalizedAmount, code),
          currency: code,
          capture: Boolean(capture),
          reference: orderId || idempotencyKey,
          ...(description ? { description } : {}),
          metadata: {
            stateset_request: idempotencyKey,
            ...(orderId ? { stateset_order_id: orderId } : {}),
          },
        },
        { idempotencyKey },
      );

      let payment = await this.commerce.payments.getByExternalId(ckoPayment.id);
      if (!payment) {
        payment = await this.commerce.payments.createExact({
          amount: normalizedAmount,
          currency: code,
          orderId: orderId || undefined,
          customerId: customerId || undefined,
          paymentMethod: 'credit_card',
          idempotencyKey,
          externalId: ckoPayment.id,
        });
      }

      let glResult = null;
      if (['Captured', 'Paid'].includes(ckoPayment.status)) {
        if (payment.status !== 'completed') {
          payment = await this.commerce.payments.markCompleted(payment.id);
        }
        if (this.autoReconcileGl) {
          glResult = await this.reconciler.postCapture({
            eventKey: `capture:${ckoPayment.id}`,
            entryDate: isoDateFromTimestamp(ckoPayment.processed_on, entryDate),
            grossAmount: normalizedAmount,
            feeAmount: paymentAmount(feeAmount, code, { allowZero: true }),
            currency: code,
            description: `Checkout.com capture ${ckoPayment.id}`,
            actor,
          });
        }
      } else if (ckoPayment.status === 'Authorized' && payment.status === 'pending') {
        payment = await this.commerce.payments.update(payment.id, {
          status: 'processing',
          metadata: JSON.stringify({ processor: 'checkout_com', cko_status: 'Authorized' }),
        });
      } else if (ckoPayment.status === 'Declined' || ckoPayment.approved === false) {
        payment = await this.commerce.payments.markFailed(
          payment.id,
          ckoPayment.response_summary || 'Checkout.com declined payment',
          ckoPayment.response_code || 'card_declined',
        );
      }

      const response = {
        ckoPayment,
        payment,
        glEntry: glResult?.journalEntry || null,
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId: ckoPayment.id,
        statesetId: payment.id,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  /**
   * Request capture on an authorized Checkout.com payment.
   * Checkout.com captures asynchronously (`action_id` 202); settlement and GL posting
   * occur when `payment_captured` arrives (or immediately if status is already `Captured`).
   */
  async captureCharge({
    paymentId,
    amount = null,
    idempotencyKey,
    feeAmount = '0',
    entryDate = null,
    actor = this.actor,
  }) {
    if (!paymentId) throw new Error('paymentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for captureCharge');

    const localPayment = await this.commerce.payments.getByExternalId(paymentId);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${paymentId}`);
    }
    const code = currencyCode(localPayment.currency);
    const captureAmount =
      amount !== null
        ? paymentAmount(amount, code)
        : localPayment.amountExact || localPayment.amount;

    const requestHash = stableHashObject({ paymentId, amount: captureAmount });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'capture_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const ckoCapture = await this.adapter.capturePayment(
        paymentId,
        { amount: toMinorUnits(captureAmount, code), reference: idempotencyKey },
        { idempotencyKey },
      );

      let payment = localPayment;
      let glResult = null;
      if (['Captured', 'Paid'].includes(ckoCapture.status)) {
        if (payment.status !== 'completed') {
          payment = await this.commerce.payments.markCompleted(payment.id);
        }
        if (this.autoReconcileGl) {
          glResult = await this.reconciler.postCapture({
            eventKey: `capture:${paymentId}`,
            entryDate: isoDateFromTimestamp(ckoCapture.processed_on, entryDate),
            grossAmount: captureAmount,
            feeAmount: paymentAmount(feeAmount, code, { allowZero: true }),
            currency: code,
            description: `Checkout.com capture ${paymentId}`,
            actor,
          });
        }
      }

      const response = {
        ckoCapture,
        payment,
        glEntry: glResult?.journalEntry || null,
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId: ckoCapture.action_id || paymentId,
        statesetId: payment.id,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  /**
   * Void an authorized Checkout.com payment.
   */
  async voidCharge({ paymentId, idempotencyKey }) {
    if (!paymentId) throw new Error('paymentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for voidCharge');

    const requestHash = stableHashObject({ paymentId });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'void_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const ckoVoid = await this.adapter.voidPayment(
        paymentId,
        { reference: idempotencyKey },
        { idempotencyKey },
      );
      let payment = await this.commerce.payments.getByExternalId(paymentId);
      if (payment && payment.status !== 'cancelled') {
        payment = await this.commerce.payments.cancel(payment.id);
      }
      const response = { ckoVoid, payment, replayed: false };
      this.store.completeOperation(idempotencyKey, {
        externalId: ckoVoid.action_id || paymentId,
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
   * Request a full or partial refund on a captured Checkout.com payment.
   * Reserves the exact refund row keyed by `action_id`; completion & GL posting occur
   * on `payment_refunded` webhook (or immediately if synchronously approved).
   */
  async refundCharge({
    paymentId,
    amount = null,
    reason = 'requested_by_customer',
    idempotencyKey,
    feeRebate = '0',
    entryDate = null,
    actor = this.actor,
  }) {
    if (!paymentId) throw new Error('paymentId is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for refundCharge');

    const localPayment = await this.commerce.payments.getByExternalId(paymentId);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${paymentId}`);
    }
    const code = currencyCode(localPayment.currency);
    const remaining = decimal(localPayment.amountExact || localPayment.amount).minus(
      decimal(localPayment.amountRefundedExact || localPayment.amountRefunded || '0'),
    );
    const refundAmount =
      amount !== null ? paymentAmount(amount, code) : formatMoney(remaining, code);

    const requestHash = stableHashObject({ paymentId, amount: refundAmount, reason });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'refund_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const ckoRefund = await this.adapter.refundPayment(
        paymentId,
        { amount: toMinorUnits(refundAmount, code), reference: idempotencyKey },
        { idempotencyKey },
      );
      const refundKey = ckoRefund.action_id || idempotencyKey;
      let refund = await this.commerce.payments.createRefundExact({
        paymentId: localPayment.id,
        amount: refundAmount,
        reason,
        idempotencyKey: refundKey,
      });

      let glResult = null;
      if (ckoRefund.status === 'Refunded' && ckoRefund.approved === true) {
        if (refund.status !== 'completed') {
          refund = await this.commerce.payments.completeRefund(refund.id);
        }
        if (this.autoReconcileGl) {
          glResult = await this.reconciler.postRefund({
            eventKey: `refund:${refundKey}`,
            entryDate: isoDateFromTimestamp(ckoRefund.processed_on, entryDate),
            amount: refundAmount,
            feeRebate: paymentAmount(feeRebate, code, { allowZero: true }),
            currency: code,
            description: `Checkout.com refund ${refundKey} for ${paymentId}`,
            actor,
          });
        }
      }

      const updatedPayment = await this.commerce.payments.get(localPayment.id);
      const response = {
        ckoRefund,
        refund,
        payment: updatedPayment,
        glEntry: glResult?.journalEntry || null,
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId: refundKey,
        statesetId: refund.id,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  /**
   * Verify a Checkout.com webhook fail-closed, claim it in the durable SQLite inbox,
   * mutate StateSet payments/refunds/disputes, and post balanced double-entry GL entries.
   */
  async processWebhook(rawBody, signatureHeader, { authorizationHeader = null } = {}) {
    const secret = this.config.webhookSecret || this.adapter.config.webhookSecret;
    if (!secret) {
      const err = new Error('Checkout.com webhook secret is not configured (fail-closed)');
      err.statusCode = 500;
      throw err;
    }
    const verification = verifyCheckoutComSignature(rawBody, signatureHeader, secret, {
      authorizationKey: this.config.authorizationKey || this.adapter.config.authorizationKey,
      authorizationHeader,
    });
    if (!verification.valid) {
      const err = new Error(`Invalid Checkout.com webhook signature: ${verification.error}`);
      err.statusCode = 401;
      throw err;
    }

    let event;
    try {
      event = JSON.parse(rawBody);
    } catch {
      const err = new Error('Invalid JSON in Checkout.com webhook body');
      err.statusCode = 400;
      throw err;
    }

    const eventType = String(event.type || '');
    const eventId = String(
      event.id || `${eventType}:${event.data?.action_id || event.data?.id || ''}`,
    );
    if (!eventId || !eventType) {
      const err = new Error('Checkout.com webhook missing id or type');
      err.statusCode = 400;
      throw err;
    }

    const payloadHash = sha256Hex(rawBody);
    let claim;
    try {
      claim = this.store.claimWebhookEvent({
        eventId,
        eventType,
        accountScope: this.config.processingChannelId || '',
        payloadHash,
      });
    } catch (error) {
      error.statusCode = 409;
      throw error;
    }

    if (claim.duplicate) {
      return {
        eventId,
        eventType,
        duplicate: true,
        ...(claim.result || { action: 'duplicate' }),
      };
    }

    try {
      const outcome = await this._applyWebhookEvent(event);
      this.store.completeWebhookEvent(eventId, outcome);
      return { eventId, eventType, duplicate: false, ...outcome };
    } catch (error) {
      this.store.failWebhookEvent(eventId, error.message);
      throw error;
    }
  }

  async _ensureLocalPayment(data, fallbackIdempotencyKey) {
    const externalId = String(data.id);
    let payment = await this.commerce.payments.getByExternalId(externalId);
    if (!payment) {
      const code = currencyCode(data.currency || 'USD');
      const amountStr = fromMinorUnits(data.amount, code);
      payment = await this.commerce.payments.createExact({
        amount: amountStr,
        currency: code,
        orderId: data.metadata?.stateset_order_id || data.metadata?.order_id || undefined,
        paymentMethod: 'credit_card',
        idempotencyKey: fallbackIdempotencyKey,
        externalId,
      });
    }
    return payment;
  }

  async _applyWebhookEvent(event) {
    const eventType = event.type;
    const data = event.data || {};
    const entryDate = isoDateFromTimestamp(data.processed_on || event.created_on);

    switch (eventType) {
      case 'payment_approved': {
        let payment = await this._ensureLocalPayment(data, `cko:${data.id}`);
        if (payment.status === 'pending') {
          payment = await this.commerce.payments.update(payment.id, {
            status: 'processing',
            metadata: JSON.stringify({ processor: 'checkout_com', cko_status: 'Authorized' }),
          });
        }
        return { action: 'authorized', paymentId: payment.id, externalId: data.id };
      }

      case 'payment_captured':
      case 'payment_paid': {
        const code = currencyCode(data.currency || 'USD');
        const amountStr = fromMinorUnits(data.amount, code);
        let payment = await this._ensureLocalPayment(data, `cko:${data.id}`);
        if (payment.status !== 'completed') {
          payment = await this.commerce.payments.markCompleted(payment.id);
        }
        let glEntry = null;
        if (this.autoReconcileGl) {
          const feeMinor = Number.isInteger(data.fee_amount) ? data.fee_amount : 0;
          const feeStr = feeMinor > 0 ? fromMinorUnits(feeMinor, code) : '0';
          const glRes = await this.reconciler.postCapture({
            eventKey: `capture:${data.id}`,
            entryDate,
            grossAmount: amountStr,
            feeAmount: feeStr,
            currency: code,
            description: `Checkout.com capture ${data.id}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return {
          action: 'captured',
          paymentId: payment.id,
          externalId: data.id,
          glEntryId: glEntry?.id || null,
        };
      }

      case 'payment_declined':
      case 'payment_capture_declined': {
        const payment = await this.commerce.payments.getByExternalId(String(data.id));
        if (payment && ['pending', 'processing', 'requires_action'].includes(payment.status)) {
          await this.commerce.payments.markFailed(
            payment.id,
            data.response_summary || eventType,
            data.response_code || eventType,
          );
        }
        return { action: 'failed', paymentId: payment?.id || null, externalId: data.id };
      }

      case 'payment_voided':
      case 'payment_canceled':
      case 'payment_expired': {
        const payment = await this.commerce.payments.getByExternalId(String(data.id));
        if (payment && ['pending', 'processing', 'requires_action'].includes(payment.status)) {
          await this.commerce.payments.cancel(payment.id);
        }
        return { action: 'cancelled', paymentId: payment?.id || null, externalId: data.id };
      }

      case 'payment_refunded': {
        const code = currencyCode(data.currency || 'USD');
        const refundAmount = fromMinorUnits(data.amount, code);
        const refundKey = String(data.action_id || event.id);
        const payment = await this.commerce.payments.getByExternalId(String(data.id));
        if (!payment) {
          return { action: 'ignored', reason: 'payment_not_found', externalId: data.id };
        }
        const existingRefunds = await this.commerce.payments.getRefunds(payment.id);
        let refund = existingRefunds.find((r) => r.idempotencyKey === refundKey) || null;
        if (refund) {
          if (!decimal(refund.amountExact || refund.amount).eq(decimal(refundAmount))) {
            throw new Error(
              `Checkout.com refund ${refundKey} amount (${refundAmount}) differs from reserved refund (${refund.amountExact || refund.amount})`,
            );
          }
        } else {
          refund = await this.commerce.payments.createRefundExact({
            paymentId: payment.id,
            amount: refundAmount,
            reason: data.reference || 'Checkout.com refund',
            idempotencyKey: refundKey,
          });
        }
        if (refund.status !== 'completed') {
          refund = await this.commerce.payments.completeRefund(refund.id);
        }
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postRefund({
            eventKey: `refund:${refundKey}`,
            entryDate,
            amount: refundAmount,
            currency: code,
            description: `Checkout.com refund ${refundKey} for ${data.id}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return {
          action: 'refunded',
          paymentId: payment.id,
          refundId: refund.id,
          externalId: refundKey,
          glEntryId: glEntry?.id || null,
        };
      }

      case 'payment_refund_declined': {
        const payment = await this.commerce.payments.getByExternalId(String(data.id));
        if (payment) {
          const refunds = await this.commerce.payments.getRefunds(payment.id);
          const match = refunds.find(
            (r) => r.idempotencyKey === data.action_id && r.status !== 'failed',
          );
          if (match) {
            await this.commerce.payments.failRefund(
              match.id,
              data.response_summary || 'Checkout.com refund declined',
            );
          }
        }
        return { action: 'refund_failed', externalId: data.action_id || data.id };
      }

      case 'dispute_received': {
        const code = currencyCode(data.currency || 'USD');
        const amountStr = fromMinorUnits(data.amount, code);
        const disputeId = String(data.id);
        const payment = data.payment_id
          ? await this.commerce.payments.getByExternalId(String(data.payment_id))
          : null;
        if (payment && payment.status === 'completed') {
          await this.commerce.payments.update(payment.id, { status: 'disputed' });
        }
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: data.payment_id || null,
          statesetPaymentId: payment?.id || null,
          amount: amountStr,
          currency: code,
          status: 'open',
          reason: data.reason_code || data.category || null,
          evidenceDueBy: data.evidence_required_by || null,
          fundsWithdrawn: true,
          raw: data,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const feeMinor = Number.isInteger(data.dispute_fee) ? data.dispute_fee : 0;
          const glRes = await this.reconciler.postDisputeWithdrawn({
            eventKey: `dispute_withdrawn:${disputeId}`,
            entryDate,
            amount: amountStr,
            disputeFee: feeMinor > 0 ? fromMinorUnits(feeMinor, code) : '0',
            currency: code,
            description: `Checkout.com dispute hold ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'dispute_opened', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'dispute_won':
      case 'dispute_canceled': {
        const code = currencyCode(data.currency || 'USD');
        const amountStr = fromMinorUnits(data.amount, code);
        const disputeId = String(data.id);
        const existing = this.store.getDispute(disputeId);
        const payment = existing?.stateset_payment_id
          ? await this.commerce.payments.get(existing.stateset_payment_id)
          : data.payment_id
            ? await this.commerce.payments.getByExternalId(String(data.payment_id))
            : null;
        if (payment && payment.status === 'disputed') {
          await this.commerce.payments.update(payment.id, { status: 'completed' });
        }
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: data.payment_id || existing?.payment_external_id || null,
          statesetPaymentId: payment?.id || null,
          amount: amountStr,
          currency: code,
          status: 'won',
          fundsWithdrawn: true,
          fundsReinstated: true,
          outcome: 'won',
          raw: data,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeReinstated({
            eventKey: `dispute_reinstated:${disputeId}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Checkout.com dispute won ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'dispute_won', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'dispute_lost': {
        const code = currencyCode(data.currency || 'USD');
        const amountStr = fromMinorUnits(data.amount, code);
        const disputeId = String(data.id);
        const existing = this.store.getDispute(disputeId);
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: data.payment_id || existing?.payment_external_id || null,
          statesetPaymentId: existing?.stateset_payment_id || null,
          amount: amountStr,
          currency: code,
          status: 'lost',
          fundsWithdrawn: true,
          fundsReinstated: false,
          outcome: 'lost',
          raw: data,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeLost({
            eventKey: `dispute_lost:${disputeId}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Checkout.com dispute lost ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'dispute_lost', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'payout_paid':
      case 'payment_payout': {
        const code = currencyCode(data.currency || 'USD');
        const amountStr = fromMinorUnits(data.amount, code);
        const payoutId = String(data.id || event.id);
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postPayout({
            eventKey: `payout:${payoutId}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Checkout.com payout ${payoutId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'payout_settled', payoutId, glEntryId: glEntry?.id || null };
      }

      default:
        return { action: 'ignored', eventType };
    }
  }

  /**
   * Reconcile StateSet subledger + Checkout.com dispute store against General Ledger balances.
   */
  async reconcile({ asOfDate, currency = 'USD' } = {}) {
    return this.reconciler.reconcileWithGeneralLedger({
      asOfDate,
      currency,
      disputes: this.store.listDisputes(),
    });
  }
}
