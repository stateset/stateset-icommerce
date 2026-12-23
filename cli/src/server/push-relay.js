/**
 * Hardened Push Notification Relay Dispatcher for StateSet iCommerce Server.
 *
 * - Validates relay URLs with SSRF rules (HTTPS required except loopback; blocks cloud metadata).
 * - Sends escalation wake alerts & operator test pushes with 5s timeout + 1 retry on 5xx/network failure.
 * - Exposes live delivery stats for `/api/server/push`, `/api/server/doctor`, and Prometheus `/metrics`.
 */

import {
  assertOutboundUrlSafeAtDispatch,
  validateOutboundWebhookUrl,
} from './outbound-webhooks.js';

function maskRelayUrl(rawUrl) {
  if (!rawUrl) return null;
  try {
    const parsed = new URL(rawUrl);
    return `${parsed.protocol}//${parsed.host}${parsed.pathname}`;
  } catch {
    return null;
  }
}

export class PushNotificationDispatcher {
  constructor({ store, eventBus, relayUrl = null, timeoutMs = 5_000, retryDelayMs = 150 } = {}) {
    this.store = store;
    this.eventBus = eventBus;
    this.timeoutMs = timeoutMs;
    this.retryDelayMs = retryDelayMs;
    this.relayUrl = null;
    this.configError = null;
    this.sentCount = 0;
    this.failedCount = 0;
    this.lastDeliveredAt = null;
    this.lastError = null;
    this._inFlight = new Set();

    if (relayUrl && String(relayUrl).trim()) {
      const checked = validateOutboundWebhookUrl(String(relayUrl).trim());
      if (checked.ok) {
        this.relayUrl = checked.url;
      } else {
        this.configError = checked.error;
      }
    }

    this._onEscalation = (ev) => {
      if (!this.relayUrl) return;
      const p = this.dispatchEscalation(ev).catch(() => undefined);
      this._track(p);
    };

    if (this.eventBus && typeof this.eventBus.on === 'function') {
      this.eventBus.on('escalation.created', this._onEscalation);
    }
  }

  _track(promise) {
    this._inFlight.add(promise);
    promise.finally(() => this._inFlight.delete(promise));
    return promise;
  }

  getStatus() {
    const tokens = this.store?.listPushTokens?.() || [];
    return {
      configured: Boolean(this.relayUrl),
      relayUrlMasked: maskRelayUrl(this.relayUrl),
      configError: this.configError,
      registeredTokens: tokens.length,
      stats: {
        sent: this.sentCount,
        failed: this.failedCount,
        lastDeliveredAt: this.lastDeliveredAt,
        lastError: this.lastError,
      },
    };
  }

  async _postOnce(payload) {
    const safeUrl = await assertOutboundUrlSafeAtDispatch(this.relayUrl, {
      allowHttpLoopback: true,
    });
    const res = await fetch(safeUrl, {
      method: 'POST',
      redirect: 'error',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(this.timeoutMs),
    });
    await res.text().catch(() => '');
    return { ok: res.ok, status: res.status };
  }

  async _sendToToken(payload) {
    let lastStatus = null;
    let lastErr = null;

    for (let attempt = 0; attempt < 2; attempt += 1) {
      try {
        const res = await this._postOnce(payload);
        lastStatus = res.status;
        if (res.ok) {
          this.sentCount += 1;
          this.lastDeliveredAt = new Date().toISOString();
          this.lastError = null;
          return { ok: true, statusCode: res.status };
        }
        lastErr = `HTTP ${res.status}`;
        if (res.status < 500) break;
      } catch (err) {
        lastErr = err instanceof Error ? err.message : String(err);
      }
      if (attempt === 0 && this.retryDelayMs > 0) {
        await new Promise((r) => setTimeout(r, this.retryDelayMs));
      }
    }

    this.failedCount += 1;
    this.lastError = lastErr || 'Push delivery failed';
    return { ok: false, statusCode: lastStatus, error: this.lastError };
  }

  async dispatchEscalation(ev) {
    if (!this.relayUrl) return { delivered: 0, failed: 0 };
    const tokens = this.store?.listPushTokens?.() || [];
    if (tokens.length === 0) return { delivered: 0, failed: 0 };
    const meta = this.store.getServerMeta();
    let delivered = 0;
    let failed = 0;
    for (const reg of tokens) {
      const outcome = await this._sendToToken({
        to: reg.token,
        title: `${meta.serverName}: Approval required`,
        body: String(ev?.payload?.title || 'An agent action needs your approval.'),
        data: {
          url: `stateset-console://autonomous?openEscalationLoopId=${encodeURIComponent(String(ev?.payload?.loop_id || ''))}`,
          serverId: meta.serverId,
          escalationId: ev?.payload?.escalation_id || null,
        },
      });
      if (outcome.ok) delivered += 1;
      else failed += 1;
    }
    return { delivered, failed };
  }

  async sendTestPush({ actor = 'operator', title = null, body = null } = {}) {
    if (!this.relayUrl) {
      return {
        ok: false,
        error: this.configError
          ? `Push relay URL invalid: ${this.configError}`
          : 'Push relay is not configured. Start stateset-server with --push-relay-url <https-url>.',
        delivered: 0,
        failed: 0,
      };
    }
    const tokens = this.store?.listPushTokens?.() || [];
    if (tokens.length === 0) {
      return {
        ok: false,
        error: 'No mobile push tokens registered on this server yet.',
        delivered: 0,
        failed: 0,
      };
    }
    const meta = this.store.getServerMeta();
    let delivered = 0;
    let failed = 0;
    let lastError = null;
    for (const reg of tokens) {
      const outcome = await this._sendToToken({
        to: reg.token,
        title: title || `${meta.serverName}: Test notification`,
        body: body || `Triggered by ${actor} to verify live push delivery.`,
        data: {
          url: 'stateset-console://store?tab=activity',
          serverId: meta.serverId,
          test: true,
        },
      });
      if (outcome.ok) delivered += 1;
      else {
        failed += 1;
        lastError = outcome.error || lastError;
      }
    }
    return {
      ok: delivered > 0 && failed === 0,
      delivered,
      failed,
      ...(lastError ? { error: lastError } : {}),
    };
  }

  async flush() {
    if (this._inFlight.size === 0) return;
    await Promise.allSettled([...this._inFlight]);
  }

  close() {
    if (this.eventBus && typeof this.eventBus.off === 'function') {
      this.eventBus.off('escalation.created', this._onEscalation);
    }
  }
}
