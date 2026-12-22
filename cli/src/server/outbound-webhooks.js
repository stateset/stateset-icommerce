/**
 * Signed Outbound Webhook Dispatcher for StateSet iCommerce Server.
 *
 * Subscribes to server events (`commerce.*`, `escalation.*`, `server.backup.*`, etc.)
 * and delivers HMAC-SHA256 signed JSON payloads to registered operator targets
 * (Slack/Zapier/n8n/3PL/ERP) with SSRF guardrails, timeout bounds, bounded retry,
 * and SQLite delivery history.
 */

import crypto from 'node:crypto';
import dns from 'node:dns/promises';
import net from 'node:net';

const BLOCKED_METADATA_HOSTS = new Set([
  '169.254.169.254',
  '169.254.170.2',
  '100.100.100.200',
  'metadata.google.internal',
  'metadata.goog',
  'metadata',
  '0.0.0.0',
  '::',
  '[::]',
  '::ffff:169.254.169.254',
  '[::ffff:169.254.169.254]',
  'fd00:ec2::254',
  '[fd00:ec2::254]',
]);

function stripBrackets(hostname) {
  return String(hostname || '')
    .trim()
    .toLowerCase()
    .replace(/^\[|\]$/g, '');
}

function isLoopbackHost(hostname) {
  const clean = stripBrackets(hostname);
  if (clean === 'localhost' || clean === '::1' || clean === '0:0:0:0:0:0:0:1') return true;
  if (net.isIPv4(clean) && clean.startsWith('127.')) return true;
  const mapped = extractIpv4FromIpv6(clean);
  return Boolean(mapped && mapped.startsWith('127.'));
}

/**
 * Extract an embedded IPv4 address from an IPv6-mapped IPv4 literal in either
 * dotted (`::ffff:169.254.169.254`) or Node URL-normalized hex (`::ffff:a9fe:a9fe`) form.
 */
function extractIpv4FromIpv6(rawIp) {
  const clean = stripBrackets(rawIp);
  const dotted = /^::ffff:(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})$/i.exec(clean);
  if (dotted && net.isIPv4(dotted[1])) {
    return dotted[1];
  }
  const hexMatch = /^::ffff:([0-9a-f]{1,4}):([0-9a-f]{1,4})$/i.exec(clean);
  if (hexMatch) {
    const hi = Number.parseInt(hexMatch[1], 16);
    const lo = Number.parseInt(hexMatch[2], 16);
    return `${(hi >> 8) & 0xff}.${hi & 0xff}.${(lo >> 8) & 0xff}.${lo & 0xff}`;
  }
  return null;
}

/**
 * Return true if `ip` is a private, link-local, metadata, CGNAT, multicast,
 * unspecified, or (unless `allowLoopback`) loopback IP address.
 */
export function isBlockedSsrfIp(rawIp, { allowLoopback = false } = {}) {
  const clean = stripBrackets(rawIp);
  if (!clean) return true;

  const mappedV4 = extractIpv4FromIpv6(clean);
  const ipv4 = net.isIPv4(clean) ? clean : mappedV4;
  if (ipv4) {
    const [a, b] = ipv4.split('.').map((part) => Number.parseInt(part, 10));
    if (a === 0) return true; // 0.0.0.0/8
    if (a === 127) return !allowLoopback; // 127.0.0.0/8 loopback
    if (a === 10) return true; // 10.0.0.0/8 RFC1918
    if (a === 100 && b >= 64 && b <= 127) return true; // 100.64.0.0/10 CGNAT + Alibaba metadata
    if (a === 169 && b === 254) return true; // 169.254.0.0/16 link-local & cloud metadata
    if (a === 172 && b >= 16 && b <= 31) return true; // 172.16.0.0/12 RFC1918
    if (a === 192 && b === 168) return true; // 192.168.0.0/16 RFC1918
    if (a >= 224) return true; // multicast & reserved
    return false;
  }

  if (net.isIPv6(clean)) {
    if (clean === '::' || clean === '0:0:0:0:0:0:0:0') return true;
    if (clean === '::1' || clean === '0:0:0:0:0:0:0:1') return !allowLoopback;
    const firstHex = clean.split(':')[0] || '0';
    const firstHextet = Number.parseInt(firstHex, 16);
    if ((firstHextet & 0xfe00) === 0xfc00) return true; // fc00::/7 ULA (incl. fd00:ec2::254)
    if ((firstHextet & 0xffc0) === 0xfe80) return true; // fe80::/10 link-local
    if ((firstHextet & 0xff00) === 0xff00) return true; // ff00::/8 multicast
    return false;
  }

  return false;
}

/**
 * Validate an outbound webhook URL with SSRF protection.
 * Blocks cloud metadata, RFC1918, CGNAT, ULA, link-local, and IPv6-mapped IPv4
 * bypasses, and enforces HTTPS (except loopback when `allowHttpLoopback` is enabled).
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
  if (parsed.username || parsed.password) {
    return { ok: false, error: 'Outbound webhook URL must not contain embedded credentials.' };
  }
  const protocol = parsed.protocol.toLowerCase();
  const host = stripBrackets(parsed.hostname);

  if (
    BLOCKED_METADATA_HOSTS.has(host) ||
    BLOCKED_METADATA_HOSTS.has(parsed.hostname.toLowerCase()) ||
    host.endsWith('.internal') ||
    host.endsWith('.localhost')
  ) {
    return { ok: false, error: `Blocked outbound webhook host: ${host}` };
  }

  const loopback = isLoopbackHost(host);
  if (net.isIP(host) && isBlockedSsrfIp(host, { allowLoopback: allowHttpLoopback })) {
    return { ok: false, error: `Blocked private or metadata outbound webhook IP: ${host}` };
  }

  if (protocol === 'https:') {
    if (loopback && !allowHttpLoopback) {
      return { ok: false, error: `Blocked loopback outbound webhook host: ${host}` };
    }
    return { ok: true, url: parsed.toString() };
  }
  if (protocol === 'http:' && allowHttpLoopback && loopback) {
    return { ok: true, url: parsed.toString() };
  }
  return {
    ok: false,
    error: 'Outbound webhook URL must use HTTPS (HTTP is permitted only for loopback hosts).',
  };
}

/**
 * Resolve DNS right before dispatching an outbound request so hostnames cannot
 * resolve/rebind to cloud metadata or RFC1918/private IP ranges.
 */
export async function assertOutboundUrlSafeAtDispatch(
  rawUrl,
  { allowHttpLoopback = true, skipDns = false } = {},
) {
  const checked = validateOutboundWebhookUrl(rawUrl, { allowHttpLoopback });
  if (!checked.ok) {
    throw new Error(checked.error);
  }
  if (skipDns) {
    return checked.url;
  }
  const parsed = new URL(checked.url);
  const host = stripBrackets(parsed.hostname);
  if (net.isIP(host) || isLoopbackHost(host)) {
    return checked.url;
  }
  let records;
  try {
    records = await dns.lookup(host, { all: true, verbatim: true });
  } catch {
    // Let fetch handle genuine NXDOMAIN/transport errors unless DNS returned a blocked IP.
    return checked.url;
  }
  for (const rec of records || []) {
    if (isBlockedSsrfIp(rec.address, { allowLoopback: false })) {
      throw new Error(`Outbound host "${host}" resolved to blocked IP ${rec.address}`);
    }
  }
  return checked.url;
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
        const safeUrl = await assertOutboundUrlSafeAtDispatch(target.url, {
          allowHttpLoopback: true,
          skipDns: this.fetchImpl !== fetch,
        });
        const res = await this.fetchImpl(safeUrl, {
          method: 'POST',
          headers,
          body,
          redirect: 'error',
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
