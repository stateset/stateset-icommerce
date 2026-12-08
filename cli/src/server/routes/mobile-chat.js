/**
 * Modular Routes: Streaming Agent Chat, Approvals & Escalations, Mobile Workspace
 * APIs (`/api/mobile/*`), Autonomous Loops & Schedules (`/api/autonomous/*`), and
 * MCP Config & Integrations (`/api/ai/*`, `/api/integrations/*`).
 */

import { CLI_VERSION } from '../../config.js';
import { buildMcpServerCatalog } from '../mcp-catalog.js';

export async function handleMobileChatRoutes(req, res, pathname, method, url, ctx) {
  const {
    store,
    commerce,
    eventBus,
    turnManager,
    loopRunner,
    meta,
    allowApply,
    mcpNodeHandler,
    toolProfile,
    requireAuth,
    readJsonBody,
    sendJson,
    parseIntParam,
    parseOffsetCursor,
    buildAttentionPage,
    buildSearchPage,
    buildRecordsPage,
  } = ctx;

  async function dispatch() {
    // ------------------------------------------------------------------------
    // Streaming Chat & Threads
    // ------------------------------------------------------------------------
    if (
      method === 'POST' &&
      (pathname === '/api/ai/agent-chat' ||
        pathname === '/api/ai/nsr-chat' ||
        pathname === '/api/ai/orchestration-agent-chat')
    ) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      await turnManager.handleChatStream(req, res, body, auth.principal);
      return;
    }

    if (method === 'GET' && pathname === '/api/ai/runtime-backend') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, {
        backend: 'durable',
        mode: 'durable',
        server_kind: 'icommerce',
        chat_computer_available: false,
        computer_teams_available: false,
        icommerce: {
          server_id: meta.serverId,
          server_name: meta.serverName,
          version: CLI_VERSION,
          allow_apply: allowApply,
          tool_profile: toolProfile,
          mcp_enabled: Boolean(mcpNodeHandler),
        },
      });
    }

    if (method === 'GET' && pathname === '/api/ai/session-status') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const chatId = url.searchParams.get('chat_id');
      const session = chatId ? store.getChatSession(chatId) : null;
      if (!session) {
        return sendJson(res, 200, {
          mode: 'durable',
          status: 'no_session',
          message: `Ready on ${meta.serverName}`,
        });
      }
      return sendJson(res, 200, {
        mode: 'durable',
        status: 'active',
        session_id: session.session_id || session.chat_id,
        created_at: session.created_at,
        updated_at: session.updated_at,
        message: `Connected to ${meta.serverName}`,
      });
    }

    if (method === 'GET' && pathname === '/api/chats') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const limit = parseIntParam(url.searchParams.get('limit'), 30, { min: 1, max: 100 });
      const offset = parseIntParam(url.searchParams.get('offset'), 0, { min: 0, max: 10000 });
      return sendJson(res, 200, {
        sessions: store.listChatSessions({ limit, offset }),
      });
    }

    const chatMessagesMatch = pathname.match(/^\/api\/chats\/([^/]+)\/messages$/);
    if (method === 'GET' && chatMessagesMatch) {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const chatId = decodeURIComponent(chatMessagesMatch[1]);
      const limit = parseIntParam(url.searchParams.get('limit'), 200, { min: 1, max: 500 });
      return sendJson(res, 200, {
        messages: store.listChatMessages(chatId, { limit }),
      });
    }

    const chatStopMatch = pathname.match(/^\/api\/chats\/([^/]+)\/stop$/);
    if (method === 'POST' && chatStopMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const chatId = decodeURIComponent(chatStopMatch[1]);
      const stopped = turnManager.cancelChatTurn(chatId);
      return sendJson(res, 200, { success: true, stopped });
    }

    const chatDeleteMatch = pathname.match(/^\/api\/chats\/([^/]+)$/);
    if (method === 'DELETE' && chatDeleteMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const chatId = decodeURIComponent(chatDeleteMatch[1]);
      turnManager.cancelChatTurn(chatId);
      store.deleteChatSession(chatId);
      return sendJson(res, 200, { success: true });
    }

    if (method === 'POST' && pathname === '/api/ai/message-feedback') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const body = await readJsonBody(req);
      if (!body.messageId && !body.message_id) {
        return sendJson(res, 400, { error: 'messageId is required' });
      }
      const saved = store.saveMessageFeedback({
        chatId: body.chatId || body.chat_id || null,
        messageId: body.messageId || body.message_id,
        principalId: auth.principal.id,
        rating: body.rating || body.feedback || 'up',
        comment: body.comment || null,
      });
      return sendJson(res, 200, { success: true, feedback: saved });
    }

    // ------------------------------------------------------------------------
    // Approvals & Escalations
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/ai/escalation-queue') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 250 });
      const offset = parseOffsetCursor(url.searchParams.get('cursor'));
      const { items, total } = store.listEscalations({ status: 'pending', limit, offset });
      const hasMore = offset + items.length < total;
      return sendJson(res, 200, {
        items,
        total,
        has_more: hasMore,
        next_cursor: hasMore ? String(offset + items.length) : null,
        coverage_complete: offset === 0 && !hasMore,
      });
    }

    if (method === 'GET' && pathname === '/api/ai/loop-escalation') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const loopId = url.searchParams.get('loop_id');
      if (!loopId) {
        return sendJson(res, 400, { error: 'loop_id query parameter is required' });
      }
      const { items } = store.listEscalations({ loopId, limit: 100 });
      return sendJson(res, 200, { escalations: items });
    }

    if (method === 'POST' && pathname === '/api/ai/loop-escalation') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      const escalationId = typeof body.escalation_id === 'string' ? body.escalation_id : '';
      const action = typeof body.action === 'string' ? body.action : '';
      const validActions = new Set(['approve', 'deny', 'modify', 'abort', 'dismiss']);
      if (!escalationId || !validActions.has(action)) {
        return sendJson(res, 400, { error: 'Valid escalation_id and action are required.' });
      }

      const existing = store.getEscalation(escalationId);
      if (!existing) {
        return sendJson(res, 404, { error: 'Escalation not found.' });
      }

      const resolved = store.resolveEscalation(escalationId, {
        action,
        resolution: typeof body.resolution === 'string' ? body.resolution : null,
        modifiedApproach:
          typeof body.modified_approach === 'string' ? body.modified_approach : null,
        resolvedBy: auth.principal.name || auth.principal.id,
      });

      const shouldResume = action === 'approve' || action === 'modify';
      // Unblock any live tool confirmation waiting in TurnManager.
      const unblockedTurn = turnManager.resolvePendingConfirmation({
        escalationId,
        confirmed: shouldResume,
      });

      let loopStatus = shouldResume ? 'running' : action === 'abort' ? 'cancelled' : 'paused';
      let resumeDispatched = Boolean(unblockedTurn);
      const loop = store.getLoop(existing.loop_id);
      if (loop) {
        if (shouldResume) {
          const updated = store.updateLoop(existing.loop_id, {
            status: 'running',
            paused_at: null,
          });
          loopStatus = updated?.status || 'running';
          loopRunner.dispatchLoop(existing.loop_id, {
            guidance: resolved?.modified_approach || resolved?.resolution || null,
          });
          resumeDispatched = true;
        } else if (action === 'abort') {
          const updated = loopRunner.cancelLoop(existing.loop_id);
          loopStatus = updated?.status || 'cancelled';
        } else {
          const updated = loopRunner.pauseLoop(existing.loop_id);
          loopStatus = updated?.status || 'paused';
        }
      }

      eventBus.publish(
        'escalation.resolved',
        {
          escalation_id: escalationId,
          loop_id: existing.loop_id,
          action,
          resolved_by: auth.principal.name || auth.principal.id,
          loop_status: loopStatus,
        },
        { sessionId: existing.loop_id },
      );

      return sendJson(res, 200, {
        success: true,
        escalation_id: escalationId,
        loop_id: existing.loop_id,
        action,
        loop_status: loopStatus,
        should_resume: shouldResume,
        resume_dispatched: resumeDispatched || shouldResume,
        resume_error: null,
        modified_approach: resolved?.modified_approach ?? null,
      });
    }

    // ------------------------------------------------------------------------
    // Mobile Workspace APIs (Attention, Search, Records, Orchestration)
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/mobile/attention') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const source = url.searchParams.get('source') || 'approvals';
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const cursor = url.searchParams.get('cursor');
      return sendJson(res, 200, await buildAttentionPage(source, { limit, cursor }));
    }

    if (method === 'GET' && pathname === '/api/mobile/search') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const source = url.searchParams.get('source') || 'chats';
      const q = url.searchParams.get('q') || '';
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const cursor = url.searchParams.get('cursor');
      return sendJson(res, 200, await buildSearchPage(source, { q, limit, cursor }));
    }

    if (method === 'GET' && pathname === '/api/mobile/records') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const source = url.searchParams.get('source') || 'loops';
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const cursor = url.searchParams.get('cursor');
      return sendJson(res, 200, buildRecordsPage(source, { limit, cursor }));
    }

    if (method === 'GET' && pathname === '/api/mobile/orchestration') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, {
        tenantId: meta.serverId,
        brandId: meta.serverId,
        brandSlug: meta.serverSlug,
        access: 'console_session',
      });
    }

    // ------------------------------------------------------------------------
    // Autonomous Loops & Sessions
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/autonomous/sessions') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 200 });
      return sendJson(res, 200, {
        sessions: store.listLoops({ limit }),
      });
    }

    const sessionControlMatch = pathname.match(
      /^\/api\/autonomous\/sessions\/([^/]+)\/(pause|resume|cancel)$/,
    );
    if (method === 'POST' && sessionControlMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const loopId = decodeURIComponent(sessionControlMatch[1]);
      const action = sessionControlMatch[2];
      const loop = store.getLoop(loopId);
      if (!loop) {
        return sendJson(res, 404, { error: 'Autonomous session not found.' });
      }
      let updated = loop;
      if (action === 'pause') {
        updated = loopRunner.pauseLoop(loopId) || loop;
      } else if (action === 'cancel') {
        updated = loopRunner.cancelLoop(loopId) || loop;
      } else if (action === 'resume') {
        updated = store.updateLoop(loopId, { status: 'running', paused_at: null }) || loop;
        eventBus.publish(
          'loop.resumed',
          { loop_id: loopId, status: updated.status },
          { sessionId: loopId },
        );
        loopRunner.dispatchLoop(loopId);
      }
      return sendJson(res, 200, { success: true, session: updated });
    }

    if (method === 'GET' && pathname === '/api/ai/loop-resume') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, { loops: store.listLoops({ limit: 50 }) });
    }

    if (method === 'POST' && pathname === '/api/ai/loop-resume') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      const loopId = typeof body.loop_id === 'string' ? body.loop_id : '';
      const loop = store.getLoop(loopId);
      if (!loop) return sendJson(res, 404, { error: 'Loop not found' });
      const updated = store.updateLoop(loopId, { status: 'running', paused_at: null });
      eventBus.publish('loop.resumed', { loop_id: loopId }, { sessionId: loopId });
      loopRunner.dispatchLoop(loopId);
      return sendJson(res, 200, {
        success: true,
        loop_id: loopId,
        status: updated.status,
        resumed_from_iteration: updated.current_iteration,
        checkpoint_id: updated.last_checkpoint_id,
      });
    }

    if (method === 'POST' && pathname === '/api/ai/loop-start') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      const task = typeof body.task === 'string' ? body.task.trim() : '';
      if (!task) return sendJson(res, 400, { error: 'task is required' });
      const idempotencyKey =
        (typeof req.headers['idempotency-key'] === 'string' && req.headers['idempotency-key']) ||
        body.idempotency_key ||
        null;
      const created = store.createLoop({
        chatId: body.chat_id || body.chatId || null,
        task,
        idempotencyKey,
        budgetCents: body.budget_cents ?? body.budgetCents ?? null,
      });
      if (created.conflict) {
        return sendJson(res, 409, {
          error:
            created.conflict === 'ended'
              ? 'Workflow start request has already ended'
              : 'Workflow idempotency key already used',
          reason: created.conflict,
          loop_id: created.loop.loop_id,
        });
      }
      eventBus.publish(
        'loop.started',
        { loop_id: created.loop.loop_id, task: created.loop.task },
        { sessionId: created.loop.loop_id },
      );
      if (created.created) {
        loopRunner.dispatchLoop(created.loop.loop_id);
      }
      return sendJson(res, 200, {
        success: true,
        loop_id: created.loop.loop_id,
        chat_id: created.loop.chat_id,
        status: created.loop.status,
      });
    }

    if (method === 'POST' && pathname === '/api/ai/loop-cancel') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      const loopId = typeof body.loop_id === 'string' ? body.loop_id : '';
      const updated = loopRunner.cancelLoop(loopId);
      if (!updated) return sendJson(res, 404, { error: 'Loop not found' });
      return sendJson(res, 200, { success: true, status: updated.status });
    }

    if (method === 'GET' && pathname === '/api/ai/loop-status') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const loopId = url.searchParams.get('loop_id');
      const loop = loopId ? store.getLoop(loopId) : null;
      if (!loop) return sendJson(res, 200, { active: false });
      return sendJson(res, 200, {
        active: loop.status === 'running' || loop.status === 'pending',
        loop_id: loop.loop_id,
        status: loop.status,
        current_iteration: loop.current_iteration,
        max_iterations: loop.max_iterations,
      });
    }

    if (method === 'GET' && pathname === '/api/ai/loop-history') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const loopId = url.searchParams.get('loop_id');
      if (!loopId) return sendJson(res, 400, { error: 'loop_id query parameter is required' });
      const iterationsLimit = parseIntParam(url.searchParams.get('iterations_limit'), 50, {
        min: 1,
        max: 200,
      });
      const detail = store.getLoopDetail(loopId, { iterationsLimit });
      if (!detail) return sendJson(res, 404, { error: 'Loop not found' });
      const { items: escalations } = store.listEscalations({ loopId, limit: 50 });
      return sendJson(res, 200, {
        ...detail,
        escalations,
        events: eventBus.getEventsSince(0, { sessionId: loopId, limit: 100 }),
      });
    }

    // ------------------------------------------------------------------------
    // Schedules
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/autonomous/schedules') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 500 });
      return sendJson(res, 200, { schedules: store.listSchedules({ limit }) });
    }

    if (method === 'POST' && pathname === '/api/autonomous/schedules') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const body = await readJsonBody(req);
      if (!body.name || !body.task) {
        return sendJson(res, 400, { error: 'name and task are required' });
      }
      const schedule = store.createSchedule({
        name: body.name,
        task: body.task,
        intervalMinutes: body.interval_minutes ?? body.intervalMinutes ?? 60,
        timezone: body.timezone || 'UTC',
        isActive: body.is_active ?? body.isActive ?? true,
        budgetCents: body.budget_cents ?? body.budgetCents ?? null,
      });
      return sendJson(res, 201, { success: true, schedule });
    }

    if (method === 'GET' && pathname === '/api/autonomous/schedules/runs') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const scheduleId = url.searchParams.get('schedule_id') || null;
      const limit = parseIntParam(url.searchParams.get('limit'), 20, { min: 1, max: 50 });
      const offset = parseOffsetCursor(url.searchParams.get('cursor'));
      return sendJson(res, 200, store.listScheduleRuns(scheduleId, { limit, offset }));
    }

    const scheduleRunMatch = pathname.match(/^\/api\/autonomous\/schedules\/([^/]+)\/run$/);
    if (method === 'POST' && scheduleRunMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const scheduleId = decodeURIComponent(scheduleRunMatch[1]);
      const run = await loopRunner.runSchedule(scheduleId, { trigger: 'manual' });
      if (!run) return sendJson(res, 404, { error: 'Schedule not found' });
      return sendJson(res, 200, { success: true, run });
    }

    const scheduleIdMatch = pathname.match(/^\/api\/autonomous\/schedules\/([^/]+)$/);
    if (scheduleIdMatch && (method === 'PATCH' || method === 'PUT')) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const scheduleId = decodeURIComponent(scheduleIdMatch[1]);
      const body = await readJsonBody(req);
      const updated = store.updateSchedule(scheduleId, body);
      if (!updated) return sendJson(res, 404, { error: 'Schedule not found' });
      return sendJson(res, 200, { success: true, schedule: updated });
    }

    if (scheduleIdMatch && method === 'DELETE') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const scheduleId = decodeURIComponent(scheduleIdMatch[1]);
      if (!store.deleteSchedule(scheduleId)) {
        return sendJson(res, 404, { error: 'Schedule not found' });
      }
      return sendJson(res, 200, { success: true });
    }

    // ------------------------------------------------------------------------
    // MCP Config & Integrations
    // ------------------------------------------------------------------------
    if (pathname === '/api/ai/mcp-config') {
      if (method === 'GET') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          config: store.getMcpConfig(),
          servers: buildMcpServerCatalog({ allowApply }),
        });
      }
      if (method === 'PUT') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const catalog = buildMcpServerCatalog({ allowApply });
        const validIds = new Set(catalog.map((s) => s.id));
        if (
          body.enabledServers !== undefined &&
          body.enabledServers !== null &&
          (!Array.isArray(body.enabledServers) ||
            body.enabledServers.some((id) => typeof id !== 'string' || !validIds.has(id)))
        ) {
          return sendJson(res, 400, { error: 'Invalid enabledServers list' });
        }
        const saved = store.saveMcpConfig(body, auth.principal.name || auth.principal.id);
        return sendJson(res, 200, {
          config: saved,
          servers: catalog,
        });
      }
    }

    if (method === 'GET' && pathname === '/api/integrations/status') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, {
        statuses: {
          'stateset-commerce': commerce ? 'connected' : 'error',
          ...(process.env.STRIPE_API_KEY ? { stripe: 'connected' } : {}),
          ...(process.env.SHOPIFY_ACCESS_TOKEN ? { shopify: 'connected' } : {}),
        },
      });
    }

    if (method === 'GET' && pathname === '/api/integrations/credentials') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, {
        credentials: {
          'stateset-commerce': {
            service: 'stateset-commerce',
            connected: Boolean(commerce),
            status: commerce ? 'connected' : 'error',
            last_sync: new Date().toISOString(),
          },
        },
      });
    }
  }

  await dispatch();
  return Boolean(res.writableEnded || res.headersSent);
}
