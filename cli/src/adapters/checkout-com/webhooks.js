/**
 * Checkout.com Webhook Event Handlers
 *
 * Processes Checkout.com webhook events and synchronizes records into StateSet.
 * Follows: validate → map → id_map check → commerce write → id_map store.
 */

import { mapPaymentToStateSet, mapRefundToStateSet, mapDisputeToStateSet } from './mapper.js';

/**
 * Create a set of Checkout.com webhook handlers.
 *
 * @param {Object} commerce - StateSet Commerce instance
 * @param {import('../id-map-store.js').IdMapStore} idMapStore
 * @returns {Object<string, (payload: Object) => Promise<Object>>}
 */
export function createCheckoutComWebhookHandlers(commerce, idMapStore) {
  const platform = 'checkout-com';

  async function createOrSkip(entityType, mapped, createFn) {
    const existing = idMapStore.lookup(platform, entityType, mapped.externalId);
    if (existing) {
      return {
        action: 'skipped',
        externalId: mapped.externalId,
        statesetId: existing.statesetId,
      };
    }

    const result = await createFn(mapped.data);
    const statesetId = result?.id || result?.[`${entityType.slice(0, -1)}_id`] || mapped.externalId;
    idMapStore.store(platform, entityType, mapped.externalId, statesetId, mapped.raw);
    return { action: 'created', externalId: mapped.externalId, statesetId };
  }

  async function upsertPayment(eventType, payload, targetStatus = null) {
    const mapped = mapPaymentToStateSet(payload, eventType);
    const existing = idMapStore.lookup(platform, 'payments', mapped.externalId);
    if (existing) {
      if (targetStatus === 'completed' && commerce.payments?.markCompleted) {
        await commerce.payments.markCompleted(existing.statesetId);
      } else if (targetStatus === 'failed' && commerce.payments?.markFailed) {
        await commerce.payments.markFailed(
          existing.statesetId,
          mapped.data.responseSummary || eventType,
          mapped.data.responseCode || eventType,
        );
      } else if (targetStatus === 'cancelled' && commerce.payments?.cancel) {
        await commerce.payments.cancel(existing.statesetId);
      }
      idMapStore.store(platform, 'payments', mapped.externalId, existing.statesetId, mapped.raw);
      return {
        action: targetStatus === 'cancelled' ? 'cancelled' : 'updated',
        externalId: mapped.externalId,
        statesetId: existing.statesetId,
        status: mapped.data.status,
      };
    }
    if (!commerce.payments?.create) {
      return { action: 'skipped', externalId: mapped.externalId, reason: 'No payments handler' };
    }
    return createOrSkip('payments', mapped, (data) => commerce.payments.create(data));
  }

  async function recordDispute(payload) {
    const mapped = mapDisputeToStateSet(payload);
    idMapStore.store(platform, 'disputes', mapped.externalId, mapped.externalId, mapped.raw);
    return { action: 'recorded', externalId: mapped.externalId, status: mapped.data.status };
  }

  return {
    // --- Authorizations & Captures ---
    payment_approved: (payload) => upsertPayment('payment_approved', payload),
    payment_captured: (payload) => upsertPayment('payment_captured', payload, 'completed'),
    payment_paid: (payload) => upsertPayment('payment_paid', payload, 'completed'),
    payment_pending: (payload) => upsertPayment('payment_pending', payload),

    // --- Declines, Voids & Expirations ---
    payment_declined: (payload) => upsertPayment('payment_declined', payload, 'failed'),
    payment_capture_declined: (payload) =>
      upsertPayment('payment_capture_declined', payload, 'failed'),
    payment_void_declined: (payload) => upsertPayment('payment_void_declined', payload),
    payment_voided: (payload) => upsertPayment('payment_voided', payload, 'cancelled'),
    payment_canceled: (payload) => upsertPayment('payment_canceled', payload, 'cancelled'),
    payment_expired: (payload) => upsertPayment('payment_expired', payload, 'cancelled'),

    // --- Refunds ---
    payment_refunded: async (payload) => {
      const mapped = mapRefundToStateSet(payload);
      const refundFn = commerce.payments?.createRefund || commerce.payments?.refund;
      if (!refundFn) {
        return { action: 'skipped', externalId: mapped.externalId, reason: 'No refund handler' };
      }
      const linkedPayment = mapped.data.paymentId
        ? idMapStore.lookup(platform, 'payments', mapped.data.paymentId)
        : null;
      return createOrSkip('refunds', mapped, (data) =>
        refundFn.call(commerce.payments, {
          ...data,
          paymentId: linkedPayment?.statesetId || data.paymentId,
        }),
      );
    },

    payment_refund_declined: async (payload) => {
      const mapped = mapRefundToStateSet(payload);
      idMapStore.store(platform, 'refunds', mapped.externalId, mapped.externalId, mapped.raw);
      return { action: 'recorded', externalId: mapped.externalId, status: 'failed' };
    },

    // --- Disputes ---
    dispute_received: recordDispute,
    dispute_won: recordDispute,
    dispute_lost: recordDispute,
    dispute_canceled: recordDispute,
  };
}

/**
 * Get the list of supported Checkout.com webhook event types.
 * @returns {string[]}
 */
export function getSupportedCheckoutComEvents() {
  return [
    'payment_approved',
    'payment_captured',
    'payment_capture_declined',
    'payment_paid',
    'payment_pending',
    'payment_declined',
    'payment_voided',
    'payment_void_declined',
    'payment_canceled',
    'payment_expired',
    'payment_refunded',
    'payment_refund_declined',
    'dispute_received',
    'dispute_won',
    'dispute_lost',
    'dispute_canceled',
  ];
}
