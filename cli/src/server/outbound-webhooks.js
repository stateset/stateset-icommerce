/**
 * Signed Outbound Webhook Dispatcher for StateSet iCommerce Server.
 *
 * Subscribes to server events (`commerce.*`, `escalation.*`, `server.backup.*`, etc.)
 * and delivers HMAC-SHA256 signed JSON payloads to registered operator targets
 * (Slack/Zapier/n8n/3PL/ERP) with SSRF guardrails, timeout bounds, bounded retry,
 * and SQLite delivery history.
 */

import crypto from 'node:crypto';

const BLOCKED_METADATA_HOSTS = new Set([
  '169.254.169.254',
  '169.254.170.2',
  '100.100.100.200',
  'metadata.google.internal',
  'metadata.goog',
  '0.0.0.0',
  '::',
  '[::]',
  '::ffff:169.254.169.254',
  '[::ffff:169.254.169.254]',
  'fd00:ec2::254',
  '[fd00:ec2::254]',
]);

function isLoopbackHost(hostname) {
  const clean = String(hostname || '')
    .toLowerCase()
    .replace(/^\[|\]$/g, '');
  return clean === 'localhost' || clean === '127.0.0.1' || clean === '::1';
}

/**
 * Validate an outbound webhook URL with SSRF protection.
 * Blocks cloud metadata endpoints and enforces HTTPS (except loopback for local dev/testing).
 */
export function validateOutboundWebhookUrl(rawUrl, { allowHttpLoopback = true } = {}) {
  const trimmed = String(rawUrl || '').trim();
  if (!trimmed) {
    return { ok: false, error: 'Outbound webhook URL is required.' };
  }
  let parsed;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { ok: false, error: 'Invalid outbound webhook URL.' };
  }
  const protocol = parsed.protocol.toLowerCase();
  const host = parsed.hostname.toLowerCase();

  if (BLOCKED_METADATA_HOSTS.has(host) || host.startsWith('169.254.')) {
    return { ok: false, error: `Blocked outbound webhook host: ${host}` };
  }

  if (protocol === 'https:') {
    return { ok: true, url: parsed.toString() };
  }
  if (protocol === 'http:' && allowHttpLoopback && isLoopbackHost(host)) {
    return { ok: true, url: parsed.toString() };
  }
  return {
    ok: false,
    error: 'Outbound webhook URL must use HTTPS (HTTP is permitted only for loopback hosts).',
  };
}

/**
 * Match a server event type against wildcard patterns (`*`, `commerce.*`, `commerce.order.shipped`).
 */
export function matchesWebhookEventPattern(eventType, patterns) {
  if (!Array.isArray(patterns) || patterns.length === 0) return false;
  const target = String(eventType || '');
  return patterns.some((raw) => {
    const pattern = String(raw || '').trim();
    if (!pattern) return false;
    if (pattern === '*') return true;
    if (pattern.endsWith('.*')) {
      const prefix = pattern.slice(0, -1); // retains trailing '.'
      return target.startsWith(prefix);
    }
    if (pattern.endsWith('*')) {
      return target.startsWith(pattern.slice(0, -1));
    }
    return target === pattern;
  });
}

export class OutboundWebhookDispatcher {
  constructor({ store, eventBus, timeoutMs = 5000, fetchImpl = fetch } = {}) {
    this.store = store;
    this.eventBus = eventBus;
    this.timeoutMs = timeoutMs;
    this.fetchImpl = fetchImpl;
    this._closed = false;
    this._inFlight = new Set();

    this._listener = (ev) => {
      if (this._closed) return;
      if (!ev?.type || ev.type.startsWith('server.webhook.')) return;
      this._dispatchEvent(ev);
    };
    this.eventBus.on('event', this._listener);
    this._unsubscribe = () => {
      this.eventBus.off('event', this._listener);
    };
  }

  _dispatchEvent(event) {
    let targets = [];
    try {
      targets = this.store.listOutboundWebhooks({ includeSecrets: true });
    } catch {
      return;
    }
    for (const target of targets) {
      if (!target.enabled) continue;
      if (!matchesWebhookEventPattern(event.type, target.events)) continue;
      const promise = this.deliverToTarget(target, event)
        .catch(() => undefined)
        .finally(() => {
          this._inFlight.delete(promise);
        });
      this._inFlight.add(promise);
    }
  }

  async deliverToTarget(target, event) {
    const deliveryId = `dlv_${crypto.randomUUID().slice(0, 12)}`;
    const timestamp = new Date().toISOString();
    const meta = this.store.getServerMeta();
    const body = JSON.stringify({
      id: deliveryId,
      serverId: meta.serverId,
      serverName: meta.serverName,
      event: event.type,
      seq: event.seq ?? null,
      timestamp: event.timestamp || timestamp,
      payload: event.payload || {},
    });
    const sigHex = crypto.createHmac('sha256', target.secret).update(body).digest('hex');

    const headers = {
      'Content-Type': 'application/json; charset=utf-8',
      'User-Agent': 'StateSet-iCommerce-Server/1.0',
      'X-StateSet-Event': String(event.type),
      'X-StateSet-Delivery': deliveryId,
      'X-StateSet-Timestamp': timestamp,
      'X-StateSet-Signature-256': `sha256=${sigHex}`,
    };

    const start = Date.now();
    let lastStatus = null;
    let lastError = null;
    let ok = false;

    for (let attempt = 0; attempt < 2; attempt += 1) {
      if (this._closed) break;
      try {
        const res = await this.fetchImpl(target.url, {
          method: 'POST',
          headers,
          body,
          signal: AbortSignal.timeout(this.timeoutMs),
        });
        await res.text?.().catch(() => '');
        lastStatus = res.status;
        if (res.ok) {
          ok = true;
          lastError = null;
          break;
        }
        lastError = `HTTP ${res.status}`;
        if (res.status < 500) break; // Do not retry 4xx
      } catch (err) {
        lastError = err instanceof Error ? err.message : String(err);
      }
      if (attempt === 0 && !this._closed) {
        await new Promise((r) => setTimeout(r, 250));
      }
    }

    const durationMs = Date.now() - start;
    if (!this._closed) {
      try {
        return this.store.recordOutboundDelivery({
          id: deliveryId,
          webhookId: target.id,
          eventType: event.type,
          statusCode: lastStatus,
          ok,
          durationMs,
          error: lastError,
          payload: event.payload || {},
        });
      } catch {
        // Ignore if store closed mid-flight.
      }
    }
    return {
      id: deliveryId,
      webhookId: target.id,
      eventType: event.type,
      statusCode: lastStatus,
      ok,
      durationMs,
      error: lastError,
      deliveredAt: new Date().toISOString(),
    };
  }

  async replayDelivery(deliveryId) {
    const prev = this.store.getOutboundDelivery(deliveryId);
    if (!prev) {
      return { ok: false, notFound: true, error: 'Outbound delivery not found.' };
    }
    const target = this.store.getOutboundWebhook(prev.webhookId);
    if (!target) {
      return { ok: false, notFound: true, error: 'Outbound webhook target no longer exists.' };
    }
    const delivery = await this.deliverToTarget(target, {
      type: prev.eventType,
      seq: this.store.getLastEventSeq(),
      timestamp: new Date().toISOString(),
      payload: {
        ...(prev.payload && typeof prev.payload === 'object' ? prev.payload : {}),
        replayed_from: prev.id,
      },
    });
    return { ok: true, delivery };
  }

  async flush() {
    if (this._inFlight.size > 0) {
      await Promise.allSettled([...this._inFlight]);
    }
  }

  close() {
    this._closed = true;
    this._unsubscribe?.();
  }
}
