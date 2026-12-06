/**
 * Adyen ↔ StateSet Data Mapper
 *
 * Pure deterministic mappers between Adyen Checkout API v71 / Webhook
 * `NotificationRequestItem` payloads and StateSet's internal commerce model.
 * Uses exact decimal minor-unit conversion — zero floating-point math.
 */

import { fromSignedMinorUnits } from '../../tools/providers/money.js';

// ---------------------------------------------------------------------------
// Status mappings
// ---------------------------------------------------------------------------

export const ADYEN_RESULT_CODE_STATUS_MAP = {
  Authorised: 'authorized',
  Received: 'pending',
  Pending: 'pending',
  RedirectShopper: 'pending',
  IdentifyShopper: 'pending',
  ChallengeShopper: 'pending',
  PresentToShopper: 'pending',
  Await: 'pending',
  Refused: 'failed',
  Error: 'failed',
  Cancelled: 'cancelled',
};

export const ADYEN_EVENT_CODE_STATUS_MAP = {
  AUTHORISATION: 'authorized',
  CAPTURE: 'completed',
  CAPTURE_FAILED: 'failed',
  CANCELLATION: 'cancelled',
  CANCEL_OR_REFUND: 'cancelled',
  REFUND: 'refunded',
  REFUND_FAILED: 'failed',
  REFUNDED_REVERSED: 'disputed',
  CHARGEBACK: 'disputed',
  CHARGEBACK_REVERSED: 'completed',
  NOTIFICATION_OF_CHARGEBACK: 'disputed',
  NOTIFICATION_OF_FRAUD: 'disputed',
  PAYOUT_THIRDPARTY: 'completed',
  PAYOUT_DECLINE: 'failed',
  PAYOUT_EXPIRE: 'cancelled',
};

export const ADYEN_DISPUTE_STATUS_MAP = {
  NOTIFICATION_OF_CHARGEBACK: 'open',
  NOTIFICATION_OF_FRAUD: 'open',
  CHARGEBACK: 'lost',
  CHARGEBACK_REVERSED: 'won',
  SECOND_CHARGEBACK: 'lost',
  REQUEST_FOR_INFORMATION: 'open',
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Convert an Adyen minor-unit integer to an exact decimal string.
 * @param {number} valueMinor
 * @param {string} [currency='EUR']
 * @returns {string}
 */
export function minorToDecimal(valueMinor, currency = 'EUR') {
  if (
    valueMinor === null ||
    valueMinor === undefined ||
    typeof valueMinor !== 'number' ||
    !Number.isInteger(valueMinor)
  ) {
    return '0.00';
  }
  const code = typeof currency === 'string' && currency.trim() ? currency.toUpperCase() : 'EUR';
  return fromSignedMinorUnits(valueMinor, code);
}

function unwrapNotification(item) {
  return item?.NotificationRequestItem || item;
}

function isSuccess(value) {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'string') return value.toLowerCase() === 'true';
  return false;
}

// ---------------------------------------------------------------------------
// Checkout Payment response mapper
// ---------------------------------------------------------------------------

/**
 * Map an Adyen Checkout `/payments` response to StateSet payment format.
 * @param {Object} payment
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapPaymentToStateSet(payment) {
  if (!payment || !payment.pspReference) {
    throw new Error('Invalid Adyen payment: missing pspReference');
  }
  const currency = (payment.amount?.currency || 'EUR').toUpperCase();
  return {
    externalId: String(payment.pspReference),
    data: {
      amount: minorToDecimal(payment.amount?.value, currency),
      currency,
      status: ADYEN_RESULT_CODE_STATUS_MAP[payment.resultCode] || 'pending',
      method: payment.paymentMethod?.type || 'card',
      processor: 'adyen',
      externalId: String(payment.pspReference),
      orderId: payment.merchantReference || null,
      refusalReason: payment.refusalReason || null,
      refusalReasonCode: payment.refusalReasonCode || null,
      createdAt: new Date().toISOString(),
    },
    raw: payment,
  };
}

// ---------------------------------------------------------------------------
// Webhook NotificationRequestItem mappers
// ---------------------------------------------------------------------------

/**
 * Map an Adyen payment notification (`AUTHORISATION`, `CAPTURE`, `CANCELLATION`, etc.)
 * to StateSet payment format.
 * @param {Object} notification
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapNotificationToStateSet(notification) {
  const n = unwrapNotification(notification);
  if (!n || !n.pspReference) {
    throw new Error('Invalid Adyen notification: missing pspReference');
  }
  const currency = (n.amount?.currency || 'EUR').toUpperCase();
  const eventCode = String(n.eventCode || '').toUpperCase();
  const succeeded = isSuccess(n.success);

  let status;
  if (
    !succeeded &&
    ['AUTHORISATION', 'CAPTURE', 'REFUND', 'PAYOUT_THIRDPARTY'].includes(eventCode)
  ) {
    status = 'failed';
  } else {
    status = ADYEN_EVENT_CODE_STATUS_MAP[eventCode] || 'pending';
  }

  // Modification webhooks reference the parent payment via `originalReference`.
  const paymentRef = n.originalReference || n.pspReference;

  return {
    externalId: String(paymentRef),
    data: {
      amount: minorToDecimal(n.amount?.value, currency),
      currency,
      status,
      method: n.paymentMethod || 'card',
      processor: 'adyen',
      externalId: String(paymentRef),
      pspReference: String(n.pspReference),
      originalReference: n.originalReference || null,
      merchantAccountCode: n.merchantAccountCode || null,
      orderId: n.merchantReference || null,
      eventCode,
      success: succeeded,
      reason: n.reason || null,
      createdAt: n.eventDate || null,
    },
    raw: n,
  };
}

/**
 * Map an Adyen `CAPTURE` / `CAPTURE_FAILED` notification to StateSet format.
 */
export function mapCaptureToStateSet(notification) {
  return mapNotificationToStateSet(notification);
}

/**
 * Map an Adyen `CANCELLATION` / `CANCEL_OR_REFUND` notification to StateSet format.
 */
export function mapCancellationToStateSet(notification) {
  return mapNotificationToStateSet(notification);
}

/**
 * Map an Adyen `REFUND` / `REFUND_FAILED` / `REFUNDED_REVERSED` notification to StateSet refund format.
 * @param {Object} notification
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapRefundToStateSet(notification) {
  const n = unwrapNotification(notification);
  if (!n || !n.pspReference) {
    throw new Error('Invalid Adyen refund notification: missing pspReference');
  }
  const currency = (n.amount?.currency || 'EUR').toUpperCase();
  const eventCode = String(n.eventCode || 'REFUND').toUpperCase();
  const succeeded = isSuccess(n.success);

  let status = 'completed';
  if (eventCode === 'REFUND_FAILED' || !succeeded) {
    status = 'failed';
  } else if (eventCode === 'REFUNDED_REVERSED') {
    status = 'cancelled';
  }

  return {
    externalId: String(n.pspReference),
    data: {
      amount: minorToDecimal(n.amount?.value, currency),
      currency,
      status,
      reason: n.reason || null,
      paymentPspReference: n.originalReference || null,
      merchantReference: n.merchantReference || null,
      externalId: String(n.pspReference),
      createdAt: n.eventDate || null,
    },
    raw: n,
  };
}

/**
 * Map an Adyen dispute/chargeback notification (`CHARGEBACK`, `CHARGEBACK_REVERSED`,
 * `NOTIFICATION_OF_CHARGEBACK`, `NOTIFICATION_OF_FRAUD`) to StateSet dispute format.
 * @param {Object} notification
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapDisputeToStateSet(notification) {
  const n = unwrapNotification(notification);
  if (!n || !n.pspReference) {
    throw new Error('Invalid Adyen dispute notification: missing pspReference');
  }
  const currency = (n.amount?.currency || 'EUR').toUpperCase();
  const eventCode = String(n.eventCode || 'CHARGEBACK').toUpperCase();

  return {
    externalId: String(n.pspReference),
    data: {
      amount: minorToDecimal(n.amount?.value, currency),
      currency,
      status: ADYEN_DISPUTE_STATUS_MAP[eventCode] || 'open',
      reason: n.reason || n.additionalData?.chargebackReasonCode || null,
      paymentPspReference: n.originalReference || null,
      merchantReference: n.merchantReference || null,
      externalId: String(n.pspReference),
      createdAt: n.eventDate || null,
    },
    raw: n,
  };
}

/**
 * Map an Adyen payout notification (`PAYOUT_THIRDPARTY`, `PAYOUT_DECLINE`, `PAYOUT_EXPIRE`).
 */
export function mapPayoutToStateSet(notification) {
  const n = unwrapNotification(notification);
  if (!n || !n.pspReference) {
    throw new Error('Invalid Adyen payout notification: missing pspReference');
  }
  const currency = (n.amount?.currency || 'EUR').toUpperCase();
  const eventCode = String(n.eventCode || 'PAYOUT_THIRDPARTY').toUpperCase();
  const succeeded = isSuccess(n.success);

  return {
    externalId: String(n.pspReference),
    data: {
      amount: minorToDecimal(n.amount?.value, currency),
      currency,
      status:
        eventCode === 'PAYOUT_DECLINE' || !succeeded
          ? 'failed'
          : eventCode === 'PAYOUT_EXPIRE'
            ? 'cancelled'
            : 'completed',
      merchantReference: n.merchantReference || null,
      reason: n.reason || null,
      externalId: String(n.pspReference),
      createdAt: n.eventDate || null,
    },
    raw: n,
  };
}

// ---------------------------------------------------------------------------
// Dispatch mapper
// ---------------------------------------------------------------------------

/**
 * Map any Adyen entity to StateSet format by type.
 * @param {string} entityType
 * @param {Object} record
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapToStateSet(entityType, record) {
  switch (entityType) {
    case 'payments':
      return record?.eventCode || record?.NotificationRequestItem
        ? mapNotificationToStateSet(record)
        : mapPaymentToStateSet(record);
    case 'captures':
      return mapCaptureToStateSet(record);
    case 'cancellations':
      return mapCancellationToStateSet(record);
    case 'refunds':
      return mapRefundToStateSet(record);
    case 'disputes':
      return mapDisputeToStateSet(record);
    case 'payouts':
      return mapPayoutToStateSet(record);
    default:
      throw new Error(`Unsupported Adyen entity type: ${entityType}`);
  }
}
