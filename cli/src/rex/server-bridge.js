/**
 * Live OSC 7501 & OSC 7577 bridge for StateSet iCommerce Server (`console-server.js`).
 *
 * Translates ServerEventBus events (agent turns, escalation approvals, autonomous
 * loops, MCP traffic) and Trust Kernel governance state (pending `commerce.approvals`
 * and dead-lettered `commerce.outbox` events) into hierarchical OSC 7501 status
 * records so Rex tabs, session pickers, and `watch-commerce.lua` reflect live
 * commerce operations in real time.
 */

import {
  ProgramStatusReporter,
  ProgramResumeReporter,
  buildOsc7501Id,
  sanitizeOsc7501Segment,
} from './protocols.js';

/**
 * Attach live OSC 7501 status reporting to an iCommerce server instance.
 *
 * @param {{
 *   server: {
 *     eventBus: import('node:events').EventEmitter,
 *     commerce?: any,
 *     getInfo?: () => any,
 *   },
 *   app?: string,
 *   stream?: { write: (data: string) => unknown, isTTY?: boolean } | null,
 *   enabled?: boolean | null,
 *   pollGovernanceMs?: number,
 * }} options
 */
export function attachServerRexStatus({
  server,
  app = 'stateset-server',
  stream = null,
  enabled = null,
  pollGovernanceMs = 5000,
}) {
  const reporter = new ProgramStatusReporter({ app, stream, enabled });
  const activeTurns = new Set();
  const activeLoops = new Set();
  const activeEscalations = new Set();
  const trackedKernelApprovals = new Set();
  let dlqAlertActive = false;
  let serverLabel = 'iCommerce Server';
  let serverUrl = null;

  const updateRootState = () => {
    const busyCount = activeTurns.size + activeLoops.size;
    const urlSuffix = serverUrl ? ` (${serverUrl})` : '';
    if (busyCount > 0) {
      reporter.working(
        `${serverLabel}${urlSuffix}`,
        `${activeTurns.size} active turn(s), ${activeLoops.size} active loop(s)`,
      );
    } else {
      reporter.idle(
        `${serverLabel}${urlSuffix}`,
        `${activeEscalations.size + trackedKernelApprovals.size} pending approval(s)`,
      );
    }
  };

  const onEvent = (event) => {
    if (!event || typeof event.type !== 'string') return;
    const payload = event.payload && typeof event.payload === 'object' ? event.payload : {};

    switch (event.type) {
      case 'server.ready': {
        serverUrl = typeof payload.url === 'string' ? payload.url : serverUrl;
        if (typeof server.getInfo === 'function') {
          const info = server.getInfo();
          if (info?.serverName) serverLabel = String(info.serverName);
          if (info?.url) serverUrl = String(info.url);
        }
        updateRootState();
        break;
      }

      case 'turn.started': {
        const id = buildOsc7501Id(
          'turns',
          sanitizeOsc7501Segment(payload.turn_id || event.session_id || 'turn'),
        );
        activeTurns.add(id);
        reporter.working(
          'Agent turn running',
          `chat=${payload.chat_id || event.session_id || 'default'}`,
          { id },
        );
        updateRootState();
        break;
      }

      case 'turn.tool_call': {
        const id = buildOsc7501Id(
          'turns',
          sanitizeOsc7501Segment(payload.turn_id || event.session_id || 'turn'),
        );
        activeTurns.add(id);
        reporter.working(
          `Tool: ${payload.tool_name || 'commerce'}`,
          `chat=${payload.chat_id || event.session_id || 'default'}`,
          { id },
        );
        break;
      }

      case 'turn.completed':
      case 'turn.cancelled': {
        const id = buildOsc7501Id(
          'turns',
          sanitizeOsc7501Segment(payload.turn_id || event.session_id || 'turn'),
        );
        activeTurns.delete(id);
        reporter.clear(id);
        updateRootState();
        break;
      }

      case 'turn.failed': {
        const id = buildOsc7501Id(
          'turns',
          sanitizeOsc7501Segment(payload.turn_id || event.session_id || 'turn'),
        );
        activeTurns.delete(id);
        reporter.error('Agent turn failed', String(payload.error || 'unknown error'), id);
        updateRootState();
        break;
      }

      case 'escalation.created': {
        const escId = buildOsc7501Id(
          'approvals',
          sanitizeOsc7501Segment(payload.escalation_id || event.id || 'pending'),
        );
        activeEscalations.add(escId);
        const toolName = payload.tool_name ? `: ${payload.tool_name}` : '';
        reporter.blocked(
          'permission',
          `Approval needed${toolName}`,
          String(payload.title || payload.description || 'Agent action requires operator approval'),
          { id: escId },
        );
        updateRootState();
        break;
      }

      case 'escalation.resolved': {
        const escId = buildOsc7501Id(
          'approvals',
          sanitizeOsc7501Segment(payload.escalation_id || event.id || 'pending'),
        );
        activeEscalations.delete(escId);
        reporter.clear(escId);
        updateRootState();
        break;
      }

      case 'loop.updated': {
        const loopId = buildOsc7501Id(
          'loops',
          sanitizeOsc7501Segment(payload.loop_id || event.session_id || 'loop'),
        );
        const status = String(payload.status || 'running');
        if (status === 'running') {
          activeLoops.add(loopId);
          reporter.working(
            `Autonomous loop #${payload.iteration ?? 1}`,
            `loop=${payload.loop_id || 'active'}`,
            { id: loopId },
          );
        } else if (status === 'completed') {
          activeLoops.delete(loopId);
          reporter.clear(loopId);
        } else if (status === 'failed') {
          activeLoops.delete(loopId);
          reporter.error('Autonomous loop failed', String(payload.error || status), loopId);
        } else if (status === 'needs_review') {
          activeLoops.delete(loopId);
          reporter.blocked(
            'permission',
            'Loop awaiting review',
            `loop=${payload.loop_id || 'paused'}`,
            {
              id: loopId,
            },
          );
        }
        updateRootState();
        break;
      }

      case 'loop.paused':
      case 'loop.cancelled':
      case 'loop.completed': {
        const loopId = buildOsc7501Id(
          'loops',
          sanitizeOsc7501Segment(payload.loop_id || event.session_id || 'loop'),
        );
        activeLoops.delete(loopId);
        reporter.clear(loopId);
        updateRootState();
        break;
      }

      default:
        break;
    }
  };

  /**
   * Synchronize Trust Kernel pending approvals (`commerce.approvals`) and
   * dead-lettered outbox events (`commerce.outbox`) into child OSC 7501 records.
   */
  const syncKernelGovernance = async () => {
    const commerce = server?.commerce;
    if (!commerce) return;

    if (commerce.approvals && typeof commerce.approvals.list === 'function') {
      try {
        const pending = await commerce.approvals.list({ status: 'pending', limit: 25 });
        const nextIds = new Set();
        for (const req of Array.isArray(pending) ? pending : []) {
          const childId = buildOsc7501Id('kernel-approvals', sanitizeOsc7501Segment(req.id));
          nextIds.add(childId);
          const amountSuffix = req.amountExact
            ? ` (${req.amountExact}${req.currency ? ` ${req.currency}` : ''})`
            : '';
          const title = `Approve ${req.commandType || 'command'}${amountSuffix}`;
          const msg = `by ${req.requestedBy || 'agent'}${req.reason ? ` — ${req.reason}` : ''}`;
          if (!trackedKernelApprovals.has(childId)) {
            reporter.blocked('permission', title, msg, { id: childId });
          }
        }
        for (const staleId of [...trackedKernelApprovals]) {
          if (!nextIds.has(staleId)) {
            reporter.clear(staleId);
            trackedKernelApprovals.delete(staleId);
          }
        }
        for (const id of nextIds) {
          trackedKernelApprovals.add(id);
        }
      } catch {
        // Non-fatal governance poll failure.
      }
    }

    if (commerce.outbox && typeof commerce.outbox.deliveryHealth === 'function') {
      try {
        const health = await commerce.outbox.deliveryHealth();
        const dlqCount = Number(health?.deadLettered ?? 0);
        if (dlqCount > 0) {
          dlqAlertActive = true;
          reporter.error(
            `Outbox DLQ (${dlqCount})`,
            `${dlqCount} dead-lettered event(s), ${health?.ready ?? 0} ready — run stateset-rex outbox redrive`,
            'outbox/dlq',
          );
        } else if (dlqAlertActive) {
          dlqAlertActive = false;
          reporter.clear('outbox/dlq');
        }
      } catch {
        // Non-fatal outbox health poll failure.
      }
    }
  };

  server.eventBus.on('event', onEvent);

  let pollTimer = null;
  if (pollGovernanceMs > 0) {
    pollTimer = setInterval(() => {
      void syncKernelGovernance();
    }, pollGovernanceMs);
    pollTimer.unref?.();
  }

  return {
    reporter,
    syncKernelGovernance,
    detach() {
      if (pollTimer) {
        clearInterval(pollTimer);
        pollTimer = null;
      }
      server.eventBus.off('event', onEvent);
      reporter.clearAll();
    },
  };
}

/**
 * Helper to create a paired OSC 7501 + OSC 7577 lifecycle controller for
 * standalone StateSet foreground processes (`stateset-server run`,
 * `stateset-mcp-http`, `stateset-chat`, `stateset-rex watch`).
 *
 * @param {{
 *   app: string,
 *   resumeArgv?: string[] | null,
 *   cwd?: string | null,
 *   stream?: { write: (data: string) => unknown, isTTY?: boolean } | null,
 *   enabled?: boolean | null,
 * }} options
 */
export function createRexBlockLifecycle({
  app,
  resumeArgv = null,
  cwd = process.cwd(),
  stream = null,
  enabled = null,
}) {
  const status = new ProgramStatusReporter({ app, stream, enabled });
  const resume = new ProgramResumeReporter({ stream, enabled });

  if (Array.isArray(resumeArgv) && resumeArgv.length > 0) {
    resume.report({ argv: resumeArgv, cwd });
  }

  return {
    status,
    resume,
    updateResume(argv, nextCwd = cwd) {
      return resume.report({ argv, cwd: nextCwd });
    },
    shutdown(signal = null) {
      status.clearAll();
      resume.handleShutdownSignal(signal);
    },
  };
}
