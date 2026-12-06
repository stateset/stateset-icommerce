/**
 * Checkout.com ↔ StateSet Data Mapper
 *
 * Pure functions that transform between Checkout.com's Payments/Webhooks model
 * and StateSet's internal commerce model using exact decimal arithmetic.
 */

import { fromSignedMinorUnits } from '../../tools/providers/money.js';

// ---------------------------------------------------------------------------
// Status mappings
// ---------------------------------------------------------------------------

export const CHECKOUT_COM_PAYMENT_STATUS_MAP = {
  Authorized: 'authorized',
  'Card Verified': 'authorized',
  Captured: 'completed',
  'Partially Captured': 'processing',
  Paid: 'completed',
  Pending: 'pending',
  Declined: 'failed',
  Canceled: 'cancelled',
  Voided: 'cancelled',
  Expired: 'cancelled',
  Refunded: 'refunded',
  'Partially Refunded': 'partially_refunded',
};

export const CHECKOUT_COM_EVENT_STATUS_MAP = {
  payment_approved: 'authorized',
  payment_captured: 'completed',
  payment_paid: 'completed',
  payment_pending: 'pending',
  payment_declined: 'failed',
  payment_capture_declined: 'failed',
  payment_void_declined: 'failed',
  payment_refund_declined: 'failed',
  payment_canceled: 'cancelled',
  payment_voided: 'cancelled',
  payment_expired: 'cancelled',
  payment_refunded: 'refunded',
};

export const CHECKOUT_COM_DISPUTE_STATUS_MAP = {
  evidence_required: 'open',
  evidence_under_review: 'under_review',
  resolved: 'closed',
  won: 'won',
  lost: 'lost',
  accepted: 'lost',
  canceled: 'closed',
  expired: 'lost',
  dispute_received: 'open',
  dispute_won: 'won',
  dispute_lost: 'lost',
  dispute_canceled: 'closed',
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Convert a Checkout.com integer minor-unit amount to an exact decimal string.
 * @param {number} amountMinor
 * @param {string} [currency='USD']
 * @returns {string}
 */
export function minorToDecimal(amountMinor, currency = 'USD') {
  if (
    amountMinor === null ||
    amountMinor === undefined ||
    typeof amountMinor !== 'number' ||
    !Number.isInteger(amountMinor)
  ) {
    return '0.00';
  }
  const code = typeof currency === 'string' && currency.trim() ? currency.toUpperCase() : 'USD';
  return fromSignedMinorUnits(amountMinor, code);
}

function splitName(fullName) {
  const clean = String(fullName || '').trim();
  if (!clean) return { firstName: '', lastName: '' };
  const parts = clean.split(/\s+/);
  return {
    firstName: parts[0] || '',
    lastName: parts.slice(1).join(' ') || '',
  };
}

// ---------------------------------------------------------------------------
// Payment mapper
// ---------------------------------------------------------------------------

/**
 * Map a Checkout.com payment object or webhook event payload to StateSet payment format.
 * @param {Object} paymentOrEvent - Checkout.com payment object or webhook event
 * @param {string} [eventType] - Optional webhook event type override
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapPaymentToStateSet(paymentOrEvent, eventType = null) {
  const data =
    paymentOrEvent?.data && typeof paymentOrEvent.data === 'object'
      ? paymentOrEvent.data
      : paymentOrEvent;
  const effectiveEvent = eventType || (paymentOrEvent?.data ? paymentOrEvent.type : null);

  if (!data || !data.id) {
    throw new Error('Invalid Checkout.com payment: missing id');
  }

  const currency = (data.currency || 'USD').toUpperCase();
  const status =
    (effectiveEvent && CHECKOUT_COM_EVENT_STATUS_MAP[effectiveEvent]) ||
    CHECKOUT_COM_PAYMENT_STATUS_MAP[data.status] ||
    (data.approved === true ? 'authorized' : data.approved === false ? 'failed' : 'pending');

  return {
    externalId: String(data.id),
    data: {
      amount: minorToDecimal(data.amount, currency),
      currency,
      status,
      method: data.source?.type || data.payment_type || 'card',
      processor: 'checkout_com',
      externalId: String(data.id),
      actionId: data.action_id || null,
      customerId: data.customer?.id || null,
      orderId:
        data.metadata?.order_id || data.metadata?.stateset_order_id || data.reference || null,
      description: data.description || null,
      responseCode: data.response_code || null,
      responseSummary: data.response_summary || null,
      createdAt: data.processed_on || paymentOrEvent?.created_on || data.requested_on || null,
    },
    raw: paymentOrEvent,
  };
}

// ---------------------------------------------------------------------------
// Refund mapper
// ---------------------------------------------------------------------------

/**
 * Map a Checkout.com refund action or `payment_refunded` webhook to StateSet refund format.
 * @param {Object} refundOrEvent
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapRefundToStateSet(refundOrEvent) {
  const data =
    refundOrEvent?.data && typeof refundOrEvent.data === 'object'
      ? refundOrEvent.data
      : refundOrEvent;
  const externalId = data?.action_id || data?.id;
  if (!data || !externalId) {
    throw new Error('Invalid Checkout.com refund: missing action_id or id');
  }

  const currency = (data.currency || 'USD').toUpperCase();
  const eventType = refundOrEvent?.type || null;
  let status = 'completed';
  if (eventType === 'payment_refund_declined' || data.approved === false) {
    status = 'failed';
  } else if (data.status === 'Pending') {
    status = 'pending';
  }

  return {
    externalId: String(externalId),
    data: {
      amount: minorToDecimal(data.amount, currency),
      currency,
      status,
      reason: data.response_summary || data.reference || null,
      paymentId: data.id || null,
      actionId: data.action_id || null,
      externalId: String(externalId),
      createdAt: data.processed_on || refundOrEvent?.created_on || null,
    },
    raw: refundOrEvent,
  };
}

// ---------------------------------------------------------------------------
// Dispute mapper
// ---------------------------------------------------------------------------

/**
 * Map a Checkout.com dispute object or webhook event to StateSet dispute format.
 * @param {Object} disputeOrEvent
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapDisputeToStateSet(disputeOrEvent) {
  const data =
    disputeOrEvent?.data && typeof disputeOrEvent.data === 'object'
      ? disputeOrEvent.data
      : disputeOrEvent;
  if (!data || !data.id) {
    throw new Error('Invalid Checkout.com dispute: missing id');
  }

  const currency = (data.currency || 'USD').toUpperCase();
  const eventType = disputeOrEvent?.type || null;

  return {
    externalId: String(data.id),
    data: {
      amount: minorToDecimal(data.amount, currency),
      currency,
      status:
        CHECKOUT_COM_DISPUTE_STATUS_MAP[data.status] ||
        CHECKOUT_COM_DISPUTE_STATUS_MAP[eventType] ||
        'open',
      reason: data.reason_code || data.category || null,
      paymentId: data.payment_id || null,
      evidenceDueBy: data.evidence_required_by || null,
      externalId: String(data.id),
      createdAt: data.received_on || disputeOrEvent?.created_on || null,
    },
    raw: disputeOrEvent,
  };
}

// ---------------------------------------------------------------------------
// Customer mapper
// ---------------------------------------------------------------------------

/**
 * Map a Checkout.com customer object to StateSet customer format.
 * @param {Object} customer
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapCustomerToStateSet(customer) {
  if (!customer || !customer.id) {
    throw new Error('Invalid Checkout.com customer: missing id');
  }
  const { firstName, lastName } = splitName(customer.name);
  return {
    externalId: String(customer.id),
    data: {
      email: customer.email || null,
      firstName,
      lastName,
      phone: customer.phone?.number || null,
      externalId: String(customer.id),
      metadata: customer.metadata || {},
      createdAt: customer.created_on || null,
    },
    raw: customer,
  };
}

// ---------------------------------------------------------------------------
// Dispatch mapper
// ---------------------------------------------------------------------------

/**
 * Map any Checkout.com entity to StateSet format by type.
 * @param {string} entityType
 * @param {Object} record
 * @returns {{ externalId: string, data: Object, raw: Object }}
 */
export function mapToStateSet(entityType, record) {
  switch (entityType) {
    case 'payments':
      return mapPaymentToStateSet(record);
    case 'refunds':
      return mapRefundToStateSet(record);
    case 'disputes':
      return mapDisputeToStateSet(record);
    case 'customers':
      return mapCustomerToStateSet(record);
    default:
      throw new Error(`Unsupported Checkout.com entity type: ${entityType}`);
  }
}
