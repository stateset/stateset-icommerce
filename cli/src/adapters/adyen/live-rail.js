/**
 * Live Adyen Payment Rail + Durable Webhook Inbox + Double-Entry GL Reconciliation
 *
 * Security & accounting invariants:
 * - Credentials come from operator-owned environment/config ONLY (never model tool arguments).
 * - Live environment requires BOTH explicit `allowLive: true` AND a valid `ADYEN_LIVE_PREFIX`.
 * - All money arithmetic uses exact decimal primitives — zero floats.
 * - Webhook ingestion is strictly fail-closed on Adyen's canonical escaped HMAC-SHA256
 *   signature over every `NotificationRequestItem` in the batch.
 * - Settled captures, fees, refunds, chargebacks, reversals, and payouts post idempotent,
 *   balanced double-entry journal entries into `commerce.generalLedger`.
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
  stableHashObject,
} from '../live-rail-base.js';
import { verifyAdyenWebhookPayload } from './signature.js';
import { AdyenAdapter } from './index.js';

export const ADYEN_GL_ACCOUNTS = Object.freeze({
  CASH: { number: '1010', name: 'Cash - Operating', type: 'asset' },
  CLEARING: { number: '1022', name: 'Adyen Clearing', type: 'asset' },
  DISPUTE_HOLD: { number: '1027', name: 'Adyen Dispute Hold', type: 'asset' },
  REVENUE: { number: '4010', name: 'Sales Revenue', type: 'revenue' },
  REFUNDS: { number: '4020', name: 'Sales Returns and Refunds', type: 'revenue' },
  PROCESSING_FEES: { number: '5200', name: 'Payment Processing Fees', type: 'expense' },
  CHARGEBACK_LOSS: { number: '5210', name: 'Chargeback and Dispute Losses', type: 'expense' },
});

/**
 * Load operator-owned Adyen configuration strictly from environment variables.
 * Refuses live mode unless `allowLive: true` is passed AND `ADYEN_LIVE_PREFIX` is valid.
 *
 * @param {Record<string, string|undefined>} [env=process.env]
 * @param {{ allowLive?: boolean, requireHmacKey?: boolean }} [options]
 */
export function loadAdyenConfigFromEnv(
  env = process.env,
  { allowLive = false, requireHmacKey = false } = {},
) {
  const apiKey = (env.ADYEN_API_KEY || '').trim();
  const merchantAccount = (env.ADYEN_MERCHANT_ACCOUNT || '').trim();
  const hmacKey = (env.ADYEN_HMAC_KEY || '').trim();
  const livePrefix = (env.ADYEN_LIVE_PREFIX || '').trim() || undefined;
  const envFlag = (env.ADYEN_ENVIRONMENT || '').trim().toLowerCase();
  const sandboxEnv = (env.ADYEN_SANDBOX || '').trim().toLowerCase();

  if (!apiKey) {
    throw new Error('ADYEN_API_KEY is required in operator environment');
  }
  if (!merchantAccount) {
    throw new Error('ADYEN_MERCHANT_ACCOUNT is required in operator environment');
  }

  const sandbox = envFlag === 'live' || sandboxEnv === 'false' || sandboxEnv === '0' ? false : true;

  if (!sandbox && !allowLive) {
    throw new Error(
      'Refusing live Adyen credentials without explicit allowLive: true operator authorization',
    );
  }
  if (!sandbox && (!livePrefix || !/^[A-Za-z0-9-]+$/.test(livePrefix))) {
    throw new Error('ADYEN_LIVE_PREFIX is required and must be alphanumeric/hyphen in live mode');
  }
  if (requireHmacKey && !hmacKey) {
    throw new Error('ADYEN_HMAC_KEY is required in operator environment');
  }
  if (hmacKey && (hmacKey.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(hmacKey))) {
    throw new Error('ADYEN_HMAC_KEY must be a valid hex string');
  }

  return {
    apiKey,
    merchantAccount,
    hmacKey: hmacKey || undefined,
    livePrefix,
    sandbox,
    mode: sandbox ? 'test' : 'live',
  };
}

export function deterministicAdyenEventUuid(eventKey, merchantAccount = 'default') {
  return deterministicRailEventUuid('adyen', eventKey, merchantAccount);
}

export class AdyenRailStore extends BaseRailStore {
  constructor(dbOrPath = ':memory:') {
    super('adyen', dbOrPath);
  }
}

export class AdyenGlReconciler extends BaseGlReconciler {
  constructor(commerce, options = {}) {
    super(commerce, {
      provider: 'adyen',
      label: 'Adyen',
      glAccounts: ADYEN_GL_ACCOUNTS,
      accountScope: options.merchantAccount || 'default',
      actor: options.actor || 'system:adyen-rail',
    });
  }
}

function isTruthySuccess(value) {
  return value === true || String(value).toLowerCase() === 'true';
}

export class AdyenLiveRail {
  /**
   * @param {Object} options
   * @param {Object} options.commerce - `@stateset/embedded` Commerce instance
   * @param {Object} [options.config] - AdyenAdapter config
   * @param {AdyenAdapter} [options.adapter]
   * @param {AdyenRailStore|string} [options.store=':memory:']
   * @param {boolean} [options.autoReconcileGl=true]
   * @param {string} [options.actor='system:adyen-rail']
   */
  constructor({
    commerce,
    config = {},
    adapter = null,
    store = ':memory:',
    autoReconcileGl = true,
    actor = 'system:adyen-rail',
  }) {
    if (!commerce || !commerce.payments) {
      throw new Error('AdyenLiveRail requires a Commerce instance with payments');
    }
    this.commerce = commerce;
    this.config = config;
    this.adapter = adapter || new AdyenAdapter(config);
    this.store = store instanceof AdyenRailStore ? store : new AdyenRailStore(store);
    this.autoReconcileGl = autoReconcileGl;
    this.actor = actor;
    this.reconciler = new AdyenGlReconciler(commerce, {
      merchantAccount: config.merchantAccount || 'default',
      actor,
    });
  }

  close() {
    this.store.close();
  }

  /**
   * Authorize a payment via Adyen Checkout v71 and record the native StateSet payment.
   */
  async createCharge({
    amount,
    currency = 'EUR',
    paymentMethod,
    orderId = null,
    customerId = null,
    returnUrl = null,
    manualCapture = true,
    idempotencyKey,
  }) {
    if (!idempotencyKey) throw new Error('idempotencyKey is required for createCharge');
    if (!paymentMethod || typeof paymentMethod !== 'object') {
      throw new Error('Adyen encrypted paymentMethod object is required');
    }
    const code = currencyCode(currency);
    const normalizedAmount = paymentAmount(amount, code);

    const requestHash = stableHashObject({
      amount: normalizedAmount,
      currency: code,
      orderId,
      customerId,
      manualCapture,
      paymentMethodType: paymentMethod.type || 'scheme',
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
      const adyenPayment = await this.adapter.createPayment(
        {
          amount: { currency: code, value: toMinorUnits(normalizedAmount, code) },
          reference: orderId || idempotencyKey,
          paymentMethod,
          ...(returnUrl ? { returnUrl } : {}),
          additionalData: { manualCapture: manualCapture ? 'true' : 'false' },
          metadata: {
            stateset_request: idempotencyKey,
            ...(orderId ? { stateset_order_id: orderId } : {}),
          },
        },
        { idempotencyKey },
      );

      const externalId = adyenPayment.pspReference || idempotencyKey;
      let payment = await this.commerce.payments.getByExternalId(externalId);
      if (!payment) {
        payment = await this.commerce.payments.createExact({
          amount: normalizedAmount,
          currency: code,
          orderId: orderId || undefined,
          customerId: customerId || undefined,
          paymentMethod: 'credit_card',
          idempotencyKey,
          externalId,
        });
      }

      if (adyenPayment.resultCode === 'Authorised' && payment.status === 'pending') {
        payment = await this.commerce.payments.update(payment.id, {
          status: 'processing',
          metadata: JSON.stringify({ processor: 'adyen', resultCode: 'Authorised' }),
        });
      } else if (
        ['RedirectShopper', 'IdentifyShopper', 'ChallengeShopper', 'PresentToShopper'].includes(
          adyenPayment.resultCode,
        ) &&
        payment.status === 'pending'
      ) {
        payment = await this.commerce.payments.update(payment.id, {
          status: 'requires_action',
          metadata: JSON.stringify({ processor: 'adyen', resultCode: adyenPayment.resultCode }),
        });
      } else if (['Refused', 'Cancelled', 'Error'].includes(adyenPayment.resultCode)) {
        payment = await this.commerce.payments.markFailed(
          payment.id,
          adyenPayment.refusalReason || adyenPayment.resultCode,
          adyenPayment.refusalReasonCode || adyenPayment.resultCode,
        );
      }

      const response = {
        adyenPayment,
        payment,
        glEntry: null, // Adyen settles asynchronously via CAPTURE webhook
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId,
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
   * Submit an asynchronous capture modification to Adyen (`/payments/{pspReference}/captures`).
   * Final settlement and GL posting occur on the signed `CAPTURE` webhook.
   */
  async captureCharge({ pspReference, amount = null, idempotencyKey }) {
    if (!pspReference) throw new Error('pspReference is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for captureCharge');

    const localPayment = await this.commerce.payments.getByExternalId(pspReference);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${pspReference}`);
    }
    const code = currencyCode(localPayment.currency);
    const captureAmount =
      amount !== null
        ? paymentAmount(amount, code)
        : localPayment.amountExact || localPayment.amount;

    const requestHash = stableHashObject({ pspReference, amount: captureAmount });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'capture_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const adyenCapture = await this.adapter.capturePayment(
        pspReference,
        {
          amount: { currency: code, value: toMinorUnits(captureAmount, code) },
          reference: idempotencyKey,
        },
        { idempotencyKey },
      );

      const response = {
        adyenCapture,
        payment: localPayment,
        glEntry: null,
        replayed: false,
      };
      this.store.completeOperation(idempotencyKey, {
        externalId: adyenCapture.pspReference || pspReference,
        statesetId: localPayment.id,
        response,
      });
      return response;
    } catch (error) {
      this.store.failOperation(idempotencyKey, error.message);
      throw error;
    }
  }

  /**
   * Cancel an authorized Adyen payment (`/payments/{pspReference}/cancels`).
   */
  async cancelCharge({ pspReference, idempotencyKey }) {
    if (!pspReference) throw new Error('pspReference is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for cancelCharge');

    const requestHash = stableHashObject({ pspReference });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'cancel_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const adyenCancel = await this.adapter.cancelPayment(
        pspReference,
        { reference: idempotencyKey },
        { idempotencyKey },
      );
      let payment = await this.commerce.payments.getByExternalId(pspReference);
      if (payment && payment.status !== 'cancelled') {
        payment = await this.commerce.payments.cancel(payment.id);
      }
      const response = { adyenCancel, payment, replayed: false };
      this.store.completeOperation(idempotencyKey, {
        externalId: adyenCancel.pspReference || pspReference,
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
   * Submit a full or partial refund modification to Adyen (`/payments/{pspReference}/refunds`).
   * Reserves the exact refund row keyed by the returned refund `pspReference`; settlement
   * and GL posting occur on the signed `REFUND` webhook.
   */
  async refundCharge({
    pspReference,
    amount = null,
    reason = 'requested_by_customer',
    idempotencyKey,
  }) {
    if (!pspReference) throw new Error('pspReference is required');
    if (!idempotencyKey) throw new Error('idempotencyKey is required for refundCharge');

    const localPayment = await this.commerce.payments.getByExternalId(pspReference);
    if (!localPayment) {
      throw new Error(`No StateSet payment found for externalId ${pspReference}`);
    }
    const code = currencyCode(localPayment.currency);
    const remaining = decimal(localPayment.amountExact || localPayment.amount).minus(
      decimal(localPayment.amountRefundedExact || localPayment.amountRefunded || '0'),
    );
    const refundAmount =
      amount !== null ? paymentAmount(amount, code) : formatMoney(remaining, code);

    const requestHash = stableHashObject({ pspReference, amount: refundAmount, reason });
    const reservation = this.store.checkOrReserveOperation({
      idempotencyKey,
      operation: 'refund_charge',
      requestHash,
    });
    if (reservation.replay) {
      return { ...reservation.response, replayed: true };
    }

    try {
      const adyenRefund = await this.adapter.refundPayment(
        pspReference,
        {
          amount: { currency: code, value: toMinorUnits(refundAmount, code) },
          reference: idempotencyKey,
        },
        { idempotencyKey },
      );
      const refundKey = adyenRefund.pspReference || idempotencyKey;
      const refund = await this.commerce.payments.createRefundExact({
        paymentId: localPayment.id,
        amount: refundAmount,
        reason,
        idempotencyKey: refundKey,
      });

      const updatedPayment = await this.commerce.payments.get(localPayment.id);
      const response = {
        adyenRefund,
        refund,
        payment: updatedPayment,
        glEntry: null,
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
   * Verify an Adyen webhook envelope fail-closed (every NotificationRequestItem must pass HMAC),
   * claim each item in the durable SQLite inbox, update StateSet payments/refunds/disputes,
   * and post balanced double-entry GL journal entries.
   */
  async processWebhook(rawBody) {
    const hmacKey = this.config.hmacKey || this.config.webhookSecret || this.adapter.config.hmacKey;
    if (!hmacKey) {
      const err = new Error('Adyen HMAC key is not configured (fail-closed)');
      err.statusCode = 500;
      throw err;
    }

    const verification = verifyAdyenWebhookPayload(rawBody, hmacKey);
    if (!verification.valid) {
      const err = new Error(`Invalid Adyen webhook HMAC: ${verification.error}`);
      err.statusCode = 401;
      throw err;
    }

    const parsed = typeof rawBody === 'string' ? JSON.parse(rawBody) : rawBody;
    const entries = Array.isArray(parsed?.notificationItems) ? parsed.notificationItems : [parsed];
    const results = [];

    for (const entry of entries) {
      const item = entry?.NotificationRequestItem || entry;
      const eventCode = String(item.eventCode || '').toUpperCase();
      const eventId = `${item.pspReference}:${eventCode}`;
      const payloadHash = stableHashObject(item);

      let claim;
      try {
        claim = this.store.claimWebhookEvent({
          eventId,
          eventType: eventCode,
          accountScope: item.merchantAccountCode || this.config.merchantAccount || '',
          payloadHash,
        });
      } catch (error) {
        error.statusCode = 409;
        throw error;
      }

      if (claim.duplicate) {
        results.push({
          eventId,
          eventCode,
          duplicate: true,
          ...(claim.result || { action: 'duplicate' }),
        });
        continue;
      }

      try {
        const outcome = await this._applyNotificationItem(item);
        this.store.completeWebhookEvent(eventId, outcome);
        results.push({ eventId, eventCode, duplicate: false, ...outcome });
      } catch (error) {
        this.store.failWebhookEvent(eventId, error.message);
        throw error;
      }
    }

    return {
      notificationResponse: '[accepted]',
      results,
    };
  }

  async _ensureLocalPayment(item, externalId) {
    let payment = await this.commerce.payments.getByExternalId(externalId);
    if (!payment) {
      const code = currencyCode(item.amount?.currency || 'EUR');
      const amountStr = fromMinorUnits(item.amount?.value, code);
      payment = await this.commerce.payments.createExact({
        amount: amountStr,
        currency: code,
        orderId: item.additionalData?.['metadata.stateset_order_id'] || undefined,
        paymentMethod: 'credit_card',
        idempotencyKey: `adyen:${externalId}`,
        externalId,
      });
    }
    return payment;
  }

  async _applyNotificationItem(item) {
    const eventCode = String(item.eventCode || '').toUpperCase();
    const succeeded = isTruthySuccess(item.success);
    const entryDate = isoDateFromTimestamp(item.eventDate);
    const parentRef = String(item.originalReference || item.pspReference);

    switch (eventCode) {
      case 'AUTHORISATION': {
        let payment = await this._ensureLocalPayment(item, String(item.pspReference));
        if (succeeded) {
          if (payment.status === 'pending') {
            payment = await this.commerce.payments.update(payment.id, {
              status: 'processing',
              metadata: JSON.stringify({ processor: 'adyen', eventCode }),
            });
          }
          return { action: 'authorized', paymentId: payment.id, externalId: item.pspReference };
        }
        if (['pending', 'processing', 'requires_action'].includes(payment.status)) {
          await this.commerce.payments.markFailed(
            payment.id,
            item.reason || 'Adyen authorisation refused',
            eventCode,
          );
        }
        return { action: 'failed', paymentId: payment.id, externalId: item.pspReference };
      }

      case 'CAPTURE': {
        const payment = await this._ensureLocalPayment(item, parentRef);
        if (!succeeded) {
          if (['pending', 'processing', 'requires_action'].includes(payment.status)) {
            await this.commerce.payments.markFailed(
              payment.id,
              item.reason || 'Adyen capture failed',
              eventCode,
            );
          }
          return { action: 'capture_failed', paymentId: payment.id, externalId: parentRef };
        }
        const code = currencyCode(item.amount?.currency || payment.currency);
        const amountStr = fromMinorUnits(item.amount?.value, code);
        let settled = payment;
        if (settled.status !== 'completed') {
          settled = await this.commerce.payments.markCompleted(settled.id);
        }
        let glEntry = null;
        if (this.autoReconcileGl) {
          const feeMinor = Number.parseInt(item.additionalData?.feeAmount || '0', 10);
          const feeStr =
            Number.isSafeInteger(feeMinor) && feeMinor > 0 ? fromMinorUnits(feeMinor, code) : '0';
          const glRes = await this.reconciler.postCapture({
            eventKey: `capture:${parentRef}`,
            entryDate,
            grossAmount: amountStr,
            feeAmount: feeStr,
            currency: code,
            description: `Adyen capture ${item.pspReference} for ${parentRef}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return {
          action: 'captured',
          paymentId: settled.id,
          externalId: parentRef,
          glEntryId: glEntry?.id || null,
        };
      }

      case 'CAPTURE_FAILED': {
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        if (payment && ['pending', 'processing', 'requires_action'].includes(payment.status)) {
          await this.commerce.payments.markFailed(
            payment.id,
            item.reason || 'Adyen capture failed',
            eventCode,
          );
        }
        return { action: 'capture_failed', paymentId: payment?.id || null, externalId: parentRef };
      }

      case 'CANCELLATION':
      case 'CANCEL_OR_REFUND': {
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        if (
          succeeded &&
          payment &&
          ['pending', 'processing', 'requires_action'].includes(payment.status)
        ) {
          await this.commerce.payments.cancel(payment.id);
        }
        return { action: 'cancelled', paymentId: payment?.id || null, externalId: parentRef };
      }

      case 'REFUND': {
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        if (!payment) {
          return { action: 'ignored', reason: 'payment_not_found', externalId: parentRef };
        }
        const code = currencyCode(item.amount?.currency || payment.currency);
        const refundAmount = fromMinorUnits(item.amount?.value, code);
        const refundKey = String(item.pspReference);

        if (!succeeded) {
          const refunds = await this.commerce.payments.getRefunds(payment.id);
          const match = refunds.find(
            (r) => r.idempotencyKey === refundKey && r.status !== 'failed',
          );
          if (match) {
            await this.commerce.payments.failRefund(match.id, item.reason || 'Adyen refund failed');
          }
          return { action: 'refund_failed', paymentId: payment.id, externalId: refundKey };
        }

        const existingRefunds = await this.commerce.payments.getRefunds(payment.id);
        let refund = existingRefunds.find((r) => r.idempotencyKey === refundKey) || null;
        if (refund) {
          if (!decimal(refund.amountExact || refund.amount).eq(decimal(refundAmount))) {
            throw new Error(
              `Adyen refund ${refundKey} amount (${refundAmount}) differs from reserved refund (${refund.amountExact || refund.amount})`,
            );
          }
        } else {
          refund = await this.commerce.payments.createRefundExact({
            paymentId: payment.id,
            amount: refundAmount,
            reason: item.reason || 'Adyen refund',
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
            description: `Adyen refund ${refundKey} for ${parentRef}`,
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

      case 'REFUND_FAILED': {
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        if (payment) {
          const refunds = await this.commerce.payments.getRefunds(payment.id);
          const match = refunds.find(
            (r) => r.idempotencyKey === item.pspReference && r.status !== 'failed',
          );
          if (match) {
            await this.commerce.payments.failRefund(match.id, item.reason || 'Adyen refund failed');
          }
        }
        return { action: 'refund_failed', externalId: item.pspReference };
      }

      case 'NOTIFICATION_OF_CHARGEBACK': {
        const code = currencyCode(item.amount?.currency || 'EUR');
        const amountStr = fromMinorUnits(item.amount?.value, code);
        const disputeId = String(item.originalReference || item.pspReference);
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: parentRef,
          statesetPaymentId: payment?.id || null,
          amount: amountStr,
          currency: code,
          status: 'open',
          reason: item.reason || item.additionalData?.chargebackReasonCode || null,
          fundsWithdrawn: false,
          raw: item,
        });
        return { action: 'dispute_notified', disputeId };
      }

      case 'CHARGEBACK': {
        const code = currencyCode(item.amount?.currency || 'EUR');
        const amountStr = fromMinorUnits(item.amount?.value, code);
        const disputeId = String(item.originalReference || item.pspReference);
        const payment = await this.commerce.payments.getByExternalId(parentRef);
        if (payment && payment.status === 'completed') {
          await this.commerce.payments.update(payment.id, { status: 'disputed' });
        }
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: parentRef,
          statesetPaymentId: payment?.id || null,
          amount: amountStr,
          currency: code,
          status: 'withdrawn',
          reason: item.reason || item.additionalData?.chargebackReasonCode || null,
          fundsWithdrawn: true,
          raw: item,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const feeMinor = Number.parseInt(item.additionalData?.disputeFee || '0', 10);
          const glRes = await this.reconciler.postDisputeWithdrawn({
            eventKey: `dispute_withdrawn:${disputeId}`,
            entryDate,
            amount: amountStr,
            disputeFee:
              Number.isSafeInteger(feeMinor) && feeMinor > 0 ? fromMinorUnits(feeMinor, code) : '0',
            currency: code,
            description: `Adyen chargeback hold ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'chargeback_withdrawn', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'CHARGEBACK_REVERSED': {
        const code = currencyCode(item.amount?.currency || 'EUR');
        const amountStr = fromMinorUnits(item.amount?.value, code);
        const disputeId = String(item.originalReference || item.pspReference);
        const existing = this.store.getDispute(disputeId);
        const payment = existing?.stateset_payment_id
          ? await this.commerce.payments.get(existing.stateset_payment_id)
          : await this.commerce.payments.getByExternalId(parentRef);
        if (payment && payment.status === 'disputed') {
          await this.commerce.payments.update(payment.id, { status: 'completed' });
        }
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: parentRef,
          statesetPaymentId: payment?.id || null,
          amount: amountStr,
          currency: code,
          status: 'won',
          fundsWithdrawn: true,
          fundsReinstated: true,
          outcome: 'won',
          raw: item,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeReinstated({
            eventKey: `dispute_reinstated:${disputeId}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Adyen chargeback reversed ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'chargeback_reversed', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'SECOND_CHARGEBACK': {
        const code = currencyCode(item.amount?.currency || 'EUR');
        const amountStr = fromMinorUnits(item.amount?.value, code);
        const disputeId = String(item.originalReference || item.pspReference);
        const existing = this.store.getDispute(disputeId);
        this.store.upsertDispute({
          disputeId,
          paymentExternalId: parentRef,
          statesetPaymentId: existing?.stateset_payment_id || null,
          amount: amountStr,
          currency: code,
          status: 'lost',
          fundsWithdrawn: true,
          fundsReinstated: false,
          outcome: 'lost',
          raw: item,
        });
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postDisputeLost({
            eventKey: `dispute_lost:${disputeId}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Adyen chargeback lost ${disputeId}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return { action: 'chargeback_lost', disputeId, glEntryId: glEntry?.id || null };
      }

      case 'PAYOUT_THIRDPARTY': {
        if (!succeeded) {
          return { action: 'payout_failed', externalId: item.pspReference };
        }
        const code = currencyCode(item.amount?.currency || 'EUR');
        const amountStr = fromMinorUnits(item.amount?.value, code);
        let glEntry = null;
        if (this.autoReconcileGl) {
          const glRes = await this.reconciler.postPayout({
            eventKey: `payout:${item.pspReference}`,
            entryDate,
            amount: amountStr,
            currency: code,
            description: `Adyen payout ${item.pspReference}`,
            actor: this.actor,
          });
          glEntry = glRes.journalEntry;
        }
        return {
          action: 'payout_settled',
          payoutId: item.pspReference,
          glEntryId: glEntry?.id || null,
        };
      }

      default:
        return { action: 'ignored', eventCode };
    }
  }

  /**
   * Reconcile StateSet subledger + Adyen dispute store against General Ledger balances.
   */
  async reconcile({ asOfDate, currency = 'EUR' } = {}) {
    return this.reconciler.reconcileWithGeneralLedger({
      asOfDate,
      currency,
      disputes: this.store.listDisputes(),
    });
  }
}
