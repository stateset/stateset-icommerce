/**
 * Cross-Organization B2B ICP/VES Federation Engine (`sha384-jcs-v1`).
 *
 * Enables two independent StateSet iCommerce server nodes (e.g., Buyer Org and
 * Supplier Org) to exchange signed, hash-chained trade envelopes over live HTTP
 * across the full autonomous B2B lifecycle:
 *   po.issued -> po.acknowledged -> asn.shipped -> invoice.issued -> settlement.recorded
 */

import crypto from 'node:crypto';
import { assertOutboundUrlSafeAtDispatch } from './outbound-webhooks.js';

const TRADE_TRANSITIONS = Object.freeze({
  'po.issued': ['po.acknowledged'],
  'po.acknowledged': ['asn.shipped'],
  'asn.shipped': ['invoice.issued'],
  'invoice.issued': ['settlement.recorded'],
  'settlement.recorded': [],
});

function canonicalize(value) {
  if (value === null || typeof value !== 'object') {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(canonicalize).join(',')}]`;
  }
  const keys = Object.keys(value).sort();
  return `{${keys.map((k) => `${JSON.stringify(k)}:${canonicalize(value[k])}`).join(',')}}`;
}

function sha384Hex(input) {
  return crypto.createHash('sha384').update(input).digest('hex');
}

function signEnvelopeHmacSha384(secret, envelopeDigest) {
  return crypto.createHmac('sha384', secret).update(envelopeDigest).digest('hex');
}

function timingSafeEqualHex(a, b) {
  if (typeof a !== 'string' || typeof b !== 'string' || a.length !== b.length) return false;
  return crypto.timingSafeEqual(Buffer.from(a, 'utf8'), Buffer.from(b, 'utf8'));
}

export function createB2bFederationNode({
  db,
  orgId,
  orgName = orgId,
  peers = {},
  securityProfile = 'cnsa-2.0',
}) {
  if (!db) throw new Error('db is required');
  if (!orgId) throw new Error('orgId is required');

  db.exec(`
    CREATE TABLE IF NOT EXISTS b2b_federation_envelopes (
      seq INTEGER PRIMARY KEY AUTOINCREMENT,
      envelope_id TEXT UNIQUE NOT NULL,
      trade_id TEXT NOT NULL,
      event_type TEXT NOT NULL,
      from_org_id TEXT NOT NULL,
      to_org_id TEXT NOT NULL,
      prev_hash TEXT NOT NULL,
      payload_json TEXT NOT NULL,
      envelope_hash TEXT NOT NULL,
      signature_sha384 TEXT NOT NULL,
      hash_algorithm TEXT NOT NULL DEFAULT 'sha384-jcs-v1',
      direction TEXT NOT NULL,
      created_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_b2b_fed_trade ON b2b_federation_envelopes(trade_id, seq);
  `);

  const peerMap = new Map(Object.entries(peers));

  function registerPeer(peerOrgId, { url, sharedSecret }) {
    peerMap.set(peerOrgId, { url, sharedSecret });
  }

  function getThreadEnvelopes(tradeId) {
    return db
      .prepare(
        `SELECT envelope_id, trade_id, event_type, from_org_id, to_org_id, prev_hash,
                payload_json, envelope_hash, signature_sha384, hash_algorithm, direction, created_at
         FROM b2b_federation_envelopes
         WHERE trade_id = ?
         ORDER BY seq ASC`,
      )
      .all(tradeId)
      .map((row) => ({ ...row, payload: JSON.parse(row.payload_json) }));
  }

  function computeEnvelopeHash({
    envelopeId,
    tradeId,
    eventType,
    fromOrgId,
    toOrgId,
    prevHash,
    payload,
    createdAt,
  }) {
    return sha384Hex(
      `stateset.b2b.federation.v1:${canonicalize({
        envelope_id: envelopeId,
        trade_id: tradeId,
        event_type: eventType,
        from_org_id: fromOrgId,
        to_org_id: toOrgId,
        prev_hash: prevHash,
        payload,
        created_at: createdAt,
      })}`,
    );
  }

  function validateTransition(tradeId, eventType, prevHash) {
    const existing = getThreadEnvelopes(tradeId);
    if (existing.length === 0) {
      if (eventType !== 'po.issued') {
        throw new Error(`New trade thread must begin with po.issued (got ${eventType})`);
      }
      if (prevHash !== 'GENESIS') {
        throw new Error(`Initial envelope must use prev_hash GENESIS`);
      }
      return;
    }
    const last = existing[existing.length - 1];
    if (prevHash !== last.envelope_hash) {
      throw new Error(`prev_hash mismatch: expected ${last.envelope_hash}, got ${prevHash}`);
    }
    const allowed = TRADE_TRANSITIONS[last.event_type] || [];
    if (!allowed.includes(eventType)) {
      throw new Error(
        `Invalid B2B trade transition ${last.event_type} -> ${eventType} (allowed: ${allowed.join(', ') || 'none'})`,
      );
    }
  }

  function buildSignedEnvelope({ tradeId, eventType, toOrgId, payload }) {
    const peer = peerMap.get(toOrgId);
    if (!peer) throw new Error(`Unknown peer org: ${toOrgId}`);

    const existing = getThreadEnvelopes(tradeId);
    const prevHash =
      existing.length === 0 ? 'GENESIS' : existing[existing.length - 1].envelope_hash;
    validateTransition(tradeId, eventType, prevHash);

    const envelopeId = crypto.randomUUID();
    const createdAt = new Date().toISOString();
    const envelopeHash = computeEnvelopeHash({
      envelopeId,
      tradeId,
      eventType,
      fromOrgId: orgId,
      toOrgId,
      prevHash,
      payload,
      createdAt,
    });
    const signatureSha384 = signEnvelopeHmacSha384(peer.sharedSecret, envelopeHash);

    return {
      envelope_id: envelopeId,
      trade_id: tradeId,
      event_type: eventType,
      from_org_id: orgId,
      to_org_id: toOrgId,
      prev_hash: prevHash,
      payload,
      envelope_hash: envelopeHash,
      signature_sha384: signatureSha384,
      hash_algorithm: 'sha384-jcs-v1',
      created_at: createdAt,
    };
  }

  function persistOutboundEnvelope(envelope) {
    db.prepare(
      `INSERT INTO b2b_federation_envelopes (
        envelope_id, trade_id, event_type, from_org_id, to_org_id, prev_hash,
        payload_json, envelope_hash, signature_sha384, hash_algorithm, direction, created_at
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'sha384-jcs-v1', 'outbound', ?)`,
    ).run(
      envelope.envelope_id,
      envelope.trade_id,
      envelope.event_type,
      envelope.from_org_id,
      envelope.to_org_id,
      envelope.prev_hash,
      JSON.stringify(envelope.payload),
      envelope.envelope_hash,
      envelope.signature_sha384,
      envelope.created_at,
    );
  }

  function createSignedEnvelope({ tradeId, eventType, toOrgId, payload }) {
    const envelope = buildSignedEnvelope({ tradeId, eventType, toOrgId, payload });
    persistOutboundEnvelope(envelope);
    return envelope;
  }

  function receiveEnvelope(envelope) {
    if (!envelope || typeof envelope !== 'object') {
      return { accepted: false, status: 'rejected', error: 'Invalid envelope payload' };
    }
    if (envelope.to_org_id !== orgId) {
      return {
        accepted: false,
        status: 'rejected',
        error: `Envelope addressed to ${envelope.to_org_id}, not ${orgId}`,
      };
    }

    const peer = peerMap.get(envelope.from_org_id);
    if (!peer) {
      return {
        accepted: false,
        status: 'rejected',
        error: `Unregistered counterparty org: ${envelope.from_org_id}`,
      };
    }

    // Idempotent duplicate check
    const dup = db
      .prepare('SELECT envelope_hash FROM b2b_federation_envelopes WHERE envelope_id = ?')
      .get(envelope.envelope_id);
    if (dup) {
      if (dup.envelope_hash === envelope.envelope_hash) {
        return { accepted: true, status: 'duplicate', envelope_id: envelope.envelope_id };
      }
      return {
        accepted: false,
        status: 'conflict',
        error: 'Conflicting payload for existing envelope_id',
      };
    }

    const recomputedHash = computeEnvelopeHash({
      envelopeId: envelope.envelope_id,
      tradeId: envelope.trade_id,
      eventType: envelope.event_type,
      fromOrgId: envelope.from_org_id,
      toOrgId: envelope.to_org_id,
      prevHash: envelope.prev_hash,
      payload: envelope.payload,
      createdAt: envelope.created_at,
    });
    if (!timingSafeEqualHex(recomputedHash, envelope.envelope_hash)) {
      return { accepted: false, status: 'rejected', error: 'Envelope SHA-384 hash mismatch' };
    }

    const expectedSig = signEnvelopeHmacSha384(peer.sharedSecret, recomputedHash);
    if (!timingSafeEqualHex(expectedSig, envelope.signature_sha384)) {
      return { accepted: false, status: 'rejected', error: 'Invalid HMAC-SHA384 signature' };
    }

    try {
      validateTransition(envelope.trade_id, envelope.event_type, envelope.prev_hash);
    } catch (err) {
      return { accepted: false, status: 'rejected', error: err.message };
    }

    db.prepare(
      `INSERT INTO b2b_federation_envelopes (
        envelope_id, trade_id, event_type, from_org_id, to_org_id, prev_hash,
        payload_json, envelope_hash, signature_sha384, hash_algorithm, direction, created_at
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'sha384-jcs-v1', 'inbound', ?)`,
    ).run(
      envelope.envelope_id,
      envelope.trade_id,
      envelope.event_type,
      envelope.from_org_id,
      envelope.to_org_id,
      envelope.prev_hash,
      JSON.stringify(envelope.payload),
      envelope.envelope_hash,
      envelope.signature_sha384,
      envelope.created_at,
    );

    return {
      accepted: true,
      status: 'accepted',
      envelope_id: envelope.envelope_id,
      trade_id: envelope.trade_id,
      event_type: envelope.event_type,
    };
  }

  async function sendToPeer({ tradeId, eventType, toOrgId, payload }) {
    const peer = peerMap.get(toOrgId);
    if (!peer || !peer.url) {
      throw new Error(`Peer ${toOrgId} has no configured HTTP URL`);
    }
    const targetUrl = `${peer.url.replace(/\/+$/, '')}/api/ops/federation/receive`;
    await assertOutboundUrlSafeAtDispatch(targetUrl, { allowHttpLoopback: true });
    // Sign first without persisting so failed/rejected peer deliveries never poison the local trade chain.
    const envelope = buildSignedEnvelope({ tradeId, eventType, toOrgId, payload });
    const res = await fetch(targetUrl, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      redirect: 'error',
      body: JSON.stringify(envelope),
    });
    const ack = await res.json();
    if (!res.ok || !ack.accepted) {
      throw new Error(`Peer ${toOrgId} rejected ${eventType}: ${ack.error || res.status}`);
    }
    persistOutboundEnvelope(envelope);
    return { envelope, ack };
  }

  function verifyThread(tradeId) {
    const envelopes = getThreadEnvelopes(tradeId);
    const errors = [];
    let expectedPrev = 'GENESIS';
    for (const env of envelopes) {
      if (env.prev_hash !== expectedPrev) {
        errors.push(
          `Chain break at ${env.envelope_id}: expected prev ${expectedPrev}, got ${env.prev_hash}`,
        );
      }
      const recomputed = computeEnvelopeHash({
        envelopeId: env.envelope_id,
        tradeId: env.trade_id,
        eventType: env.event_type,
        fromOrgId: env.from_org_id,
        toOrgId: env.to_org_id,
        prevHash: env.prev_hash,
        payload: env.payload,
        createdAt: env.created_at,
      });
      if (recomputed !== env.envelope_hash) {
        errors.push(`Digest mismatch at ${env.envelope_id}`);
      }
      expectedPrev = env.envelope_hash;
    }
    const lastStage = envelopes.length ? envelopes[envelopes.length - 1].event_type : null;
    return {
      valid: errors.length === 0,
      trade_id: tradeId,
      org_id: orgId,
      org_name: orgName,
      security_profile: securityProfile,
      hash_algorithm: 'sha384-jcs-v1',
      envelopes: envelopes.length,
      stage: lastStage,
      settled: lastStage === 'settlement.recorded',
      head_hash: envelopes.length ? envelopes[envelopes.length - 1].envelope_hash : null,
      errors,
    };
  }

  return {
    orgId,
    orgName,
    securityProfile,
    registerPeer,
    createSignedEnvelope,
    receiveEnvelope,
    sendToPeer,
    getThreadEnvelopes,
    verifyThread,
  };
}

export async function handleFederationRoutes(req, res, pathname, method, ctx) {
  const { federation, readJsonBody, sendJson, checkCommerceWriteGuards } = ctx;
  if (!federation) return false;

  if (method === 'POST' && pathname === '/api/ops/federation/receive') {
    const body = await readJsonBody(req);
    const result = federation.receiveEnvelope(body);
    sendJson(res, result.accepted ? 200 : 400, result);
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/federation/send') {
    if (typeof checkCommerceWriteGuards === 'function' && !checkCommerceWriteGuards(res)) {
      return true;
    }
    const body = await readJsonBody(req);
    const result = await federation.sendToPeer(body);
    sendJson(res, 200, result);
    return true;
  }

  if (method === 'GET' && pathname.startsWith('/api/ops/federation/verify')) {
    const url = new URL(req.url, 'http://127.0.0.1');
    const tradeId = url.searchParams.get('tradeId');
    if (!tradeId) {
      sendJson(res, 400, { error: 'tradeId query parameter required' });
      return true;
    }
    sendJson(res, 200, federation.verifyThread(tradeId));
    return true;
  }

  return false;
}
