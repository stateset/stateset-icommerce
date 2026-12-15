import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { openSqliteDatabase as openSqlite } from '../../src/server/sqlite.js';
import { createServerVesSync } from '../../src/server/ves-sync.js';
import { handleOpsRoutes } from '../../src/server/routes/ops.js';

describe('server VES multi-store & offline POS sync', () => {
  it('records canonical hash-chained outbox events and detects tampering', () => {
    const db = openSqlite(':memory:');
    const sync = createServerVesSync({
      db,
      nodeId: 'pos-nyc-1',
      storeId: 'store:nyc',
      securityProfile: 'cnsa-2.0',
    });

    const e1 = sync.recordEvent({
      eventType: 'pos.checkout',
      aggregateType: 'order',
      aggregateId: 'ord-1',
      locationId: 'loc-soho',
      payload: { total: '49.99', currency: 'USD', items: [{ sku: 'SKU-1', qty: 1 }] },
    });
    const e2 = sync.recordEvent({
      eventType: 'pos.shift.closed',
      aggregateType: 'shift',
      aggregateId: 'shift-1',
      locationId: 'loc-soho',
      payload: { expectedCash: '49.99', countedCash: '49.99', variance: '0.00' },
    });

    assert.equal(e1.hash_algorithm, 'sha384-jcs-v1');
    assert.equal(e1.payload_hash.length, 96);
    assert.equal(e2.prev_hash, e1.chain_hash);
    assert.equal(sync.verifyOutboxChain().valid, true);
    assert.equal(sync.getStatus().outbox.pending, 2);

    // Tamper with stored payload_json and verify chain fails closed.
    db.prepare('UPDATE server_ves_outbox SET payload_json = ? WHERE seq = ?').run(
      '{"total":"0.01"}',
      e1.seq,
    );
    const broken = sync.verifyOutboxChain();
    assert.equal(broken.valid, false);
    assert.equal(broken.failures.length, 1);
    assert.match(broken.failures[0].reason, /payload_hash/);
  });

  it('pushes pending events from an edge store to a hub, deduplicates replays, and flags conflicts', async () => {
    const edgeDb = openSqlite(':memory:');
    const hubDb = openSqlite(':memory:');

    const hub = createServerVesSync({
      db: hubDb,
      nodeId: 'hub-central',
      storeId: 'store:hq',
      securityProfile: 'cnsa-2.0',
    });

    // Mock fetch routing directly to the hub sync instance.
    const mockFetch = async (url, init = {}) => {
      const parsed = new URL(url);
      if (init.method === 'POST' && parsed.pathname === '/api/ops/sync/ingest') {
        const body = JSON.parse(init.body);
        const result = hub.ingestRemoteEvents({
          events: body.events,
          sourceNodeId: body.sourceNodeId,
        });
        return { ok: true, status: 200, json: async () => result };
      }
      if (init.method === 'GET' && parsed.pathname === '/api/ops/sync/events') {
        const afterSeq = Number(parsed.searchParams.get('after') || 0);
        const excludeNodeId = parsed.searchParams.get('excludeNode') || null;
        return {
          ok: true,
          status: 200,
          json: async () => ({ events: hub.listOutbox({ afterSeq, excludeNodeId }) }),
        };
      }
      return { ok: false, status: 404, json: async () => ({ error: 'not found' }) };
    };

    const edge = createServerVesSync({
      db: edgeDb,
      nodeId: 'pos-sf-1',
      storeId: 'store:sf',
      securityProfile: 'cnsa-2.0',
      hubUrl: 'https://hub.example.test',
      hubToken: 'secret-token',
      fetchImpl: mockFetch,
    });

    edge.recordEvent({
      eventType: 'transfer.created',
      aggregateType: 'transfer',
      aggregateId: 'tr-101',
      locationId: 'loc-sf',
      payload: { sku: 'SKU-9', qty: '5', toLocation: 'loc-nyc' },
    });

    // Dry run previews without pushing.
    const preview = await edge.pushPending({ dryRun: true });
    assert.equal(preview.dryRun, true);
    assert.equal(preview.pendingCount, 1);
    assert.equal(hub.getStatus().inbox.total, 0);

    // Real push marks edge event pushed and applies on hub inbox.
    const pushed = await edge.pushPending();
    assert.equal(pushed.pushed, 1);
    assert.equal(pushed.remaining, 0);
    assert.equal(hub.getStatus().inbox.applied, 1);

    // Hub records its own event and edge pulls it down idempotently.
    hub.recordEvent({
      eventType: 'transfer.received',
      aggregateType: 'transfer',
      aggregateId: 'tr-101',
      locationId: 'loc-nyc',
      payload: { sku: 'SKU-9', qty: '5' },
    });
    const pulled = await edge.pullFromHub();
    assert.equal(pulled.pulled, 1);
    assert.equal(pulled.accepted, 1);
    assert.equal(edge.getStatus().inbox.applied, 1);

    // Re-ingesting same event_id with identical payload is a duplicate; altered payload is a conflict.
    const [hubEvt] = hub.listOutbox();
    const dup = edge.ingestRemoteEvents({ events: [hubEvt] });
    assert.equal(dup.duplicates, 1);
    assert.equal(dup.conflicts, 0);

    const conflictingPayload = '{"qty":"99","sku":"SKU-9"}';
    const conflictEvt = {
      ...hubEvt,
      payload_json: conflictingPayload,
      payload_hash: (await import('node:crypto'))
        .createHash('sha384')
        .update(conflictingPayload)
        .digest('hex'),
    };
    const conflict = edge.ingestRemoteEvents({ events: [conflictEvt] });
    assert.equal(conflict.conflicts, 1);
    assert.equal(edge.getStatus().inbox.conflicts, 1);
  });

  it('exposes /api/ops/sync/* routes via handleOpsRoutes', async () => {
    const db = openSqlite(':memory:');
    const vesSync = createServerVesSync({ db, nodeId: 'node-http-1', storeId: 'store:http' });
    vesSync.recordEvent({
      eventType: 'bopis.pickup.completed',
      aggregateType: 'order',
      aggregateId: 'ord-77',
      payload: { code: 'PK-123456' },
    });

    const invoke = async (method, pathname, body = null) => {
      let captured = null;
      const ctx = {
        vesSync,
        allowApply: true,
        requireAuth: () => ({ principal: { id: 'op-1', role: 'operator' } }),
        readJsonBody: async () => body,
        sendJson: (_res, status, payload) => {
          captured = { status, payload };
        },
        parseIntParam: (val, def) => (val ? Number(val) : def),
      };
      const handled = await handleOpsRoutes(
        {},
        {},
        pathname,
        method,
        new URL(`http://localhost${pathname}`),
        ctx,
      );
      assert.equal(handled, true);
      return captured;
    };

    const status = await invoke('GET', '/api/ops/sync/status');
    assert.equal(status.status, 200);
    assert.equal(status.payload.sync.outbox.pending, 1);

    const verified = await invoke('POST', '/api/ops/sync/verify');
    assert.equal(verified.status, 200);
    assert.equal(verified.payload.verification.valid, true);

    const events = await invoke('GET', '/api/ops/sync/events');
    assert.equal(events.status, 200);
    assert.equal(events.payload.events.length, 1);

    const dryPush = await invoke('POST', '/api/ops/sync/push', { dryRun: true });
    assert.equal(dryPush.status, 200);
    assert.equal(dryPush.payload.dryRun, true);
    assert.equal(dryPush.payload.pendingCount, 1);

    // Seed a remote event and then a divergent payload for the same event_id to trigger a conflict.
    const remoteDb = openSqlite(':memory:');
    const remoteSync = createServerVesSync({
      db: remoteDb,
      nodeId: 'pos-remote',
      storeId: 'store:remote',
    });
    const remoteEvt = remoteSync.recordEvent({
      eventType: 'bopis.pickup.completed',
      aggregateType: 'order',
      aggregateId: 'ord-77',
      payload: { code: 'PK-999999' },
    });
    const firstIngest = await invoke('POST', '/api/ops/sync/ingest', {
      events: [remoteEvt],
      sourceNodeId: 'pos-remote',
    });
    assert.equal(firstIngest.status, 200);
    assert.equal(firstIngest.payload.accepted, 1);

    const divergentEvt = remoteSync.recordEvent({
      eventType: 'bopis.pickup.completed',
      aggregateType: 'order',
      aggregateId: 'ord-77',
      payload: { code: 'PK-DIVERGENT' },
    });
    const ingested = await invoke('POST', '/api/ops/sync/ingest', {
      events: [{ ...divergentEvt, event_id: remoteEvt.event_id }],
      sourceNodeId: 'pos-remote',
    });
    assert.equal(ingested.status, 200);
    assert.equal(ingested.payload.conflicts, 1);

    const conflictsRes = await invoke('GET', '/api/ops/sync/conflicts');
    assert.equal(conflictsRes.status, 200);
    assert.equal(conflictsRes.payload.count, 1);
    assert.equal(conflictsRes.payload.conflicts[0].event_id, remoteEvt.event_id);

    let publishedEvent = null;
    const resolveRes = await (async () => {
      let captured = null;
      const ctx = {
        vesSync,
        allowApply: true,
        eventBus: {
          publish: (type, payload) => {
            publishedEvent = { type, payload };
          },
        },
        requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
        readJsonBody: async () => ({
          eventId: remoteEvt.event_id,
          resolution: 'keep_local',
          note: 'local pickup verified',
        }),
        sendJson: (_res, status, payload) => {
          captured = { status, payload };
        },
        parseIntParam: (val, def) => (val ? Number(val) : def),
      };
      await handleOpsRoutes(
        {},
        {},
        '/api/ops/sync/conflicts/resolve',
        'POST',
        new URL('http://localhost/api/ops/sync/conflicts/resolve'),
        ctx,
      );
      return captured;
    })();
    assert.equal(resolveRes.status, 200);
    assert.equal(resolveRes.payload.resolved, true);
    assert.equal(resolveRes.payload.newStatus, 'kept_local');
    assert.equal(publishedEvent?.type, 'sync.conflict.resolved');

    const afterConflicts = await invoke('GET', '/api/ops/sync/conflicts');
    assert.equal(afterConflicts.payload.count, 0);
    assert.equal(vesSync.getStatus().inbox.resolved, 1);
  });

  it('reports ves_sync and cnsa2_posture checks in /api/server/doctor', async () => {
    const db = openSqlite(':memory:');
    const vesSync = createServerVesSync({
      db,
      nodeId: 'pos-doc-1',
      storeId: 'store:doc',
      securityProfile: 'cnsa-2.0',
    });
    vesSync.recordEvent({
      eventType: 'pos.checkout',
      aggregateType: 'order',
      aggregateId: 'ord-doc-1',
      payload: { total: '20.00' },
    });

    const invokeDoctor = async () => {
      let captured = null;
      const ctx = {
        vesSync,
        allowApply: false,
        kernel: null,
        toolProfile: 'core',
        mcpNodeHandler: () => {},
        meta: { serverName: 'Doctor Test', version: '2.5.0', startedAt: new Date().toISOString() },
        store: {
          checkIntegrity: () => ({ ok: true, detail: 'ok' }),
          listPrincipals: () => [{ id: 'p-1' }],
          listWebhookSources: () => [],
          listOutboundWebhooks: () => [],
          listSchedules: () => [],
          listLoops: () => [],
          listApprovals: () => [],
          listBackups: () => [],
          getPolicy: () => ({ maintenanceMode: false }),
          getOperatorPolicy: () => ({ maintenanceMode: false }),
        },
        listHotBackups: () => [],
        backupIntervalMs: 0,
        backupRetainCount: 0,
        eventBus: { listConnectedClients: () => [] },
        pushDispatcher: { getStatus: () => ({ configured: false, stats: {} }) },
        pushRelay: null,
        emailService: null,
        commerce: null,
        requireAuth: () => ({ principal: { id: 'op-1', name: 'Operator', role: 'operator' } }),
        sendJson: (_res, status, payload) => {
          captured = { status, payload };
        },
      };
      await handleOpsRoutes(
        {},
        {},
        '/api/server/doctor',
        'GET',
        new URL('http://localhost/api/server/doctor'),
        ctx,
      );
      return captured;
    };

    const healthy = await invokeDoctor();
    assert.equal(healthy.status, 200);
    const vesCheck = healthy.payload.checks.find((c) => c.id === 'ves_sync');
    const cnsaCheck = healthy.payload.checks.find((c) => c.id === 'cnsa2_posture');
    assert.equal(vesCheck?.status, 'pass');
    assert.match(vesCheck?.detail, /sha384-jcs-v1/);
    assert.equal(cnsaCheck?.status, 'pass');
    assert.match(cnsaCheck?.detail, /CNSA 2\.0 strict mode active/);

    // Tamper with outbox row and verify /api/server/doctor flags ves_sync as fail.
    db.prepare('UPDATE server_ves_outbox SET payload_json = ?').run('{"total":"0.00"}');
    const tampered = await invokeDoctor();
    const tamperedCheck = tampered.payload.checks.find((c) => c.id === 'ves_sync');
    assert.equal(tamperedCheck?.status, 'fail');
    assert.match(tamperedCheck?.detail, /INVALID/);
  });

  it('replays verified inbox events idempotently into hub Commerce with preview-first semantics', async () => {
    const edgeDb = openSqlite(':memory:');
    const hubDb = openSqlite(':memory:');
    const edge = createServerVesSync({ db: edgeDb, nodeId: 'pos-1', storeId: 'store:edge' });
    const hub = createServerVesSync({ db: hubDb, nodeId: 'hub-1', storeId: 'store:hub' });

    const sale = edge.recordEvent({
      eventType: 'pos.checkout',
      aggregateType: 'order',
      aggregateId: 'ord-pos-1',
      payload: { items: [{ sku: 'SKU-1', qty: 3 }] },
    });
    const pickup = edge.recordEvent({
      eventType: 'bopis.pickup.completed',
      aggregateType: 'order',
      aggregateId: 'ord-bopis-1',
      payload: { orderId: 'ord-bopis-1' },
    });

    hub.ingestRemoteEvents({ events: [sale, pickup], sourceNodeId: 'pos-1' });

    const adjustments = [];
    const statusUpdates = [];
    const mockCommerce = {
      inventory: {
        adjust: async (sku, qty, reason) => adjustments.push({ sku, qty, reason }),
      },
      orders: {
        updateStatus: async (orderId, status) => statusUpdates.push({ orderId, status }),
      },
    };

    // Preview mode must not mutate Commerce or mark events replayed.
    const preview = await hub.replayInboxToCommerce({ commerce: mockCommerce, allowApply: false });
    assert.equal(preview.dryRun, true);
    assert.equal(preview.scanned, 2);
    assert.equal(preview.replayed, 2);
    assert.equal(adjustments.length, 0);
    assert.equal(statusUpdates.length, 0);

    // Apply mode replays once and records idempotency.
    const applied = await hub.replayInboxToCommerce({ commerce: mockCommerce, allowApply: true });
    assert.equal(applied.dryRun, false);
    assert.equal(applied.replayed, 2);
    assert.deepEqual(adjustments, [
      { sku: 'SKU-1', qty: -3, reason: `ves-replay:${sale.event_id}` },
    ]);
    assert.deepEqual(statusUpdates, [{ orderId: 'ord-bopis-1', status: 'delivered' }]);

    // Second apply is a strict no-op (zero double-application).
    const second = await hub.replayInboxToCommerce({ commerce: mockCommerce, allowApply: true });
    assert.equal(second.scanned, 0);
    assert.equal(second.replayed, 0);
    assert.equal(adjustments.length, 1);
  });
});
