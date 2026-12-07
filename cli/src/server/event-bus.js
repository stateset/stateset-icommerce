/**
 * Unified Server Event Bus for StateSet iCommerce Server (Rex `events` model).
 *
 * Every mutation, agent turn, escalation, autonomous loop change, and client
 * attachment publishes a monotonic sequenced event persisted in ServerStateStore
 * and fanned out over SSE (`GET /api/events`) with `Last-Event-ID` replay.
 */

import { EventEmitter } from 'node:events';

const MAX_RING_EVENTS = 1000;
const KEEPALIVE_INTERVAL_MS = 15_000;

export class ServerEventBus extends EventEmitter {
  /**
   * @param {{ store?: import('./store.js').ServerStateStore | null }} [options]
   */
  constructor({ store = null } = {}) {
    super();
    this.setMaxListeners(200);
    this.store = store;
    this._ring = [];
    this._nextSeq = store ? store.getLastEventSeq() + 1 : 1;
    /** @type {Set<{ res: import('node:http').ServerResponse, sessionId: string | null, types: Set<string> | null, clientId: string, principalId: string, connectedAt: number, keepalive: NodeJS.Timeout }>} */
    this._subscribers = new Set();
  }

  /**
   * Publish an event onto the bus, persist it, and fan out to matching SSE clients.
   *
   * @param {string} type
   * @param {Record<string, unknown>} [payload]
   * @param {{ sessionId?: string | null }} [meta]
   */
  publish(type, payload = {}, meta = {}) {
    const createdAt = new Date().toISOString();
    const sessionId = meta.sessionId ?? payload?.chat_id ?? payload?.loop_id ?? null;

    let seq;
    if (this.store) {
      seq = this.store.appendEvent({ type, sessionId, payload, createdAt });
      this._nextSeq = Math.max(this._nextSeq, seq + 1);
    } else {
      seq = this._nextSeq++;
    }

    const event = {
      seq,
      id: String(seq),
      type,
      session_id: sessionId,
      timestamp: createdAt,
      payload,
    };

    this._ring.push(event);
    if (this._ring.length > MAX_RING_EVENTS) {
      this._ring.splice(0, this._ring.length - MAX_RING_EVENTS);
    }

    this.emit('event', event);
    this.emit(type, event);

    const frame = formatSseEvent(event);
    for (const sub of this._subscribers) {
      if (sub.sessionId && event.session_id !== sub.sessionId) continue;
      if (sub.types && !sub.types.has(event.type)) continue;
      try {
        if (!sub.res.writableEnded) {
          sub.res.write(frame);
        }
      } catch {
        this._removeSubscriber(sub);
      }
    }

    return event;
  }

  /**
   * Return historical events after `afterSeq` (for `Last-Event-ID` replay).
   */
  getEventsSince(afterSeq, { sessionId = null, types = null, limit = 200 } = {}) {
    const minSeq = Number.isFinite(afterSeq) && afterSeq > 0 ? Math.floor(afterSeq) : 0;
    const typeSet =
      types && types.length > 0
        ? new Set(types.map((t) => String(t).trim()).filter(Boolean))
        : null;

    if (this.store) {
      return this.store
        .listEventsSince(minSeq, { sessionId, limit })
        .filter((ev) => !typeSet || typeSet.has(ev.type));
    }

    return this._ring
      .filter((ev) => {
        if (ev.seq <= minSeq) return false;
        if (sessionId && ev.session_id !== sessionId) return false;
        if (typeSet && !typeSet.has(ev.type)) return false;
        return true;
      })
      .slice(0, limit);
  }

  /**
   * Attach an HTTP response as a live SSE event subscriber.
   */
  attachSseClient(
    req,
    res,
    { clientId, principalId, sessionId = null, types = null, afterSeq = 0 } = {},
  ) {
    res.writeHead(200, {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache, no-transform',
      Connection: 'keep-alive',
      'X-Accel-Buffering': 'no',
    });

    res.write(':connected\n\n');

    if (afterSeq > 0) {
      const backlog = this.getEventsSince(afterSeq, { sessionId, types, limit: 200 });
      for (const ev of backlog) {
        if (!res.writableEnded) {
          res.write(formatSseEvent(ev));
        }
      }
    }

    const typeSet =
      Array.isArray(types) && types.length > 0
        ? new Set(types.map((t) => String(t).trim()).filter(Boolean))
        : null;

    const sub = {
      res,
      sessionId: sessionId || null,
      types: typeSet,
      clientId: clientId || `sse-${Date.now()}`,
      principalId: principalId || 'unknown',
      connectedAt: Date.now(),
      keepalive: setInterval(() => {
        try {
          if (!res.writableEnded) {
            res.write(':ping\n\n');
          }
        } catch {
          this._removeSubscriber(sub);
        }
      }, KEEPALIVE_INTERVAL_MS),
    };
    sub.keepalive.unref?.();

    this._subscribers.add(sub);

    const cleanup = () => this._removeSubscriber(sub);
    req.on('close', cleanup);
    res.on('close', cleanup);
    res.on('error', cleanup);

    return sub;
  }

  /**
   * List currently connected SSE clients.
   */
  listConnectedClients() {
    return [...this._subscribers].map((sub) => ({
      clientId: sub.clientId,
      principalId: sub.principalId,
      sessionId: sub.sessionId,
      types: sub.types ? [...sub.types] : null,
      connectedAt: new Date(sub.connectedAt).toISOString(),
    }));
  }

  /**
   * Close all active SSE streams (used on graceful server shutdown).
   */
  closeAll() {
    for (const sub of [...this._subscribers]) {
      this._removeSubscriber(sub);
      try {
        if (!sub.res.writableEnded) {
          sub.res.end();
        }
      } catch {
        // Ignore shutdown write errors.
      }
    }
  }

  _removeSubscriber(sub) {
    if (!this._subscribers.has(sub)) return;
    this._subscribers.delete(sub);
    clearInterval(sub.keepalive);
  }
}

export function formatSseEvent(event) {
  return `id: ${event.seq}\nevent: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`;
}
