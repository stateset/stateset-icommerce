/**
 * Checkout.com Platform Adapter for StateSet Commerce
 *
 * Webhook-first payment processor adapter with full Checkout.com Payments API
 * write-back support (request payment, capture, void, refund, customers, disputes).
 *
 * Supported entities: payments, refunds, disputes, customers
 */

import { BasePlatformAdapter } from '../base-adapter.js';
import { toMinorUnits } from '../../tools/providers/money.js';
import {
  mapToStateSet,
  mapPaymentToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
} from './mapper.js';
import { createCheckoutComWebhookHandlers, getSupportedCheckoutComEvents } from './webhooks.js';
import { verifyCheckoutComSignature } from './signature.js';

const SANDBOX_BASE_URL = 'https://api.sandbox.checkout.com';
const LIVE_BASE_URL = 'https://api.checkout.com';

export class CheckoutComAdapter extends BasePlatformAdapter {
  /**
   * @param {Object} [config]
   * @param {string} [config.secretKey] - Checkout.com secret key (sk_sbox_... / sk_...)
   * @param {string} [config.apiKey] - Alias for secretKey
   * @param {string} [config.publicKey] - Optional Checkout.com public key (pk_sbox_... / pk_...)
   * @param {string} [config.processingChannelId] - Optional NAS processing channel ID (pc_...)
   * @param {string} [config.webhookSecret] - Webhook HMAC-SHA256 signature key
   * @param {string} [config.authorizationKey] - Optional webhook Authorization header key
   * @param {boolean} [config.sandbox=true] - Use sandbox API unless false
   * @param {string} [config.apiBaseUrl] - Custom base URL override
   * @param {boolean} [config.allowInsecureLocalhost=false] - Allow http://localhost for local tests
   * @param {number} [config.timeoutMs=15000] - Request timeout in ms
   * @param {Function} [config.fetchImpl] - Optional fetch implementation for deterministic testing
   */
  constructor(config = {}) {
    super('checkout-com');
    this.config = {
      sandbox: true,
      ...config,
      secretKey: config.secretKey || config.apiKey || undefined,
    };
  }

  _fetch() {
    return this.config.fetchImpl || globalThis.fetch;
  }

  _baseUrl() {
    const defaultUrl = this.config.sandbox ? SANDBOX_BASE_URL : LIVE_BASE_URL;
    const base = (this.config.apiBaseUrl || defaultUrl).replace(/\/+$/, '');
    const parsed = new URL(base);
    const isLoopback =
      parsed.hostname === '127.0.0.1' ||
      parsed.hostname === 'localhost' ||
      parsed.hostname === '::1';
    if (parsed.protocol !== 'https:' && !(isLoopback && this.config.allowInsecureLocalhost)) {
      throw new Error(`Refusing non-HTTPS Checkout.com API base URL: ${base}`);
    }
    return base;
  }

  /**
   * Test connection against Checkout.com or verify webhook configuration.
   */
  async testConnection() {
    if (this.config.secretKey) {
      try {
        await this._request('GET', '/payments?limit=1');
        return true;
      } catch {
        return false;
      }
    }
    return !!this.config.webhookSecret;
  }

  /**
   * Make an authenticated request to the Checkout.com Payments API.
   *
   * @param {string} method
   * @param {string} path
   * @param {Object} [body]
   * @param {Object} [requestOptions]
   * @param {string} [requestOptions.idempotencyKey]
   * @param {number} [requestOptions.timeoutMs]
   * @returns {Promise<Object>}
   */
  async _request(method, path, body, requestOptions = {}) {
    if (!this.config.secretKey) {
      throw new Error(
        'Checkout.com secret key is required for API operations. Set config.secretKey.',
      );
    }

    const url = `${this._baseUrl()}${path}`;
    const headers = {
      Authorization: `Bearer ${this.config.secretKey}`,
      Accept: 'application/json',
    };

    if (requestOptions.idempotencyKey && method.toUpperCase() !== 'GET') {
      headers['Cko-Idempotency-Key'] = String(requestOptions.idempotencyKey);
    }

    const options = {
      method,
      headers,
      redirect: 'error',
      signal: AbortSignal.timeout(requestOptions.timeoutMs ?? this.config.timeoutMs ?? 15_000),
    };

    if (body !== undefined && body !== null && method.toUpperCase() !== 'GET') {
      headers['Content-Type'] = 'application/json';
      options.body = JSON.stringify(body);
    }

    const response = await this._fetch()(url, options);
    const text = typeof response.text === 'function' ? await response.text() : null;
    let data = {};
    if (text !== null) {
      data = text ? JSON.parse(text) : {};
    } else if (typeof response.json === 'function') {
      data = await response.json();
    }

    if (!response.ok) {
      const code = Array.isArray(data?.error_codes) ? data.error_codes[0] : data?.error_type;
      const errMsg = code
        ? `Checkout.com API error (${response.status}): ${code}`
        : `Checkout.com API error: ${response.status}`;
      const err = new Error(errMsg);
      err.status = response.status;
      err.errorType = data?.error_type || null;
      err.errorCodes = data?.error_codes || [];
      err.requestId = response.headers?.get?.('cko-request-id') || data?.request_id || null;
      throw err;
    }

    return data;
  }

  /**
   * Request a payment (`POST /payments`).
   */
  async requestPayment(params, options = {}) {
    const payload = { ...params };
    if (this.config.processingChannelId && !payload.processing_channel_id) {
      payload.processing_channel_id = this.config.processingChannelId;
    }
    return this._request('POST', '/payments', payload, options);
  }

  /**
   * Get payment details (`GET /payments/{id}`).
   */
  async getPayment(paymentId, options = {}) {
    return this._request('GET', `/payments/${encodeURIComponent(paymentId)}`, null, options);
  }

  /**
   * List payment actions (`GET /payments/{id}/actions`).
   */
  async getPaymentActions(paymentId, options = {}) {
    return this._request(
      'GET',
      `/payments/${encodeURIComponent(paymentId)}/actions`,
      null,
      options,
    );
  }

  /**
   * Capture an authorized payment (`POST /payments/{id}/captures`).
   */
  async capturePayment(paymentId, params = {}, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentId)}/captures`,
      params,
      options,
    );
  }

  /**
   * Void an authorized payment (`POST /payments/{id}/voids`).
   */
  async voidPayment(paymentId, params = {}, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentId)}/voids`,
      params,
      options,
    );
  }

  /**
   * Refund a captured payment (`POST /payments/{id}/refunds`).
   */
  async refundPayment(paymentId, params = {}, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentId)}/refunds`,
      params,
      options,
    );
  }

  /**
   * Create a Checkout.com customer (`POST /customers`).
   */
  async createCustomer(params, options = {}) {
    return this._request('POST', '/customers', params, options);
  }

  /**
   * Retrieve a Checkout.com customer (`GET /customers/{id}`).
   */
  async getCustomer(customerId, options = {}) {
    return this._request('GET', `/customers/${encodeURIComponent(customerId)}`, null, options);
  }

  /**
   * Retrieve a Checkout.com dispute (`GET /disputes/{id}`).
   */
  async getDispute(disputeId, options = {}) {
    return this._request('GET', `/disputes/${encodeURIComponent(disputeId)}`, null, options);
  }

  /**
   * Map a Checkout.com entity to StateSet format.
   */
  mapToStateSet(entityType, record, _context = {}) {
    return mapToStateSet(entityType, record);
  }

  /**
   * Reverse mapping: convert StateSet records to Checkout.com API request params
   * using exact decimal minor units.
   */
  mapFromStateSet(entityType, record) {
    switch (entityType) {
      case 'payment':
      case 'payment_intent': {
        const currency = (record.currency || 'USD').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount ?? record.total ?? '0';
        const token = record.token || record.paymentMethodToken || record.paymentMethodId;
        const source = token
          ? String(token).startsWith('src_')
            ? { type: 'id', id: String(token) }
            : { type: 'token', token: String(token) }
          : record.source;
        const result = {
          ...(source ? { source } : {}),
          amount: toMinorUnits(rawAmount, currency, { allowZero: true }),
          currency,
          capture: record.capture ?? false,
          reference: record.orderId || record.reference || record.id,
          description: record.description || record.memo || undefined,
          metadata: { stateset_order_id: record.orderId || record.id },
        };
        if (this.config.processingChannelId) {
          result.processing_channel_id = this.config.processingChannelId;
        }
        return result;
      }
      case 'refund': {
        const currency = (record.currency || 'USD').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount;
        return {
          payment_id: record.checkoutComPaymentId || record.paymentId || record.externalId,
          amount:
            rawAmount !== undefined && rawAmount !== null
              ? toMinorUnits(rawAmount, currency, { allowZero: false })
              : undefined,
          reference: record.returnId || record.id,
          metadata: { stateset_return_id: record.returnId || record.id },
        };
      }
      case 'customer':
        return {
          email: record.email,
          name: record.name || `${record.firstName || ''} ${record.lastName || ''}`.trim(),
          metadata: { stateset_customer_id: record.id },
        };
      default:
        throw new Error(
          `Unsupported reverse mapping entity: ${entityType}; reverse mapping is not supported`,
        );
    }
  }

  /**
   * Checkout.com is webhook-first — no batch API fetching.
   */
  // eslint-disable-next-line require-yield
  async *fetchBatches(_entityType, _options = {}) {
    throw new Error(
      'Checkout.com adapter is webhook-first. Use createWebhookHandlers() for real-time sync.',
    );
  }

  /**
   * Process a webhook event by mapping the payload.
   */
  handleWebhook(eventType, payload) {
    const paymentEvents = new Set([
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
    ]);
    if (paymentEvents.has(eventType)) {
      return mapPaymentToStateSet(payload, eventType);
    }
    if (eventType === 'payment_refunded' || eventType === 'payment_refund_declined') {
      return mapRefundToStateSet(payload);
    }
    if (
      eventType === 'dispute_received' ||
      eventType === 'dispute_won' ||
      eventType === 'dispute_lost' ||
      eventType === 'dispute_canceled'
    ) {
      return mapDisputeToStateSet(payload);
    }
    return null;
  }

  getSupportedWebhookTopics() {
    return getSupportedCheckoutComEvents();
  }

  createWebhookHandlers(commerce, idMapStore) {
    return createCheckoutComWebhookHandlers(commerce, idMapStore);
  }

  getSupportedEntities() {
    return ['payments', 'refunds', 'disputes', 'customers'];
  }

  getImportOrder() {
    return ['customers', 'payments'];
  }

  /**
   * Verify a Checkout.com webhook signature (`Cko-Signature`).
   */
  verifyWebhookSignature(rawBody, signatureHeader, options = {}) {
    if (!this.config.webhookSecret) {
      return { valid: false, error: 'No webhook secret configured' };
    }
    return verifyCheckoutComSignature(rawBody, signatureHeader, this.config.webhookSecret, {
      authorizationKey: this.config.authorizationKey,
      ...options,
    });
  }
}

export {
  mapToStateSet,
  mapPaymentToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
  mapCustomerToStateSet,
  CHECKOUT_COM_PAYMENT_STATUS_MAP,
  CHECKOUT_COM_EVENT_STATUS_MAP,
  CHECKOUT_COM_DISPUTE_STATUS_MAP,
  minorToDecimal,
} from './mapper.js';
export { verifyCheckoutComSignature, computeCheckoutComSignature } from './signature.js';
export { createCheckoutComWebhookHandlers, getSupportedCheckoutComEvents } from './webhooks.js';
export {
  CHECKOUT_COM_GL_ACCOUNTS,
  loadCheckoutComConfigFromEnv,
  deterministicCheckoutComEventUuid,
  CheckoutComRailStore,
  CheckoutComGlReconciler,
  CheckoutComLiveRail,
} from './live-rail.js';
