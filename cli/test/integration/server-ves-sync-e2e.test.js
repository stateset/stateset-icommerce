import { describe, it, after } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';

import { openSqliteDatabase } from '../../src/server/sqlite.js';
import { createServerVesSync } from '../../src/server/ves-sync.js';
import { handleOpsRoutes } from '../../src/server/routes/ops.js';

function createNodeHttpServer({ nodeId, storeId, token, commerce }) {
  const db = openSqliteDatabase(':memory:');
  const vesSync = createServerVesSync({
    db,
    nodeId,
    storeId,
    securityProfile: 'cnsa-2.0',
  });
  const subscribers = new Set();
  const eventBus = {
    subscribe: (fn) => {
      subscribers.add(fn);
      return () => subscribers.delete(fn);
    },
    publish: (type, payload) => {
      const evt = { type, payload, seq: Date.now() };
      for (const fn of subscribers) fn(evt);
    },
    listConnectedClients: () => [],
  };
  vesSync.attachToEventBus(eventBus);

  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const rawBody = Buffer.concat(chunks).toString('utf8');

    const ctx = {
      vesSync,
      commerce,
      allowApply: true,
      kernel: null,
      toolProfile: 'core',
      mcpNodeHandler: () => {},
      meta: { serverName: nodeId, version: '2.9.0', startedAt: new Date().toISOString() },
      store: {
        checkIntegrity: () => ({ ok: true, detail: 'ok' }),
        listPrincipals: () => [{ id: 'op-1' }],
        listWebhookSources: () => [],
        listOutboundWebhooks: () => [],
        listSchedules: () => [],
        listLoops: () => [],
        listApprovals: () => [],
        listBackups: () => [],
        getOperatorPolicy: () => ({ maintenanceMode: false }),
      },
      listHotBackups: () => [],
      backupIntervalMs: 0,
      backupRetainCount: 0,
      pushDispatcher: { getStatus: () => ({ configured: false, stats: {} }) },
      emailService: null,
      eventBus,
      requireAuth: (r, response) => {
        const authHeader = r.headers.authorization || '';
        if (token && authHeader !== `Bearer ${token}`) {
          response.writeHead(401, { 'content-type': 'application/json' });
          response.end(JSON.stringify({ error: 'Unauthorized' }));
          return null;
        }
        return { principal: { id: 'op-1', name: 'Operator', role: 'operator' } };
      },
      readJsonBody: async () => (rawBody ? JSON.parse(rawBody) : {}),
      sendJson: (response, status, payload) => {
        response.writeHead(status, { 'content-type': 'application/json' });
        response.end(JSON.stringify(payload));
      },
      parseIntParam: (val, def) => (val ? Number(val) : def),
      safeCommerceList: async (fn) => {
        try {
          return (await fn()) || [];
        } catch {
          return [];
        }
      },
    };

    const handled = await handleOpsRoutes(req, res, url.pathname, req.method, url, ctx);
    if (!handled) {
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'Not found' }));
    }
  });

  return { db, vesSync, eventBus, server };
}

async function listen(server) {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  return `http://127.0.0.1:${port}`;
}

async function jsonPost(baseUrl, path, token, body = {}) {
  const res = await fetch(`${baseUrl}${path}`, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      authorization: `Bearer ${token}`,
    },
    body: JSON.stringify(body),
  });
  return { status: res.status, body: await res.json() };
}

async function jsonGet(baseUrl, path, token) {
  const res = await fetch(`${baseUrl}${path}`, {
    headers: { authorization: `Bearer ${token}` },
  });
  return { status: res.status, body: await res.json() };
}

describe('Live two-node multi-store POS edge-to-hub VES sync E2E (CNSA 2.0)', () => {
  const cleanups = [];

  after(async () => {
    for (const fn of cleanups) await fn();
  });

  it('syncs offline POS events over live HTTP, replays idempotently into hub Commerce, resolves conflicts, and passes doctor', async () => {
    const token = 'test-sync-bearer-token';
    const hubAdjustments = [];
    const hubOrderStatuses = [];
    const hubCommerce = {
      inventory: {
        list: async () => [],
        adjust: async (sku, qty, reason) => hubAdjustments.push({ sku, qty, reason }),
      },
      orders: {
        list: async () => [],
        updateStatus: async (orderId, status) => hubOrderStatuses.push({ orderId, status }),
      },
      returns: {
        listPending: async () => [],
      },
    };

    const edge = createNodeHttpServer({
      nodeId: 'pos-nyc-soho',
      storeId: 'store:nyc-soho',
      token,
      commerce: hubCommerce,
    });
    const hub = createNodeHttpServer({
      nodeId: 'hub-hq',
      storeId: 'store:hq',
      token,
      commerce: hubCommerce,
    });

    const edgeUrl = await listen(edge.server);
    const hubUrl = await listen(hub.server);
    cleanups.push(
      () =>
        new Promise((r) => {
          edge.server.closeAllConnections?.();
          edge.server.close(r);
        }),
      () =>
        new Promise((r) => {
          hub.server.closeAllConnections?.();
          hub.server.close(r);
        }),
      () => edge.db.close(),
      () => hub.db.close(),
    );

    // 1. Offline POS events on Edge are automatically captured via EventBus into SHA-384 VES outbox.
    edge.eventBus.publish('pos.checkout', {
      orderId: 'ord-pos-101',
      items: [
        { sku: 'TEE-BLK-M', qty: 2 },
        { sku: 'CAP-NVY-OS', qty: 1 },
      ],
    });
    edge.eventBus.publish('bopis.pickup.completed', {
      orderId: 'ord-bopis-202',
    });

    // 2. Verify Edge outbox hash chain over HTTP.
    const verifyRes = await jsonPost(edgeUrl, '/api/ops/sync/verify', token);
    assert.equal(verifyRes.status, 200);
    assert.equal(verifyRes.body.verification.valid, true);
    assert.equal(verifyRes.body.verification.entries, 2);
    assert.equal(verifyRes.body.verification.hash_algorithm, 'sha384-jcs-v1');

    // 3. Push Edge -> Hub over real HTTP.
    const pushRes = await jsonPost(edgeUrl, '/api/ops/sync/push', token, {
      hubUrl,
      hubToken: token,
      dryRun: false,
    });
    assert.equal(pushRes.status, 200);
    assert.equal(pushRes.body.pushed, 2);
    assert.equal(pushRes.body.remaining, 0);
    assert.equal(pushRes.body.conflicts, 0);
    assert.equal(pushRes.body.rejected, 0);

    // 4. Verify Hub inbox & Edge outbox status over HTTP.
    const edgeStatus = await jsonGet(edgeUrl, '/api/ops/sync/status', token);
    assert.equal(edgeStatus.body.sync.outbox.pending, 0);
    assert.equal(edgeStatus.body.sync.outbox.pushed, 2);

    const hubStatus = await jsonGet(hubUrl, '/api/ops/sync/status', token);
    assert.equal(hubStatus.body.sync.inbox.applied, 2);

    // 5. Replay Hub inbox into Hub Commerce: preview first, then apply once, then prove idempotency.
    const previewReplay = await jsonPost(hubUrl, '/api/ops/sync/replay', token, { dryRun: true });
    assert.equal(previewReplay.status, 200);
    assert.equal(previewReplay.body.dryRun, true);
    assert.equal(previewReplay.body.replayed, 2);
    assert.equal(hubAdjustments.length, 0);

    const applyReplay = await jsonPost(hubUrl, '/api/ops/sync/replay', token, { dryRun: false });
    assert.equal(applyReplay.status, 200);
    assert.equal(applyReplay.body.dryRun, false);
    assert.equal(applyReplay.body.replayed, 2);
    assert.equal(hubAdjustments.length, 2);
    assert.equal(hubAdjustments[0].sku, 'TEE-BLK-M');
    assert.equal(hubAdjustments[0].qty, -2);
    assert.equal(hubAdjustments[1].sku, 'CAP-NVY-OS');
    assert.equal(hubAdjustments[1].qty, -1);
    assert.deepEqual(hubOrderStatuses, [{ orderId: 'ord-bopis-202', status: 'delivered' }]);

    const secondReplay = await jsonPost(hubUrl, '/api/ops/sync/replay', token, { dryRun: false });
    assert.equal(secondReplay.body.scanned, 0);
    assert.equal(hubAdjustments.length, 2);

    // 6. Trigger a conflict on Hub and resolve it over HTTP.
    const [firstEdgeEvent] = edge.vesSync.listOutbox({ limit: 1 });
    const divergent = edge.vesSync.recordEvent({
      eventType: 'pos.checkout',
      aggregateType: 'order',
      aggregateId: 'ord-pos-101',
      payload: { items: [{ sku: 'TEE-BLK-M', qty: 99 }] },
    });
    const conflictIngest = await jsonPost(hubUrl, '/api/ops/sync/ingest', token, {
      events: [{ ...divergent, event_id: firstEdgeEvent.event_id }],
      sourceNodeId: 'pos-nyc-soho',
    });
    assert.equal(conflictIngest.body.conflicts, 1);

    const conflictsList = await jsonGet(hubUrl, '/api/ops/sync/conflicts', token);
    assert.equal(conflictsList.body.count, 1);

    const resolveRes = await jsonPost(hubUrl, '/api/ops/sync/conflicts/resolve', token, {
      eventId: firstEdgeEvent.event_id,
      resolution: 'keep_local',
    });
    assert.equal(resolveRes.status, 200);
    assert.equal(resolveRes.body.newStatus, 'kept_local');

    // 7. Hub /api/server/doctor reports healthy VES sync + CNSA 2.0 strict posture.
    const doctorRes = await jsonGet(hubUrl, '/api/server/doctor', token);
    assert.equal(doctorRes.status, 200);
    const vesCheck = doctorRes.body.checks.find((c) => c.id === 'ves_sync');
    const cnsaCheck = doctorRes.body.checks.find((c) => c.id === 'cnsa2_posture');
    assert.equal(vesCheck?.status, 'pass');
    assert.match(vesCheck?.detail, /sha384-jcs-v1/);
    assert.equal(cnsaCheck?.status, 'pass');
    assert.match(cnsaCheck?.detail, /CNSA 2\.0 strict mode active/);
  });
});
