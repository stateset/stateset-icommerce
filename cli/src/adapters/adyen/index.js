/**
 * Adyen Platform Adapter for StateSet Commerce
 *
 * Webhook-first payment processor adapter with full Adyen Checkout API v71
 * write-back support (payments, 3DS details, captures, cancellations, refunds,
 * sessions, payment links, payment method discovery).
 *
 * Supported entities: payments, captures, cancellations, refunds, disputes, payouts
 */

import { BasePlatformAdapter } from '../base-adapter.js';
import { toMinorUnits } from '../../tools/providers/money.js';
import {
  mapToStateSet,
  mapNotificationToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
  mapPayoutToStateSet,
} from './mapper.js';
import { createAdyenWebhookHandlers, getSupportedAdyenEvents } from './webhooks.js';
import { verifyAdyenSignature, verifyAdyenWebhookPayload } from './signature.js';

const SANDBOX_BASE_URL = 'https://checkout-test.adyen.com/v71';

function buildLiveBaseUrl(livePrefix) {
  const clean = String(livePrefix || '').trim();
  if (!clean || !/^[A-Za-z0-9-]+$/.test(clean)) {
    throw new Error(
      'Adyen live mode requires a valid livePrefix (e.g. "1797a841fbb37ca7-YourCompany") or apiBaseUrl',
    );
  }
  return `https://${clean}-checkout-live.adyenpayments.com/checkout/v71`;
}

export class AdyenAdapter extends BasePlatformAdapter {
  /**
   * @param {Object} [config]
   * @param {string} [config.apiKey] - Adyen Checkout API key (sent in `X-API-Key`)
   * @param {string} [config.merchantAccount] - Adyen merchant account name
   * @param {string} [config.hmacKey] - Hex-encoded Adyen webhook HMAC key
   * @param {string} [config.webhookSecret] - Alias for hmacKey
   * @param {boolean} [config.sandbox=true] - Use test environment unless false
   * @param {string} [config.livePrefix] - Merchant live URL prefix (required when sandbox=false)
   * @param {string} [config.apiBaseUrl] - Custom base URL override
   * @param {boolean} [config.allowInsecureLocalhost=false] - Allow http://localhost for tests
   * @param {number} [config.timeoutMs=15000] - Request timeout in ms
   * @param {Function} [config.fetchImpl] - Optional fetch implementation for testing
   */
  constructor(config = {}) {
    super('adyen');
    this.config = {
      sandbox: true,
      ...config,
      hmacKey: config.hmacKey || config.webhookSecret || undefined,
    };
  }

  _fetch() {
    return this.config.fetchImpl || globalThis.fetch;
  }

  _baseUrl() {
    const defaultUrl = this.config.sandbox
      ? SANDBOX_BASE_URL
      : buildLiveBaseUrl(this.config.livePrefix);
    const base = (this.config.apiBaseUrl || defaultUrl).replace(/\/+$/, '');
    const parsed = new URL(base);
    const isLoopback =
      parsed.hostname === '127.0.0.1' ||
      parsed.hostname === 'localhost' ||
      parsed.hostname === '::1';
    if (parsed.protocol !== 'https:' && !(isLoopback && this.config.allowInsecureLocalhost)) {
      throw new Error(`Refusing non-HTTPS Adyen API base URL: ${base}`);
    }
    return base;
  }

  /**
   * Test connection against Adyen Checkout API (`/paymentMethods`) or verify HMAC key.
   */
  async testConnection() {
    if (this.config.apiKey && this.config.merchantAccount) {
      try {
        await this.listPaymentMethods({});
        return true;
      } catch {
        return false;
      }
    }
    return !!this.config.hmacKey;
  }

  /**
   * Make an authenticated request to Adyen Checkout API v71.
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
    if (!this.config.apiKey) {
      throw new Error('Adyen API key is required for API operations. Set config.apiKey.');
    }

    const url = `${this._baseUrl()}${path}`;
    const headers = {
      'X-API-Key': this.config.apiKey,
      Accept: 'application/json',
    };

    if (requestOptions.idempotencyKey && method.toUpperCase() !== 'GET') {
      headers['Idempotency-Key'] = String(requestOptions.idempotencyKey);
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
      const errMsg = data?.message || `Adyen API error: ${response.status}`;
      const err = new Error(errMsg);
      err.status = response.status;
      err.errorCode = data?.errorCode || null;
      err.errorType = data?.errorType || null;
      err.pspReference = data?.pspReference || null;
      throw err;
    }

    return data;
  }

  _withMerchantAccount(params = {}) {
    const merchantAccount = params.merchantAccount || this.config.merchantAccount;
    if (!merchantAccount) {
      throw new Error(
        'Adyen merchantAccount is required. Set config.merchantAccount or pass params.merchantAccount.',
      );
    }
    return { ...params, merchantAccount };
  }

  /**
   * Discover available Adyen payment methods (`POST /paymentMethods`).
   */
  async listPaymentMethods(params = {}, options = {}) {
    return this._request('POST', '/paymentMethods', this._withMerchantAccount(params), options);
  }

  /**
   * Create an Adyen Drop-in / Web Components session (`POST /sessions`).
   */
  async createSession(params, options = {}) {
    return this._request('POST', '/sessions', this._withMerchantAccount(params), options);
  }

  /**
   * Authorize a payment (`POST /payments`).
   */
  async createPayment(params, options = {}) {
    return this._request('POST', '/payments', this._withMerchantAccount(params), options);
  }

  /**
   * Submit 3DS2 / redirect payment details (`POST /payments/details`).
   */
  async submitPaymentDetails(params, options = {}) {
    return this._request('POST', '/payments/details', params, options);
  }

  /**
   * Capture an authorized payment (`POST /payments/{paymentPspReference}/captures`).
   */
  async capturePayment(paymentPspReference, params, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentPspReference)}/captures`,
      this._withMerchantAccount(params),
      options,
    );
  }

  /**
   * Cancel an authorized payment (`POST /payments/{paymentPspReference}/cancels`).
   */
  async cancelPayment(paymentPspReference, params = {}, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentPspReference)}/cancels`,
      this._withMerchantAccount(params),
      options,
    );
  }

  /**
   * Refund a captured payment (`POST /payments/{paymentPspReference}/refunds`).
   */
  async refundPayment(paymentPspReference, params, options = {}) {
    return this._request(
      'POST',
      `/payments/${encodeURIComponent(paymentPspReference)}/refunds`,
      this._withMerchantAccount(params),
      options,
    );
  }

  /**
   * Create an Adyen Pay by Link (`POST /paymentLinks`).
   */
  async createPaymentLink(params, options = {}) {
    return this._request('POST', '/paymentLinks', this._withMerchantAccount(params), options);
  }

  /**
   * Map an Adyen entity to StateSet format.
   */
  mapToStateSet(entityType, record, _context = {}) {
    return mapToStateSet(entityType, record);
  }

  /**
   * Reverse mapping: convert StateSet records to Adyen Checkout v71 request params
   * using exact decimal minor units.
   */
  mapFromStateSet(entityType, record) {
    switch (entityType) {
      case 'payment':
      case 'payment_intent': {
        const currency = (record.currency || 'EUR').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount ?? record.total ?? '0';
        return {
          ...(this.config.merchantAccount ? { merchantAccount: this.config.merchantAccount } : {}),
          amount: {
            currency,
            value: toMinorUnits(rawAmount, currency, { allowZero: true }),
          },
          reference: record.orderId || record.reference || record.id,
          ...(record.paymentMethod ? { paymentMethod: record.paymentMethod } : {}),
          ...(record.returnUrl ? { returnUrl: record.returnUrl } : {}),
          additionalData: {
            manualCapture: record.manualCapture === false ? 'false' : 'true',
          },
          metadata: { stateset_order_id: record.orderId || record.id },
        };
      }
      case 'capture': {
        const currency = (record.currency || 'EUR').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount;
        return {
          ...(this.config.merchantAccount ? { merchantAccount: this.config.merchantAccount } : {}),
          paymentPspReference: record.adyenPspReference || record.pspReference || record.externalId,
          amount: {
            currency,
            value: toMinorUnits(rawAmount, currency, { allowZero: false }),
          },
          reference: record.reference || record.orderId || record.id,
        };
      }
      case 'refund': {
        const currency = (record.currency || 'EUR').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount;
        return {
          ...(this.config.merchantAccount ? { merchantAccount: this.config.merchantAccount } : {}),
          paymentPspReference: record.adyenPspReference || record.pspReference || record.externalId,
          amount: {
            currency,
            value: toMinorUnits(rawAmount, currency, { allowZero: false }),
          },
          reference: record.returnId || record.id,
        };
      }
      default:
        throw new Error(
          `Unsupported reverse mapping entity: ${entityType}; reverse mapping is not supported`,
        );
    }
  }

  /**
   * Adyen is webhook-first — no batch API fetching.
   */
  // eslint-disable-next-line require-yield
  async *fetchBatches(_entityType, _options = {}) {
    throw new Error(
      'Adyen adapter is webhook-first. Use createWebhookHandlers() for real-time sync.',
    );
  }

  /**
   * Process an incoming Adyen webhook event by mapping the NotificationRequestItem.
   */
  handleWebhook(eventType, payload) {
    const item =
      payload?.NotificationRequestItem ||
      payload?.notificationItems?.[0]?.NotificationRequestItem ||
      payload;
    const code = String(eventType || item?.eventCode || '').toUpperCase();

    if (
      ['AUTHORISATION', 'CAPTURE', 'CAPTURE_FAILED', 'CANCELLATION', 'CANCEL_OR_REFUND'].includes(
        code,
      )
    ) {
      return mapNotificationToStateSet({ ...item, eventCode: code });
    }
    if (['REFUND', 'REFUND_FAILED', 'REFUNDED_REVERSED'].includes(code)) {
      return mapRefundToStateSet({ ...item, eventCode: code });
    }
    if (
      [
        'CHARGEBACK',
        'CHARGEBACK_REVERSED',
        'NOTIFICATION_OF_CHARGEBACK',
        'NOTIFICATION_OF_FRAUD',
      ].includes(code)
    ) {
      return mapDisputeToStateSet({ ...item, eventCode: code });
    }
    if (['PAYOUT_THIRDPARTY', 'PAYOUT_DECLINE', 'PAYOUT_EXPIRE'].includes(code)) {
      return mapPayoutToStateSet({ ...item, eventCode: code });
    }
    return null;
  }

  getSupportedWebhookTopics() {
    return getSupportedAdyenEvents();
  }

  createWebhookHandlers(commerce, idMapStore) {
    return createAdyenWebhookHandlers(commerce, idMapStore);
  }

  getSupportedEntities() {
    return ['payments', 'captures', 'cancellations', 'refunds', 'disputes', 'payouts'];
  }

  getImportOrder() {
    return ['payments'];
  }

  /**
   * Verify an Adyen webhook payload (raw JSON body or NotificationRequestItem)
   * using the configured hex-encoded HMAC key.
   */
  verifyWebhookSignature(rawBodyOrItem) {
    if (!this.config.hmacKey) {
      return { valid: false, error: 'No Adyen HMAC key configured' };
    }
    if (typeof rawBodyOrItem === 'string' || Buffer.isBuffer(rawBodyOrItem)) {
      return verifyAdyenWebhookPayload(rawBodyOrItem, this.config.hmacKey);
    }
    if (Array.isArray(rawBodyOrItem?.notificationItems)) {
      return verifyAdyenWebhookPayload(rawBodyOrItem, this.config.hmacKey);
    }
    return verifyAdyenSignature(rawBodyOrItem, this.config.hmacKey);
  }
}

export {
  mapToStateSet,
  mapPaymentToStateSet,
  mapNotificationToStateSet,
  mapCaptureToStateSet,
  mapCancellationToStateSet,
  mapRefundToStateSet,
  mapDisputeToStateSet,
  mapPayoutToStateSet,
  ADYEN_RESULT_CODE_STATUS_MAP,
  ADYEN_EVENT_CODE_STATUS_MAP,
  ADYEN_DISPUTE_STATUS_MAP,
  minorToDecimal,
} from './mapper.js';
export {
  buildAdyenSigningString,
  computeAdyenHmac,
  verifyAdyenSignature,
  verifyAdyenWebhookPayload,
} from './signature.js';
export {
  createAdyenWebhookHandlers,
  processAdyenNotificationEnvelope,
  getSupportedAdyenEvents,
} from './webhooks.js';
export {
  ADYEN_GL_ACCOUNTS,
  loadAdyenConfigFromEnv,
  deterministicAdyenEventUuid,
  AdyenRailStore,
  AdyenGlReconciler,
  AdyenLiveRail,
} from './live-rail.js';
