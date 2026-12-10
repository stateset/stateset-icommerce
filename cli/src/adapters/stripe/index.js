/**
 * Stripe Platform Adapter for StateSet Commerce
 *
 * Unlike Shopify, Stripe is primarily a webhook-first adapter — you don't
 * "import products" from Stripe. Instead, payment events flow in via webhooks
 * and sync into StateSet's local database in real time.
 *
 * Supported entities: customers, payments, subscriptions, invoices
 */

import { BasePlatformAdapter } from '../base-adapter.js';
import { toMinorUnits } from '../../tools/providers/money.js';
import {
  mapToStateSet,
  mapPaymentIntentToStateSet,
  mapChargeToStateSet,
  mapCustomerToStateSet,
  mapSubscriptionToStateSet,
  mapInvoiceToStateSet,
  mapDisputeToStateSet,
} from './mapper.js';
import { createStripeWebhookHandlers, getSupportedStripeEvents } from './webhooks.js';
import { verifyStripeSignature } from './signature.js';

const DEFAULT_STRIPE_API_VERSION = '2024-06-20';
const DEFAULT_STRIPE_BASE_URL = 'https://api.stripe.com';

/**
 * Flatten a nested object for Stripe's URL-encoded body format.
 * { metadata: { foo: 'bar' } } → { 'metadata[foo]': 'bar' }
 * { expand: ['latest_charge.balance_transaction'] } → { 'expand[0]': '...' }
 */
function _flattenObject(obj, prefix = '') {
  const result = {};
  for (const [key, value] of Object.entries(obj)) {
    const fullKey = prefix ? `${prefix}[${key}]` : key;
    if (Array.isArray(value)) {
      value.forEach((item, index) => {
        const idxKey = `${fullKey}[${index}]`;
        if (item !== null && item !== undefined && typeof item === 'object') {
          Object.assign(result, _flattenObject(item, idxKey));
        } else if (item !== null && item !== undefined) {
          result[idxKey] = String(item);
        }
      });
    } else if (value !== null && value !== undefined && typeof value === 'object') {
      Object.assign(result, _flattenObject(value, fullKey));
    } else if (value !== null && value !== undefined) {
      result[fullKey] = String(value);
    }
  }
  return result;
}

export class StripeAdapter extends BasePlatformAdapter {
  /**
   * @param {Object} [config]
   * @param {string} [config.apiKey] - Stripe secret/restricted key (sk_test_... / sk_live_...)
   * @param {string} [config.webhookSecret] - Stripe webhook signing secret (whsec_...)
   * @param {string} [config.stripeAccountId] - Optional Stripe Connect account ID (acct_...)
   * @param {string} [config.apiVersion] - Stripe-Version header override
   * @param {string} [config.apiBaseUrl] - API base URL (default https://api.stripe.com)
   * @param {number} [config.timeoutMs] - Request timeout in ms (default 15000)
   * @param {Function} [config.fetchImpl] - Optional fetch implementation for deterministic testing
   */
  constructor(config = {}) {
    super('stripe');
    this.config = config;
  }

  _fetch() {
    return this.config.fetchImpl || globalThis.fetch;
  }

  _baseUrl() {
    const base = (this.config.apiBaseUrl || DEFAULT_STRIPE_BASE_URL).replace(/\/+$/, '');
    const parsed = new URL(base);
    const isLoopback =
      parsed.hostname === '127.0.0.1' ||
      parsed.hostname === 'localhost' ||
      parsed.hostname === '::1';
    if (parsed.protocol !== 'https:' && !(isLoopback && this.config.allowInsecureLocalhost)) {
      throw new Error(`Refusing non-HTTPS Stripe API base URL: ${base}`);
    }
    return base;
  }

  /**
   * Test connection. If an API key is configured, pings the Stripe API.
   */
  async testConnection() {
    if (this.config.apiKey) {
      try {
        await this._stripeRequest('GET', '/v1/balance');
        return true;
      } catch {
        return false;
      }
    }
    return !!this.config.webhookSecret;
  }

  /**
   * Make an authenticated request to the Stripe API.
   * @param {string} method
   * @param {string} path - e.g., '/v1/payment_intents'
   * @param {Object} [body] - URL-encoded body params (or query params for GET)
   * @param {Object} [requestOptions]
   * @param {string} [requestOptions.idempotencyKey]
   * @param {number} [requestOptions.timeoutMs]
   * @param {string} [requestOptions.stripeAccountId]
   * @returns {Promise<Object>}
   */
  async _stripeRequest(method, path, body, requestOptions = {}) {
    if (!this.config.apiKey) {
      throw new Error('Stripe API key is required for API operations. Set config.apiKey.');
    }

    let url = `${this._baseUrl()}${path}`;
    const headers = {
      Authorization: `Bearer ${this.config.apiKey}`,
      'Stripe-Version': this.config.apiVersion || DEFAULT_STRIPE_API_VERSION,
    };

    const stripeAccount = requestOptions.stripeAccountId || this.config.stripeAccountId;
    if (stripeAccount) {
      headers['Stripe-Account'] = stripeAccount;
    }

    if (requestOptions.idempotencyKey && method.toUpperCase() !== 'GET') {
      headers['Idempotency-Key'] = String(requestOptions.idempotencyKey);
    }

    const options = {
      method,
      headers,
      redirect: 'error',
      signal: AbortSignal.timeout(requestOptions.timeoutMs ?? this.config.timeoutMs ?? 15_000),
    };

    if (body && Object.keys(body).length > 0) {
      const encoded = new URLSearchParams(_flattenObject(body)).toString();
      if (method.toUpperCase() === 'GET') {
        url += (url.includes('?') ? '&' : '?') + encoded;
      } else {
        headers['Content-Type'] = 'application/x-www-form-urlencoded';
        options.body = encoded;
      }
    }

    const fetchFn = this._fetch();
    const response = await fetchFn(url, options);
    const data = await response.json();

    if (!response.ok) {
      const errMsg = data?.error?.message || `Stripe API error: ${response.status}`;
      const err = new Error(errMsg);
      err.status = response.status;
      err.stripeCode = data?.error?.code || null;
      err.stripeType = data?.error?.type || null;
      err.declineCode = data?.error?.decline_code || null;
      err.requestId = response.headers?.get?.('request-id') || null;
      throw err;
    }

    return data;
  }

  /** Commit a saved Stripe Tax calculation under the merchant's operation key. */
  createTaxTransaction(calculation, reference, options) {
    return this._stripeRequest(
      'POST',
      '/v1/tax/transactions/create_from_calculation',
      { calculation, reference },
      options,
    );
  }

  /** Record a full reversal of an existing Stripe Tax transaction. */
  reverseTaxTransaction(originalTransaction, reference, options) {
    return this._stripeRequest(
      'POST',
      '/v1/tax/transactions/create_reversal',
      {
        mode: 'full',
        original_transaction: originalTransaction,
        reference,
      },
      options,
    );
  }

  /** Retrieve an event with the configured Stripe account's credentials. */
  retrieveProviderEvent(eventId) {
    return this._stripeRequest('GET', '/v1/events/' + encodeURIComponent(eventId));
  }

  /**
   * Create a Stripe PaymentIntent.
   * @param {Object} params - { amount (minor units), currency, description, metadata, ... }
   * @param {Object} [options] - { idempotencyKey }
   * @returns {Promise<Object>}
   */
  async createPaymentIntent(params, options = {}) {
    return this._stripeRequest('POST', '/v1/payment_intents', params, options);
  }

  /**
   * Retrieve a Stripe PaymentIntent.
   */
  async retrievePaymentIntent(paymentIntentId, params = {}, options = {}) {
    return this._stripeRequest(
      'GET',
      `/v1/payment_intents/${encodeURIComponent(paymentIntentId)}`,
      params,
      options,
    );
  }

  /**
   * Confirm a Stripe PaymentIntent.
   */
  async confirmPaymentIntent(paymentIntentId, params = {}, options = {}) {
    return this._stripeRequest(
      'POST',
      `/v1/payment_intents/${encodeURIComponent(paymentIntentId)}/confirm`,
      params,
      options,
    );
  }

  /**
   * Capture an authorized Stripe PaymentIntent.
   */
  async capturePaymentIntent(paymentIntentId, params = {}, options = {}) {
    return this._stripeRequest(
      'POST',
      `/v1/payment_intents/${encodeURIComponent(paymentIntentId)}/capture`,
      params,
      options,
    );
  }

  /**
   * Cancel a Stripe PaymentIntent.
   */
  async cancelPaymentIntent(paymentIntentId, params = {}, options = {}) {
    return this._stripeRequest(
      'POST',
      `/v1/payment_intents/${encodeURIComponent(paymentIntentId)}/cancel`,
      params,
      options,
    );
  }

  /**
   * Create a Stripe Refund.
   * @param {Object} params - { payment_intent, amount (minor units), reason, metadata }
   * @param {Object} [options] - { idempotencyKey }
   * @returns {Promise<Object>}
   */
  async createRefund(params, options = {}) {
    return this._stripeRequest('POST', '/v1/refunds', params, options);
  }

  /**
   * Retrieve a Stripe Refund.
   */
  async retrieveRefund(refundId, options = {}) {
    return this._stripeRequest('GET', `/v1/refunds/${encodeURIComponent(refundId)}`, null, options);
  }

  /**
   * Retrieve a Stripe Dispute.
   */
  async retrieveDispute(disputeId, options = {}) {
    return this._stripeRequest(
      'GET',
      `/v1/disputes/${encodeURIComponent(disputeId)}`,
      null,
      options,
    );
  }

  /**
   * Submit or update evidence for a Stripe Dispute.
   */
  async submitDisputeEvidence(disputeId, params = {}, options = {}) {
    return this._stripeRequest(
      'POST',
      `/v1/disputes/${encodeURIComponent(disputeId)}`,
      params,
      options,
    );
  }

  /**
   * Retrieve a Stripe Balance Transaction (gross, fee, net).
   */
  async retrieveBalanceTransaction(balanceTransactionId, options = {}) {
    return this._stripeRequest(
      'GET',
      `/v1/balance_transactions/${encodeURIComponent(balanceTransactionId)}`,
      null,
      options,
    );
  }

  /**
   * List Stripe Balance Transactions for payout/ledger reconciliation.
   */
  async listBalanceTransactions(params = {}, options = {}) {
    return this._stripeRequest('GET', '/v1/balance_transactions', params, options);
  }

  /**
   * Retrieve a Stripe Payout.
   */
  async retrievePayout(payoutId, options = {}) {
    return this._stripeRequest('GET', `/v1/payouts/${encodeURIComponent(payoutId)}`, null, options);
  }

  /**
   * Update order fulfillment metadata in Stripe (via PaymentIntent metadata update).
   * @param {string} paymentIntentId
   * @param {Object} metadata
   * @returns {Promise<Object>}
   */
  async updateFulfillment(paymentIntentId, metadata, options = {}) {
    return this._stripeRequest(
      'POST',
      `/v1/payment_intents/${encodeURIComponent(paymentIntentId)}`,
      {
        metadata: {
          ...metadata,
          fulfillment_status: metadata.fulfillment_status || 'fulfilled',
          fulfilled_at: new Date().toISOString(),
        },
      },
      options,
    );
  }

  /**
   * Create a Stripe Customer.
   * @param {Object} params - { email, name, metadata }
   * @returns {Promise<Object>}
   */
  async createCustomer(params, options = {}) {
    return this._stripeRequest('POST', '/v1/customers', params, options);
  }

  /**
   * Map a Stripe entity to StateSet format.
   */
  mapToStateSet(entityType, record, _context = {}) {
    return mapToStateSet(entityType, record);
  }

  /**
   * Reverse mapping: convert StateSet records to Stripe API params using exact decimal minor units.
   * @param {string} entityType
   * @param {Object} record
   * @returns {Object}
   */
  mapFromStateSet(entityType, record) {
    switch (entityType) {
      case 'payment_intent': {
        const currency = (record.currency || 'USD').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount ?? record.total ?? '0';
        return {
          amount: toMinorUnits(rawAmount, currency, { allowZero: true }),
          currency: currency.toLowerCase(),
          description: record.description || record.memo || undefined,
          metadata: { stateset_order_id: record.orderId || record.id },
        };
      }
      case 'refund': {
        const currency = (record.currency || 'USD').toUpperCase();
        const rawAmount = record.amountExact ?? record.amount;
        return {
          payment_intent: record.stripePaymentIntentId || record.externalId,
          amount:
            rawAmount !== undefined && rawAmount !== null
              ? toMinorUnits(rawAmount, currency, { allowZero: false })
              : undefined,
          reason: record.reason || 'requested_by_customer',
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
   * Stripe is webhook-first — no batch API fetching.
   */
  // eslint-disable-next-line require-yield
  async *fetchBatches(_entityType, _options = {}) {
    throw new Error(
      'Stripe adapter is webhook-first. Use createWebhookHandlers() for real-time sync.',
    );
  }

  /**
   * No file import for Stripe.
   */
  // eslint-disable-next-line require-yield
  async *parseBatchesFromFile(_entityType, _filePath, _format, _batchSize) {
    throw new Error('Stripe adapter does not support file-based import.');
  }

  /**
   * Process a webhook event by mapping the payload.
   * @param {string} eventType - Stripe event type (e.g., 'payment_intent.succeeded')
   * @param {Object} payload - Stripe event payload
   * @returns {Object|null}
   */
  handleWebhook(eventType, payload) {
    const obj = payload.data?.object || payload;

    const mappers = {
      'payment_intent.succeeded': mapPaymentIntentToStateSet,
      'payment_intent.payment_failed': mapPaymentIntentToStateSet,
      'payment_intent.canceled': mapPaymentIntentToStateSet,
      'charge.succeeded': mapChargeToStateSet,
      'charge.refunded': mapChargeToStateSet,
      'charge.dispute.created': mapDisputeToStateSet,
      'customer.created': mapCustomerToStateSet,
      'customer.updated': mapCustomerToStateSet,
      'customer.subscription.created': mapSubscriptionToStateSet,
      'customer.subscription.updated': mapSubscriptionToStateSet,
      'customer.subscription.deleted': mapSubscriptionToStateSet,
      'invoice.paid': mapInvoiceToStateSet,
      'invoice.payment_failed': mapInvoiceToStateSet,
    };

    const mapper = mappers[eventType];
    if (!mapper) return null;
    return mapper(obj);
  }

  /**
   * Get supported webhook event types.
   */
  getSupportedWebhookTopics() {
    return getSupportedStripeEvents();
  }

  /**
   * Create webhook handlers for real-time sync.
   */
  createWebhookHandlers(commerce, idMapStore) {
    return createStripeWebhookHandlers(commerce, idMapStore);
  }

  /**
   * Get the list of entity types this adapter supports.
   */
  getSupportedEntities() {
    return ['customers', 'payments', 'subscriptions', 'invoices'];
  }

  /**
   * Import order (not applicable for Stripe — webhook-first).
   */
  getImportOrder() {
    return ['customers', 'subscriptions'];
  }

  /**
   * Verify a Stripe webhook signature.
   * @param {string} rawBody
   * @param {string} signatureHeader
   * @returns {{ valid: boolean, error?: string }}
   */
  verifyWebhookSignature(rawBody, signatureHeader) {
    if (!this.config.webhookSecret) {
      return { valid: false, error: 'No webhook secret configured' };
    }
    return verifyStripeSignature(rawBody, signatureHeader, this.config.webhookSecret);
  }
}

// Re-export everything
export {
  mapToStateSet,
  mapPaymentIntentToStateSet,
  mapChargeToStateSet,
  mapCustomerToStateSet,
  mapSubscriptionToStateSet,
  mapRefundToStateSet,
  mapInvoiceToStateSet,
  mapDisputeToStateSet,
  PAYMENT_INTENT_STATUS_MAP,
  CHARGE_STATUS_MAP,
  REFUND_STATUS_MAP,
  SUBSCRIPTION_STATUS_MAP,
  INVOICE_STATUS_MAP,
  DISPUTE_STATUS_MAP,
  centsToDecimal,
  timestampToIso,
} from './mapper.js';
export {
  verifyStripeSignature,
  parseStripeSignatureHeader,
  computeSignature,
} from './signature.js';
export { createStripeWebhookHandlers, getSupportedStripeEvents } from './webhooks.js';
export {
  STRIPE_GL_ACCOUNTS,
  loadStripeConfigFromEnv,
  deterministicStripeEventUuid,
  StripeRailStore,
  StripeGlReconciler,
  StripeLiveRail,
} from './live-rail.js';
