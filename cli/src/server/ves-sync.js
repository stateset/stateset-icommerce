/**
 * Multi-Store & Offline POS Edge-to-Hub VES Sync Bridge for StateSet iCommerce Server.
 *
 * Bridges `stateset-server` (multi-location stores, inter-store stock transfers,
 * offline `/pos` PWA sales/refunds/Z-reports, BOPIS handoffs, and B2B wholesale)
 * to a verifiable, tamper-evident SQLite outbox/inbox chain compatible with
 * StateSet VES and CNSA 2.0 (`sha384-jcs-v1`) audit profiles.
 */

import crypto from 'node:crypto';
import { assertOutboundUrlSafeAtDispatch } from './outbound-webhooks.js';

const ZERO_HASH_256 = '0'.repeat(64);
const ZERO_HASH_384 = '0'.repeat(96);

/**
 * Deterministic JCS-style canonical JSON serialization (recursive key sort).
 */
export function canonicalJson(value) {
  if (value === null || value === undefined) return 'null';
  if (typeof value === 'boolean' || typeof value === 'number') {
    if (typeof value === 'number' && !Number.isFinite(value)) {
      throw new TypeError('Non-finite numbers are not valid canonical JSON');
    }
    return JSON.stringify(value);
  }
  if (typeof value === 'string') return JSON.stringify(value);
  if (Array.isArray(value)) {
    return `[${value.map((item) => (item === undefined ? 'null' : canonicalJson(item))).join(',')}]`;
  }
  if (typeof value === 'object') {
    const keys = Object.keys(value)
      .filter((key) => value[key] !== undefined)
      .sort();
    return `{${keys.map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`).join(',')}}`;
  }
  throw new TypeError(`Unsupported JSON value type: ${typeof value}`);
}

export function hashAlgorithmForProfile(securityProfile) {
  return securityProfile === 'cnsa-2.0' ? 'sha384-jcs-v1' : 'sha256-jcs-v1';
}

function digestForProfile(securityProfile, text) {
  const algo = securityProfile === 'cnsa-2.0' ? 'sha384' : 'sha256';
  return crypto.createHash(algo).update(text, 'utf8').digest('hex');
}

function zeroHashForProfile(securityProfile) {
  return securityProfile === 'cnsa-2.0' ? ZERO_HASH_384 : ZERO_HASH_256;
}

/**
 * Event types emitted by `stateset-server` that should automatically replicate
 * across multi-store / offline POS nodes.
 */
export const REPLICATED_SERVER_EVENTS = Object.freeze(
  new Set([
    // Legacy short event names (kept for backward compatibility & direct recordEvent callers)
    'pos.checkout',
    'pos.refund',
    'pos.shift.opened',
    'pos.shift.closed',
    'bopis.pickup.completed',
    'transfer.created',
    'transfer.received',
    'transfer.cancelled',
    'wholesale.quote.converted',
    'storefront.checkout',
    // Real stateset-server EventBus event names
    'commerce.pos.sale_completed',
    'commerce.pos.refund_completed',
    'commerce.pos.shift_opened',
    'commerce.pos.shift_closed',
    'commerce.pos.pickup_completed',
    'commerce.order.created',
    'commerce.transfer.dispatched',
    'commerce.transfer.received',
    'commerce.transfer.cancelled',
    'commerce.b2b.quote_converted',
  ]),
);

function initSchema(db) {
  db.exec(`
    CREATE TABLE IF NOT EXISTS server_ves_outbox (
      seq INTEGER PRIMARY KEY AUTOINCREMENT,
      event_id TEXT NOT NULL UNIQUE,
      node_id TEXT NOT NULL,
      store_id TEXT NOT NULL,
      location_id TEXT,
      event_type TEXT NOT NULL,
      aggregate_type TEXT NOT NULL,
      aggregate_id TEXT NOT NULL,
      payload_json TEXT NOT NULL,
      payload_hash TEXT NOT NULL,
      hash_algorithm TEXT NOT NULL,
      prev_hash TEXT NOT NULL,
      chain_hash TEXT NOT NULL,
      status TEXT NOT NULL DEFAULT 'pending',
      remote_seq INTEGER,
      last_error TEXT,
      created_at TEXT NOT NULL,
      pushed_at TEXT
    );
    CREATE INDEX IF NOT EXISTS idx_server_ves_outbox_status ON server_ves_outbox(status, seq);

    CREATE TABLE IF NOT EXISTS server_ves_inbox (
      seq INTEGER PRIMARY KEY AUTOINCREMENT,
      event_id TEXT NOT NULL UNIQUE,
      source_node_id TEXT NOT NULL,
      store_id TEXT NOT NULL,
      location_id TEXT,
      event_type TEXT NOT NULL,
      aggregate_type TEXT NOT NULL,
      aggregate_id TEXT NOT NULL,
      payload_json TEXT NOT NULL,
      payload_hash TEXT NOT NULL,
      hash_algorithm TEXT NOT NULL,
      chain_hash TEXT NOT NULL,
      remote_seq INTEGER,
      status TEXT NOT NULL DEFAULT 'applied',
      conflict_reason TEXT,
      received_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_server_ves_inbox_source ON server_ves_inbox(source_node_id, remote_seq);

    CREATE TABLE IF NOT EXISTS server_ves_state (
      key TEXT PRIMARY KEY,
      value TEXT NOT NULL,
      updated_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS server_ves_replays (
      event_id TEXT PRIMARY KEY,
      event_type TEXT NOT NULL,
      status TEXT NOT NULL,
      detail TEXT,
      replayed_at TEXT NOT NULL
    );
  `);
}

/**
 * Create a persistent multi-store / offline POS VES sync bridge backed by the
 * server's SQLite database (`openSqlite` / `better-sqlite3` / `node:sqlite`).
 */
export function createServerVesSync({
  db,
  nodeId,
  storeId = 'store:local',
  securityProfile = 'hybrid',
  hubUrl = null,
  hubToken = null,
  fetchImpl = globalThis.fetch,
} = {}) {
  if (!db) {
    throw new TypeError('createServerVesSync requires a SQLite db handle');
  }
  initSchema(db);

  const getState = (key) => {
    const row = db.prepare('SELECT value FROM server_ves_state WHERE key = ?').get(key);
    return row ? row.value : null;
  };
  const setState = (key, value) => {
    db.prepare(
      `INSERT INTO server_ves_state (key, value, updated_at)
       VALUES (?, ?, ?)
       ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at`,
    ).run(key, String(value), new Date().toISOString());
  };

  let resolvedNodeId = nodeId || getState('node_id');
  if (!resolvedNodeId) {
    resolvedNodeId = `node_${crypto.randomBytes(8).toString('hex')}`;
    setState('node_id', resolvedNodeId);
  }
  const effectiveProfile =
    securityProfile === 'cnsa-2.0' ? 'cnsa-2.0' : securityProfile || 'hybrid';
  const hashAlgorithm = hashAlgorithmForProfile(effectiveProfile);
  if (hubUrl) setState('hub_url', hubUrl);

  function getHeadRow() {
    return db
      .prepare(
        'SELECT seq, chain_hash, hash_algorithm FROM server_ves_outbox ORDER BY seq DESC LIMIT 1',
      )
      .get();
  }

  /**
   * Append a canonical, hash-chained event to the local SQLite VES outbox.
   */
  function recordEvent({
    eventId = crypto.randomUUID(),
    eventType,
    aggregateType = 'commerce',
    aggregateId = 'global',
    locationId = null,
    payload = {},
  }) {
    if (!eventType || typeof eventType !== 'string') {
      throw new TypeError('recordEvent requires a non-empty eventType');
    }
    const createdAt = new Date().toISOString();
    const payloadJson = canonicalJson(payload);
    const payloadHash = digestForProfile(effectiveProfile, payloadJson);
    const head = getHeadRow();
    const prevHash = head ? head.chain_hash : zeroHashForProfile(effectiveProfile);
    const chainInput = canonicalJson({
      event_id: eventId,
      node_id: resolvedNodeId,
      store_id: storeId,
      location_id: locationId,
      event_type: eventType,
      aggregate_type: aggregateType,
      aggregate_id: String(aggregateId),
      payload_hash: payloadHash,
      hash_algorithm: hashAlgorithm,
      prev_hash: prevHash,
      created_at: createdAt,
    });
    const chainHash = digestForProfile(effectiveProfile, chainInput);

    const info = db
      .prepare(
        `INSERT INTO server_ves_outbox (
          event_id, node_id, store_id, location_id, event_type, aggregate_type, aggregate_id,
          payload_json, payload_hash, hash_algorithm, prev_hash, chain_hash, status, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?)`,
      )
      .run(
        eventId,
        resolvedNodeId,
        storeId,
        locationId,
        eventType,
        aggregateType,
        String(aggregateId),
        payloadJson,
        payloadHash,
        hashAlgorithm,
        prevHash,
        chainHash,
        createdAt,
      );

    return {
      seq: Number(info.lastInsertRowid),
      event_id: eventId,
      node_id: resolvedNodeId,
      store_id: storeId,
      location_id: locationId,
      event_type: eventType,
      aggregate_type: aggregateType,
      aggregate_id: String(aggregateId),
      payload_json: payloadJson,
      payload_hash: payloadHash,
      hash_algorithm: hashAlgorithm,
      prev_hash: prevHash,
      chain_hash: chainHash,
      status: 'pending',
      created_at: createdAt,
    };
  }

  /**
   * Verify the full local outbox hash chain offline.
   */
  function verifyOutboxChain() {
    const rows = db.prepare('SELECT * FROM server_ves_outbox ORDER BY seq ASC').all();
    let expectedPrev = null;
    const failures = [];
    for (const row of rows) {
      const rowProfile = row.hash_algorithm === 'sha384-jcs-v1' ? 'cnsa-2.0' : 'hybrid';
      const initialPrev = expectedPrev ?? zeroHashForProfile(rowProfile);
      if (row.prev_hash !== initialPrev) {
        failures.push({
          seq: row.seq,
          event_id: row.event_id,
          reason: `prev_hash mismatch (expected ${initialPrev}, got ${row.prev_hash})`,
        });
      }
      const recomputedPayloadHash = digestForProfile(rowProfile, row.payload_json);
      if (recomputedPayloadHash !== row.payload_hash) {
        failures.push({
          seq: row.seq,
          event_id: row.event_id,
          reason: 'payload_hash does not match payload_json',
        });
      }
      const chainInput = canonicalJson({
        event_id: row.event_id,
        node_id: row.node_id,
        store_id: row.store_id,
        location_id: row.location_id ?? null,
        event_type: row.event_type,
        aggregate_type: row.aggregate_type,
        aggregate_id: row.aggregate_id,
        payload_hash: row.payload_hash,
        hash_algorithm: row.hash_algorithm,
        prev_hash: row.prev_hash,
        created_at: row.created_at,
      });
      const recomputedChainHash = digestForProfile(rowProfile, chainInput);
      if (recomputedChainHash !== row.chain_hash) {
        failures.push({
          seq: row.seq,
          event_id: row.event_id,
          reason: 'chain_hash does not match canonical header',
        });
      }
      expectedPrev = row.chain_hash;
    }
    return {
      valid: failures.length === 0,
      entries: rows.length,
      head_hash: rows.length > 0 ? rows[rows.length - 1].chain_hash : null,
      hash_algorithm: hashAlgorithm,
      failures,
    };
  }

  function listOutbox({ status = null, afterSeq = 0, limit = 100, excludeNodeId = null } = {}) {
    const clauses = ['seq > ?'];
    const params = [Number(afterSeq) || 0];
    if (status) {
      clauses.push('status = ?');
      params.push(status);
    }
    if (excludeNodeId) {
      clauses.push('node_id != ?');
      params.push(excludeNodeId);
    }
    params.push(Math.min(Math.max(Number(limit) || 100, 1), 1000));
    return db
      .prepare(
        `SELECT * FROM server_ves_outbox WHERE ${clauses.join(' AND ')} ORDER BY seq ASC LIMIT ?`,
      )
      .all(...params);
  }

  function listInbox({ limit = 100 } = {}) {
    return db
      .prepare('SELECT * FROM server_ves_inbox ORDER BY seq DESC LIMIT ?')
      .all(Math.min(Math.max(Number(limit) || 100, 1), 1000));
  }

  function listConflicts({ limit = 100 } = {}) {
    return db
      .prepare("SELECT * FROM server_ves_inbox WHERE status = 'conflict' ORDER BY seq DESC LIMIT ?")
      .all(Math.min(Math.max(Number(limit) || 100, 1), 1000));
  }

  function resolveConflict({ eventId, resolution, actor = null, note = null } = {}) {
    if (typeof eventId !== 'string' || !eventId.trim()) {
      throw new TypeError('eventId is required');
    }
    const validResolutions = {
      keep_local: 'kept_local',
      accept_remote: 'applied',
      dismiss: 'dismissed',
    };
    const newStatus = validResolutions[resolution];
    if (!newStatus) {
      throw new TypeError(
        `Unsupported conflict resolution "${resolution}" (expected keep_local, accept_remote, or dismiss)`,
      );
    }
    const existing = db
      .prepare('SELECT * FROM server_ves_inbox WHERE event_id = ?')
      .get(eventId.trim());
    if (!existing) {
      return { resolved: false, error: `Inbox event not found: ${eventId}` };
    }
    if (existing.status !== 'conflict') {
      return {
        resolved: false,
        error: `Inbox event ${eventId} is not in conflict state (status=${existing.status})`,
      };
    }
    const resolvedAt = new Date().toISOString();
    const auditNote = [
      existing.conflict_reason || 'conflict',
      `resolved:${resolution}`,
      actor ? `by:${actor}` : null,
      note ? `note:${note}` : null,
      `at:${resolvedAt}`,
    ]
      .filter(Boolean)
      .join(' | ');
    db.prepare(
      'UPDATE server_ves_inbox SET status = ?, conflict_reason = ? WHERE event_id = ?',
    ).run(newStatus, auditNote, eventId.trim());
    return {
      resolved: true,
      eventId: eventId.trim(),
      resolution,
      previousStatus: existing.status,
      newStatus,
      resolvedAt,
      actor: actor || null,
    };
  }

  function getStatus() {
    const counts = db
      .prepare(
        `SELECT
          SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END) AS pending,
          SUM(CASE WHEN status = 'pushed' THEN 1 ELSE 0 END) AS pushed,
          SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END) AS failed,
          COUNT(*) AS total
         FROM server_ves_outbox`,
      )
      .get();
    const inboxCounts = db
      .prepare(
        `SELECT
          SUM(CASE WHEN status = 'applied' THEN 1 ELSE 0 END) AS applied,
          SUM(CASE WHEN status = 'conflict' THEN 1 ELSE 0 END) AS conflicts,
          SUM(CASE WHEN status IN ('kept_local', 'dismissed') THEN 1 ELSE 0 END) AS resolved,
          COUNT(*) AS total
         FROM server_ves_inbox`,
      )
      .get();
    const head = getHeadRow();
    return {
      nodeId: resolvedNodeId,
      storeId,
      securityProfile: effectiveProfile,
      hashAlgorithm,
      hubUrl: hubUrl || getState('hub_url') || null,
      outbox: {
        total: Number(counts?.total || 0),
        pending: Number(counts?.pending || 0),
        pushed: Number(counts?.pushed || 0),
        failed: Number(counts?.failed || 0),
        headSeq: head ? Number(head.seq) : 0,
        headChainHash: head ? head.chain_hash : null,
      },
      inbox: {
        total: Number(inboxCounts?.total || 0),
        applied: Number(inboxCounts?.applied || 0),
        conflicts: Number(inboxCounts?.conflicts || 0),
        resolved: Number(inboxCounts?.resolved || 0),
      },
      lastPushedSeq: Number(getState('last_pushed_seq') || 0),
      lastPulledSeq: Number(getState('last_pulled_seq') || 0),
    };
  }

  /**
   * Idempotently ingest a batch of signed/hash-bound events from a remote node.
   */
  function ingestRemoteEvents({ events = [], sourceNodeId = null } = {}) {
    if (!Array.isArray(events)) {
      throw new TypeError('events must be an array');
    }
    const receivedAt = new Date().toISOString();
    let accepted = 0;
    let duplicates = 0;
    let conflicts = 0;
    let rejected = 0;
    const acks = [];

    for (const evt of events) {
      if (!evt || typeof evt.event_id !== 'string' || typeof evt.payload_json !== 'string') {
        rejected += 1;
        continue;
      }
      const evtProfile = evt.hash_algorithm === 'sha384-jcs-v1' ? 'cnsa-2.0' : 'hybrid';
      const expectedPayloadHash = digestForProfile(evtProfile, evt.payload_json);
      if (expectedPayloadHash !== evt.payload_hash) {
        rejected += 1;
        acks.push({
          event_id: evt.event_id,
          status: 'rejected',
          reason: 'payload_hash_mismatch',
        });
        continue;
      }

      const existing = db
        .prepare('SELECT seq, payload_hash, status FROM server_ves_inbox WHERE event_id = ?')
        .get(evt.event_id);
      if (existing) {
        if (existing.payload_hash === evt.payload_hash) {
          duplicates += 1;
          acks.push({
            event_id: evt.event_id,
            status: 'duplicate',
            remote_seq: Number(existing.seq),
          });
        } else {
          conflicts += 1;
          db.prepare(
            `UPDATE server_ves_inbox
             SET status = 'conflict', conflict_reason = 'payload_hash_divergence'
             WHERE event_id = ?`,
          ).run(evt.event_id);
          acks.push({
            event_id: evt.event_id,
            status: 'conflict',
            reason: 'payload_hash_divergence',
          });
        }
        continue;
      }

      // Verify canonical chain_hash on new events when complete chain headers are supplied.
      if (
        typeof evt.prev_hash === 'string' &&
        typeof evt.chain_hash === 'string' &&
        typeof evt.created_at === 'string' &&
        typeof evt.node_id === 'string'
      ) {
        const expectedChainInput = canonicalJson({
          event_id: evt.event_id,
          node_id: evt.node_id,
          store_id: evt.store_id || storeId,
          location_id: evt.location_id ?? null,
          event_type: evt.event_type || 'unknown',
          aggregate_type: evt.aggregate_type || 'commerce',
          aggregate_id: String(evt.aggregate_id || 'global'),
          payload_hash: evt.payload_hash,
          hash_algorithm: evt.hash_algorithm || 'sha256-jcs-v1',
          prev_hash: evt.prev_hash,
          created_at: evt.created_at,
        });
        const expectedChainHash = digestForProfile(evtProfile, expectedChainInput);
        if (expectedChainHash !== evt.chain_hash) {
          rejected += 1;
          acks.push({
            event_id: evt.event_id,
            status: 'rejected',
            reason: 'chain_hash_mismatch',
          });
          continue;
        }
      }

      const info = db
        .prepare(
          `INSERT INTO server_ves_inbox (
            event_id, source_node_id, store_id, location_id, event_type, aggregate_type,
            aggregate_id, payload_json, payload_hash, hash_algorithm, chain_hash,
            remote_seq, status, received_at
          ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'applied', ?)`,
        )
        .run(
          evt.event_id,
          evt.node_id || sourceNodeId || 'remote',
          evt.store_id || storeId,
          evt.location_id ?? null,
          evt.event_type || 'unknown',
          evt.aggregate_type || 'commerce',
          String(evt.aggregate_id || 'global'),
          evt.payload_json,
          evt.payload_hash,
          evt.hash_algorithm || 'sha256-jcs-v1',
          evt.chain_hash || evt.payload_hash,
          evt.seq ?? null,
          receivedAt,
        );
      accepted += 1;
      acks.push({
        event_id: evt.event_id,
        status: 'accepted',
        remote_seq: Number(info.lastInsertRowid),
      });
    }

    return { accepted, duplicates, conflicts, rejected, acks };
  }

  /**
   * Push pending outbox events to a remote hub (`POST /api/ops/sync/ingest`).
   */
  async function pushPending({
    targetHubUrl = hubUrl || getState('hub_url'),
    targetHubToken = hubToken,
    limit = 100,
    dryRun = false,
  } = {}) {
    const pending = listOutbox({ status: 'pending', limit });
    if (dryRun) {
      return {
        dryRun: true,
        pendingCount: pending.length,
        hubUrl: targetHubUrl || null,
        events: pending.map((e) => ({
          seq: e.seq,
          event_id: e.event_id,
          event_type: e.event_type,
          payload_hash: e.payload_hash,
        })),
      };
    }
    if (!targetHubUrl) {
      throw new Error('No VES sync hub URL configured (pass hubUrl or set STATESET_SYNC_HUB_URL)');
    }
    if (pending.length === 0) {
      return { pushed: 0, duplicates: 0, conflicts: 0, rejected: 0, remaining: 0 };
    }

    const endpoint = `${String(targetHubUrl).replace(/\/+$/, '')}/api/ops/sync/ingest`;
    await assertOutboundUrlSafeAtDispatch(endpoint, {
      allowHttpLoopback: true,
      skipDns: fetchImpl !== globalThis.fetch,
    });
    const headers = { 'content-type': 'application/json' };
    if (targetHubToken) headers.authorization = `Bearer ${targetHubToken}`;

    const response = await fetchImpl(endpoint, {
      method: 'POST',
      headers,
      redirect: 'error',
      body: JSON.stringify({
        sourceNodeId: resolvedNodeId,
        storeId,
        securityProfile: effectiveProfile,
        events: pending,
      }),
    });
    if (!response.ok) {
      const msg = `Hub ingest failed with HTTP ${response.status}`;
      for (const evt of pending) {
        db.prepare('UPDATE server_ves_outbox SET last_error = ? WHERE event_id = ?').run(
          msg,
          evt.event_id,
        );
      }
      throw new Error(msg);
    }
    const body = await response.json();
    const acksById = new Map((body.acks || []).map((ack) => [ack.event_id, ack]));
    const pushedAt = new Date().toISOString();
    let pushed = 0;
    let maxPushedSeq = Number(getState('last_pushed_seq') || 0);

    for (const evt of pending) {
      const ack = acksById.get(evt.event_id);
      if (ack && (ack.status === 'accepted' || ack.status === 'duplicate')) {
        db.prepare(
          `UPDATE server_ves_outbox
           SET status = 'pushed', remote_seq = ?, pushed_at = ?, last_error = NULL
           WHERE event_id = ?`,
        ).run(ack.remote_seq ?? null, pushedAt, evt.event_id);
        pushed += 1;
        if (evt.seq > maxPushedSeq) maxPushedSeq = evt.seq;
      } else if (ack) {
        db.prepare(
          `UPDATE server_ves_outbox
           SET status = 'failed', last_error = ?
           WHERE event_id = ?`,
        ).run(ack.reason || ack.status, evt.event_id);
      }
    }
    setState('last_pushed_seq', maxPushedSeq);

    return {
      pushed,
      duplicates: Number(body.duplicates || 0),
      conflicts: Number(body.conflicts || 0),
      rejected: Number(body.rejected || 0),
      remaining: getStatus().outbox.pending,
    };
  }

  /**
   * Pull remote events from a hub (`GET /api/ops/sync/events`) and ingest them
   * idempotently into `server_ves_inbox`.
   */
  async function pullFromHub({
    targetHubUrl = hubUrl || getState('hub_url'),
    targetHubToken = hubToken,
    afterSeq = Number(getState('last_pulled_seq') || 0),
    limit = 100,
  } = {}) {
    if (!targetHubUrl) {
      throw new Error('No VES sync hub URL configured (pass hubUrl or set STATESET_SYNC_HUB_URL)');
    }
    const endpoint = `${String(targetHubUrl).replace(/\/+$/, '')}/api/ops/sync/events?after=${encodeURIComponent(
      String(afterSeq),
    )}&limit=${encodeURIComponent(String(limit))}&excludeNode=${encodeURIComponent(resolvedNodeId)}`;
    await assertOutboundUrlSafeAtDispatch(endpoint, {
      allowHttpLoopback: true,
      skipDns: fetchImpl !== globalThis.fetch,
    });
    const headers = {};
    if (targetHubToken) headers.authorization = `Bearer ${targetHubToken}`;

    const response = await fetchImpl(endpoint, { method: 'GET', headers, redirect: 'error' });
    if (!response.ok) {
      throw new Error(`Hub pull failed with HTTP ${response.status}`);
    }
    const body = await response.json();
    const events = Array.isArray(body.events) ? body.events : [];
    const ingested = ingestRemoteEvents({ events });
    const maxSeq = events.reduce((max, evt) => Math.max(max, Number(evt.seq || 0)), afterSeq);
    if (maxSeq > afterSeq) {
      setState('last_pulled_seq', maxSeq);
    }
    return {
      pulled: events.length,
      lastPulledSeq: maxSeq,
      ...ingested,
    };
  }

  /**
   * Idempotently replay verified `applied` inbox events into the hub's local
   * `Commerce` engine. Preview-only unless `allowApply: true`. Every event is
   * recorded in `server_ves_replays` so it is applied at most once.
   */
  async function replayInboxToCommerce({ commerce, allowApply = false, limit = 100 } = {}) {
    if (!commerce) {
      throw new TypeError('replayInboxToCommerce requires a commerce instance');
    }
    const maxRows = Math.min(Math.max(Number(limit) || 100, 1), 1000);
    const pending = db
      .prepare(
        `SELECT i.*
         FROM server_ves_inbox i
         LEFT JOIN server_ves_replays r ON r.event_id = i.event_id
         WHERE i.status = 'applied' AND r.event_id IS NULL
         ORDER BY i.seq ASC
         LIMIT ?`,
      )
      .all(maxRows);

    let replayed = 0;
    let skipped = 0;
    let failed = 0;
    const results = [];

    for (const row of pending) {
      const evtProfile = row.hash_algorithm === 'sha384-jcs-v1' ? 'cnsa-2.0' : 'hybrid';
      const expectedHash = digestForProfile(evtProfile, row.payload_json);
      if (expectedHash !== row.payload_hash) {
        failed += 1;
        results.push({
          event_id: row.event_id,
          event_type: row.event_type,
          status: 'failed',
          reason: 'payload_hash_mismatch',
        });
        continue;
      }

      let payload = {};
      try {
        payload = JSON.parse(row.payload_json);
      } catch {
        failed += 1;
        results.push({
          event_id: row.event_id,
          event_type: row.event_type,
          status: 'failed',
          reason: 'invalid_payload_json',
        });
        continue;
      }

      const items = Array.isArray(payload.items) ? payload.items : [];
      const reason = `ves-replay:${row.event_id}`;
      let action = 'audit_only';

      const isSaleDeduct =
        row.event_type === 'pos.checkout' ||
        row.event_type === 'storefront.checkout' ||
        row.event_type === 'commerce.pos.sale_completed' ||
        row.event_type === 'commerce.order.created';
      const isRestockEvent =
        row.event_type === 'pos.refund' ||
        row.event_type === 'transfer.received' ||
        row.event_type === 'commerce.pos.refund_completed' ||
        row.event_type === 'commerce.transfer.received';
      const isPickupEvent =
        row.event_type === 'bopis.pickup.completed' ||
        row.event_type === 'commerce.pos.pickup_completed';
      const pickupOrderId = payload.orderId || payload.order_id;

      if (isSaleDeduct && items.length > 0 && commerce.inventory?.adjust) {
        action = `inventory_deduct:${items.length}_line(s)`;
        if (allowApply) {
          for (const item of items) {
            const sku = item?.sku;
            const qty = Number(item?.qty ?? item?.quantity ?? 0);
            if (sku && qty > 0) {
              await commerce.inventory.adjust(sku, -qty, reason);
            }
          }
        }
      } else if (isRestockEvent && items.length > 0 && commerce.inventory?.adjust) {
        action = `inventory_restock:${items.length}_line(s)`;
        if (allowApply) {
          for (const item of items) {
            const sku = item?.sku;
            const qty = Number(item?.qty ?? item?.quantity ?? 0);
            if (sku && qty > 0) {
              await commerce.inventory.adjust(sku, qty, reason);
            }
          }
        }
      } else if (isPickupEvent && pickupOrderId && commerce.orders?.updateStatus) {
        action = `order_delivered:${pickupOrderId}`;
        if (allowApply) {
          await commerce.orders.updateStatus(pickupOrderId, 'delivered');
        }
      } else {
        skipped += 1;
      }

      if (allowApply) {
        db.prepare(
          `INSERT INTO server_ves_replays (event_id, event_type, status, detail, replayed_at)
           VALUES (?, ?, ?, ?, ?)`,
        ).run(
          row.event_id,
          row.event_type,
          action === 'audit_only' ? 'audit_only' : 'replayed',
          action,
          new Date().toISOString(),
        );
      }
      if (action !== 'audit_only') {
        replayed += 1;
      }
      results.push({
        event_id: row.event_id,
        event_type: row.event_type,
        status: allowApply ? (action === 'audit_only' ? 'audit_only' : 'replayed') : 'preview',
        action,
      });
    }

    return {
      dryRun: !allowApply,
      scanned: pending.length,
      replayed,
      skipped,
      failed,
      results,
    };
  }

  /**
   * Attach automatic capture to a server `EventBus` (supporting both custom
   * `.subscribe(fn)` buses and Node `EventEmitter` buses emitting `'event'`).
   */
  function attachToEventBus(eventBus) {
    if (!eventBus) return () => {};
    const handleEvent = (event) => {
      if (!event || !REPLICATED_SERVER_EVENTS.has(event.type)) return;
      const payload = event.payload || {};
      // POS sales already emit `commerce.pos.sale_completed`; skip the companion
      // `commerce.order.created` (source === 'pos') so a sale is never replicated twice.
      if (event.type === 'commerce.order.created' && payload.source === 'pos') return;
      const parts = String(event.type).split('.');
      const aggregateType = parts[0] === 'commerce' && parts[1] ? parts[1] : parts[0] || 'commerce';
      recordEvent({
        eventType: event.type,
        aggregateType,
        aggregateId:
          payload.orderId ||
          payload.order_id ||
          payload.transferId ||
          payload.transfer_id ||
          payload.shiftId ||
          payload.shift_id ||
          payload.quoteRef ||
          payload.quote_ref ||
          payload.refundId ||
          payload.refund_id ||
          payload.id ||
          String(event.seq || 'global'),
        locationId:
          payload.locationId ||
          payload.location_id ||
          payload.fromLocationId ||
          payload.from_location_id ||
          null,
        payload,
      });
    };
    if (typeof eventBus.subscribe === 'function') {
      return eventBus.subscribe(handleEvent);
    }
    if (typeof eventBus.on === 'function') {
      eventBus.on('event', handleEvent);
      return () => {
        if (typeof eventBus.off === 'function') {
          eventBus.off('event', handleEvent);
        } else if (typeof eventBus.removeListener === 'function') {
          eventBus.removeListener('event', handleEvent);
        }
      };
    }
    return () => {};
  }

  return {
    nodeId: resolvedNodeId,
    storeId,
    securityProfile: effectiveProfile,
    hashAlgorithm,
    recordEvent,
    verifyOutboxChain,
    listOutbox,
    listInbox,
    listConflicts,
    resolveConflict,
    getStatus,
    ingestRemoteEvents,
    pushPending,
    pullFromHub,
    replayInboxToCommerce,
    attachToEventBus,
  };
}
