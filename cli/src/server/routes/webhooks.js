/**
 * Modular Routes: Inbound Verified HMAC Webhooks (`/api/webhooks/:source`,
 * `/api/server/webhooks*`) and Signed Outbound Webhooks (`/api/server/outbound-webhooks*`).
 */

import {
  extractInboundWebhookEventId,
  reconcileInboundWebhookEvent,
  verifyInboundWebhookSignature,
} from '../inbound-webhooks.js';
import { validateOutboundWebhookUrl } from '../outbound-webhooks.js';

export async function handleWebhookRoutes(req, res, pathname, method, ctx) {
  const {
    store,
    commerce,
    eventBus,
    loopRunner,
    outboundWebhooks,
    allowApply,
    requireAuth,
    readRawBody,
    readJsonBody,
    sendJson,
    incrementDuplicateWebhooks,
  } = ctx;

  const inboundWebhookMatch = pathname.match(/^\/api\/webhooks\/([^/]+)$/);
  if (method === 'POST' && inboundWebhookMatch) {
    const sourceName = decodeURIComponent(inboundWebhookMatch[1]).toLowerCase();
    const sourceCfg = store.getWebhookSource(sourceName);
    if (!sourceCfg || !sourceCfg.enabled) {
      sendJson(res, 404, { error: `Unknown or disabled webhook source: ${sourceName}` });
      return true;
    }
    const rawBuf = await readRawBody(req);
    const sigResult = verifyInboundWebhookSignature(rawBuf, req.headers, sourceCfg.secret);
    if (!sigResult.ok) {
      sendJson(res, 401, {
        error:
          sigResult.reason === 'timestamp_expired'
            ? 'Webhook signature timestamp expired.'
            : 'Invalid webhook signature.',
        reason: sigResult.reason,
      });
      return true;
    }
    let payload = {};
    try {
      payload = rawBuf.length > 0 ? JSON.parse(rawBuf.toString('utf8')) : {};
    } catch {
      sendJson(res, 400, { error: 'Webhook body must be valid JSON.' });
      return true;
    }
    const eventType = String(
      req.headers['x-stateset-event'] ||
        req.headers['x-shopify-topic'] ||
        payload?.type ||
        payload?.event ||
        'webhook',
    );
    const externalEventId = extractInboundWebhookEventId(req.headers, payload);
    const recorded = store.recordWebhookEvent({
      source: sourceName,
      eventType,
      externalEventId,
      verified: true,
      payload,
    });

    if (recorded.duplicate) {
      incrementDuplicateWebhooks();
      sendJson(res, 200, {
        success: true,
        duplicate: true,
        id: recorded.id,
        source: sourceName,
        event_type: recorded.event_type,
        external_event_id: recorded.external_event_id,
        reconciliation: recorded.reconciliation,
      });
      return true;
    }

    let reconciliation = null;
    if (sourceCfg.reconcile) {
      reconciliation = await reconcileInboundWebhookEvent({
        source: sourceName,
        eventType,
        webhookEventId: recorded.id,
        payload,
        commerce,
        store,
        eventBus,
        allowApply,
      });
      store.updateWebhookEventReconciliation(recorded.id, reconciliation);
    }

    let triggeredLoopId = null;
    if (sourceCfg.autoTask) {
      const renderedTask = sourceCfg.autoTask
        .replace(/\{\{source\}\}/g, sourceName)
        .replace(/\{\{event_type\}\}/g, eventType)
        .replace(/\{\{event_id\}\}/g, recorded.id);
      const createdLoop = store.createLoop({
        task: renderedTask,
        idempotencyKey: `webhook:${recorded.id}`,
      });
      if (!createdLoop.conflict && createdLoop.loop?.loop_id) {
        triggeredLoopId = createdLoop.loop.loop_id;
        eventBus.publish(
          'loop.started',
          {
            loop_id: triggeredLoopId,
            task: renderedTask,
            source: `webhook:${sourceName}`,
            webhook_event_id: recorded.id,
          },
          { sessionId: triggeredLoopId },
        );
        loopRunner.dispatchLoop(triggeredLoopId);
      }
    }

    eventBus.publish(`commerce.webhook.${sourceName}`, {
      webhook_event_id: recorded.id,
      external_event_id: recorded.external_event_id,
      source: sourceName,
      event_type: eventType,
      triggered_loop_id: triggeredLoopId,
      reconciliation,
    });
    sendJson(res, 200, {
      success: true,
      duplicate: false,
      id: recorded.id,
      source: sourceName,
      event_type: eventType,
      external_event_id: recorded.external_event_id,
      triggered_loop_id: triggeredLoopId,
      reconciliation,
    });
    return true;
  }

  if (pathname === '/api/server/webhooks') {
    if (method === 'GET') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
      sendJson(res, 200, {
        sources: store.listWebhookSources(),
        recentEvents: store.listWebhookEvents({ limit: 25 }),
      });
      return true;
    }
    if (method === 'POST') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const body = await readJsonBody(req);
      if (!body.source) {
        sendJson(res, 400, { error: 'source is required' });
        return true;
      }
      const created = store.upsertWebhookSource({
        source: body.source,
        secret: body.secret || null,
        description: body.description || null,
        autoTask:
          typeof body.autoTask === 'string'
            ? body.autoTask
            : typeof body.auto_task === 'string'
              ? body.auto_task
              : null,
        reconcile: body.reconcile !== undefined ? Boolean(body.reconcile) : null,
        enabled: body.enabled !== false,
      });
      sendJson(res, 201, { success: true, webhook: created });
      return true;
    }
  }

  const webhookDeleteMatch = pathname.match(/^\/api\/server\/webhooks\/([^/]+)$/);
  if (method === 'DELETE' && webhookDeleteMatch) {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const src = decodeURIComponent(webhookDeleteMatch[1]);
    if (!store.deleteWebhookSource(src)) {
      sendJson(res, 404, { error: 'Webhook source not found.' });
      return true;
    }
    sendJson(res, 200, { success: true, source: src });
    return true;
  }

  if (pathname === '/api/server/outbound-webhooks') {
    if (method === 'GET') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
      sendJson(res, 200, {
        webhooks: store.listOutboundWebhooks(),
        recentDeliveries: store.listOutboundDeliveries({ limit: 50 }),
      });
      return true;
    }
    if (method === 'POST') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const body = await readJsonBody(req);
      const validated = validateOutboundWebhookUrl(body.url);
      if (!validated.ok) {
        sendJson(res, 400, { error: validated.error });
        return true;
      }
      const events = Array.isArray(body.events)
        ? body.events.map((e) => String(e).trim()).filter(Boolean)
        : typeof body.events === 'string'
          ? body.events
              .split(',')
              .map((e) => e.trim())
              .filter(Boolean)
          : ['commerce.*', 'escalation.*'];
      const created = store.createOutboundWebhook({
        name: body.name || new URL(validated.url).hostname,
        url: validated.url,
        secret: typeof body.secret === 'string' ? body.secret : null,
        events: events.length > 0 ? events : ['*'],
        enabled: body.enabled !== false,
      });
      sendJson(res, 201, { success: true, webhook: created });
      return true;
    }
  }

  const outboundTestMatch = pathname.match(/^\/api\/server\/outbound-webhooks\/([^/]+)\/test$/);
  if (method === 'POST' && outboundTestMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const id = decodeURIComponent(outboundTestMatch[1]);
    const target = store.getOutboundWebhook(id);
    if (!target) {
      sendJson(res, 404, { error: 'Outbound webhook not found.' });
      return true;
    }
    const delivery = await outboundWebhooks.deliverToTarget(target, {
      type: 'server.webhook.test',
      seq: store.getLastEventSeq(),
      timestamp: new Date().toISOString(),
      payload: {
        webhook_id: target.id,
        triggered_by: auth.principal.name,
      },
    });
    sendJson(res, 200, { success: delivery.ok, delivery });
    return true;
  }

  const outboundReplayMatch = pathname.match(
    /^\/api\/server\/outbound-webhooks\/deliveries\/([^/]+)\/replay$/,
  );
  if (method === 'POST' && outboundReplayMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const deliveryId = decodeURIComponent(outboundReplayMatch[1]);
    const replayed = await outboundWebhooks.replayDelivery(deliveryId);
    if (replayed.notFound) {
      sendJson(res, 404, { error: replayed.error });
      return true;
    }
    sendJson(res, 200, { success: replayed.delivery.ok, delivery: replayed.delivery });
    return true;
  }

  const outboundDeleteMatch = pathname.match(/^\/api\/server\/outbound-webhooks\/([^/]+)$/);
  if (method === 'DELETE' && outboundDeleteMatch) {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const id = decodeURIComponent(outboundDeleteMatch[1]);
    const deleted = store.deleteOutboundWebhook(id);
    sendJson(res, deleted ? 200 : 404, { success: deleted, id });
    return true;
  }

  return false;
}
