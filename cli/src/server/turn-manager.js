/**
 * Streaming Agent Turn Manager for StateSet iCommerce Server.
 *
 * Bridges mobile chat requests (`POST /api/ai/agent-chat`) to either:
 *   1. An injected `turnExecutor` (for testing / custom runtimes),
 *   2. The full StateSet Claude/multi-provider agent harness (`runAgentStream`), or
 *   3. A deterministic local Commerce Engine responder when no LLM API key is
 *      configured (directly querying live `store.db` orders, inventory,
 *      customers, and products and emitting mobile-friendly rich JSON cards).
 *
 * Implements SSE framing (`id: <turnId>:<seq>`), per-turn replay buffers for
 * `Last-Event-ID` resume after mobile background/network drops, 15-second
 * `:ping` keepalives, and interactive `confirm_required` / `confirm_action`
 * approval gates.
 */

import crypto from 'node:crypto';

const KEEPALIVE_INTERVAL_MS = 15_000;
const TURN_BUFFER_TTL_MS = 10 * 60_000;
const MAX_BUFFERED_TURNS = 100;

function hasConfiguredLlmProvider() {
  return Boolean(
    process.env.ANTHROPIC_API_KEY ||
    process.env.OPENAI_API_KEY ||
    process.env.GEMINI_API_KEY ||
    process.env.STATESET_OLLAMA_HOST,
  );
}

async function safeList(fn) {
  try {
    const result = await fn();
    return Array.isArray(result) ? result : [];
  } catch {
    return [];
  }
}

/**
 * Deterministic direct-store commerce responder used when no external LLM key
 * is configured on the server. Queries live `@stateset/embedded` SQLite data
 * and formats summaries + structured JSON code blocks rendered natively by
 * `stateset-console-mobile`.
 */
export async function executeLocalCommerceQuery({ message, commerce, serverMeta, allowApply }) {
  const text = String(message || '').trim();
  const lower = text.toLowerCase();
  const toolCalls = [];

  if (!commerce) {
    return {
      text: `Connected to **${serverMeta.serverName}** (iCommerce Server), but no commerce store is attached.`,
      toolCalls,
    };
  }

  if (/\b(order|orders|delayed|fulfill|shipment)\b/.test(lower)) {
    const orders = await safeList(() => commerce.orders.list());
    toolCalls.push({
      id: `tc_${crypto.randomBytes(6).toString('hex')}`,
      name: 'list_orders',
      input: { limit: 20 },
      output: { count: orders.length },
    });
    const top = orders.slice(0, 20).map((order) => ({
      id: String(order.id ?? ''),
      name: String(order.orderNumber ?? order.order_number ?? order.id ?? ''),
      createdAt: order.createdAt ?? order.created_at ?? new Date().toISOString(),
      total: String(order.totalAmount ?? order.total_amount ?? order.total ?? '0.00'),
      currency: String(order.currency ?? 'USD'),
      financialStatus: String(order.paymentStatus ?? order.payment_status ?? 'pending'),
      fulfillmentStatus: String(
        order.fulfillmentStatus ?? order.fulfillment_status ?? order.status ?? 'unfulfilled',
      ),
      customerName: String(order.customerName ?? order.customer_id ?? 'Customer'),
      email: String(order.customerEmail ?? order.email ?? ''),
    }));
    const summary =
      orders.length === 0
        ? `No orders found in **${serverMeta.serverName}**.`
        : `Found **${orders.length}** order(s) in **${serverMeta.serverName}**. Showing the latest ${top.length}.`;
    return {
      text: `${summary}\n\n\`\`\`orders_json\n${JSON.stringify({ orders: top }, null, 2)}\n\`\`\``,
      toolCalls,
    };
  }

  if (/\b(inventory|stock|low[- ]stock|reorder|sku)\b/.test(lower)) {
    const [items, reorder] = await Promise.all([
      safeList(() => commerce.inventory.list()),
      safeList(() => commerce.inventory.getReorderNeeded()),
    ]);
    toolCalls.push({
      id: `tc_${crypto.randomBytes(6).toString('hex')}`,
      name: 'list_inventory',
      input: {},
      output: { totalItems: items.length, reorderNeeded: reorder.length },
    });
    const lines = [
      `**Inventory snapshot for ${serverMeta.serverName}**`,
      `- Total SKUs tracked: **${items.length}**`,
      `- SKUs needing reorder: **${reorder.length}**`,
    ];
    for (const item of (reorder.length > 0 ? reorder : items).slice(0, 10)) {
      lines.push(
        `  - \`${item.sku || item.id}\` (${item.name || 'Item'}): on hand ${item.quantityOnHand ?? item.quantity_on_hand ?? 0}, reorder point ${item.reorderPoint ?? item.reorder_point ?? 0}`,
      );
    }
    return { text: lines.join('\n'), toolCalls };
  }

  if (/\b(customer|customers|buyer|buyers)\b/.test(lower)) {
    const customers = await safeList(() => commerce.customers.list());
    toolCalls.push({
      id: `tc_${crypto.randomBytes(6).toString('hex')}`,
      name: 'list_customers',
      input: { limit: 20 },
      output: { count: customers.length },
    });
    const top = customers.slice(0, 20).map((c) => ({
      id: String(c.id ?? ''),
      name:
        [c.firstName ?? c.first_name, c.lastName ?? c.last_name].filter(Boolean).join(' ') ||
        c.email ||
        'Customer',
      email: String(c.email ?? ''),
      createdAt: c.createdAt ?? c.created_at ?? new Date().toISOString(),
    }));
    const summary =
      customers.length === 0
        ? `No customers found in **${serverMeta.serverName}**.`
        : `Found **${customers.length}** customer(s) in **${serverMeta.serverName}**.`;
    return {
      text: `${summary}\n\n\`\`\`customers_json\n${JSON.stringify({ customers: top }, null, 2)}\n\`\`\``,
      toolCalls,
    };
  }

  if (/\b(product|products|catalog|variant)\b/.test(lower)) {
    const products = await safeList(() => commerce.products.list());
    toolCalls.push({
      id: `tc_${crypto.randomBytes(6).toString('hex')}`,
      name: 'list_products',
      input: { limit: 20 },
      output: { count: products.length },
    });
    const top = products.slice(0, 20).map((p) => ({
      id: String(p.id ?? ''),
      title: String(p.name ?? p.title ?? 'Product'),
      status: String(p.status ?? 'active'),
      createdAt: p.createdAt ?? p.created_at ?? new Date().toISOString(),
    }));
    const summary =
      products.length === 0
        ? `No products found in **${serverMeta.serverName}**.`
        : `Found **${products.length}** product(s) in **${serverMeta.serverName}**.`;
    return {
      text: `${summary}\n\n\`\`\`products_json\n${JSON.stringify({ products: top }, null, 2)}\n\`\`\``,
      toolCalls,
    };
  }

  // Default: live store overview so first-run chat is immediately useful.
  const [orders, customers, products, inventory] = await Promise.all([
    safeList(() => commerce.orders.list()),
    safeList(() => commerce.customers.list()),
    safeList(() => commerce.products.list()),
    safeList(() => commerce.inventory.list()),
  ]);
  toolCalls.push({
    id: `tc_${crypto.randomBytes(6).toString('hex')}`,
    name: 'store_overview',
    input: {},
    output: {
      orders: orders.length,
      customers: customers.length,
      products: products.length,
      inventoryItems: inventory.length,
    },
  });

  const modeLabel = allowApply ? 'read-write (--apply enabled)' : 'preview / read-only';
  return {
    text: [
      `Connected to **${serverMeta.serverName}** (\`${serverMeta.serverId}\`, ${modeLabel}).`,
      '',
      `- **Orders:** ${orders.length}`,
      `- **Customers:** ${customers.length}`,
      `- **Products:** ${products.length}`,
      `- **Inventory SKUs:** ${inventory.length}`,
      '',
      'Ask about **orders**, **inventory / low stock**, **customers**, or **products** — or set `ANTHROPIC_API_KEY` on the server to unlock full multi-step Claude agent execution across all MCP commerce tools.',
    ].join('\n'),
    toolCalls,
  };
}

export class AgentTurnManager {
  /**
   * @param {{
   *   store: import('./store.js').ServerStateStore,
   *   eventBus: import('./event-bus.js').ServerEventBus,
   *   commerce?: any,
   *   dbPath?: string,
   *   allowApply?: boolean,
   *   model?: string,
   *   turnExecutor?: Function | null,
   *   agentStreamFn?: Function | null,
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
    turnExecutor = null,
    agentStreamFn = null,
  }) {
    this.store = store;
    this.eventBus = eventBus;
    this.commerce = commerce;
    this.dbPath = dbPath;
    this.allowApply = Boolean(allowApply);
    this.model = model;
    this.useLlm = useLlm;
    this.turnExecutor = turnExecutor;
    this.agentStreamFn = agentStreamFn;

    /** @type {Map<string, { turnId: string, chatId: string, events: Array<{ id: string, data: Record<string, unknown> }>, done: boolean, createdAt: number, subscribers: Set<import('node:http').ServerResponse>, abortController: AbortController }>} */
    this._turns = new Map();
    /** @type {Map<string, string>} */
    this._activeTurnByChat = new Map();
    /** @type {Map<string, { token: string, chatId: string, toolCallId: string, toolName: string, input: unknown, escalationId: string | null, resolve: (decision: { confirmed: boolean }) => void, createdAt: number }>} */
    this._pendingConfirmations = new Map();
  }

  /**
   * Parse a mobile `Last-Event-ID` header (`<turnId>:<seq>`).
   */
  parseResumeHeader(rawHeader) {
    if (typeof rawHeader !== 'string' || !rawHeader.trim()) return null;
    const trimmed = rawHeader.trim();
    const sep = trimmed.lastIndexOf(':');
    if (sep <= 0) return null;
    const turnId = trimmed.slice(0, sep);
    const seq = Number.parseInt(trimmed.slice(sep + 1), 10);
    if (!turnId || !Number.isFinite(seq) || seq < 0) return null;
    return { turnId, seq };
  }

  /**
   * Stop an active turn for `chatId`, if any.
   */
  cancelChatTurn(chatId) {
    const turnId = this._activeTurnByChat.get(chatId);
    if (!turnId) return false;
    const turn = this._turns.get(turnId);
    if (!turn || turn.done) return false;
    turn.abortController.abort();
    return true;
  }

  /**
   * Resolve an in-flight tool confirmation (either via `confirm_action` or via
   * `/api/ai/loop-escalation` approval resolution).
   */
  resolvePendingConfirmation({
    confirmationToken = null,
    toolCallId = null,
    escalationId = null,
    confirmed,
  }) {
    for (const [key, entry] of this._pendingConfirmations.entries()) {
      const matched =
        (confirmationToken && entry.token === confirmationToken) ||
        (toolCallId && entry.toolCallId === toolCallId) ||
        (escalationId && entry.escalationId === escalationId);
      if (!matched) continue;
      this._pendingConfirmations.delete(key);
      if (entry.escalationId) {
        this.store.resolveEscalation(entry.escalationId, {
          action: confirmed ? 'approve' : 'deny',
          resolution: confirmed ? 'Confirmed in chat' : 'Denied in chat',
        });
        this.eventBus.publish(
          'escalation.resolved',
          {
            escalation_id: entry.escalationId,
            action: confirmed ? 'approve' : 'deny',
            chat_id: entry.chatId,
          },
          { sessionId: entry.chatId },
        );
      }
      entry.resolve({ confirmed: Boolean(confirmed) });
      return entry;
    }
    return null;
  }

  /**
   * Handle `POST /api/ai/agent-chat` (or `/api/ai/nsr-chat`) as an SSE stream.
   */
  async handleChatStream(req, res, body, principal) {
    this._pruneOldTurns();

    const resumeHeader = req.headers?.['last-event-id'];
    const resumeInfo = this.parseResumeHeader(
      Array.isArray(resumeHeader) ? resumeHeader[0] : resumeHeader,
    );

    // 1. Resume existing turn if Last-Event-ID matches a buffered turn.
    if (resumeInfo && this._turns.has(resumeInfo.turnId)) {
      const existingTurn = this._turns.get(resumeInfo.turnId);
      this._attachResponseToTurn(req, res, existingTurn, resumeInfo.seq);
      return;
    }

    const chatId =
      typeof body?.chat_id === 'string' && body.chat_id.trim()
        ? body.chat_id.trim()
        : crypto.randomUUID();

    // 2. If this request carries a `confirm_action` for an in-flight tool gate,
    // settle that confirmation and attach/stream the continuation cleanly.
    const confirmAction =
      body?.confirm_action && typeof body.confirm_action === 'object' ? body.confirm_action : null;
    if (confirmAction) {
      const settled = this.resolvePendingConfirmation({
        confirmationToken: confirmAction.confirmation_token || null,
        toolCallId: confirmAction.tool_call_id || null,
        confirmed: Boolean(confirmAction.confirmed),
      });
      const activeTurnId = this._activeTurnByChat.get(chatId);
      if (settled && activeTurnId && this._turns.has(activeTurnId)) {
        const activeTurn = this._turns.get(activeTurnId);
        this._attachResponseToTurn(req, res, activeTurn, activeTurn.events.length);
        return;
      }

      // If no live suspended promise (e.g. stateless continuation), respond clearly.
      const decisionTurn = this._createTurn(chatId);
      this._attachResponseToTurn(req, res, decisionTurn, 0);
      const reply = confirmAction.confirmed
        ? `Confirmed action \`${confirmAction.tool_call_id || 'action'}\`.`
        : `Cancelled action \`${confirmAction.tool_call_id || 'action'}\` — no changes were applied.`;
      this._emitTurnEvent(decisionTurn, { type: 'session', chat_id: chatId, session_id: chatId });
      this._emitTurnEvent(decisionTurn, { type: 'text_delta', content: reply });
      this.store.appendChatMessage(chatId, { role: 'assistant', body: reply, fromAgent: true });
      this._finishTurn(decisionTurn, { response: reply });
      return;
    }

    const rawMessage = typeof body?.message === 'string' ? body.message.trim() : '';
    if (!rawMessage) {
      res.writeHead(400, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ error: 'Message is required.' }));
      return;
    }

    this.store.ensureChatSession(chatId, {
      principalId: principal?.id || null,
      status: 'running',
    });
    this.store.appendChatMessage(chatId, {
      role: 'user',
      body: rawMessage,
      fromAgent: false,
      metadata: Array.isArray(body?.attachments)
        ? { attachmentCount: body.attachments.length }
        : null,
    });
    this.store.updateChatSession(chatId, { status: 'running' });

    const turn = this._createTurn(chatId);
    this._activeTurnByChat.set(chatId, turn.turnId);
    this._attachResponseToTurn(req, res, turn, 0);

    this.eventBus.publish(
      'turn.started',
      {
        turn_id: turn.turnId,
        chat_id: chatId,
        principal_id: principal?.id || null,
      },
      { sessionId: chatId },
    );

    this._emitTurnEvent(turn, {
      type: 'session',
      chat_id: chatId,
      session_id: body?.session_id || chatId,
    });

    // Run turn asynchronously so client disconnects don't abort buffered execution
    // unless explicitly cancelled, allowing mobile Last-Event-ID resume.
    void this._runTurn({
      turn,
      chatId,
      message: rawMessage,
      sessionId: typeof body?.session_id === 'string' ? body.session_id : null,
      principal,
      persona: body?.mcp_config?.persona || null,
    });
  }

  async _runTurn({ turn, chatId, message, sessionId, principal, persona }) {
    const serverMeta = this.store.getServerMeta();
    let collectedText = '';
    const collectedTools = [];

    const emitDelta = (delta) => {
      if (!delta) return;
      collectedText += delta;
      this._emitTurnEvent(turn, { type: 'text_delta', content: delta });
      this.eventBus.publish(
        'turn.delta',
        { turn_id: turn.turnId, chat_id: chatId, delta },
        { sessionId: chatId },
      );
    };

    const emitToolStart = ({ id, name, input }) => {
      const toolCallId = id || `tc_${crypto.randomBytes(6).toString('hex')}`;
      collectedTools.push({ id: toolCallId, name, input, status: 'running' });
      this._emitTurnEvent(turn, {
        type: 'tool_call',
        tool_call_id: toolCallId,
        tool_name: name,
        input,
        server: 'stateset-commerce',
      });
      this.eventBus.publish(
        'turn.tool_call',
        { turn_id: turn.turnId, chat_id: chatId, tool_call_id: toolCallId, tool_name: name },
        { sessionId: chatId },
      );
      return toolCallId;
    };

    const emitToolResult = ({ id, name, output, isError = false }) => {
      const existing = collectedTools.find((t) => t.id === id);
      if (existing) {
        existing.output = output;
        existing.status = isError ? 'error' : 'completed';
      }
      this._emitTurnEvent(turn, {
        type: isError ? 'tool_error' : 'tool_result',
        tool_call_id: id,
        tool_name: name,
        output,
        is_error: Boolean(isError),
        server: 'stateset-commerce',
      });
      this.eventBus.publish(
        'turn.tool_result',
        {
          turn_id: turn.turnId,
          chat_id: chatId,
          tool_call_id: id,
          tool_name: name,
          is_error: Boolean(isError),
        },
        { sessionId: chatId },
      );
    };

    const requestConfirmation = async ({ toolCallId, toolName, input, hint = null }) => {
      const token = `cfm_${crypto.randomBytes(12).toString('hex')}`;
      const callId = toolCallId || `tc_${crypto.randomBytes(6).toString('hex')}`;

      const escalation = this.store.createEscalation({
        loopId: chatId,
        chatId,
        type: 'tool_approval',
        severity: 'high',
        title: `Approve ${toolName || 'action'}`,
        description: hint || `Agent requested confirmation to run ${toolName || 'tool'}.`,
        toolCallId: callId,
        toolName: toolName || 'tool',
        toolInput: input ?? null,
      });

      this.store.updateChatSession(chatId, { status: 'waiting_approval' });
      this._emitTurnEvent(turn, {
        type: 'confirm_required',
        tool_call_id: callId,
        tool_name: toolName || 'tool',
        confirmation_token: token,
        hint: hint || `Confirm ${toolName || 'action'}`,
        input,
      });
      this.eventBus.publish(
        'escalation.created',
        {
          escalation_id: escalation.id,
          loop_id: chatId,
          chat_id: chatId,
          tool_call_id: callId,
          tool_name: toolName || 'tool',
          title: escalation.title,
        },
        { sessionId: chatId },
      );

      const decision = await new Promise((resolve) => {
        const entry = {
          token,
          chatId,
          toolCallId: callId,
          toolName: toolName || 'tool',
          input,
          escalationId: escalation.id,
          resolve,
          createdAt: Date.now(),
        };
        this._pendingConfirmations.set(token, entry);
        turn.abortController.signal.addEventListener(
          'abort',
          () => {
            if (this._pendingConfirmations.delete(token)) {
              resolve({ confirmed: false });
            }
          },
          { once: true },
        );
      });

      this.store.updateChatSession(chatId, { status: 'running' });
      return Boolean(decision.confirmed);
    };

    try {
      if (typeof this.turnExecutor === 'function') {
        const result = await this.turnExecutor({
          chatId,
          sessionId,
          message,
          principal,
          persona,
          commerce: this.commerce,
          allowApply: this.allowApply,
          signal: turn.abortController.signal,
          emitDelta,
          emitToolStart,
          emitToolResult,
          requestConfirmation,
          emitEvent: (evt) => this._emitTurnEvent(turn, evt),
        });
        if (typeof result?.response === 'string' && !collectedText) {
          emitDelta(result.response);
        }
      } else if (
        typeof this.agentStreamFn === 'function' ||
        (this.useLlm !== false && (this.useLlm === true || hasConfiguredLlmProvider()))
      ) {
        let runStream = this.agentStreamFn;
        if (!runStream) {
          const harness = await import('../claude-harness.js');
          runStream = harness.runAgentStream;
        }
        const history = this.store
          .listChatMessages(chatId, { limit: 40 })
          .slice(0, -1)
          .map((m) => ({ role: m.fromAgent ? 'assistant' : 'user', content: m.body }));

        const stream = runStream({
          request: message,
          dbPath: this.dbPath,
          allowApply: this.allowApply,
          model: this.model,
          resumeSessionId: sessionId || undefined,
          conversationHistory: history,
          abortController: turn.abortController,
          onConfirmRequired: async (reqInfo) =>
            requestConfirmation({
              toolCallId: reqInfo?.toolCallId || reqInfo?.id,
              toolName: reqInfo?.tool || reqInfo?.operation || 'commerce_action',
              input: reqInfo?.details || reqInfo?.input || reqInfo,
              hint: reqInfo?.description || reqInfo?.message || null,
            }),
          onEvent: (event) => {
            if (!event || typeof event !== 'object') return;
            if (event.type === 'message_update' && typeof event.delta === 'string') {
              emitDelta(event.delta);
            } else if (event.type === 'tool_execution_start') {
              emitToolStart({
                id: event.toolCallId,
                name: event.toolName,
                input: event.args,
              });
            } else if (event.type === 'tool_execution_end') {
              emitToolResult({
                id: event.toolCallId,
                name: event.toolName,
                output: event.result,
                isError: Boolean(event.isError),
              });
            } else if (event.type === 'agent_end' && event.sessionId) {
              this.store.updateChatSession(chatId, { session_id: event.sessionId });
              this._emitTurnEvent(turn, {
                type: 'session',
                chat_id: chatId,
                session_id: event.sessionId,
              });
            }
          },
        });

        for await (const _chunk of stream) {
          if (turn.abortController.signal.aborted) break;
        }
      } else {
        const local = await executeLocalCommerceQuery({
          message,
          commerce: this.commerce,
          serverMeta,
          allowApply: this.allowApply,
        });
        for (const tc of local.toolCalls) {
          emitToolStart({ id: tc.id, name: tc.name, input: tc.input });
          emitToolResult({ id: tc.id, name: tc.name, output: tc.output, isError: false });
        }
        emitDelta(local.text);
      }

      if (collectedText) {
        this.store.appendChatMessage(chatId, {
          role: 'assistant',
          body: collectedText,
          fromAgent: true,
          toolCalls: collectedTools.length > 0 ? collectedTools : null,
        });
      }
      this.store.updateChatSession(chatId, { status: 'idle' });
      this._finishTurn(turn, { response: collectedText || null });
      this.eventBus.publish(
        'turn.completed',
        { turn_id: turn.turnId, chat_id: chatId, length: collectedText.length },
        { sessionId: chatId },
      );
    } catch (err) {
      const errorMessage = err instanceof Error ? err.message : String(err);
      this.store.updateChatSession(chatId, { status: 'error' });
      this._emitTurnEvent(turn, { type: 'error', message: errorMessage });
      this._finishTurn(turn, { error: errorMessage });
      this.eventBus.publish(
        'turn.error',
        { turn_id: turn.turnId, chat_id: chatId, error: errorMessage },
        { sessionId: chatId },
      );
    } finally {
      if (this._activeTurnByChat.get(chatId) === turn.turnId) {
        this._activeTurnByChat.delete(chatId);
      }
    }
  }

  _createTurn(chatId) {
    const turnId = `turn_${crypto.randomBytes(8).toString('hex')}`;
    const turn = {
      turnId,
      chatId,
      events: [],
      done: false,
      createdAt: Date.now(),
      subscribers: new Set(),
      abortController: new AbortController(),
    };
    this._turns.set(turnId, turn);
    return turn;
  }

  _attachResponseToTurn(req, res, turn, afterSeq = 0) {
    res.writeHead(200, {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache, no-transform',
      Connection: 'keep-alive',
      'X-Accel-Buffering': 'no',
    });

    // Replay events after `afterSeq`.
    const startIdx = Math.max(0, Math.min(afterSeq, turn.events.length));
    for (let i = startIdx; i < turn.events.length; i += 1) {
      const frame = turn.events[i];
      if (!res.writableEnded) {
        res.write(`id: ${frame.id}\ndata: ${JSON.stringify(frame.data)}\n\n`);
      }
    }

    if (turn.done) {
      if (!res.writableEnded) res.end();
      return;
    }

    turn.subscribers.add(res);
    const keepalive = setInterval(() => {
      try {
        if (!res.writableEnded) {
          res.write(':ping\n\n');
        }
      } catch {
        clearInterval(keepalive);
        turn.subscribers.delete(res);
      }
    }, KEEPALIVE_INTERVAL_MS);
    keepalive.unref?.();

    const cleanup = () => {
      clearInterval(keepalive);
      turn.subscribers.delete(res);
    };
    req.on('close', cleanup);
    res.on('close', cleanup);
    res.on('error', cleanup);
  }

  _emitTurnEvent(turn, data) {
    if (turn.done) return;
    const seq = turn.events.length + 1;
    const id = `${turn.turnId}:${seq}`;
    const frame = { id, data };
    turn.events.push(frame);
    const serialized = `id: ${id}\ndata: ${JSON.stringify(data)}\n\n`;
    for (const res of [...turn.subscribers]) {
      try {
        if (!res.writableEnded) {
          res.write(serialized);
        }
      } catch {
        turn.subscribers.delete(res);
      }
    }
  }

  _finishTurn(turn, { response = null, error = null } = {}) {
    if (turn.done) return;
    if (!error) {
      this._emitTurnEvent(turn, {
        type: 'done',
        chat_id: turn.chatId,
        ...(response ? { response } : {}),
      });
    }
    turn.done = true;
    for (const res of [...turn.subscribers]) {
      try {
        if (!res.writableEnded) {
          res.end();
        }
      } catch {
        // Ignore close error.
      }
    }
    turn.subscribers.clear();
  }

  _pruneOldTurns() {
    const cutoff = Date.now() - TURN_BUFFER_TTL_MS;
    for (const [turnId, turn] of this._turns.entries()) {
      if (turn.done && turn.createdAt < cutoff) {
        this._turns.delete(turnId);
      }
    }
    if (this._turns.size > MAX_BUFFERED_TURNS) {
      const doneTurns = [...this._turns.values()]
        .filter((t) => t.done)
        .sort((a, b) => a.createdAt - b.createdAt);
      const excess = this._turns.size - MAX_BUFFERED_TURNS;
      for (const old of doneTurns.slice(0, excess)) {
        this._turns.delete(old.turnId);
      }
    }
  }

  closeAll() {
    for (const turn of this._turns.values()) {
      if (!turn.done) {
        turn.abortController.abort();
        this._finishTurn(turn, { error: 'Server shutting down' });
      }
    }
    for (const [token, entry] of this._pendingConfirmations.entries()) {
      this._pendingConfirmations.delete(token);
      entry.resolve({ confirmed: false });
    }
  }
}
