/**
 * Autonomous Loop & Schedule Execution Runner for StateSet iCommerce Server.
 *
 * Executes autonomous loops started via `POST /api/ai/loop-start`, resumed via
 * `POST /api/ai/loop-resume` or approval escalations, and triggered by active
 * cron/interval schedules. Persists real iterations and checkpoints to
 * `ServerStateStore` and broadcasts live progress on `ServerEventBus`.
 */

import { executeLocalCommerceQuery } from './turn-manager.js';

const DEFAULT_SCHEDULE_TICK_MS = 30_000;

function hasConfiguredLlmProvider() {
  return Boolean(
    process.env.ANTHROPIC_API_KEY ||
    process.env.OPENAI_API_KEY ||
    process.env.GEMINI_API_KEY ||
    process.env.STATESET_OLLAMA_HOST,
  );
}

export class ServerAutonomousRunner {
  /**
   * @param {{
   *   store: import('./store.js').ServerStateStore,
   *   eventBus: import('./event-bus.js').ServerEventBus,
   *   commerce?: any,
   *   dbPath?: string,
   *   allowApply?: boolean,
   *   model?: string,
   *   useLlm?: boolean | null,
   *   loopExecutor?: Function | null,
   *   agentStreamFn?: Function | null,
   *   enableSchedulerTicker?: boolean,
   *   scheduleTickMs?: number,
   * }} options
   */
  constructor({
    store,
    eventBus,
    commerce = null,
    dbPath = ':memory:',
    allowApply = false,
    model = undefined,
    useLlm = null,
    loopExecutor = null,
    agentStreamFn = null,
    enableSchedulerTicker = true,
    scheduleTickMs = DEFAULT_SCHEDULE_TICK_MS,
  }) {
    this.store = store;
    this.eventBus = eventBus;
    this.commerce = commerce;
    this.dbPath = dbPath;
    this.allowApply = Boolean(allowApply);
    this.model = model;
    this.useLlm = useLlm;
    this.loopExecutor = loopExecutor;
    this.agentStreamFn = agentStreamFn;
    this.enableSchedulerTicker = Boolean(enableSchedulerTicker);
    this.scheduleTickMs = Math.max(250, Number(scheduleTickMs) || DEFAULT_SCHEDULE_TICK_MS);

    /** @type {Map<string, AbortController>} */
    this._activeControllers = new Map();
    /** @type {Map<string, Promise<unknown>>} */
    this._activePromises = new Map();
    /** @type {NodeJS.Timeout | null} */
    this._ticker = null;
    this._ticking = false;
  }

  startScheduler() {
    if (!this.enableSchedulerTicker || this._ticker) return;
    this._ticker = setInterval(() => {
      void this.tickSchedules();
    }, this.scheduleTickMs);
    this._ticker.unref?.();
  }

  stopScheduler() {
    if (this._ticker) {
      clearInterval(this._ticker);
      this._ticker = null;
    }
  }

  /**
   * Check and execute any active schedules whose `next_run_at <= now`.
   */
  async tickSchedules() {
    if (this._ticking) return [];
    this._ticking = true;
    const triggered = [];
    try {
      const due = this.store.listDueSchedules(new Date().toISOString());
      for (const schedule of due) {
        const run = await this.runSchedule(schedule.id, { trigger: 'scheduled' });
        if (run) triggered.push(run);
      }
    } finally {
      this._ticking = false;
    }
    return triggered;
  }

  /**
   * Dispatch a loop asynchronously (or await completion when `wait: true`).
   */
  dispatchLoop(loopId, { guidance = null, wait = false } = {}) {
    if (this._activePromises.has(loopId)) {
      return this._activePromises.get(loopId);
    }

    const controller = new AbortController();
    this._activeControllers.set(loopId, controller);

    const promise = this._executeLoop(loopId, { guidance, signal: controller.signal }).finally(
      () => {
        if (this._activeControllers.get(loopId) === controller) {
          this._activeControllers.delete(loopId);
        }
        if (this._activePromises.get(loopId) === promise) {
          this._activePromises.delete(loopId);
        }
      },
    );

    this._activePromises.set(loopId, promise);
    if (!wait) {
      promise.catch(() => undefined);
    }
    return promise;
  }

  pauseLoop(loopId) {
    const controller = this._activeControllers.get(loopId);
    if (controller) controller.abort('paused');
    const updated = this.store.updateLoop(loopId, {
      status: 'paused',
      paused_at: new Date().toISOString(),
    });
    if (updated) {
      this.store.createLoopCheckpoint(loopId, {
        iteration: updated.current_iteration,
        type: 'pause',
        reason: 'Paused by operator',
      });
      this.eventBus.publish(
        'loop.paused',
        { loop_id: loopId, status: 'paused' },
        { sessionId: loopId },
      );
    }
    return updated;
  }

  cancelLoop(loopId) {
    const controller = this._activeControllers.get(loopId);
    if (controller) controller.abort('cancelled');
    const updated = this.store.updateLoop(loopId, {
      status: 'cancelled',
      completed_at: new Date().toISOString(),
    });
    if (updated) {
      this.eventBus.publish(
        'loop.cancelled',
        { loop_id: loopId, status: 'cancelled' },
        { sessionId: loopId },
      );
    }
    return updated;
  }

  /**
   * Execute a schedule immediately and record its run history.
   */
  async runSchedule(scheduleId, { trigger = 'manual' } = {}) {
    const schedule = this.store.getSchedule(scheduleId);
    if (!schedule) return null;

    // Advance next_run_at immediately so overlapping ticks do not double-fire.
    if (schedule.is_active) {
      this.store.updateSchedule(scheduleId, {
        next_run_at: new Date(Date.now() + schedule.interval_minutes * 60_000).toISOString(),
      });
    }

    const created = this.store.createLoop({
      task: schedule.task,
      budgetCents: schedule.budget_cents,
    });
    const loopId = created.loop.loop_id;
    this.eventBus.publish(
      'schedule.triggered',
      { schedule_id: scheduleId, loop_id: loopId, trigger, name: schedule.name },
      { sessionId: loopId },
    );

    const outcome = await this.dispatchLoop(loopId, { wait: true });
    const runStatus = outcome?.status === 'failed' ? 'failed' : 'completed';
    const run = this.store.recordScheduleRun(scheduleId, {
      trigger,
      status: runStatus,
      sessionId: loopId,
      resultSummary: outcome?.summary || `Executed ${schedule.name}`,
      error: outcome?.error || null,
    });

    this.eventBus.publish(
      'schedule.completed',
      { schedule_id: scheduleId, run_id: run.id, loop_id: loopId, status: runStatus },
      { sessionId: loopId },
    );
    return run;
  }

  async _executeLoop(loopId, { guidance = null, signal }) {
    const loop = this.store.getLoop(loopId);
    if (!loop) return null;
    if (loop.status === 'cancelled' || loop.status === 'completed') {
      return { status: loop.status, summary: null };
    }

    const nextIteration = (loop.current_iteration || 0) + 1;
    const startedAt = Date.now();
    this.store.updateLoop(loopId, {
      status: 'running',
      current_iteration: nextIteration,
      paused_at: null,
    });
    this.eventBus.publish(
      'loop.updated',
      { loop_id: loopId, status: 'running', iteration: nextIteration },
      { sessionId: loopId },
    );

    const requestEscalation = ({
      title,
      description = null,
      toolName = null,
      toolInput = null,
      severity = 'high',
    }) => {
      const escalation = this.store.createEscalation({
        loopId,
        chatId: loop.chat_id,
        iteration: nextIteration,
        type: 'loop_escalation',
        severity,
        title: title || `Approval needed for ${loop.task}`,
        description,
        toolName,
        toolInput,
      });
      this.store.updateLoop(loopId, {
        status: 'needs_review',
        paused_at: new Date().toISOString(),
      });
      this.store.createLoopCheckpoint(loopId, {
        iteration: nextIteration,
        type: 'escalation',
        reason: escalation.title,
      });
      this.eventBus.publish(
        'escalation.created',
        {
          escalation_id: escalation.id,
          loop_id: loopId,
          chat_id: loop.chat_id,
          title: escalation.title,
          tool_name: escalation.tool_name,
        },
        { sessionId: loopId },
      );
      return escalation;
    };

    try {
      const prompt = guidance ? `${loop.task}\n\nOperator guidance: ${guidance}` : loop.task;
      let summary = '';
      let promptTokens = 0;
      let completionTokens = 0;
      let pausedForEscalation = false;

      if (typeof this.loopExecutor === 'function') {
        const res = await this.loopExecutor({
          loop,
          iteration: nextIteration,
          prompt,
          guidance,
          commerce: this.commerce,
          allowApply: this.allowApply,
          signal,
          requestEscalation: (info) => {
            pausedForEscalation = true;
            return requestEscalation(info);
          },
        });
        summary = String(res?.summary ?? res?.response ?? '');
        promptTokens = Number(res?.promptTokens ?? 0);
        completionTokens = Number(res?.completionTokens ?? 0);
        if (res?.escalated) pausedForEscalation = true;
      } else if (
        typeof this.agentStreamFn === 'function' ||
        (this.useLlm !== false && (this.useLlm === true || hasConfiguredLlmProvider()))
      ) {
        let runStream = this.agentStreamFn;
        if (!runStream) {
          const harness = await import('../claude-harness.js');
          runStream = harness.runAgentStream;
        }
        let collected = '';
        const stream = runStream({
          request: prompt,
          dbPath: this.dbPath,
          allowApply: this.allowApply,
          model: this.model,
          onConfirmRequired: async (reqInfo) => {
            pausedForEscalation = true;
            requestEscalation({
              title: `Approve ${reqInfo?.tool || reqInfo?.operation || 'action'}`,
              description: reqInfo?.description || reqInfo?.message || null,
              toolName: reqInfo?.tool || reqInfo?.operation || 'commerce_action',
              toolInput: reqInfo?.details || reqInfo?.input || null,
            });
            return false;
          },
          onEvent: (event) => {
            if (event?.type === 'message_update' && typeof event.delta === 'string') {
              collected += event.delta;
            }
          },
        });
        for await (const _chunk of stream) {
          if (signal.aborted) break;
        }
        summary = collected.trim() || `Completed iteration ${nextIteration} for "${loop.task}".`;
      } else {
        const local = await executeLocalCommerceQuery({
          message: prompt,
          commerce: this.commerce,
          serverMeta: this.store.getServerMeta(),
          allowApply: this.allowApply,
        });
        summary = local.text;
        promptTokens = Math.max(16, Math.ceil(prompt.length / 4));
        completionTokens = Math.max(24, Math.ceil(summary.length / 4));
      }

      if (signal.aborted) {
        const current = this.store.getLoop(loopId);
        return { status: current?.status || 'paused', summary };
      }

      const durationMs = Math.max(1, Date.now() - startedAt);
      const totalTokens = (loop.total_tokens || 0) + promptTokens + completionTokens;

      this.store.recordLoopIteration(loopId, {
        iterationNumber: nextIteration,
        contextSummary: summary.slice(0, 1000),
        promptTokens,
        completionTokens,
        durationMs,
        completionDetected: !pausedForEscalation,
        completionPhrase: pausedForEscalation ? 'awaiting_approval' : 'completed',
      });

      if (pausedForEscalation) {
        this.store.updateLoop(loopId, {
          status: 'needs_review',
          total_tokens: totalTokens,
        });
        return { status: 'needs_review', summary };
      }

      this.store.createLoopCheckpoint(loopId, {
        iteration: nextIteration,
        type: 'complete',
        reason: 'Iteration finished',
      });
      this.store.updateLoop(loopId, {
        status: 'completed',
        total_tokens: totalTokens,
        completed_at: new Date().toISOString(),
      });

      if (loop.chat_id && summary) {
        this.store.appendChatMessage(loop.chat_id, {
          role: 'assistant',
          body: summary,
          fromAgent: true,
          metadata: { loopId, iteration: nextIteration },
        });
      }

      this.eventBus.publish(
        'loop.completed',
        { loop_id: loopId, iteration: nextIteration, duration_ms: durationMs },
        { sessionId: loopId },
      );
      return { status: 'completed', summary };
    } catch (err) {
      if (signal.aborted) {
        const current = this.store.getLoop(loopId);
        return { status: current?.status || 'paused', summary: null };
      }
      const message = err instanceof Error ? err.message : String(err);
      const durationMs = Math.max(1, Date.now() - startedAt);
      this.store.recordLoopIteration(loopId, {
        iterationNumber: nextIteration,
        contextSummary: null,
        durationMs,
        errors: [message],
        completionDetected: false,
      });
      this.store.updateLoop(loopId, {
        status: 'failed',
        total_errors: (loop.total_errors || 0) + 1,
        completed_at: new Date().toISOString(),
      });
      this.eventBus.publish(
        'loop.failed',
        { loop_id: loopId, error: message },
        { sessionId: loopId },
      );
      return { status: 'failed', error: message };
    }
  }

  closeAll() {
    this.stopScheduler();
    for (const controller of this._activeControllers.values()) {
      controller.abort('shutdown');
    }
    this._activeControllers.clear();
  }
}
