/**
 * Adyen Webhook Event Handlers
 *
 * Processes Adyen `NotificationRequestItem` webhook notifications and syncs
 * payments, captures, cancellations, refunds, chargebacks, and payouts into StateSet.
 */

import {
  mapNotificationToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
  mapPayoutToStateSet,
} from './mapper.js';

/**
 * Create a set of Adyen webhook handlers keyed by Adyen `eventCode`.
 *
 * @param {Object} commerce - StateSet Commerce instance
 * @param {import('../id-map-store.js').IdMapStore} idMapStore
 * @returns {Object<string, (payload: Object) => Promise<Object>>}
 */
export function createAdyenWebhookHandlers(commerce, idMapStore) {
  const platform = 'adyen';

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

  async function syncPaymentEvent(payload, mode = 'upsert') {
    const mapped = mapNotificationToStateSet(payload);
    const existing = idMapStore.lookup(platform, 'payments', mapped.externalId);

    if (existing) {
      if (mode === 'complete' && mapped.data.success && commerce.payments?.markCompleted) {
        await commerce.payments.markCompleted(existing.statesetId);
      } else if ((mode === 'fail' || !mapped.data.success) && commerce.payments?.markFailed) {
        await commerce.payments.markFailed(
          existing.statesetId,
          mapped.data.reason || mapped.data.eventCode,
          mapped.data.eventCode,
        );
      } else if (mode === 'cancel' && mapped.data.success && commerce.payments?.cancel) {
        await commerce.payments.cancel(existing.statesetId);
      }
      idMapStore.store(platform, 'payments', mapped.externalId, existing.statesetId, mapped.raw);
      return {
        action: mode === 'cancel' ? 'cancelled' : 'updated',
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

  async function recordPayout(payload) {
    const mapped = mapPayoutToStateSet(payload);
    idMapStore.store(platform, 'payouts', mapped.externalId, mapped.externalId, mapped.raw);
    return { action: 'recorded', externalId: mapped.externalId, status: mapped.data.status };
  }

  return {
    // --- Authorizations & Captures ---
    AUTHORISATION: (payload) => syncPaymentEvent(payload, 'upsert'),
    CAPTURE: (payload) => syncPaymentEvent(payload, 'complete'),
    CAPTURE_FAILED: (payload) => syncPaymentEvent(payload, 'fail'),

    // --- Cancellations ---
    CANCELLATION: (payload) => syncPaymentEvent(payload, 'cancel'),
    CANCEL_OR_REFUND: (payload) => syncPaymentEvent(payload, 'cancel'),

    // --- Refunds ---
    REFUND: async (payload) => {
      const mapped = mapRefundToStateSet(payload);
      if (mapped.data.status === 'failed') {
        idMapStore.store(platform, 'refunds', mapped.externalId, mapped.externalId, mapped.raw);
        return { action: 'recorded', externalId: mapped.externalId, status: 'failed' };
      }
      const refundFn = commerce.payments?.createRefund || commerce.payments?.refund;
      if (!refundFn) {
        return { action: 'skipped', externalId: mapped.externalId, reason: 'No refund handler' };
      }
      const linkedPayment = mapped.data.paymentPspReference
        ? idMapStore.lookup(platform, 'payments', mapped.data.paymentPspReference)
        : null;
      return createOrSkip('refunds', mapped, (data) =>
        refundFn.call(commerce.payments, {
          ...data,
          paymentId: linkedPayment?.statesetId || data.paymentPspReference,
        }),
      );
    },

    REFUND_FAILED: async (payload) => {
      const mapped = mapRefundToStateSet(payload);
      idMapStore.store(platform, 'refunds', mapped.externalId, mapped.externalId, mapped.raw);
      return { action: 'recorded', externalId: mapped.externalId, status: 'failed' };
    },

    REFUNDED_REVERSED: async (payload) => {
      const mapped = mapRefundToStateSet(payload);
      idMapStore.store(platform, 'refunds', mapped.externalId, mapped.externalId, mapped.raw);
      return { action: 'recorded', externalId: mapped.externalId, status: 'cancelled' };
    },

    // --- Disputes / Chargebacks ---
    CHARGEBACK: recordDispute,
    CHARGEBACK_REVERSED: recordDispute,
    NOTIFICATION_OF_CHARGEBACK: recordDispute,
    NOTIFICATION_OF_FRAUD: recordDispute,

    // --- Payouts ---
    PAYOUT_THIRDPARTY: recordPayout,
    PAYOUT_DECLINE: recordPayout,
    PAYOUT_EXPIRE: recordPayout,
  };
}

/**
 * Process a full Adyen `NotificationRequest` envelope containing `notificationItems`.
 *
 * @param {Object} envelope - `{ live, notificationItems: [{ NotificationRequestItem }] }`
 * @param {Object<string, (payload: Object) => Promise<Object>>} handlers
 * @returns {Promise<{ notificationResponse: string, results: Object[] }>}
 */
export async function processAdyenNotificationEnvelope(envelope, handlers) {
  const items = Array.isArray(envelope?.notificationItems)
    ? envelope.notificationItems
    : [envelope];
  const results = [];

  for (const entry of items) {
    const item = entry?.NotificationRequestItem || entry;
    const eventCode = String(item?.eventCode || '').toUpperCase();
    const handler = handlers[eventCode];
    if (!handler) {
      results.push({ action: 'ignored', eventCode, pspReference: item?.pspReference || null });
      continue;
    }
    const outcome = await handler(item);
    results.push({ eventCode, ...outcome });
  }

  return {
    notificationResponse: '[accepted]',
    results,
  };
}

/**
 * Get the list of supported Adyen webhook `eventCode` values.
 * @returns {string[]}
 */
export function getSupportedAdyenEvents() {
  return [
    'AUTHORISATION',
    'CAPTURE',
    'CAPTURE_FAILED',
    'CANCELLATION',
    'CANCEL_OR_REFUND',
    'REFUND',
    'REFUND_FAILED',
    'REFUNDED_REVERSED',
    'CHARGEBACK',
    'CHARGEBACK_REVERSED',
    'NOTIFICATION_OF_CHARGEBACK',
    'NOTIFICATION_OF_FRAUD',
    'PAYOUT_THIRDPARTY',
    'PAYOUT_DECLINE',
    'PAYOUT_EXPIRE',
  ];
}
