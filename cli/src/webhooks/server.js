/**
 * Webhook Event Handler for StateSet Commerce
 *
 * Enables AI agents to react to external events:
 * - Payment processor webhooks (Stripe, Square, PayPal)
 * - Shipping carrier updates (FedEx, UPS, USPS)
 * - Marketplace notifications (Shopify, Amazon, eBay)
 * - Custom integrations
 */

import { EventEmitter } from 'events';
import { randomUUID } from 'crypto';
import { createServer } from 'http';
import { createHmac, timingSafeEqual } from 'crypto';
import fs from 'fs';
import path from 'path';

/**
 * Webhook source configuration
 */
export class WebhookSource {
  constructor({
    id = randomUUID(),
    name,
    description = '',
    enabled = true,
    path, // URL path to listen on (e.g., '/webhooks/stripe')
    secret = null, // Signing secret for verification
    signatureHeader = 'x-signature', // Header containing signature
    signatureAlgorithm = 'sha256', // HMAC algorithm
    signaturePrefix = '', // Prefix in signature (e.g., 'sha256=')
    eventTypeField = 'type', // Field containing event type
    payloadField = null, // Field containing payload (null = entire body)
    retryOnFailure = true,
    maxRetries = 3,
    metadata = {},
    customVerifier = null, // Optional: (rawBody, signatureHeader, secret) => { valid: boolean, error?: string }
    requireSignature = false, // When true, fail closed if secret is absent
  }) {
    this.id = id;
    this.name = name;
    this.description = description;
    this.enabled = enabled;
    this.path = path;
    this.secret = secret;
    this.signatureHeader = signatureHeader;
    this.signatureAlgorithm = signatureAlgorithm;
    this.signaturePrefix = signaturePrefix;
    this.eventTypeField = eventTypeField;
    this.payloadField = payloadField;
    this.retryOnFailure = retryOnFailure;
    this.maxRetries = maxRetries;
    this.metadata = metadata;
    this.customVerifier = customVerifier;
    this.requireSignature = requireSignature;
  }

  /**
   * Verify webhook signature
   */
  verifySignature(payload, signature, headers = {}) {
    if (!this.secret) {
      if (this.requireSignature) {
        console.warn(
          `[webhook] ${this.name} rejected: requireSignature is enabled but no secret is configured`,
        );
        return false;
      }
      return true; // No secret = no verification (legacy opt-out)
    }

    // Use platform-specific verifier if available (e.g., Stripe v1 scheme)
    if (typeof this.customVerifier === 'function') {
      const result = this.customVerifier(payload, signature, this.secret, headers);
      if (!result.valid) {
        console.warn(
          `[webhook] ${this.name} signature verification failed:`,
          result.error || 'unknown',
        );
      }
      return result.valid;
    }

    const expectedSignature =
      this.signaturePrefix +
      createHmac(this.signatureAlgorithm, this.secret).update(payload).digest('hex');

    try {
      return timingSafeEqual(Buffer.from(signature), Buffer.from(expectedSignature));
    } catch (err) {
      console.warn('[webhook] signature verification error:', err.message);
      return false;
    }
  }

  toJSON() {
    return {
      id: this.id,
      name: this.name,
      description: this.description,
      enabled: this.enabled,
      path: this.path,
      signatureHeader: this.signatureHeader,
      requireSignature: this.requireSignature,
      eventTypeField: this.eventTypeField,
      retryOnFailure: this.retryOnFailure,
      maxRetries: this.maxRetries,
      metadata: this.metadata,
      // Don't expose secret
    };
  }
}

/**
 * Webhook event handler mapping
 */
export class WebhookHandler {
  constructor({
    id = randomUUID(),
    name,
    description = '',
    enabled = true,
    sourceId, // WebhookSource ID
    eventTypes = ['*'], // Event types to handle ('*' = all)
    conditions = null, // Optional conditions for filtering
    action, // Action to execute: { agent, request } or { workflow }
    priority = 0,
    metadata = {},
  }) {
    this.id = id;
    this.name = name;
    this.description = description;
    this.enabled = enabled;
    this.sourceId = sourceId;
    this.eventTypes = eventTypes;
    this.conditions = conditions;
    this.action = action;
    this.priority = priority;
    this.metadata = metadata;
  }

  /**
   * Check if handler matches event
   */
  matches(eventType, payload) {
    if (!this.enabled) return false;

    // Check event type
    if (!this.eventTypes.includes('*') && !this.eventTypes.includes(eventType)) {
      return false;
    }

    // Check conditions if present
    if (this.conditions) {
      // Simple field matching
      for (const [field, expected] of Object.entries(this.conditions)) {
        const actual = getNestedValue(payload, field);
        if (actual !== expected) {
          return false;
        }
      }
    }

    return true;
  }

  toJSON() {
    return {
      id: this.id,
      name: this.name,
      description: this.description,
      enabled: this.enabled,
      sourceId: this.sourceId,
      eventTypes: this.eventTypes,
      conditions: this.conditions,
      action: this.action,
      priority: this.priority,
      metadata: this.metadata,
    };
  }
}

/**
 * Get nested value from object
 */
function getNestedValue(obj, path) {
  if (!path) return obj;
  return path.split('.').reduce((o, k) => o?.[k], obj);
}

/**
 * Webhook event record
 */
export class WebhookEvent {
  constructor({
    id = randomUUID(),
    sourceId,
    sourceName,
    eventType,
    payload,
    headers = {},
    status = 'pending', // pending, processing, completed, failed
    receivedAt = new Date().toISOString(),
    processedAt = null,
    handlers = [],
    results = [],
    error = null,
    retryCount = 0,
  }) {
    this.id = id;
    this.sourceId = sourceId;
    this.sourceName = sourceName;
    this.eventType = eventType;
    this.payload = payload;
    this.headers = headers;
    this.status = status;
    this.receivedAt = receivedAt;
    this.processedAt = processedAt;
    this.handlers = handlers;
    this.results = results;
    this.error = error;
    this.retryCount = retryCount;
  }

  toJSON() {
    return {
      id: this.id,
      sourceId: this.sourceId,
      sourceName: this.sourceName,
      eventType: this.eventType,
      payload: this.payload,
      status: this.status,
      receivedAt: this.receivedAt,
      processedAt: this.processedAt,
      handlers: this.handlers,
      results: this.results,
      error: this.error,
      retryCount: this.retryCount,
    };
  }
}

/**
 * Webhook Server
 */
export class WebhookServer extends EventEmitter {
  constructor({
    port = 3000,
    host = '0.0.0.0',
    storePath = null,
    executor = null, // Function to execute actions
    autoStart = false,
    maxPayloadBytes = 1024 * 1024, // 1 MiB default
  }) {
    super();

    this.port = port;
    this.host = host;
    this.storePath = storePath;
    this.executor = executor;

    this.sources = new Map();
    this.handlers = new Map();
    this.eventHistory = [];
    this.pendingEvents = [];

    this.server = null;
    this.isRunning = false;
    this.maxPayloadBytes = maxPayloadBytes;

    if (autoStart) {
      this.start();
    }
  }

  /**
   * Load configuration from storage
   */
  async load() {
    if (!this.storePath) return;

    try {
      const sourcesFile = path.join(this.storePath, 'webhook-sources.json');
      const handlersFile = path.join(this.storePath, 'webhook-handlers.json');

      try {
        const data = JSON.parse(await fs.promises.readFile(sourcesFile, 'utf-8'));
        for (const sourceData of data) {
          const source = new WebhookSource(sourceData);
          this.sources.set(source.id, source);
        }
      } catch (error) {
        if (error.code !== 'ENOENT') {
          throw error;
        }
      }

      try {
        const data = JSON.parse(await fs.promises.readFile(handlersFile, 'utf-8'));
        for (const handlerData of data) {
          const handler = new WebhookHandler(handlerData);
          this.handlers.set(handler.id, handler);
        }
      } catch (error) {
        if (error.code !== 'ENOENT') {
          throw error;
        }
      }

      this.emit('loaded', {
        sourceCount: this.sources.size,
        handlerCount: this.handlers.size,
      });
    } catch (error) {
      this.emit('error', { type: 'load', error });
    }
  }

  /**
   * Save configuration to storage
   */
  async save() {
    if (!this.storePath) return;

    try {
      await fs.promises.mkdir(this.storePath, { recursive: true });

      const sourcesFile = path.join(this.storePath, 'webhook-sources.json');
      const handlersFile = path.join(this.storePath, 'webhook-handlers.json');

      // Don't save secrets to disk - they should come from environment
      const sourcesData = Array.from(this.sources.values()).map((s) => ({
        ...s.toJSON(),
        secret: null, // Redact
      }));
      await fs.promises.writeFile(sourcesFile, JSON.stringify(sourcesData, null, 2));

      const handlersData = Array.from(this.handlers.values()).map((h) => h.toJSON());
      await fs.promises.writeFile(handlersFile, JSON.stringify(handlersData, null, 2));

      this.emit('saved');
    } catch (error) {
      this.emit('error', { type: 'save', error });
    }
  }

  /**
   * Register a webhook source
   */
  registerSource(config) {
    const source = config instanceof WebhookSource ? config : new WebhookSource(config);
    this.sources.set(source.id, source);
    this.emit('source:registered', { source: source.toJSON() });
    this.save();
    return source;
  }

  /**
   * Register a webhook handler
   */
  registerHandler(config) {
    const handler = config instanceof WebhookHandler ? config : new WebhookHandler(config);
    this.handlers.set(handler.id, handler);
    this.emit('handler:registered', { handler: handler.toJSON() });
    this.save();
    return handler;
  }

  /**
   * Find source by path
   */
  findSourceByPath(urlPath) {
    for (const source of this.sources.values()) {
      if (source.enabled && source.path === urlPath) {
        return source;
      }
    }
    return null;
  }

  /**
   * Find handlers for source and event type
   */
  findHandlers(sourceId, _eventType) {
    return Array.from(this.handlers.values())
      .filter((h) => h.sourceId === sourceId || h.sourceId === '*')
      .filter((h) => h.enabled)
      .sort((a, b) => b.priority - a.priority);
  }

  /**
   * Process a webhook event
   */
  async processEvent(event) {
    event.status = 'processing';
    this.emit('event:processing', { event: event.toJSON() });

    const handlers = this.findHandlers(event.sourceId, event.eventType).filter((h) =>
      h.matches(event.eventType, event.payload),
    );

    event.handlers = handlers.map((h) => h.id);

    if (handlers.length === 0) {
      event.status = 'completed';
      event.processedAt = new Date().toISOString();
      event.results.push({ message: 'No matching handlers' });
      this.emit('event:completed', { event: event.toJSON() });
      return event;
    }

    for (const handler of handlers) {
      try {
        let result = null;

        if (this.executor && handler.action) {
          // Interpolate payload values into action
          const interpolatedAction = this.interpolateAction(handler.action, event);
          result = await this.executor(interpolatedAction, {
            eventId: event.id,
            eventType: event.eventType,
            sourceId: event.sourceId,
            payload: event.payload,
          });
        }

        event.results.push({
          handlerId: handler.id,
          handlerName: handler.name,
          success: true,
          result,
        });

        this.emit('handler:executed', { handler: handler.toJSON(), event: event.toJSON(), result });
      } catch (error) {
        event.results.push({
          handlerId: handler.id,
          handlerName: handler.name,
          success: false,
          error: error.message,
        });

        this.emit('handler:failed', { handler: handler.toJSON(), event: event.toJSON(), error });
      }
    }

    event.status = 'completed';
    event.processedAt = new Date().toISOString();

    this.eventHistory.push(event);
    if (this.eventHistory.length > 1000) {
      this.eventHistory = this.eventHistory.slice(-1000);
    }

    this.emit('event:completed', { event: event.toJSON() });
    return event;
  }

  /**
   * Interpolate payload values into action
   */
  interpolateAction(action, event) {
    const interpolate = (str) => {
      if (typeof str !== 'string') return str;

      return str.replace(/\{([^}]+)\}/g, (match, path) => {
        // Support both payload.field and just field
        let value = getNestedValue(event.payload, path);
        if (value === undefined) {
          value = getNestedValue(event, path);
        }
        return value !== undefined ? value : match;
      });
    };

    const result = { ...action };

    if (result.request) {
      result.request = interpolate(result.request);
    }

    if (result.workflow) {
      result.workflow = interpolate(result.workflow);
    }

    return result;
  }

  /**
   * Handle incoming HTTP request
   */
  async handleRequest(req, res) {
    // Parse URL
    let url;
    try {
      url = new URL(req.url, `http://${req.headers.host || 'localhost'}`);
    } catch {
      res.writeHead(400, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Invalid request URL' }));
      return;
    }

    // Health check
    if (url.pathname === '/health') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ status: 'ok', timestamp: new Date().toISOString() }));
      return;
    }

    // Find source
    const source = this.findSourceByPath(url.pathname);
    if (!source) {
      res.writeHead(404, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Unknown webhook endpoint' }));
      return;
    }

    // Only accept POST
    if (req.method !== 'POST') {
      res.writeHead(405, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Method not allowed' }));
      return;
    }

    // Optional pre-check for oversized payloads
    const contentLength = Number.parseInt(req.headers['content-length'], 10);
    if (Number.isFinite(contentLength) && contentLength > this.maxPayloadBytes) {
      this.emit('event:rejected', {
        reason: 'Payload too large (Content-Length)',
        source: source.name,
        sizeBytes: contentLength,
        maxBytes: this.maxPayloadBytes,
      });
      res.writeHead(413, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          error: 'Payload too large',
          maxBytes: this.maxPayloadBytes,
          sizeBytes: contentLength,
        }),
      );
      return;
    }

    // Read body with streaming size guard
    const chunks = [];
    let bodyBytes = 0;
    for await (const chunk of req) {
      const chunkSize = Buffer.isBuffer(chunk) ? chunk.length : Buffer.byteLength(chunk);
      bodyBytes += chunkSize;
      if (bodyBytes > this.maxPayloadBytes) {
        this.emit('event:rejected', {
          reason: 'Payload too large',
          source: source.name,
          sizeBytes: bodyBytes,
          maxBytes: this.maxPayloadBytes,
        });
        req.destroy();
        res.writeHead(413, { 'Content-Type': 'application/json' });
        res.end(
          JSON.stringify({
            error: 'Payload too large',
            maxBytes: this.maxPayloadBytes,
          }),
        );
        return;
      }
      chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
    }
    const body = Buffer.concat(chunks).toString();

    // Verify signature
    const signature = req.headers[source.signatureHeader.toLowerCase()];
    if (
      (source.secret || source.requireSignature) &&
      !source.verifySignature(body, signature || '', req.headers)
    ) {
      this.emit('event:rejected', { reason: 'Invalid signature', source: source.name });
      res.writeHead(401, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Invalid signature' }));
      return;
    }

    // Parse payload
    let payload;
    try {
      payload = JSON.parse(body);
    } catch (err) {
      console.debug('[webhooks] Webhook payload JSON parse failed:', err.message || err);
      res.writeHead(400, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Invalid JSON' }));
      return;
    }

    // Extract event type
    const eventType = getNestedValue(payload, source.eventTypeField) || 'unknown';

    // Extract actual payload if nested
    const eventPayload = source.payloadField
      ? getNestedValue(payload, source.payloadField)
      : payload;

    // Create event
    const event = new WebhookEvent({
      sourceId: source.id,
      sourceName: source.name,
      eventType,
      payload: eventPayload,
      headers: { ...req.headers },
    });

    this.emit('event:received', { event: event.toJSON() });

    // Respond immediately (async processing)
    res.writeHead(200, { 'Content-Type': 'application/json' });
    const responseBody = { received: true, eventId: event.id };
    if (source.name === 'Adyen') {
      responseBody.notificationResponse = '[accepted]';
    }
    res.end(JSON.stringify(responseBody));

    // Process asynchronously
    this.processEvent(event).catch((error) => {
      event.status = 'failed';
      event.error = error.message;
      this.emit('event:failed', { event: event.toJSON(), error });
    });
  }

  /**
   * Start the webhook server
   */
  start() {
    if (this.isRunning) return;

    this.server = createServer((req, res) => {
      this.handleRequest(req, res).catch((error) => {
        this.emit('error', { type: 'request', error });
        if (!res.headersSent) {
          res.writeHead(500, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({ error: 'Internal server error' }));
        }
      });
    });

    this.server.listen(this.port, this.host, () => {
      this.isRunning = true;
      this.emit('started', { port: this.port, host: this.host });
    });

    this.server.on('error', (error) => {
      this.emit('error', { type: 'server', error });
    });
  }

  /**
   * Stop the webhook server
   */
  stop() {
    if (!this.isRunning || !this.server) return;

    return new Promise((resolve) => {
      this.server.close(() => {
        this.isRunning = false;
        this.emit('stopped');
        resolve();
      });
    });
  }

  /**
   * Get server status
   */
  getStatus() {
    return {
      isRunning: this.isRunning,
      port: this.port,
      host: this.host,
      sourceCount: this.sources.size,
      handlerCount: this.handlers.size,
      recentEvents: this.eventHistory.slice(-10).map((e) => e.toJSON()),
    };
  }

  /**
   * Get event history
   */
  getHistory({ sourceId = null, eventType = null, status = null, limit = 100 } = {}) {
    let history = this.eventHistory;

    if (sourceId) {
      history = history.filter((e) => e.sourceId === sourceId);
    }

    if (eventType) {
      history = history.filter((e) => e.eventType === eventType);
    }

    if (status) {
      history = history.filter((e) => e.status === status);
    }

    return history.slice(-limit).map((e) => e.toJSON());
  }

  /**
   * List sources
   */
  listSources() {
    return Array.from(this.sources.values()).map((s) => s.toJSON());
  }

  /**
   * List handlers
   */
  listHandlers() {
    return Array.from(this.handlers.values()).map((h) => h.toJSON());
  }
}

/**
 * Pre-configured webhook source templates
 */
/**
 * Get the Stripe webhook source template with proper v1 signature verification.
 * @param {object} [opts]
 * @param {Function} [opts.verifyStripeSignature] - Override for testing
 * @returns {object} WebhookSource config
 */
export async function getStripeSourceTemplate(opts = {}) {
  let verifyFn = opts.verifyStripeSignature;
  if (!verifyFn) {
    const mod = await import('../adapters/stripe/signature.js');
    verifyFn = mod.verifyStripeSignature;
  }
  return {
    ...WebhookSourceTemplates.stripe,
    requireSignature: true,
    customVerifier: (rawBody, signatureHeader, secret) =>
      verifyFn(rawBody, signatureHeader, secret),
  };
}

/**
 * Get the Checkout.com webhook source template with HMAC-SHA256 verification.
 * @param {object} [opts]
 * @param {Function} [opts.verifyCheckoutComSignature] - Override for testing
 * @returns {Promise<object>} WebhookSource config
 */
export async function getCheckoutComSourceTemplate(opts = {}) {
  let verifyFn = opts.verifyCheckoutComSignature;
  if (!verifyFn) {
    const mod = await import('../adapters/checkout-com/signature.js');
    verifyFn = mod.verifyCheckoutComSignature;
  }
  return {
    ...WebhookSourceTemplates.checkoutCom,
    requireSignature: true,
    customVerifier: (rawBody, signatureHeader, secret, headers = {}) =>
      verifyFn(rawBody, signatureHeader, secret, {
        authorizationKey: opts.authorizationHeader,
        authorizationHeader: headers?.authorization,
      }),
  };
}

/**
 * Get the Adyen webhook source template with payload HMAC-SHA256 verification.
 * @param {object} [opts]
 * @param {Function} [opts.verifyAdyenWebhookPayload] - Override for testing
 * @returns {Promise<object>} WebhookSource config
 */
export async function getAdyenSourceTemplate(opts = {}) {
  let verifyFn = opts.verifyAdyenWebhookPayload;
  if (!verifyFn) {
    const mod = await import('../adapters/adyen/signature.js');
    verifyFn = mod.verifyAdyenWebhookPayload;
  }
  return {
    ...WebhookSourceTemplates.adyen,
    requireSignature: true,
    customVerifier: (rawBody, _signatureHeader, secret) => verifyFn(rawBody, secret),
  };
}

export const WebhookSourceTemplates = {
  stripe: {
    name: 'Stripe',
    description: 'Stripe payment webhooks (v1 signature scheme)',
    path: '/webhooks/stripe',
    signatureHeader: 'stripe-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'type',
    payloadField: 'data.object',
    requireSignature: true,
    // Note: For proper Stripe verification, use getStripeSourceTemplate() which
    // sets a customVerifier using the v1 timestamp+HMAC scheme.
  },

  checkoutCom: {
    name: 'Checkout.com',
    description: 'Checkout.com payment webhooks (Cko-Signature HMAC-SHA256)',
    path: '/webhooks/checkout-com',
    signatureHeader: 'cko-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'type',
    payloadField: 'data',
    requireSignature: true,
    customVerifier: (rawBody, signatureHeader, secret) => {
      if (!signatureHeader || !secret) {
        return { valid: false, error: 'Missing Cko-Signature or secret' };
      }
      const trimmed = String(signatureHeader).trim().toLowerCase();
      if (!/^[0-9a-f]{64}$/.test(trimmed)) {
        return { valid: false, error: 'Malformed Cko-Signature header' };
      }
      try {
        const expected = createHmac('sha256', secret).update(rawBody, 'utf-8').digest('hex');
        return timingSafeEqual(Buffer.from(trimmed, 'hex'), Buffer.from(expected, 'hex'))
          ? { valid: true }
          : { valid: false, error: 'Signature mismatch' };
      } catch (err) {
        return { valid: false, error: err.message };
      }
    },
  },

  adyen: {
    name: 'Adyen',
    description: 'Adyen payment webhooks (payload HMAC-SHA256 notification signing)',
    path: '/webhooks/adyen',
    signatureHeader: 'x-adyen-hmac-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'notificationItems.0.NotificationRequestItem.eventCode',
    payloadField: 'notificationItems.0.NotificationRequestItem',
    requireSignature: true,
    // Verifies Adyen's payload-embedded additionalData.hmacSignature over all notificationItems.
    customVerifier: (rawBody, _signatureHeader, secret) => {
      const trimmedKey = String(secret || '').trim();
      if (!trimmedKey || trimmedKey.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(trimmedKey)) {
        return { valid: false, error: 'Adyen HMAC key must be a valid hex string' };
      }
      let parsed;
      try {
        parsed = typeof rawBody === 'string' ? JSON.parse(rawBody) : rawBody;
      } catch {
        return { valid: false, error: 'Invalid JSON in Adyen webhook body' };
      }
      const items = Array.isArray(parsed?.notificationItems) ? parsed.notificationItems : [parsed];
      if (items.length === 0) {
        return { valid: false, error: 'Empty Adyen notificationItems' };
      }
      const keyBytes = Buffer.from(trimmedKey, 'hex');
      const escape = (v) =>
        v === null || v === undefined ? '' : String(v).replace(/\\/g, '\\\\').replace(/:/g, '\\:');
      for (const entry of items) {
        const n = entry?.NotificationRequestItem || entry;
        const received = n?.additionalData?.hmacSignature;
        if (!received || typeof received !== 'string') {
          return { valid: false, error: 'Missing additionalData.hmacSignature' };
        }
        const signingString = [
          n.pspReference || '',
          n.originalReference || '',
          n.merchantAccountCode || '',
          n.merchantReference || '',
          n.amount?.value ?? '',
          n.amount?.currency || '',
          n.eventCode || '',
          n.success ?? '',
        ]
          .map(escape)
          .join(':');
        const expected = createHmac('sha256', keyBytes)
          .update(signingString, 'utf-8')
          .digest('base64');
        const expBuf = Buffer.from(expected, 'utf-8');
        const recBuf = Buffer.from(received.trim(), 'utf-8');
        if (expBuf.length !== recBuf.length || !timingSafeEqual(expBuf, recBuf)) {
          return { valid: false, error: 'Adyen HMAC signature mismatch' };
        }
      }
      return { valid: true };
    },
  },

  shopify: {
    name: 'Shopify',
    description: 'Shopify store webhooks',
    path: '/webhooks/shopify',
    signatureHeader: 'x-shopify-hmac-sha256',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'topic',
    requireSignature: true,
    // Shopify sends base64-encoded HMAC-SHA256 in X-Shopify-Hmac-Sha256.
    customVerifier: (rawBody, signatureHeader, secret) => {
      if (!signatureHeader || !secret) {
        return { valid: false, error: 'Missing signature or secret' };
      }
      try {
        const expected = createHmac('sha256', secret).update(rawBody, 'utf-8').digest('base64');
        const sigBuf = Buffer.from(String(signatureHeader).trim(), 'utf-8');
        const expBuf = Buffer.from(expected, 'utf-8');
        if (sigBuf.length !== expBuf.length) {
          return { valid: false, error: 'Signature mismatch' };
        }
        return timingSafeEqual(sigBuf, expBuf)
          ? { valid: true }
          : { valid: false, error: 'Signature mismatch' };
      } catch (err) {
        return { valid: false, error: err.message };
      }
    },
  },

  woocommerce: {
    name: 'WooCommerce',
    description: 'WooCommerce store webhooks',
    path: '/webhooks/woocommerce',
    signatureHeader: 'x-wc-webhook-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'action',
    requireSignature: true,
    // WooCommerce sends base64-encoded HMAC-SHA256 in x-wc-webhook-signature.
    // The customVerifier handles the base64 decode for proper comparison.
    customVerifier: (rawBody, signatureHeader, secret) => {
      if (!signatureHeader || !secret)
        return { valid: false, error: 'Missing signature or secret' };
      try {
        const expected = createHmac('sha256', secret).update(rawBody, 'utf-8').digest('base64');
        const sigBuf = Buffer.from(signatureHeader, 'utf-8');
        const expBuf = Buffer.from(expected, 'utf-8');
        if (sigBuf.length !== expBuf.length) return { valid: false, error: 'Signature mismatch' };
        return timingSafeEqual(sigBuf, expBuf)
          ? { valid: true }
          : { valid: false, error: 'Signature mismatch' };
      } catch (err) {
        return { valid: false, error: err.message };
      }
    },
  },

  square: {
    name: 'Square',
    description: 'Square payment webhooks',
    path: '/webhooks/square',
    signatureHeader: 'x-square-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'type',
    payloadField: 'data',
  },

  shippo: {
    name: 'Shippo',
    description: 'Shippo shipping webhooks',
    path: '/webhooks/shippo',
    signatureHeader: 'x-shippo-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'event',
  },

  carrierHub: {
    name: 'Carrier Hub',
    description: 'Unified carrier (UPS/FedEx/USPS) shipping webhooks',
    path: '/webhooks/carrier-hub',
    signatureHeader: 'x-carrier-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'event_type',
    payloadField: 'data',
  },

  avalara: {
    name: 'Avalara',
    description: 'Avalara tax calculation webhooks',
    path: '/webhooks/avalara',
    signatureHeader: 'x-avalara-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'eventType',
    payloadField: 'payload',
  },

  taxjar: {
    name: 'TaxJar',
    description: 'TaxJar tax transaction webhooks',
    path: '/webhooks/taxjar',
    signatureHeader: 'x-taxjar-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'event',
    payloadField: 'data',
  },

  custom: {
    name: 'Custom',
    description: 'Custom webhook endpoint',
    path: '/webhooks/custom',
    signatureHeader: 'x-signature',
    signatureAlgorithm: 'sha256',
    signaturePrefix: '',
    eventTypeField: 'event_type',
  },
};

/**
 * Pre-configured webhook handler templates
 */
export const WebhookHandlerTemplates = {
  stripePaymentSucceeded: {
    name: 'Stripe Payment Succeeded',
    eventTypes: ['payment_intent.succeeded', 'charge.succeeded'],
    action: {
      agent: 'payments',
      request: 'Record successful payment of {amount} {currency} for customer {customer}',
    },
  },

  stripePaymentFailed: {
    name: 'Stripe Payment Failed',
    eventTypes: ['payment_intent.payment_failed', 'charge.failed'],
    action: {
      agent: 'payments',
      request: 'Handle failed payment for customer {customer}: {failure_message}',
    },
  },

  stripePaymentCanceled: {
    name: 'Stripe Payment Canceled',
    eventTypes: ['payment_intent.canceled'],
    action: {
      agent: 'payments',
      request: 'Reconcile canceled payment intent {id} and trigger recovery outreach',
    },
  },

  stripeSubscriptionUpdated: {
    name: 'Stripe Subscription Updated',
    eventTypes: ['customer.subscription.updated', 'customer.subscription.deleted'],
    action: {
      agent: 'subscriptions',
      request: 'Sync subscription status for {id}: status is now {status}',
    },
  },

  checkoutComPaymentCaptured: {
    name: 'Checkout.com Payment Captured',
    eventTypes: ['payment_captured', 'payment_paid'],
    action: {
      agent: 'payments',
      request: 'Record captured Checkout.com payment {id} of {amount} {currency}',
    },
  },

  checkoutComPaymentDeclined: {
    name: 'Checkout.com Payment Declined',
    eventTypes: ['payment_declined', 'payment_capture_declined'],
    action: {
      agent: 'payments',
      request: 'Handle declined Checkout.com payment {id}: {response_summary}',
    },
  },

  checkoutComPaymentRefunded: {
    name: 'Checkout.com Payment Refunded',
    eventTypes: ['payment_refunded'],
    action: {
      agent: 'payments',
      request: 'Record Checkout.com refund {action_id} for payment {id} of {amount} {currency}',
    },
  },

  adyenAuthorisation: {
    name: 'Adyen Authorisation',
    eventTypes: ['AUTHORISATION'],
    action: {
      agent: 'payments',
      request:
        'Sync Adyen authorisation {pspReference} ({amount.value} {amount.currency}, success={success})',
    },
  },

  adyenCapture: {
    name: 'Adyen Capture',
    eventTypes: ['CAPTURE', 'CAPTURE_FAILED'],
    action: {
      agent: 'payments',
      request:
        'Sync Adyen capture {pspReference} for payment {originalReference} (success={success})',
    },
  },

  adyenRefund: {
    name: 'Adyen Refund',
    eventTypes: ['REFUND', 'REFUND_FAILED'],
    action: {
      agent: 'payments',
      request:
        'Sync Adyen refund {pspReference} for payment {originalReference} (success={success})',
    },
  },

  shopifyOrderCreated: {
    name: 'Shopify Order Created',
    eventTypes: ['orders/create'],
    action: {
      agent: 'orders',
      request: 'Import order {order_number} from Shopify with total {total_price}',
    },
  },

  shippoTrackingUpdate: {
    name: 'Shippo Tracking Update',
    eventTypes: ['track_updated'],
    action: {
      agent: 'shipments',
      request: 'Update tracking for {tracking_number}: status is {tracking_status.status}',
    },
  },

  carrierHubTrackingEvent: {
    name: 'Carrier Hub Tracking Event',
    eventTypes: [
      'shipment.in_transit',
      'shipment.out_for_delivery',
      'shipment.delivered',
      'shipment.exception',
    ],
    action: {
      agent: 'shipments',
      request:
        'Reconcile shipping label {label_id} for tracking {tracking_number} with status {status}',
    },
  },

  avalaraTransactionCommitted: {
    name: 'Avalara Transaction Committed',
    eventTypes: ['transaction.committed', 'tax.committed'],
    action: {
      agent: 'tax',
      request: 'Reconcile tax transaction commit for quote {quote_id} reference {reference}',
    },
  },

  taxProviderTransactionVoided: {
    name: 'Tax Provider Transaction Voided',
    eventTypes: ['transaction.voided', 'tax.voided'],
    action: {
      agent: 'tax',
      request: 'Reconcile tax transaction void for transaction {transaction_id} reason {reason}',
    },
  },
};

export default WebhookServer;
