import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { execFile, execFileSync } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);

import { createIcommerceServer } from '../../src/server/console-server.js';
import { ServerStateStore } from '../../src/server/store.js';
import { loadKernelConfig } from '../../src/kernel-config.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SERVER_BIN = path.resolve(__dirname, '../../bin/stateset-server.js');

async function readSseFrames(response) {
  const text = await response.text();
  const blocks = text.split('\n\n').filter((b) => b.trim() && !b.trim().startsWith(':'));
  return blocks.map((block) => {
    let id = null;
    let event = null;
    let data = '';
    for (const line of block.split('\n')) {
      if (line.startsWith('id:')) id = line.slice(3).trim();
      else if (line.startsWith('event:')) event = line.slice(6).trim();
      else if (line.startsWith('data:')) data += line.slice(5).trimStart();
    }
    return { id, event, data: data ? JSON.parse(data) : null };
  });
}

test('iCommerce Server satisfies mobile backend anonymous contract, pairing, and revocation', async () => {
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Test Store Server',
    enableMcp: false,
    bootstrapPrincipals: [
      { name: 'Admin CLI', role: 'admin', token: 'ss_srv_bootstrap_admin_token' },
    ],
  });

  try {
    const info = await server.start();
    const base = info.url;

    // 1. Anonymous backend probe contract (matches stateset-console-mobile/scripts/check-mobile-backend.js)
    const meAnon = await fetch(`${base}/api/auth/me`);
    assert.equal(meAnon.status, 200);
    assert.deepEqual(await meAnon.json(), { authenticated: false });

    for (const protectedRoute of [
      '/api/mobile/attention',
      '/api/mobile/records',
      '/api/mobile/search',
      '/api/mobile/orchestration',
    ]) {
      const r = await fetch(`${base}${protectedRoute}`);
      assert.equal(r.status, 401, `expected 401 on ${protectedRoute}`);
    }

    // 2. Admin mints a one-time pairing code + QR deep link
    const pairCreateRes = await fetch(`${base}/api/server/pairings`, {
      method: 'POST',
      headers: {
        Authorization: 'Bearer ss_srv_bootstrap_admin_token',
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ label: 'Test iPhone', role: 'operator' }),
    });
    assert.equal(pairCreateRes.status, 201);
    const pairCreated = await pairCreateRes.json();
    assert.ok(pairCreated.code);
    assert.ok(pairCreated.deepLink.startsWith('stateset-console://connect?'));

    // 3. iPhone exchanges one-time code for a revocable bearer token + session cookie
    const pairExchangeRes = await fetch(`${base}/api/auth/pair`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: pairCreated.code, deviceName: 'iPhone 16', clientType: 'ios' }),
    });
    assert.equal(pairExchangeRes.status, 200);
    const setCookie = pairExchangeRes.headers.get('set-cookie') || '';
    assert.match(setCookie, /stateset_session=/);
    const paired = await pairExchangeRes.json();
    assert.equal(paired.success, true);
    assert.equal(paired.authenticated, true);
    assert.equal(paired.orgId, info.serverId);
    assert.equal(paired.organization.name, 'Test Store Server');
    assert.ok(paired.token.startsWith('ss_srv_'));

    // Replay of pairing code fails
    const replayRes = await fetch(`${base}/api/auth/pair`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: pairCreated.code }),
    });
    assert.equal(replayRes.status, 401);

    // Paired token works on /api/auth/me and /api/mobile/orchestration
    const meAuthed = await fetch(`${base}/api/auth/me`, {
      headers: { Authorization: `Bearer ${paired.token}` },
    });
    assert.equal(meAuthed.status, 200);
    const profile = await meAuthed.json();
    assert.equal(profile.authenticated, true);
    assert.equal(profile.userId, paired.principal.id);

    // 4. Admin revokes the iPhone principal → token immediately returns 401
    const revokeRes = await fetch(`${base}/api/server/clients/${paired.principal.id}`, {
      method: 'DELETE',
      headers: { Authorization: 'Bearer ss_srv_bootstrap_admin_token' },
    });
    assert.equal(revokeRes.status, 200);

    const afterRevoke = await fetch(`${base}/api/auth/me`, {
      headers: { Authorization: `Bearer ${paired.token}` },
    });
    assert.deepEqual(await afterRevoke.json(), { authenticated: false });
  } finally {
    await server.close();
  }
});

test('iCommerce Server streams chat SSE, resumes via Last-Event-ID, and handles interactive approvals', async () => {
  const adminToken = 'ss_srv_chat_test_token_12345';
  let confirmDecisionObserved = null;

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Streaming Store',
    enableMcp: false,
    bootstrapPrincipals: [{ name: 'Operator', role: 'admin', token: adminToken }],
    turnExecutor: async ({
      message,
      emitDelta,
      emitToolStart,
      emitToolResult,
      requestConfirmation,
    }) => {
      if (message.includes('refund')) {
        const tcId = emitToolStart({
          name: 'create_refund',
          input: { orderId: 'ORD-42', amount: '95.00' },
        });
        const approved = await requestConfirmation({
          toolCallId: tcId,
          toolName: 'create_refund',
          input: { orderId: 'ORD-42', amount: '95.00' },
          hint: 'Approve $95.00 refund for ORD-42',
        });
        confirmDecisionObserved = approved;
        emitToolResult({
          id: tcId,
          name: 'create_refund',
          output: approved ? { refunded: true } : { cancelled: true },
          isError: !approved,
        });
        emitDelta(approved ? 'Refund issued for ORD-42.' : 'Refund cancelled.');
        return;
      }
      emitDelta('Chunk 1 ');
      emitDelta('Chunk 2');
    },
  });

  try {
    const info = await server.start();
    const headers = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Standard SSE streaming chat + persistence + Last-Event-ID replay
    const chatRes = await fetch(`${info.url}/api/ai/agent-chat`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ chat_id: 'chat-sse-1', message: 'Check store status' }),
    });
    assert.equal(chatRes.status, 200);
    const frames = await readSseFrames(chatRes);
    const textDeltas = frames
      .filter((f) => f.data?.type === 'text_delta')
      .map((f) => f.data.content);
    assert.deepEqual(textDeltas, ['Chunk 1 ', 'Chunk 2']);
    assert.ok(frames.some((f) => f.data?.type === 'done'));

    // Resume after frame 2 (`<turnId>:2`) should replay only frames after seq 2.
    const secondFrameId = frames[1].id;
    assert.match(secondFrameId, /^turn_[0-9a-f]+:2$/);
    const resumeRes = await fetch(`${info.url}/api/ai/agent-chat`, {
      method: 'POST',
      headers: { ...headers, 'Last-Event-ID': secondFrameId },
      body: JSON.stringify({ chat_id: 'chat-sse-1', message: 'Check store status' }),
    });
    const resumedFrames = await readSseFrames(resumeRes);
    assert.equal(resumedFrames.length, frames.length - 2);
    assert.deepEqual(
      resumedFrames.filter((f) => f.data?.type === 'text_delta').map((f) => f.data.content),
      ['Chunk 2'],
    );

    // Messages persisted to /api/chats and /api/chats/:id/messages
    const chats = await (await fetch(`${info.url}/api/chats`, { headers })).json();
    assert.equal(chats.sessions.length, 1);
    assert.equal(chats.sessions[0].chat_id, 'chat-sse-1');
    const msgs = await (
      await fetch(`${info.url}/api/chats/chat-sse-1/messages`, { headers })
    ).json();
    assert.equal(msgs.messages.length, 2);
    assert.equal(msgs.messages[1].body, 'Chunk 1 Chunk 2');

    // 2. Interactive approval escalation: start turn, approve via /api/ai/loop-escalation, watch stream finish
    const approvalTurnPromise = fetch(`${info.url}/api/ai/agent-chat`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ chat_id: 'chat-approval-1', message: 'Please refund ORD-42' }),
    }).then(readSseFrames);

    // Wait briefly for escalation to appear in /api/ai/escalation-queue
    let pendingEsc = null;
    for (let i = 0; i < 30; i += 1) {
      const q = await (await fetch(`${info.url}/api/ai/escalation-queue`, { headers })).json();
      if (q.items.length > 0) {
        pendingEsc = q.items[0];
        assert.equal(q.coverage_complete, true);
        assert.equal(q.total, 1);
        break;
      }
      await new Promise((r) => setTimeout(r, 25));
    }
    assert.ok(pendingEsc, 'expected pending escalation in queue');

    // Approve from iPhone Approvals tab API
    const resolveRes = await fetch(`${info.url}/api/ai/loop-escalation`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ escalation_id: pendingEsc.id, action: 'approve' }),
    });
    assert.equal(resolveRes.status, 200);
    const resolvedBody = await resolveRes.json();
    assert.equal(resolvedBody.success, true);
    assert.equal(resolvedBody.should_resume, true);

    const approvalFrames = await approvalTurnPromise;
    assert.equal(confirmDecisionObserved, true);
    assert.ok(approvalFrames.some((f) => f.data?.type === 'confirm_required'));
    assert.ok(
      approvalFrames.some(
        (f) => f.data?.type === 'text_delta' && f.data.content === 'Refund issued for ORD-42.',
      ),
    );
  } finally {
    await server.close();
  }
});

test('iCommerce Server serves live MCP /mcp, commerce direct queries, loops, schedules, and /api/events', async () => {
  const adminToken = 'ss_srv_full_stack_token_999';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Agentic Commerce Node',
    seedDemo: true,
    enableMcp: true,
    useLlm: false,
    trustTailscaleHeaders: true,
    bootstrapPrincipals: [{ name: 'Owner', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const headers = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Live direct commerce store query without Anthropic key returns real orders_json card
    const chatRes = await fetch(`${info.url}/api/ai/agent-chat`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ chat_id: 'chat-orders', message: 'Show recent orders' }),
    });
    const frames = await readSseFrames(chatRes);
    const fullText = frames
      .filter((f) => f.data?.type === 'text_delta')
      .map((f) => f.data.content)
      .join('');
    assert.match(fullText, /```orders_json/);

    // 2. Tailscale Serve identity header works over loopback without a bearer token
    const tsMe = await fetch(`${info.url}/api/auth/me`, {
      headers: {
        'Tailscale-User-Login': 'dom@stateset.com',
        'Tailscale-User-Name': 'Dom',
      },
    });
    const tsProfile = await tsMe.json();
    assert.equal(tsProfile.authenticated, true);
    assert.equal(tsProfile.user.tailscaleLogin, 'dom@stateset.com');

    // 3. Autonomous loops + Schedules + Workspace APIs
    const startLoop = await (
      await fetch(`${info.url}/api/ai/loop-start`, {
        method: 'POST',
        headers: { ...headers, 'Idempotency-Key': 'loop-key-1' },
        body: JSON.stringify({ chat_id: 'chat-orders', task: 'Monitor late shipments' }),
      })
    ).json();
    assert.equal(startLoop.success, true);

    const records = await (
      await fetch(`${info.url}/api/mobile/records?source=loops`, { headers })
    ).json();
    assert.equal(records.items.length, 1);
    assert.equal(records.complete, true);

    const sched = await (
      await fetch(`${info.url}/api/autonomous/schedules`, {
        method: 'POST',
        headers,
        body: JSON.stringify({
          name: 'Daily Stock Check',
          task: 'Check reorder points',
          interval_minutes: 1440,
        }),
      })
    ).json();
    assert.equal(sched.success, true);

    const runRes = await (
      await fetch(`${info.url}/api/autonomous/schedules/${sched.schedule.id}/run`, {
        method: 'POST',
        headers,
      })
    ).json();
    assert.equal(runRes.success, true);

    // 4. MCP config GET + PUT
    const mcpCfg = await (await fetch(`${info.url}/api/ai/mcp-config`, { headers })).json();
    assert.ok(mcpCfg.servers.some((s) => s.id === 'stateset-commerce'));

    // 5. Streamable HTTP MCP `/mcp` responds to JSON-RPC initialize on the SAME server!
    const mcpInit = await fetch(`${info.url}/mcp`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${adminToken}`,
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
      },
      body: JSON.stringify({
        jsonrpc: '2.0',
        id: 1,
        method: 'initialize',
        params: {
          protocolVersion: '2025-03-26',
          capabilities: {},
          clientInfo: { name: 'icommerce-test', version: '1.0.0' },
        },
      }),
    });
    assert.equal(mcpInit.status, 200);
    const mcpText = await mcpInit.text();
    assert.match(mcpText, /stateset-commerce/i);

    // 6. Rex-style `/api/events` SSE stream replays historical events from Last-Event-ID
    const abortCtrl = new AbortController();
    const evRes = await fetch(`${info.url}/api/events`, {
      headers: {
        Authorization: `Bearer ${adminToken}`,
        'Last-Event-ID': '1',
      },
      signal: abortCtrl.signal,
    });
    assert.equal(evRes.status, 200);
    const reader = evRes.body.getReader();
    const { value } = await reader.read();
    abortCtrl.abort();
    const chunk = new TextDecoder().decode(value);
    assert.match(chunk, /:connected|event:/);
  } finally {
    await server.close();
  }
});

test('stateset-server CLI start, status, pair, clients, and stop lifecycle works end-to-end', () => {
  const tmpState = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-cli-srv-'));
  try {
    const startOut = JSON.parse(
      execFileSync(
        process.execPath,
        [
          SERVER_BIN,
          'start',
          '--state-dir',
          tmpState,
          '--port',
          '0',
          '--name',
          'CLI Lifecycle Box',
          '--no-mcp',
          '--json',
        ],
        { encoding: 'utf8', timeout: 15_000 },
      ),
    );
    assert.equal(startOut.started, true);
    assert.ok(startOut.pid > 0);
    assert.equal(startOut.serverName, 'CLI Lifecycle Box');

    const statusOut = JSON.parse(
      execFileSync(process.execPath, [SERVER_BIN, 'status', '--state-dir', tmpState, '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    assert.equal(statusOut.reachable, true);
    assert.equal(statusOut.info.serverName, 'CLI Lifecycle Box');

    const pairOut = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'pair', '--state-dir', tmpState, '--label', 'Dom iPhone', '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.ok(pairOut.code);
    assert.ok(pairOut.deepLink.startsWith('stateset-console://connect?'));

    const clientsOut = JSON.parse(
      execFileSync(process.execPath, [SERVER_BIN, 'clients', '--state-dir', tmpState, '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    assert.ok(clientsOut.principals.length >= 1);

    // 4. CLI store, chat, and approvals commands against the live background server
    const storeOut = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'store', 'summary', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(typeof storeOut.counts.orders, 'number');

    const approvalsOut = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'approvals', 'ls', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(approvalsOut.total, 0);

    const whAdd = JSON.parse(
      execFileSync(
        process.execPath,
        [
          SERVER_BIN,
          'webhooks',
          'add',
          'shopify',
          '--auto-task',
          'Check {{source}} {{event_type}}',
          '--state-dir',
          tmpState,
          '--json',
        ],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(whAdd.success, true);
    assert.equal(whAdd.webhook.source, 'shopify');
    assert.equal(whAdd.webhook.autoTask, 'Check {{source}} {{event_type}}');
    assert.ok(whAdd.webhook.secret);

    const recentEvents = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'events', '--recent', '-n', '10', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.ok(Array.isArray(recentEvents.events));
    assert.ok(recentEvents.lastSeq >= 1);

    const backupOut = JSON.parse(
      execFileSync(process.execPath, [SERVER_BIN, 'backup', '--state-dir', tmpState, '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    assert.equal(backupOut.success, true);
    assert.ok(backupOut.backup.id.startsWith('bkp_'));
    assert.ok(backupOut.backup.totalBytes > 0);

    const backupsList = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'backup', 'ls', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.ok(backupsList.backups.some((b) => b.id === backupOut.backup.id));

    const whList = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'webhooks', 'ls', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.ok(whList.sources.some((s) => s.source === 'shopify'));

    const whRm = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'webhooks', 'remove', 'shopify', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(whRm.success, true);

    const doctorOut = JSON.parse(
      execFileSync(process.execPath, [SERVER_BIN, 'doctor', '--state-dir', tmpState, '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    assert.equal(doctorOut.ok, true);
    assert.ok(doctorOut.checks.some((c) => c.id === 'state_db' && c.status === 'pass'));
    assert.ok(doctorOut.checks.some((c) => c.id === 'backups' && c.status === 'pass'));

    const mcpCfgOut = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'mcp-config', '--label', 'Claude Desktop', '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(mcpCfgOut.success, true);
    assert.equal(mcpCfgOut.principal.role, 'agent');
    assert.ok(mcpCfgOut.mcpUrl.endsWith('/mcp'));
    assert.ok(mcpCfgOut.mcpConfig.mcpServers);

    const csvOut = execFileSync(
      process.execPath,
      [SERVER_BIN, 'store', 'export', 'orders', '--state-dir', tmpState],
      { encoding: 'utf8', timeout: 10_000 },
    );
    assert.match(csvOut, /^id,orderNumber,status,currency,totalAmount/);

    const stopOut = JSON.parse(
      execFileSync(process.execPath, [SERVER_BIN, 'stop', '--state-dir', tmpState, '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    assert.equal(stopOut.stopped, true);

    const restoreOut = JSON.parse(
      execFileSync(
        process.execPath,
        [SERVER_BIN, 'restore', backupOut.backup.id, '--state-dir', tmpState, '--json'],
        { encoding: 'utf8', timeout: 10_000 },
      ),
    );
    assert.equal(restoreOut.restored, true);
    assert.equal(restoreOut.backupId, backupOut.backup.id);
  } finally {
    // Ensure process stopped even if an assertion failed mid-test.
    try {
      execFileSync(process.execPath, [SERVER_BIN, 'stop', '--state-dir', tmpState], {
        stdio: 'ignore',
        timeout: 5_000,
      });
    } catch {
      // Ignore cleanup error.
    }
    fs.rmSync(tmpState, { recursive: true, force: true });
  }
});

test('ServerAutonomousRunner executes loops, pauses on escalation, resumes with guidance, ticks schedules, and powers live analytics', async () => {
  const adminToken = 'ss_srv_runner_analytics_token_777';
  const observedGuidance = [];

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Autonomous Analytics Box',
    seedDemo: true,
    enableMcp: false,
    useLlm: false,
    enableSchedulerTicker: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
    loopExecutor: async ({ iteration, guidance, requestEscalation }) => {
      observedGuidance.push(guidance);
      if (iteration === 1) {
        requestEscalation({
          title: 'Approve high-value vendor PO',
          description: 'PO total exceeds $2,500 threshold',
          toolName: 'create_purchase_order',
          toolInput: { amount: '3100.00' },
        });
        return {
          escalated: true,
          summary: 'Paused awaiting PO approval',
          promptTokens: 40,
          completionTokens: 20,
        };
      }
      return {
        summary: `Completed PO after operator guidance: ${guidance}`,
        promptTokens: 60,
        completionTokens: 45,
      };
    },
  });

  try {
    const info = await server.start();
    const headers = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Start autonomous loop → iteration 1 triggers escalation and pauses at needs_review
    const started = await (
      await fetch(`${info.url}/api/ai/loop-start`, {
        method: 'POST',
        headers: { ...headers, 'Idempotency-Key': 'po-loop-1' },
        body: JSON.stringify({ chat_id: 'chat-po', task: 'Replenish low-stock SKUs' }),
      })
    ).json();
    assert.equal(started.success, true);

    let esc = null;
    for (let i = 0; i < 40; i += 1) {
      const q = await (await fetch(`${info.url}/api/ai/escalation-queue`, { headers })).json();
      if (q.items.length > 0) {
        esc = q.items[0];
        break;
      }
      await new Promise((r) => setTimeout(r, 25));
    }
    assert.ok(esc, 'expected loop escalation to be created');
    assert.equal(esc.loop_id, started.loop_id);

    // 2. Operator modifies & approves → loop automatically resumes iteration 2 with modified_approach!
    const resolveRes = await (
      await fetch(`${info.url}/api/ai/loop-escalation`, {
        method: 'POST',
        headers,
        body: JSON.stringify({
          escalation_id: esc.id,
          action: 'modify',
          modified_approach: 'Cap PO at $2,000',
        }),
      })
    ).json();
    assert.equal(resolveRes.success, true);
    assert.equal(resolveRes.should_resume, true);
    assert.equal(resolveRes.resume_dispatched, true);

    // Wait for loop completion
    let detail = null;
    for (let i = 0; i < 40; i += 1) {
      detail = await (
        await fetch(
          `${info.url}/api/ai/loop-history?loop_id=${encodeURIComponent(started.loop_id)}`,
          {
            headers,
          },
        )
      ).json();
      if (detail.loop?.status === 'completed') break;
      await new Promise((r) => setTimeout(r, 25));
    }
    assert.equal(detail.loop.status, 'completed');
    assert.equal(detail.iterations.length, 2);
    assert.ok(detail.checkpoints.length >= 2);
    assert.equal(detail.analytics.total_iterations, 2);
    assert.equal(detail.analytics.total_tokens, 165);
    assert.deepEqual(observedGuidance, [null, 'Cap PO at $2,000']);

    // 3. Schedule ticker runs due schedules automatically
    const sched = server.store.createSchedule({
      name: 'Due Inventory Sweep',
      task: 'Check inventory status',
      intervalMinutes: 60,
      isActive: true,
    });
    server.store.updateSchedule(sched.id, {
      next_run_at: new Date(Date.now() - 10_000).toISOString(),
    });
    const runs = await server.loopRunner.tickSchedules();
    assert.equal(runs.length, 1);
    assert.equal(runs[0].trigger, 'scheduled');
    assert.equal(runs[0].status, 'completed');

    // 4. Real analytics + direct /api/commerce/* inspection
    const chatRes = await fetch(`${info.url}/api/ai/agent-chat`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ chat_id: 'chat-analytics', message: 'Check inventory stock' }),
    });
    await chatRes.text();

    const [summary, overTime, toolUsage, orgAnalytics, storeSummary] = await Promise.all([
      fetch(`${info.url}/api/analytics/summary?range=7d`, { headers }).then((r) => r.json()),
      fetch(`${info.url}/api/analytics/messages-over-time?range=7d`, { headers }).then((r) =>
        r.json(),
      ),
      fetch(`${info.url}/api/analytics/tool-usage?range=7d`, { headers }).then((r) => r.json()),
      fetch(`${info.url}/api/ai/org-analytics?range=7d`, { headers }).then((r) => r.json()),
      fetch(`${info.url}/api/commerce/summary`, { headers }).then((r) => r.json()),
    ]);

    assert.ok(summary.totalMessages >= 2);
    assert.ok(summary.totalToolCalls >= 1);
    assert.equal(summary.period.range, '7d');
    assert.ok(overTime.data.length >= 1);
    assert.ok(toolUsage.total >= 1);
    assert.equal(toolUsage.data[0].tool, 'list_inventory');
    assert.ok(orgAnalytics.completed_loops >= 1);
    assert.ok(storeSummary.counts.products >= 1);
  } finally {
    await server.close();
  }
});

test('iCommerce Server verifies inbound HMAC webhooks, persists history, and broadcasts live events', async () => {
  const adminToken = 'ss_srv_webhook_admin_token_101';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Webhook Receiver Box',
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const authHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Register Shopify and Stripe webhook sources
    const shopifyRes = await fetch(`${info.url}/api/server/webhooks`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({
        source: 'shopify',
        secret: 'shpss_test_secret_123',
        description: 'Main storefront',
      }),
    });
    assert.equal(shopifyRes.status, 201);
    const shopifyCreated = await shopifyRes.json();
    assert.equal(shopifyCreated.webhook.source, 'shopify');

    const stripeRes = await fetch(`${info.url}/api/server/webhooks`, {
      method: 'POST',
      headers: authHeaders,
      body: JSON.stringify({ source: 'stripe', secret: 'whsec_test_secret_456' }),
    });
    assert.equal(stripeRes.status, 201);

    // 2. Reject unknown source and bad signature
    const unknownRes = await fetch(`${info.url}/api/webhooks/unknown`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ok: true }),
    });
    assert.equal(unknownRes.status, 404);

    const badSigRes = await fetch(`${info.url}/api/webhooks/shopify`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Shopify-Hmac-Sha256': 'not-a-valid-hmac',
      },
      body: JSON.stringify({ id: 999 }),
    });
    assert.equal(badSigRes.status, 401);

    // 3. Verified Shopify HMAC-SHA256 (base64) delivery
    const shopifyBody = JSON.stringify({ id: 1001, total_price: '129.99' });
    const shopifyHmac = crypto
      .createHmac('sha256', 'shpss_test_secret_123')
      .update(shopifyBody)
      .digest('base64');
    const okShopify = await fetch(`${info.url}/api/webhooks/shopify`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Shopify-Topic': 'orders/paid',
        'X-Shopify-Hmac-Sha256': shopifyHmac,
      },
      body: shopifyBody,
    });
    assert.equal(okShopify.status, 200);
    const okShopifyData = await okShopify.json();
    assert.equal(okShopifyData.success, true);
    assert.equal(okShopifyData.event_type, 'orders/paid');

    // 4. Verified Stripe timestamped signature delivery (`t=...,v1=...`)
    const stripeBody = JSON.stringify({ id: 'evt_1', type: 'payment_intent.succeeded' });
    const ts = String(Math.floor(Date.now() / 1000));
    const stripeSig = crypto
      .createHmac('sha256', 'whsec_test_secret_456')
      .update(`${ts}.${stripeBody}`)
      .digest('hex');
    const okStripe = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Stripe-Signature': `t=${ts},v1=${stripeSig}`,
      },
      body: stripeBody,
    });
    assert.equal(okStripe.status, 200);
    const okStripeData = await okStripe.json();
    assert.equal(okStripeData.event_type, 'payment_intent.succeeded');

    // 5. Persisted events visible via admin API AND on server event bus
    const listed = await (
      await fetch(`${info.url}/api/server/webhooks`, { headers: authHeaders })
    ).json();
    assert.equal(listed.sources.length, 2);
    assert.equal(listed.recentEvents.length, 2);

    const events = server.store.listEventsSince(0, { limit: 100 });
    assert.ok(events.some((e) => e.type === 'commerce.webhook.shopify'));
    assert.ok(events.some((e) => e.type === 'commerce.webhook.stripe'));

    // 6. Delete webhook source → subsequent POST returns 404
    const delRes = await fetch(`${info.url}/api/server/webhooks/stripe`, {
      method: 'DELETE',
      headers: authHeaders,
    });
    assert.equal(delRes.status, 200);

    const afterDel = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Stripe-Signature': `t=${ts},v1=${stripeSig}`,
      },
      body: stripeBody,
    });
    assert.equal(afterDel.status, 404);
  } finally {
    await server.close();
  }
});

test('iCommerce Server enforces --apply gate on commerce mutations and strict kernel policy on /mcp', async () => {
  const adminToken = 'ss_srv_governed_ops_token_202';

  // 1. Preview mode (allowApply: false) refuses direct commerce mutations with 403 previewOnly
  const previewServer = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Preview Store',
    seedDemo: true,
    allowApply: false,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await previewServer.start();
    const headers = { Authorization: `Bearer ${adminToken}`, 'Content-Type': 'application/json' };
    const cust = await previewServer.commerce.customers.create({
      email: 'preview-buyer@example.com',
      firstName: 'Preview',
      lastName: 'Buyer',
    });
    const prod = await previewServer.commerce.products.create({
      name: 'Preview Widget',
      variants: [{ sku: 'PRV-001', name: 'Preview Widget', price: 29.99 }],
    });
    await previewServer.commerce.products.activate(prod.id);
    await previewServer.commerce.inventory.createItem({
      sku: 'PRV-001',
      name: 'Preview Widget',
      initialQuantity: 20,
    });
    const createdOrder = await previewServer.commerce.orders.create({
      customerId: cust.id,
      items: [{ sku: 'PRV-001', name: 'Preview Widget', quantity: 1, unitPrice: 29.99 }],
      currency: 'USD',
    });

    const sku = 'PRV-001';
    const orderId = createdOrder.id;

    const adjBlocked = await fetch(
      `${info.url}/api/commerce/inventory/${encodeURIComponent(sku)}/adjust`,
      {
        method: 'POST',
        headers,
        body: JSON.stringify({ delta: 5, reason: 'Restock' }),
      },
    );
    assert.equal(adjBlocked.status, 403);
    assert.equal((await adjBlocked.json()).previewOnly, true);

    const shipBlocked = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(orderId)}/ship`,
      {
        method: 'POST',
        headers,
        body: JSON.stringify({ trackingNumber: '1Z999' }),
      },
    );
    assert.equal(shipBlocked.status, 403);
    assert.equal((await shipBlocked.json()).previewOnly, true);

    const cancelBlocked = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(orderId)}/cancel`,
      {
        method: 'POST',
        headers,
      },
    );
    assert.equal(cancelBlocked.status, 403);
    assert.equal((await cancelBlocked.json()).previewOnly, true);
  } finally {
    await previewServer.close();
  }

  // 2. Apply mode + strict kernel policy enforces governed writes and publishes live commerce events
  const repoRoot = path.resolve(__dirname, '../../..');
  const kernel = loadKernelConfig({
    policyPath: path.join(repoRoot, 'kernel/examples/strict-policy.json'),
    principalPath: path.join(repoRoot, 'kernel/examples/strict-principal.json'),
    storeId: 'store:replace-me',
  });
  kernel.principal.capabilities.push('inventory.adjust');
  kernel.policy.commands['inventory.adjust'] = {
    ...kernel.policy.commands['inventory.item.create'],
    required_capabilities: ['inventory.adjust'],
  };

  const liveServer = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Governed Production Store',
    toolProfile: 'all',
    seedDemo: true,
    allowApply: true,
    enableMcp: true,
    useLlm: false,
    kernel,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await liveServer.start();
    const headers = { Authorization: `Bearer ${adminToken}`, 'Content-Type': 'application/json' };

    const health = await (await fetch(`${info.url}/health`)).json();
    assert.equal(health.kernel.enabled, true);
    assert.equal(health.kernel.strict, true);
    assert.equal(health.kernel.storeId, 'store:replace-me');
    assert.equal(health.kernel.principalId, 'agent:replace-me');

    const cust = await liveServer.commerce.customers.create({
      email: 'live-buyer@example.com',
      firstName: 'Live',
      lastName: 'Buyer',
    });
    const prod = await liveServer.commerce.products.create({
      name: 'Live Widget',
      variants: [{ sku: 'LIVE-001', name: 'Live Widget', price: 49.99 }],
    });
    await liveServer.commerce.products.activate(prod.id);
    await liveServer.commerce.inventory.createItem({
      sku: 'LIVE-001',
      name: 'Live Widget',
      initialQuantity: 40,
    });
    const orderToShip = await liveServer.commerce.orders.create({
      customerId: cust.id,
      items: [{ sku: 'LIVE-001', name: 'Live Widget', quantity: 1, unitPrice: 49.99 }],
      currency: 'USD',
    });
    const orderToCancel = await liveServer.commerce.orders.create({
      customerId: cust.id,
      items: [{ sku: 'LIVE-001', name: 'Live Widget', quantity: 1, unitPrice: 49.99 }],
      currency: 'USD',
    });

    const adjOk = await fetch(`${info.url}/api/commerce/inventory/LIVE-001/adjust`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ delta: 10, reason: 'Warehouse cycle count' }),
    });
    assert.equal(adjOk.status, 200);
    assert.equal((await adjOk.json()).success, true);

    const shipOk = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(orderToShip.id)}/ship`,
      {
        method: 'POST',
        headers,
        body: JSON.stringify({ trackingNumber: '1ZTRACK123' }),
      },
    );
    assert.equal(shipOk.status, 200);
    const shipBody = await shipOk.json();
    assert.equal(shipBody.success, true);
    assert.equal(shipBody.order.status, 'shipped');

    const cancelOk = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(orderToCancel.id)}/cancel`,
      {
        method: 'POST',
        headers,
      },
    );
    assert.equal(cancelOk.status, 200);
    const cancelBody = await cancelOk.json();
    assert.equal(cancelBody.success, true);
    assert.equal(cancelBody.order.status, 'cancelled');

    // Verify /mcp works under strict kernel mode and emits commerce.mcp.request
    const mcpInit = await fetch(`${info.url}/mcp`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${adminToken}`,
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
      },
      body: JSON.stringify({
        jsonrpc: '2.0',
        id: 1,
        method: 'initialize',
        params: {
          protocolVersion: '2025-03-26',
          capabilities: {},
          clientInfo: { name: 'strict-kernel-test', version: '1.0.0' },
        },
      }),
    });
    assert.equal(mcpInit.status, 200);

    async function kernelCall(name, args, key) {
      const reply = await fetch(info.url + '/mcp', {
        method: 'POST',
        headers: {
          ...headers,
          Accept: 'application/json, text/event-stream',
          'MCP-Protocol-Version': '2026-07-28',
          'Mcp-Method': 'tools/call',
          'Mcp-Name': name,
        },
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 2,
          method: 'tools/call',
          params: {
            name,
            arguments: args,
            _meta: {
              'io.modelcontextprotocol/protocolVersion': '2026-07-28',
              'io.modelcontextprotocol/clientInfo': { name: 'server-kernel', version: '1' },
              'io.modelcontextprotocol/clientCapabilities': {},
              'stateset.com/idempotency-key': key,
            },
          },
        }),
      });
      assert.equal(reply.status, 200);
      const body = await reply.text();
      const message = body
        .split('\n')
        .filter((line) => line.startsWith('data:'))
        .at(-1);
      const rpc = JSON.parse(message ? message.slice(5) : body);
      assert.ok(rpc.result?.content?.[0], body);
      return JSON.parse(rpc.result.content[0].text);
    }
    const buyer = { email: 'mcp-buyer@example.invalid', firstName: 'MCP', lastName: 'Buyer' };
    const first = await kernelCall('create_customer', buyer, 'server-buyer');
    assert.equal(first.receipt?.status, 'succeeded', JSON.stringify(first));
    const again = await kernelCall('create_customer', buyer, 'server-buyer');
    assert.equal(again.receipt.receipt_id, first.receipt.receipt_id);
    const refused = await kernelCall(
      'delete_customer',
      { customerId: first.customer.id },
      'server-delete',
    );
    assert.equal(refused.receipt?.status, 'rejected', JSON.stringify(refused));
    assert.equal((await liveServer.commerce.customers.get(first.customer.id)).status, 'active');

    const sku = 'FRACTIONAL-COUNT';
    await liveServer.commerce.inventory.createItem({ sku, name: 'Measured stock' });
    const count = { sku, quantity: '1.375', reason: 'Cycle count correction' };
    const adjustment = await kernelCall('adjust_inventory', count, 'server-count');
    assert.equal(adjustment.receipt?.status, 'succeeded', JSON.stringify(adjustment));
    assert.equal(adjustment.receipt.command_type, 'inventory.adjust');
    const retry = await kernelCall('adjust_inventory', count, 'server-count');
    assert.equal(retry.receipt.audit_hash, adjustment.receipt.audit_hash);
    assert.equal((await liveServer.commerce.inventory.getStock(sku)).totalOnHand, '1.375');

    const events = liveServer.store.listEventsSince(0, { limit: 100 });
    assert.ok(events.some((e) => e.type === 'commerce.inventory.adjusted'));
    assert.ok(events.some((e) => e.type === 'commerce.order.shipped'));
    assert.ok(events.some((e) => e.type === 'commerce.order.cancelled'));
    assert.ok(events.some((e) => e.type === 'commerce.mcp.request'));
  } finally {
    await liveServer.close();
  }
});

test('Webhook autoTask triggers autonomous loops, GET /api/server/events filters history, and demo seed populates orders + enriched stock', async () => {
  const adminToken = 'ss_srv_wave4_auto_token_404';
  const executedTasks = [];

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Event-Driven Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
    loopExecutor: async ({ loop }) => {
      executedTasks.push(loop.task);
      return { summary: `Handled task: ${loop.task}`, promptTokens: 20, completionTokens: 15 };
    },
  });

  try {
    const info = await server.start();
    const headers = { Authorization: `Bearer ${adminToken}`, 'Content-Type': 'application/json' };

    // 1. Seeded demo store now includes starter orders AND enriched inventory stock figures
    const [ordersData, invData] = await Promise.all([
      fetch(`${info.url}/api/commerce/orders`, { headers }).then((r) => r.json()),
      fetch(`${info.url}/api/commerce/inventory`, { headers }).then((r) => r.json()),
    ]);
    assert.equal(ordersData.allowApply, true);
    assert.ok(ordersData.orders.length >= 3, 'expected starter demo orders');
    assert.equal(invData.allowApply, true);
    assert.ok(invData.items.length >= 1);
    assert.ok(
      invData.items.some((item) => item.totalOnHand !== null),
      'expected enriched stock',
    );

    // 2. Register webhook source with autoTask template
    const whRes = await fetch(`${info.url}/api/server/webhooks`, {
      method: 'POST',
      headers,
      body: JSON.stringify({
        source: 'shopify',
        secret: 'whsec_auto_loop_secret',
        autoTask: 'Review {{source}} {{event_type}} ({{event_id}}) for fulfillment holds',
      }),
    });
    assert.equal(whRes.status, 201);
    const whData = await whRes.json();
    assert.match(whData.webhook.autoTask, /\{\{source\}\}/);

    // 3. Deliver verified Shopify webhook → triggers autonomous loop automatically
    const payload = JSON.stringify({ order_id: 'ORD-9001', risk: 'high' });
    const sig = crypto
      .createHmac('sha256', 'whsec_auto_loop_secret')
      .update(payload)
      .digest('base64');
    const deliverRes = await fetch(`${info.url}/api/webhooks/shopify`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Shopify-Topic': 'orders/high_risk',
        'X-Shopify-Hmac-Sha256': sig,
      },
      body: payload,
    });
    assert.equal(deliverRes.status, 200);
    const delivered = await deliverRes.json();
    assert.ok(delivered.triggered_loop_id, 'expected webhook to trigger an autonomous loop');

    // Wait for triggered autonomous loop to complete
    let detail = null;
    for (let i = 0; i < 40; i += 1) {
      detail = await fetch(
        `${info.url}/api/ai/loop-history?loop_id=${encodeURIComponent(delivered.triggered_loop_id)}`,
        { headers },
      ).then((r) => r.json());
      if (detail.loop?.status === 'completed') break;
      await new Promise((r) => setTimeout(r, 25));
    }
    assert.equal(detail.loop.status, 'completed');
    assert.equal(executedTasks.length, 1);
    assert.match(executedTasks[0], /^Review shopify orders\/high_risk \(whev_/);

    // 4. GET /api/server/events returns descending recent history with type prefix filtering
    const evFiltered = await fetch(`${info.url}/api/server/events?limit=20&types=commerce,loop`, {
      headers,
    }).then((r) => r.json());
    assert.ok(evFiltered.lastSeq >= 2);
    assert.ok(evFiltered.events.length >= 2);
    assert.ok(evFiltered.events[0].seq >= evFiltered.events[evFiltered.events.length - 1].seq);
    assert.ok(evFiltered.events.some((e) => e.type === 'commerce.webhook.shopify'));
    assert.ok(evFiltered.events.some((e) => e.type === 'loop.started'));
    assert.ok(
      evFiltered.events.every((e) => e.type.startsWith('commerce.') || e.type.startsWith('loop.')),
    );
  } finally {
    await server.close();
  }
});

test('iCommerce Server governs Returns approve/reject, serves order details, and creates verifiable hot SQLite backups', async () => {
  const adminToken = 'ss_srv_wave5_returns_backup_token';
  const backupRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-wave5-bkp-'));

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Returns & Backup Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    backupDir: backupRoot,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const headers = { Authorization: `Bearer ${adminToken}`, 'Content-Type': 'application/json' };

    // 1. Summary includes pendingReturns >= 1 from demo seed
    const summary = await fetch(`${info.url}/api/commerce/summary`, { headers }).then((r) =>
      r.json(),
    );
    assert.ok(summary.counts.pendingReturns >= 1, 'expected seeded pending return');

    // 2. List returns & inspect parent order detail
    const returnsList = await fetch(`${info.url}/api/commerce/returns`, { headers }).then((r) =>
      r.json(),
    );
    assert.equal(returnsList.allowApply, true);
    assert.ok(returnsList.pending.length >= 1);
    const firstReturn = returnsList.pending[0];

    const orderDetail = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(firstReturn.orderId)}`,
      { headers },
    ).then((r) => r.json());
    assert.equal(orderDetail.order.id, firstReturn.orderId);
    assert.ok(orderDetail.customer?.email);
    assert.ok(orderDetail.returns.length >= 1);

    // 3. Approve first return + create & reject a second return
    const approveRes = await fetch(
      `${info.url}/api/commerce/returns/${encodeURIComponent(firstReturn.id)}/approve`,
      { method: 'POST', headers, body: '{}' },
    );
    assert.equal(approveRes.status, 200);
    const approvedBody = await approveRes.json();
    assert.equal(approvedBody.return.status, 'approved');

    // Create another shipped order + return to test reject
    const cust = await server.commerce.customers.create({
      email: 'reject-return@example.com',
      firstName: 'Reject',
      lastName: 'Tester',
    });
    const ord2 = await server.commerce.orders.create({
      customerId: cust.id,
      items: [
        { sku: 'WBH-001', name: 'Wireless Bluetooth Headphones', quantity: 1, unitPrice: 79.99 },
      ],
      currency: 'USD',
    });
    await server.commerce.orders.ship(ord2.id, '1ZREJ123');
    const ret2 = await server.commerce.returns.create({
      orderId: ord2.id,
      reason: 'no_longer_needed',
      items: [{ orderItemId: ord2.items[0].id, quantity: 1 }],
    });

    const rejectRes = await fetch(
      `${info.url}/api/commerce/returns/${encodeURIComponent(ret2.id)}/reject`,
      {
        method: 'POST',
        headers,
        body: JSON.stringify({ reason: 'Outside 30-day window' }),
      },
    );
    assert.equal(rejectRes.status, 200);
    assert.equal((await rejectRes.json()).return.status, 'rejected');

    // 4. Trigger hot SQLite backup & verify both server.db + store.db + manifest.json exist
    const bkpRes = await fetch(`${info.url}/api/server/backup`, {
      method: 'POST',
      headers,
      body: '{}',
    });
    assert.equal(bkpRes.status, 201);
    const bkpData = await bkpRes.json();
    assert.equal(bkpData.success, true);
    assert.ok(bkpData.backup.files.some((f) => f.name === 'server.db'));
    assert.ok(bkpData.backup.files.some((f) => f.name === 'store.db'));

    const snapDir = path.join(backupRoot, bkpData.backup.id);
    assert.equal(fs.existsSync(path.join(snapDir, 'server.db')), true);
    assert.equal(fs.existsSync(path.join(snapDir, 'store.db')), true);
    assert.equal(fs.existsSync(path.join(snapDir, 'manifest.json')), true);

    const bkpList = await fetch(`${info.url}/api/server/backups`, { headers }).then((r) =>
      r.json(),
    );
    assert.ok(bkpList.backups.some((b) => b.id === bkpData.backup.id));

    const events = server.store.listEventsSince(0, { limit: 100 });
    assert.ok(events.some((e) => e.type === 'commerce.return.approved'));
    assert.ok(events.some((e) => e.type === 'commerce.return.rejected'));
    assert.ok(events.some((e) => e.type === 'server.backup.created'));

    // 5. GET /api/server/doctor reports healthy checks + product archive/activate lifecycle
    const doctor = await fetch(`${info.url}/api/server/doctor`, { headers }).then((r) => r.json());
    assert.equal(doctor.ok, true);
    assert.ok(doctor.checks.some((c) => c.id === 'state_db' && c.status === 'pass'));
    assert.ok(doctor.checks.some((c) => c.id === 'commerce_store' && c.status === 'pass'));
    assert.ok(doctor.checks.some((c) => c.id === 'backups' && c.status === 'pass'));

    const prodList = await fetch(`${info.url}/api/commerce/products`, { headers }).then((r) =>
      r.json(),
    );
    assert.equal(prodList.allowApply, true);
    assert.ok(prodList.products.length >= 1);

    // Create a fresh draft product to test draft -> active -> archived governance transitions
    const draftProd = await server.commerce.products.create({
      name: 'Lifecycle Test Mug',
      variants: [{ sku: 'LTM-001', name: 'Lifecycle Test Mug', price: 18.5 }],
    });
    assert.equal(draftProd.status, 'draft');

    const actRes = await fetch(
      `${info.url}/api/commerce/products/${encodeURIComponent(draftProd.id)}/activate`,
      { method: 'POST', headers, body: '{}' },
    );
    assert.equal(actRes.status, 200);
    assert.equal((await actRes.json()).product.status, 'active');

    const archRes = await fetch(
      `${info.url}/api/commerce/products/${encodeURIComponent(draftProd.id)}/archive`,
      { method: 'POST', headers, body: '{}' },
    );
    assert.equal(archRes.status, 200);
    assert.equal((await archRes.json()).product.status, 'archived');

    const finalEvents = server.store.listEventsSince(0, { limit: 100 });
    assert.ok(finalEvents.some((e) => e.type === 'commerce.product.activated'));
    assert.ok(finalEvents.some((e) => e.type === 'commerce.product.archived'));
  } finally {
    await server.close();
    fs.rmSync(backupRoot, { recursive: true, force: true });
  }
});

test('iCommerce Server mints scoped MCP agent tokens, creates products/customers/orders, completes returns, and exports formula-safe CSV', async () => {
  const adminToken = 'ss_srv_wave7_full_ops_token';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 7 Full Ops Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: true,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Mint a scoped MCP agent token — authenticates to /mcp, refused on admin endpoints
    const mintedRes = await fetch(`${info.url}/api/server/agent-tokens`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ name: 'Cursor IDE', role: 'agent' }),
    });
    assert.equal(mintedRes.status, 201);
    const minted = await mintedRes.json();
    assert.equal(minted.principal.role, 'agent');
    assert.ok(minted.token.startsWith('ss_srv_'));
    assert.ok(minted.mcpUrl.endsWith('/mcp'));

    const mcpRes = await fetch(`${info.url}/mcp`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${minted.token}`,
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
      },
      body: JSON.stringify({
        jsonrpc: '2.0',
        id: 1,
        method: 'initialize',
        params: {
          protocolVersion: '2025-03-26',
          capabilities: {},
          clientInfo: { name: 'cursor', version: '1.0.0' },
        },
      }),
    });
    assert.equal(mcpRes.status, 200);

    const forbiddenBackup = await fetch(`${info.url}/api/server/backup`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${minted.token}`, 'Content-Type': 'application/json' },
      body: '{}',
    });
    assert.equal(forbiddenBackup.status, 403);

    // 2. Create customer (with formula-like firstName to test CSV neutralization), product+stock, & order
    const custRes = await fetch(`${info.url}/api/commerce/customers`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        email: 'wave7@example.com',
        firstName: '=CMD|calc',
        lastName: 'Tester',
      }),
    });
    assert.equal(custRes.status, 201);
    const cust = (await custRes.json()).customer;

    const prodRes = await fetch(`${info.url}/api/commerce/products`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        name: 'Titanium Bottle',
        sku: 'TB-001',
        price: '39.50',
        initialQuantity: 15,
        activate: true,
      }),
    });
    assert.equal(prodRes.status, 201);
    const prodData = await prodRes.json();
    assert.equal(prodData.product.status, 'active');

    const orderRes = await fetch(`${info.url}/api/commerce/orders`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        customerId: cust.id,
        currency: 'USD',
        items: [{ sku: 'TB-001', name: 'Titanium Bottle', quantity: 1, unitPrice: 39.5 }],
      }),
    });
    assert.equal(orderRes.status, 201);
    const order = (await orderRes.json()).order;

    // 3. Ship order -> open return -> approve -> complete & restock
    const shipRes = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(order.id)}/ship`,
      { method: 'POST', headers: adminHeaders, body: JSON.stringify({ trackingNumber: '1ZW7' }) },
    );
    assert.equal(shipRes.status, 200);

    const ret = await server.commerce.returns.create({
      orderId: order.id,
      reason: 'damaged',
      items: [{ orderItemId: order.items[0].id, quantity: 1 }],
    });
    const appRes = await fetch(
      `${info.url}/api/commerce/returns/${encodeURIComponent(ret.id)}/approve`,
      { method: 'POST', headers: adminHeaders, body: '{}' },
    );
    assert.equal(appRes.status, 200);

    const compRes = await fetch(
      `${info.url}/api/commerce/returns/${encodeURIComponent(ret.id)}/complete`,
      {
        method: 'POST',
        headers: adminHeaders,
        body: JSON.stringify({ trackingNumber: '1ZRET7', disposition: 'restock' }),
      },
    );
    assert.equal(compRes.status, 200);
    assert.equal((await compRes.json()).return.status, 'completed');

    // 4. Formula-safe CSV exports across all 4 types
    const custCsvRes = await fetch(`${info.url}/api/commerce/export?type=customers`, {
      headers: adminHeaders,
    });
    assert.equal(custCsvRes.status, 200);
    assert.match(custCsvRes.headers.get('content-type') || '', /text\/csv/);
    const custCsv = await custCsvRes.text();
    assert.match(custCsv, /'=CMD\|calc/);

    const invCsv = await (
      await fetch(`${info.url}/api/commerce/export?type=inventory`, { headers: adminHeaders })
    ).text();
    assert.match(invCsv, /TB-001/);

    const retCsv = await (
      await fetch(`${info.url}/api/commerce/export?type=returns`, { headers: adminHeaders })
    ).text();
    assert.match(retCsv, /completed/);

    const events = server.store.listEventsSince(0, { limit: 100 });
    assert.ok(events.some((e) => e.type === 'commerce.product.created'));
    assert.ok(events.some((e) => e.type === 'commerce.customer.created'));
    assert.ok(events.some((e) => e.type === 'commerce.order.created'));
    assert.ok(events.some((e) => e.type === 'commerce.return.completed'));
  } finally {
    await server.close();
  }
});

test('Operator Web Dashboard (GET /), auth rate limiting (429), exact-decimal orders, and audit API + CLI', async () => {
  const adminToken = 'ss_srv_wave8_admin_token_808';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 8 <Control> Plane',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    authRateLimitMax: 3,
    authRateLimitWindowMs: 60_000,
    bootstrapPrincipals: [{ name: 'Wave 8 Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Operator Web Dashboard with unique per-response CSP nonce and HTML-escaped title
    const dash1 = await fetch(`${info.url}/`);
    assert.equal(dash1.status, 200);
    assert.match(dash1.headers.get('content-type') || '', /text\/html/);
    const csp1 = dash1.headers.get('content-security-policy') || '';
    assert.match(csp1, /script-src 'nonce-[A-Za-z0-9+/=]+'/);
    assert.match(csp1, /frame-ancestors 'none'/);
    const html1 = await dash1.text();
    assert.match(html1, /Wave 8 &lt;Control&gt; Plane/);

    const dash2 = await fetch(`${info.url}/dashboard`);
    assert.equal(dash2.status, 200);
    const csp2 = dash2.headers.get('content-security-policy') || '';
    assert.notEqual(csp1, csp2, 'CSP nonce must be freshly generated per response');

    // 2. Sliding-window auth rate limiting on POST /api/auth/pair
    for (let i = 0; i < 3; i += 1) {
      const attempt = await fetch(`${info.url}/api/auth/pair`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ code: 'INVALID-CODE-0000' }),
      });
      assert.equal(attempt.status, 401);
    }
    const blocked = await fetch(`${info.url}/api/auth/pair`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: 'INVALID-CODE-0000' }),
    });
    assert.equal(blocked.status, 429);
    assert.ok(Number(blocked.headers.get('retry-after')) >= 1);

    // 3. CLI `store create-customer` + exact-decimal order creation + bad price rejection
    const cliCust = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'create-customer',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--email',
      'ada-wave8@example.com',
      '--first',
      'Ada',
      '--last',
      'Lovelace',
      '--json',
    ]);
    const createdCust = JSON.parse(cliCust.stdout);
    assert.equal(createdCust.success, true);
    assert.equal(createdCust.customer.email, 'ada-wave8@example.com');

    const badPriceRes = await fetch(`${info.url}/api/commerce/orders`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        customerId: createdCust.customer.id,
        items: [{ sku: 'SKU-W8', name: 'Widget', quantity: 1, unitPrice: 'not-a-number' }],
      }),
    });
    assert.equal(badPriceRes.status, 400);

    const exactOrderRes = await fetch(`${info.url}/api/commerce/orders`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        customerId: createdCust.customer.id,
        currency: 'USD',
        items: [{ sku: 'SKU-W8', name: 'Widget', quantity: 2, unitPrice: '19.95' }],
      }),
    });
    assert.equal(exactOrderRes.status, 201);
    const exactOrder = (await exactOrderRes.json()).order;
    assert.equal(String(exactOrder.totalAmountExact ?? exactOrder.totalAmount), '39.90');

    // 4. Operator audit trail API & CLI (`stateset-server audit --json`)
    const auditRes = await fetch(`${info.url}/api/server/audit?limit=30`, {
      headers: adminHeaders,
    });
    assert.equal(auditRes.status, 200);
    const auditData = await auditRes.json();
    assert.ok(auditData.entries.some((e) => e.type === 'commerce.customer.created'));
    assert.ok(auditData.entries.some((e) => e.type === 'commerce.order.created'));

    const cliAudit = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'audit',
      '--server',
      info.url,
      '--token',
      adminToken,
      '-n',
      '20',
      '--json',
    ]);
    const parsedCliAudit = JSON.parse(cliAudit.stdout);
    assert.ok(parsedCliAudit.entries.some((e) => e.type === 'commerce.order.created'));
  } finally {
    await server.close();
  }
});

test('Payments, exact-decimal refunds, operator-configured promotions/coupons, and CLI store workflows', async () => {
  const adminToken = 'ss_srv_wave9_admin_token_909';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 9 Billing Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Wave 9 Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Create customer & order via CLI `store create-order`
    const cust = await server.commerce.customers.create({
      email: 'billing@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const cliOrder = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'create-order',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--customer',
      cust.id,
      '--sku',
      'PRO-1',
      '--qty',
      '2',
      '--price',
      '25.00',
      '--json',
    ]);
    const order = JSON.parse(cliOrder.stdout).order;
    assert.ok(order?.id);

    // 2. Record & capture payment via CLI, list payments, refund partial exact amount via CLI, & export CSV
    const cliPay = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'record-payment',
      order.id,
      '--server',
      info.url,
      '--token',
      adminToken,
      '--amount',
      '50.00',
      '--json',
    ]);
    const payment = JSON.parse(cliPay.stdout).payment;
    assert.ok(payment?.id);

    const listedPayments = await fetch(`${info.url}/api/commerce/payments`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(listedPayments.payments.length, 1);

    const cliRefund = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'refund-payment',
      payment.id,
      '--server',
      info.url,
      '--token',
      adminToken,
      '--amount',
      '12.50',
      '--reason',
      'Goodwill adjustment',
      '--json',
    ]);
    const refundRes = JSON.parse(cliRefund.stdout);
    assert.equal(refundRes.success, true);

    const payCsvRes = await fetch(`${info.url}/api/commerce/export?type=payments`, {
      headers: adminHeaders,
    });
    assert.equal(payCsvRes.status, 200);
    const payCsv = await payCsvRes.text();
    assert.match(payCsv, /^id,orderId,status,currency,amount,paymentMethod,createdAt/);
    assert.match(payCsv, new RegExp(payment.id));

    // 3. Provision operator promotion + coupon code via CLI, then deactivate and re-activate via API
    const cliPromo = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'create-promo',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--name',
      'Launch 20% Off',
      '--type',
      'percentage_off',
      '--value',
      '20',
      '--code',
      'LAUNCH20',
      '--json',
    ]);
    const createdPromo = JSON.parse(cliPromo.stdout);
    assert.equal(createdPromo.success, true);
    assert.equal(createdPromo.promotion.status, 'active');
    assert.equal(createdPromo.coupon.code, 'LAUNCH20');

    const pauseRes = await fetch(
      `${info.url}/api/commerce/promotions/${encodeURIComponent(createdPromo.promotion.id)}/deactivate`,
      { method: 'POST', headers: adminHeaders, body: '{}' },
    );
    assert.equal(pauseRes.status, 200);
    assert.notEqual((await pauseRes.json()).promotion.status, 'active');

    const resumeRes = await fetch(
      `${info.url}/api/commerce/promotions/${encodeURIComponent(createdPromo.promotion.id)}/activate`,
      { method: 'POST', headers: adminHeaders, body: '{}' },
    );
    assert.equal(resumeRes.status, 200);
    assert.equal((await resumeRes.json()).promotion.status, 'active');

    const summary = await fetch(`${info.url}/api/commerce/summary`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(summary.counts.payments, 1);
    assert.equal(summary.counts.activePromotions, 1);

    const dashHtml = await fetch(`${info.url}/`).then((r) => r.text());
    assert.match(dashHtml, /Operator Audit Trail/);
  } finally {
    await server.close();
  }
});

test('Hot backup retention pruning, Prometheus /metrics + JSON /api/server/metrics, CLI metrics, and interactive Dashboard', async () => {
  const adminToken = 'ss_srv_wave10_admin_token_1010';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 10 Ops Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    backupRetainCount: 2,
    bootstrapPrincipals: [{ name: 'Wave 10 Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Trigger 3 hot backups with backupRetainCount = 2 -> only latest 2 snapshots remain
    for (let i = 0; i < 3; i += 1) {
      const bRes = await fetch(`${info.url}/api/server/backup`, {
        method: 'POST',
        headers: adminHeaders,
        body: '{}',
      });
      assert.equal(bRes.status, 201);
      await new Promise((r) => setTimeout(r, 15));
    }
    const listedBackups = await fetch(`${info.url}/api/server/backups`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(
      listedBackups.backups.length,
      2,
      'backup retention must prune snapshots beyond limit',
    );

    // 2. JSON & Prometheus metrics endpoints + CLI `stateset-server metrics --prometheus`
    const jsonMetrics = await fetch(`${info.url}/api/server/metrics`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(jsonMetrics.backups, 2);
    assert.equal(jsonMetrics.backupRetainCount, 2);
    assert.ok(jsonMetrics.commerce.orders >= 3);
    assert.ok(jsonMetrics.commerce.payments >= 1);

    const promRes = await fetch(`${info.url}/metrics`, { headers: adminHeaders });
    assert.equal(promRes.status, 200);
    assert.match(promRes.headers.get('content-type') || '', /text\/plain/);
    const promText = await promRes.text();
    assert.match(promText, /stateset_server_backups_total 2/);
    assert.match(promText, /stateset_commerce_orders_total \d+/);
    assert.match(promText, /stateset_commerce_payments_total \d+/);

    const cliProm = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'metrics',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--prometheus',
    ]);
    assert.match(cliProm.stdout, /stateset_server_uptime_seconds \d+/);

    // 3. Interactive Web Dashboard HTML includes Returns & Promotions card & allowApply actions
    const dashHtml = await fetch(`${info.url}/`).then((r) => r.text());
    assert.match(dashHtml, /Returns &amp; Promotions/);
    assert.match(dashHtml, /allowApply = true/);
  } finally {
    await server.close();
  }
});

test('Signed outbound webhooks (SSRF guard, test ping, live fan-out) and gift card issuance/disable via API + CLI', async () => {
  const adminToken = 'ss_srv_wave11_admin_token_1111';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 11 Automation Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Wave 11 Admin', role: 'admin', token: adminToken }],
  });

  const received = [];
  const receiver = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString('utf8');
    received.push({
      event: req.headers['x-stateset-event'],
      sig: req.headers['x-stateset-signature-256'],
      raw,
    });
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end('{"ok":true}');
  });
  await new Promise((r) => receiver.listen(0, '127.0.0.1', r));
  const receiverUrl = `http://127.0.0.1:${receiver.address().port}/events`;

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. SSRF rejection of cloud metadata IP
    const blockedRes = await fetch(`${info.url}/api/server/outbound-webhooks`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ name: 'Bad', url: 'http://169.254.169.254/latest/meta-data' }),
    });
    assert.equal(blockedRes.status, 400);

    // 2. Register outbound webhook via CLI and send signed test ping via CLI
    const cliAdd = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'outbound',
      'add',
      'Local Receiver',
      receiverUrl,
      '--server',
      info.url,
      '--token',
      adminToken,
      '--events',
      'commerce.gift_card.*',
      '--json',
    ]);
    const webhook = JSON.parse(cliAdd.stdout).webhook;
    assert.ok(webhook.id.startsWith('owh_'));
    assert.ok(webhook.secret.startsWith('whsec_'));

    const cliPing = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'outbound',
      'test',
      webhook.id,
      '--server',
      info.url,
      '--token',
      adminToken,
      '--json',
    ]);
    const pingRes = JSON.parse(cliPing.stdout);
    assert.equal(pingRes.success, true);
    assert.equal(pingRes.delivery.statusCode, 200);

    // 3. Issue gift card via CLI -> triggers live signed outbound delivery + verify HMAC-SHA256
    const cliGc = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'issue-gift-card',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--amount',
      '50.00',
      '--email',
      'ada@example.com',
      '--code',
      'WAVE11GC',
      '--json',
    ]);
    const gcData = JSON.parse(cliGc.stdout);
    assert.equal(gcData.success, true);
    assert.equal(gcData.giftCard.code, 'WAVE11GC');

    await server.outboundWebhooks.flush();
    const gcEvent = received.find((r) => r.event === 'commerce.gift_card.created');
    assert.ok(gcEvent, 'expected live outbound webhook delivery on gift card issuance');
    const expectedSig = `sha256=${crypto.createHmac('sha256', webhook.secret).update(gcEvent.raw).digest('hex')}`;
    assert.equal(gcEvent.sig, expectedSig);

    // 4. List & disable gift card, verify outbound delivery history
    const listedGc = await fetch(`${info.url}/api/commerce/gift-cards`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(listedGc.giftCards.length, 1);

    const disableRes = await fetch(
      `${info.url}/api/commerce/gift-cards/${encodeURIComponent(gcData.giftCard.id)}/disable`,
      { method: 'POST', headers: adminHeaders, body: '{}' },
    );
    assert.equal(disableRes.status, 200);
    assert.equal((await disableRes.json()).giftCard.status, 'disabled');

    const outboundList = await fetch(`${info.url}/api/server/outbound-webhooks`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(outboundList.webhooks.length, 1);
    assert.equal(
      outboundList.webhooks[0].secret,
      undefined,
      'listing must not leak signing secrets',
    );
    assert.ok(outboundList.recentDeliveries.length >= 2);
  } finally {
    await server.close();
    await new Promise((r) => receiver.close(r));
  }
});

test('Store credit issuance, subscription pause/resume/cancel, and failed outbound delivery replay via API + CLI', async () => {
  const adminToken = 'ss_srv_wave12_admin_token_1212';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave 12 Subscriptions Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Wave 12 Admin', role: 'admin', token: adminToken }],
  });

  let shouldFail = true;
  const payloads = [];
  const receiver = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString('utf8').trim();
    if (!raw) {
      res.writeHead(400);
      res.end();
      return;
    }
    const body = JSON.parse(raw);
    payloads.push(body);
    if (shouldFail) {
      res.writeHead(500);
      res.end('downstream outage');
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end('{"ok":true}');
  });
  await new Promise((r) => receiver.listen(0, '127.0.0.1', r));
  const receiverUrl = `http://127.0.0.1:${receiver.address().port}/hook`;

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Register outbound webhook for store credit events while receiver returns 500
    const whCreated = await fetch(`${info.url}/api/server/outbound-webhooks`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        name: 'ERP Sync',
        url: receiverUrl,
        events: ['commerce.store_credit.*'],
      }),
    }).then((r) => r.json());
    assert.equal(whCreated.success, true);

    // 2. Create customer & issue store credit via CLI -> triggers failed delivery
    const cust = await server.commerce.customers.create({
      email: 'sub-member@example.com',
      firstName: 'Alan',
      lastName: 'Turing',
    });
    const cliCredit = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'store',
      'issue-credit',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--customer',
      cust.id,
      '--amount',
      '25.00',
      '--reason',
      'compensation',
      '--json',
    ]);
    const creditRes = JSON.parse(cliCredit.stdout);
    assert.equal(creditRes.success, true);

    const creditsList = await fetch(`${info.url}/api/commerce/store-credits`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(creditsList.credits.length, 1);

    await server.outboundWebhooks.flush();
    const outBefore = await fetch(`${info.url}/api/server/outbound-webhooks`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    const failedDlv = outBefore.recentDeliveries.find((d) => !d.ok);
    assert.ok(failedDlv, 'expected failed outbound delivery recorded');

    const promText = await fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) =>
      r.text(),
    );
    assert.match(promText, /stateset_server_outbound_deliveries_failed_total [1-9]/);

    // 3. Downstream recovers -> replay failed delivery via CLI
    shouldFail = false;
    const cliReplay = await execFileAsync(process.execPath, [
      SERVER_BIN,
      'outbound',
      'replay',
      failedDlv.id,
      '--server',
      info.url,
      '--token',
      adminToken,
      '--json',
    ]);
    const replayed = JSON.parse(cliReplay.stdout);
    assert.equal(replayed.success, true);
    assert.equal(replayed.delivery.statusCode, 200);
    assert.ok(payloads.some((p) => p.payload?.replayed_from === failedDlv.id));

    // 4. Subscriptions lifecycle via API & CLI (pause -> resume -> cancel)
    const plan = await server.commerce.subscriptions.createPlan({
      name: 'Coffee Club Monthly',
      billingInterval: 'monthly',
      price: 29.0,
      currency: 'USD',
    });
    await server.commerce.subscriptions.activatePlan(plan.id);
    const sub = await server.commerce.subscriptions.subscribe({
      customerId: cust.id,
      planId: plan.id,
    });

    const subsList = await fetch(`${info.url}/api/commerce/subscriptions`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(subsList.subscriptions.length, 1);

    const paused = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'pause-subscription',
          sub.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--reason',
          'Vacation hold',
          '--json',
        ])
      ).stdout,
    );
    assert.equal(paused.subscription.status, 'paused');

    const resumed = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'resume-subscription',
          sub.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(resumed.subscription.status, 'active');

    const cancelled = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'cancel-subscription',
          sub.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.ok(
      ['cancelled', 'expired'].includes(cancelled.subscription.status),
      `expected cancelled or expired, got ${cancelled.subscription.status}`,
    );
  } finally {
    await server.close();
    await new Promise((r) => receiver.close(r));
  }
});

test('iCommerce Server enforces operator policy maintenance mode + exact decimal spend caps and governs Shipments lifecycle', async () => {
  const adminToken = 'ss_srv_wave13_policy_ship_token';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave13 Guardrail Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Create order + capture payment so we can test refund caps & shipments
    const cust = await server.commerce.customers.create({
      email: 'policy-tester@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const order = await server.commerce.orders.createExact({
      customerId: cust.id,
      items: [{ sku: 'W13-1', name: 'Guardrail Widget', quantity: 1, unitPrice: '80.00' }],
      currency: 'USD',
    });
    const payRes = await fetch(`${info.url}/api/commerce/payments`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ orderId: order.id, amount: '80.00', capture: true }),
    });
    assert.equal(payRes.status, 201);
    const { payment } = await payRes.json();

    // 2. Shipments lifecycle via CLI: create -> list -> deliver -> CSV export
    const createdShp = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'create-shipment',
          order.id,
          '--carrier',
          'ups',
          '--tracking',
          '1Z13WAVE',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(createdShp.success, true);
    assert.equal(createdShp.shipment.trackingNumber, '1Z13WAVE');

    const shpList = await fetch(`${info.url}/api/commerce/shipments`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.ok(shpList.shipments.some((s) => s.id === createdShp.shipment.id));

    const deliveredShp = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'deliver-shipment',
          createdShp.shipment.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(deliveredShp.success, true);
    assert.equal(deliveredShp.shipment.status, 'delivered');

    const shpCsv = await fetch(`${info.url}/api/commerce/export?type=shipments`, {
      headers: adminHeaders,
    }).then((r) => r.text());
    assert.match(shpCsv, /^id,shipmentNumber,orderId,status,carrier,trackingNumber,createdAt/);
    assert.match(shpCsv, /1Z13WAVE/);

    // 3. Configure exact decimal spend caps via `stateset-server policy set`
    const policyUpdated = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'policy',
          'set',
          '--max-refund',
          '20.00',
          '--max-credit',
          '30.00',
          '--max-gift-card',
          '50.00',
          '--maintenance',
          'off',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(policyUpdated.success, true);
    assert.equal(policyUpdated.policy.maxSingleRefundAmount, '20.00');
    assert.equal(policyUpdated.policy.maxStoreCreditAmount, '30.00');
    assert.equal(policyUpdated.policy.maxGiftCardAmount, '50.00');

    // Above cap -> 403 policyBlocked; at/below cap -> succeeds
    const blockedRefund = await fetch(
      `${info.url}/api/commerce/payments/${encodeURIComponent(payment.id)}/refund`,
      {
        method: 'POST',
        headers: adminHeaders,
        body: JSON.stringify({ amount: '25.00', reason: 'Too high' }),
      },
    );
    assert.equal(blockedRefund.status, 403);
    assert.equal((await blockedRefund.json()).policyBlocked, true);

    const allowedRefund = await fetch(
      `${info.url}/api/commerce/payments/${encodeURIComponent(payment.id)}/refund`,
      {
        method: 'POST',
        headers: adminHeaders,
        body: JSON.stringify({ amount: '15.00', reason: 'Within cap' }),
      },
    );
    assert.equal(allowedRefund.status, 201);

    const blockedCredit = await fetch(`${info.url}/api/commerce/store-credits`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ customerId: cust.id, amount: '30.01' }),
    });
    assert.equal(blockedCredit.status, 403);
    assert.equal((await blockedCredit.json()).policyBlocked, true);

    const blockedGc = await fetch(`${info.url}/api/commerce/gift-cards`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ initialBalance: '50.0001' }),
    });
    assert.equal(blockedGc.status, 403);
    assert.equal((await blockedGc.json()).policyBlocked, true);

    // 4. Enable maintenance mode -> commerce writes return 503 maintenanceMode, reads & policy still work
    await execFileAsync(process.execPath, [
      SERVER_BIN,
      'policy',
      'set',
      '--maintenance',
      'on',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--json',
    ]);

    const blockedOrderWrite = await fetch(`${info.url}/api/commerce/customers`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ email: 'paused@example.com', firstName: 'P', lastName: 'M' }),
    });
    assert.equal(blockedOrderWrite.status, 503);
    assert.equal((await blockedOrderWrite.json()).maintenanceMode, true);

    const readWhilePaused = await fetch(`${info.url}/api/commerce/orders`, {
      headers: adminHeaders,
    });
    assert.equal(readWhilePaused.status, 200);

    const [doctorReport, promText, auditData] = await Promise.all([
      fetch(`${info.url}/api/server/doctor`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) => r.text()),
      fetch(`${info.url}/api/server/audit`, { headers: adminHeaders }).then((r) => r.json()),
    ]);
    const policyCheck = doctorReport.checks.find((c) => c.id === 'operator_policy');
    assert.equal(policyCheck?.status, 'warn');
    assert.match(promText, /stateset_server_maintenance_mode 1/);
    assert.match(promText, /stateset_commerce_shipments_total [1-9]/);
    assert.ok(auditData.entries.some((e) => e.type === 'server.policy.updated'));

    // 5. Disable maintenance mode -> writes resume
    await execFileAsync(process.execPath, [
      SERVER_BIN,
      'policy',
      'set',
      '--maintenance',
      'off',
      '--server',
      info.url,
      '--token',
      adminToken,
      '--json',
    ]);
    const resumedWrite = await fetch(`${info.url}/api/commerce/customers`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ email: 'resumed@example.com', firstName: 'R', lastName: 'W' }),
    });
    assert.equal(resumedWrite.status, 201);
  } finally {
    await server.close();
  }
});

test('iCommerce Server serves live commerce analytics and governs shopping carts lifecycle via API + CLI', async () => {
  const adminToken = 'ss_srv_wave14_analytics_carts_token';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave14 Analytics Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Live analytics via HTTP and CLI
    const analytics = await fetch(`${info.url}/api/commerce/analytics?period=all_time`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(analytics.period, 'all_time');
    assert.ok(analytics.salesSummary.orderCount >= 1);
    assert.ok(analytics.inventoryHealth.totalSkus >= 1);

    const cliAnalytics = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'analytics',
          '--period',
          'all_time',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(cliAnalytics.period, 'all_time');
    assert.equal(cliAnalytics.salesSummary.orderCount, analytics.salesSummary.orderCount);

    // 2. Create two carts, abandon one, verify abandoned count + Prometheus gauge + CLI expire/cancel + CSV export
    const cust = await server.commerce.customers.create({
      email: 'cart-shopper@example.com',
      firstName: 'Ada',
      lastName: 'Cart',
    });
    const cart1 = await server.commerce.carts.create({
      customerId: cust.id,
      customerEmail: cust.email,
      currency: 'USD',
    });
    await server.commerce.carts.addItem(cart1.id, {
      sku: 'WBH-001',
      name: 'Headphones',
      quantity: 1,
      unitPriceExact: '79.99',
    });
    await server.commerce.carts.abandon(cart1.id);

    const cart2 = await server.commerce.carts.create({
      customerId: cust.id,
      customerEmail: cust.email,
      currency: 'USD',
    });
    await server.commerce.carts.addItem(cart2.id, {
      sku: 'WBH-001',
      name: 'Headphones',
      quantity: 2,
      unitPriceExact: '79.99',
    });

    const cart3 = await server.commerce.carts.create({
      customerId: cust.id,
      customerEmail: cust.email,
      currency: 'USD',
    });

    const [cartsList, summary, promText] = await Promise.all([
      fetch(`${info.url}/api/commerce/carts`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/api/commerce/summary`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) => r.text()),
    ]);
    assert.ok(cartsList.total >= 3);
    assert.ok(cartsList.abandonedCount >= 1);
    assert.ok(summary.counts.abandonedCarts >= 1);
    assert.match(promText, /stateset_commerce_abandoned_carts [1-9]/);

    const expired = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'expire-cart',
          cart2.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(expired.success, true);
    assert.equal(expired.cart.status, 'expired');

    const cancelled = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'cancel-cart',
          cart3.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(cancelled.success, true);
    assert.equal(cancelled.cart.status, 'cancelled');

    const cartsCsv = await fetch(`${info.url}/api/commerce/export?type=carts`, {
      headers: adminHeaders,
    }).then((r) => r.text());
    assert.match(
      cartsCsv,
      /^id,cartNumber,status,customerEmail,currency,grandTotal,itemCount,createdAt/,
    );
    assert.match(cartsCsv, /cart-shopper@example\.com/);

    const events = server.store.listEventsSince(0, { limit: 100 });
    assert.ok(events.some((e) => e.type === 'commerce.cart.expired'));
    assert.ok(events.some((e) => e.type === 'commerce.cart.cancelled'));
  } finally {
    await server.close();
  }
});

test('iCommerce Server rotates principal tokens atomically and governs B2B Invoices lifecycle via API + CLI', async () => {
  const adminToken = 'ss_srv_wave15_rotate_invoice_token';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave15 B2B Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Create a device principal, rotate its token via CLI, verify old token -> 401 and new token -> 200
    const device = server.store.createPrincipal({
      name: 'Ops iPhone',
      role: 'operator',
      clientType: 'ios',
    });
    const beforeMe = await fetch(`${info.url}/api/auth/me`, {
      headers: { Authorization: `Bearer ${device.token}` },
    });
    assert.equal(beforeMe.status, 200);

    const rotatedOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'clients',
          'rotate',
          device.principal.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(rotatedOut.success, true);
    assert.ok(rotatedOut.token.startsWith('ss_srv_'));
    assert.notEqual(rotatedOut.token, device.token);

    const oldMe = await fetch(`${info.url}/api/auth/me`, {
      headers: { Authorization: `Bearer ${device.token}` },
    }).then((r) => r.json());
    assert.equal(oldMe.authenticated, false);

    const oldProtected = await fetch(`${info.url}/api/commerce/orders`, {
      headers: { Authorization: `Bearer ${device.token}` },
    });
    assert.equal(oldProtected.status, 401);

    const newAfter = await fetch(`${info.url}/api/commerce/orders`, {
      headers: { Authorization: `Bearer ${rotatedOut.token}` },
    });
    assert.equal(newAfter.status, 200);

    // 2. B2B Invoices lifecycle via CLI: create -> send -> pay -> void second invoice -> CSV export
    const cust = await server.commerce.customers.create({
      email: 'accounts@acme.example',
      firstName: 'Acme',
      lastName: 'Wholesale',
    });
    const createdInv = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'create-invoice',
          '--customer',
          cust.id,
          '--name',
          'Wholesale Crate',
          '--price',
          '120.00',
          '--qty',
          '5',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(createdInv.success, true);
    assert.equal(createdInv.invoice.status, 'draft');
    assert.equal(createdInv.invoice.totalExact, '600.00');

    const sentInv = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'send-invoice',
          createdInv.invoice.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(sentInv.invoice.status, 'sent');

    const paidInv = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'pay-invoice',
          createdInv.invoice.id,
          '--amount',
          '600.00',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(paidInv.invoice.status, 'paid');

    const inv2 = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'create-invoice',
          '--customer',
          cust.id,
          '--name',
          'Draft Sample',
          '--price',
          '50.00',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    const voidedInv = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'void-invoice',
          inv2.invoice.id,
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(voidedInv.invoice.status, 'voided');

    const [invList, invCsv, auditData, promText] = await Promise.all([
      fetch(`${info.url}/api/commerce/invoices`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/api/commerce/export?type=invoices`, { headers: adminHeaders }).then((r) =>
        r.text(),
      ),
      fetch(`${info.url}/api/server/audit`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) => r.text()),
    ]);
    assert.equal(invList.total, 2);
    assert.match(
      invCsv,
      /^id,invoiceNumber,customerId,status,currency,total,amountPaid,balanceDue/,
    );
    assert.ok(auditData.entries.some((e) => e.type === 'client.rotated'));
    assert.ok(auditData.entries.some((e) => e.type === 'commerce.invoice.paid'));
    assert.match(promText, /stateset_commerce_overdue_invoices 0/);
  } finally {
    await server.close();
  }
});

test('iCommerce Server dispatches push test notifications with retry and governs Reviews moderation & Loyalty points via API + CLI', async () => {
  const adminToken = 'ss_srv_wave16_push_engage_token';
  const receivedPushes = [];
  let relayAttempts = 0;
  const pushRelay = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const raw = Buffer.concat(chunks).toString('utf8');
    relayAttempts += 1;
    if (relayAttempts === 1) {
      res.writeHead(503, { 'Content-Type': 'text/plain' });
      res.end('retry once');
      return;
    }
    if (raw) {
      receivedPushes.push(JSON.parse(raw));
    }
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end('{"status":"ok"}');
  });
  await new Promise((r) => pushRelay.listen(0, '127.0.0.1', r));
  const relayUrl = `http://127.0.0.1:${pushRelay.address().port}/push`;

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Wave16 Engagement Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    pushRelayUrl: relayUrl,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Register mobile push token & trigger `stateset-server push test`
    const regRes = await fetch(`${info.url}/api/notifications/register`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ token: 'ExponentPushToken[wave16]', platform: 'ios' }),
    });
    assert.equal(regRes.status, 200);

    const pushTest = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'push',
          'test',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(pushTest.success, true);
    assert.equal(pushTest.delivered, 1);
    assert.equal(receivedPushes.length, 1);
    assert.equal(receivedPushes[0].to, 'ExponentPushToken[wave16]');

    const [pushStatus, doctor, prom] = await Promise.all([
      fetch(`${info.url}/api/server/push`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/api/server/doctor`, { headers: adminHeaders }).then((r) => r.json()),
      fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) => r.text()),
    ]);
    assert.equal(pushStatus.configured, true);
    assert.equal(pushStatus.stats.sent, 1);
    assert.equal(doctor.checks.find((c) => c.id === 'push_relay')?.status, 'pass');
    assert.match(prom, /stateset_server_push_tokens_registered 1/);

    // 2. Reviews moderation via CLI
    const cust = await server.commerce.customers.create({
      email: 'reviewer@example.com',
      firstName: 'Ada',
      lastName: 'Reviewer',
    });
    const prod = await server.commerce.products.create({
      name: 'Espresso Cup',
      variants: [{ sku: 'CUP-1', name: 'Espresso Cup', price: 18.0 }],
    });
    const rev = await server.commerce.reviews.create({
      productId: prod.id,
      customerId: cust.id,
      rating: 5,
      title: 'Perfect',
      body: 'Keeps coffee hot',
    });

    const moderated = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'moderate-review',
          rev.id,
          '--status',
          'approved',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(moderated.success, true);
    assert.equal(moderated.review.status, 'approved');

    // 3. Loyalty program -> enroll -> adjust points via CLI
    const progRes = await fetch(`${info.url}/api/commerce/loyalty/programs`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ name: 'Roasters VIP', pointsPerDollar: 10 }),
    }).then((r) => r.json());
    assert.equal(progRes.success, true);

    const enrollRes = await fetch(`${info.url}/api/commerce/loyalty/enroll`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ customerId: cust.id, programId: progRes.program.id }),
    }).then((r) => r.json());
    assert.equal(enrollRes.success, true);

    const adjOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'store',
          'adjust-points',
          enrollRes.account.id,
          '250',
          '--reason',
          'VIP welcome',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(adjOut.success, true);

    const loyList = await fetch(`${info.url}/api/commerce/loyalty`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    assert.equal(loyList.accounts[0].pointsBalance, 250);
  } finally {
    await server.close();
    await new Promise((r) => pushRelay.close(r));
  }
});

test('stateset-server init --strict bootstraps kernel governance and passes Doctor end-to-end', async () => {
  const stateDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-strict-cli-'));
  const emptyDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-strict-uninit-'));

  // Allocate a free ephemeral port
  const probe = http.createServer();
  await new Promise((r) => probe.listen(0, '127.0.0.1', r));
  const port = probe.address().port;
  await new Promise((r) => probe.close(r));

  try {
    // 1. Fail closed when starting with --strict before init
    await assert.rejects(
      execFileAsync(process.execPath, [
        SERVER_BIN,
        'start',
        '--strict',
        '--apply',
        '--state-dir',
        emptyDir,
        '--port',
        String(port),
      ]),
      /stateset-server init --strict/,
    );

    // 2. Bootstrap strict kernel policy + exact-decimal refund spend cap
    const initOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'init',
          '--strict',
          '--state-dir',
          stateDir,
          '--tenant-id',
          'tenant:e2e',
          '--kernel-store-id',
          'store:strict-e2e',
          '--max-refund',
          '125.00',
          '--json',
        ])
      ).stdout,
    );
    assert.equal(initOut.initialized, true);
    assert.equal(initOut.strict, true);
    assert.equal(initOut.storeId, 'store:strict-e2e');
    assert.equal(initOut.operatorPolicy.maxSingleRefundAmount, '125.00');

    // 3. Start daemon with --strict --apply
    const startOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'start',
          '--strict',
          '--apply',
          '--state-dir',
          stateDir,
          '--port',
          String(port),
          '--json',
        ])
      ).stdout,
    );
    assert.equal(startOut.started, true);

    // 4. Verify /health exposes active strict kernel governance
    const health = await fetch(`${startOut.url}/health`).then((r) => r.json());
    assert.equal(health.kernel.enabled, true);
    assert.equal(health.kernel.strict, true);
    assert.equal(health.kernel.storeId, 'store:strict-e2e');

    // 5. Verify Doctor reports Write & Kernel Governance as PASS and refund cap as 125.00
    const doctorOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'doctor',
          '--state-dir',
          stateDir,
          '--json',
        ])
      ).stdout,
    );
    const govCheck = doctorOut.checks.find((c) => c.id === 'write_governance');
    assert.ok(govCheck, 'doctor should include write_governance check');
    assert.equal(govCheck.status, 'pass');
    assert.match(govCheck.detail, /Strict kernel policy/);
    const policyCheck = doctorOut.checks.find((c) => c.id === 'operator_policy');
    assert.ok(policyCheck);
    assert.match(policyCheck.detail, /125\.00/);
  } finally {
    try {
      await execFileAsync(process.execPath, [SERVER_BIN, 'stop', '--state-dir', stateDir]);
    } catch {
      // Ignore if already stopped.
    }
    fs.rmSync(stateDir, { recursive: true, force: true });
    fs.rmSync(emptyDir, { recursive: true, force: true });
  }
});

test('iCommerce Server enforces webhook replay protection and governed Stripe payment/refund reconciliation', async () => {
  const adminToken = 'ss_srv_wh_reconcile_token_808';
  const stripeSecret = 'whsec_live_reconcile_secret';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Webhook Reconcile Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  const signStripe = (payloadObj, tsSec = Math.floor(Date.now() / 1000)) => {
    const raw = JSON.stringify(payloadObj);
    const v1 = crypto.createHmac('sha256', stripeSecret).update(`${tsSec}.${raw}`).digest('hex');
    return { raw, header: `t=${tsSec},v1=${v1}` };
  };

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // Set single-refund spend cap to $30.00
    server.store.updateOperatorPolicy({ maxSingleRefundAmount: '30.00' }, 'test');

    // Create a fresh order to reconcile payments against
    const cust = await server.commerce.customers.create({
      email: 'stripe-reconcile@example.com',
      firstName: 'Stripe',
      lastName: 'Buyer',
    });
    const prod = await server.commerce.products.create({
      name: 'Pour-Over Kettle',
      variants: [{ sku: 'KTL-100', name: 'Pour-Over Kettle', price: 54.99 }],
    });
    await server.commerce.products.activate(prod.id);
    const order = await server.commerce.orders.create({
      customerId: cust.id,
      items: [{ sku: 'KTL-100', name: 'Pour-Over Kettle', quantity: 1, unitPrice: 54.99 }],
      currency: 'USD',
    });

    // Register Stripe webhook with --reconcile via CLI
    const regOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'webhooks',
          'add',
          'stripe',
          '--secret',
          stripeSecret,
          '--reconcile',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(regOut.success, true);
    assert.equal(regOut.webhook.reconcile, true);

    const initialPayments = (await server.commerce.payments.list()).length;

    // 1. Stale Stripe timestamp (600s old) is rejected with 401 timestamp_expired
    const payEvent = {
      id: 'evt_stripe_pay_001',
      type: 'payment_intent.succeeded',
      data: {
        object: {
          id: 'pi_reconcile_001',
          amount_received: 5499,
          currency: 'usd',
          metadata: { order_id: order.id },
        },
      },
    };
    const stale = signStripe(payEvent, Math.floor(Date.now() / 1000) - 600);
    const staleRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': stale.header },
      body: stale.raw,
    });
    assert.equal(staleRes.status, 401);
    assert.equal((await staleRes.json()).reason, 'timestamp_expired');

    // 2. Fresh payment_intent.succeeded reconciles payment in exact decimal ("54.99")
    const freshPay = signStripe(payEvent);
    const payRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': freshPay.header },
      body: freshPay.raw,
    });
    assert.equal(payRes.status, 200);
    const payJson = await payRes.json();
    assert.equal(payJson.duplicate, false);
    assert.equal(payJson.reconciliation.status, 'reconciled');
    assert.equal(payJson.reconciliation.kind, 'payment_completed');
    assert.equal(payJson.reconciliation.amount, '54.99');
    assert.ok(payJson.reconciliation.paymentId);
    assert.equal((await server.commerce.payments.list()).length, initialPayments + 1);

    // 3. Replaying the exact same event ID is deduplicated without double-recording payment
    const replayRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': freshPay.header },
      body: freshPay.raw,
    });
    assert.equal(replayRes.status, 200);
    const replayJson = await replayRes.json();
    assert.equal(replayJson.duplicate, true);
    assert.equal(replayJson.id, payJson.id);
    assert.equal((await server.commerce.payments.list()).length, initialPayments + 1);

    // 4. Refund exceeding spend cap ($45.00 > $30.00) is policy_blocked and creates an escalation
    const overCapRefund = signStripe({
      id: 'evt_stripe_ref_over',
      type: 'charge.refunded',
      data: {
        object: {
          id: 'ch_001',
          amount_refunded: 4500,
          currency: 'usd',
          metadata: { payment_id: payJson.reconciliation.paymentId },
        },
      },
    });
    const overRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': overCapRefund.header },
      body: overCapRefund.raw,
    });
    assert.equal(overRes.status, 200);
    const overJson = await overRes.json();
    assert.equal(overJson.reconciliation.status, 'policy_blocked');
    assert.equal(overJson.reconciliation.reason, 'max_single_refund_exceeded');
    assert.ok(overJson.reconciliation.escalationId);

    // 5. Refund within spend cap ($15.00 <= $30.00) reconciles cleanly
    const okRefund = signStripe({
      id: 'evt_stripe_ref_ok',
      type: 'charge.refunded',
      data: {
        object: {
          id: 'ch_002',
          amount_refunded: 1500,
          currency: 'usd',
          metadata: { payment_id: payJson.reconciliation.paymentId },
        },
      },
    });
    const okRefRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': okRefund.header },
      body: okRefund.raw,
    });
    assert.equal(okRefRes.status, 200);
    const okRefJson = await okRefRes.json();
    assert.equal(okRefJson.reconciliation.status, 'reconciled');
    assert.equal(okRefJson.reconciliation.kind, 'payment_refunded');
    assert.equal(okRefJson.reconciliation.amount, '15.00');

    // 6. Payment failure escalates cleanly for operator review
    const failPay = signStripe({
      id: 'evt_stripe_fail_001',
      type: 'payment_intent.payment_failed',
      data: {
        object: {
          id: 'pi_fail_001',
          amount: 5499,
          currency: 'usd',
          last_payment_error: { message: 'Card declined: insufficient funds' },
          metadata: { order_id: order.id },
        },
      },
    });
    const failRes = await fetch(`${info.url}/api/webhooks/stripe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Stripe-Signature': failPay.header },
      body: failPay.raw,
    });
    assert.equal(failRes.status, 200);
    const failJson = await failRes.json();
    assert.equal(failJson.reconciliation.status, 'escalated');
    assert.ok(failJson.reconciliation.escalationId);

    // 7. Prometheus /metrics reports reconciled & duplicate webhook counters
    const promText = await fetch(`${info.url}/metrics`, { headers: adminHeaders }).then((r) =>
      r.text(),
    );
    assert.match(promText, /stateset_server_webhooks_reconciled_total 2/);
    assert.match(promText, /stateset_server_webhooks_duplicates_total 1/);
  } finally {
    await server.close();
  }
});

test('iCommerce Server manages Autonomous Ops Playbooks via REST API, CLI, and Dashboard', async () => {
  const adminToken = 'ss_srv_playbooks_token_909';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Playbooks Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    loopExecutor: async ({ task }) => ({
      summary: `Executed playbook task: ${task.slice(0, 40)}`,
      actions: [],
    }),
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. CLI list returns all 5 built-in playbooks disabled initially
    const listOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'playbooks',
          'ls',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(listOut.playbooks.length, 5);
    assert.ok(listOut.playbooks.every((p) => p.enabled === false));

    // 2. CLI enable with custom interval
    const enableOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'playbooks',
          'enable',
          'low-stock-watchdog',
          '--interval',
          '90',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(enableOut.success, true);
    assert.equal(enableOut.playbook.enabled, true);
    assert.equal(enableOut.playbook.intervalMinutes, 90);

    // 3. CLI immediate run dispatches a live loop and publishes audit/SSE events
    const runOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'playbooks',
          'run',
          'daily-store-briefing',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(runOut.success, true);
    assert.equal(runOut.playbookId, 'daily-store-briefing');
    assert.ok(runOut.loopId);

    // 4. CLI disable turns off schedule cleanly
    const disableOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'playbooks',
          'disable',
          'low-stock-watchdog',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(disableOut.success, true);
    assert.equal(disableOut.playbook.enabled, false);

    // 5. Operator Web Dashboard includes the Autonomous Ops Playbooks panel
    const dashHtml = await fetch(`${info.url}/`).then((r) => r.text());
    assert.match(dashHtml, /Autonomous Ops Playbooks/);
    assert.match(dashHtml, /\/api\/server\/playbooks/);
  } finally {
    await server.close();
  }
});

test('iCommerce Server serves global public storefront (/shop), AI discovery, exact-decimal checkout, and order tracking', async () => {
  const adminToken = 'ss_srv_storefront_token_999';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Global Demo Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: true,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Configure storefront globally (EUR, de-DE, 19% VAT, €6.50 shipping, free over €100) via CLI
    const sfOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'storefront',
          'set',
          '--name',
          'Nordic Roast',
          '--currency',
          'EUR',
          '--locale',
          'de-DE',
          '--tax-bps',
          '1900',
          '--shipping',
          '6.50',
          '--free-shipping',
          '100.00',
          '--accent',
          '#0f766e',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(sfOut.success, true);
    assert.equal(sfOut.storefront.currency, 'EUR');
    assert.equal(sfOut.storefront.taxRateBps, 1900);

    // 2. Seed an active product (stock=5) and an active 20% promo coupon (WELCOME20)
    const prod = await server.commerce.products.create({
      name: 'Nordic Espresso Beans',
      variants: [{ sku: 'NRD-001', name: 'Nordic Espresso Beans', price: 40.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'NRD-001',
      name: 'Nordic Espresso Beans',
      initialQuantity: 5,
    });
    const promo = await server.commerce.promotions.create({
      name: 'Welcome 20%',
      promotionType: 'percentage_off',
      trigger: 'coupon_code',
      target: 'order',
      stacking: 'stackable',
      priority: 1,
      percentageOff: 0.2,
    });
    await server.commerce.promotions.createCoupon({ promotionId: promo.id, code: 'WELCOME20' });
    await server.commerce.promotions.activate(promo.id);

    // 3. Public /shop HTML renders with strict CSP nonce & branding
    const shopRes = await fetch(`${info.url}/shop`);
    assert.equal(shopRes.status, 200);
    assert.match(shopRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const shopHtml = await shopRes.text();
    assert.match(shopHtml, /Nordic Roast/);
    assert.match(shopHtml, /\/api\/storefront\/checkout/);

    // 4. AI Shopping Discovery manifest advertises storefront + MCP
    const manifest = await fetch(`${info.url}/.well-known/agent-commerce.json`).then((r) =>
      r.json(),
    );
    assert.equal(manifest.protocol, 'stateset-agent-commerce/v1');
    assert.equal(manifest.store.name, 'Nordic Roast');
    assert.equal(manifest.store.currency, 'EUR');
    assert.equal(manifest.store.activeProducts, 1);
    assert.equal(manifest.capabilities.publicCheckout, true);
    assert.ok(manifest.endpoints.storefront.endsWith('/shop'));

    // 5. Public catalog & exact-decimal coupon quote
    const cat = await fetch(`${info.url}/api/storefront/products?q=NRD-001`).then((r) => r.json());
    assert.equal(cat.products.length, 1);
    assert.equal(cat.products[0].price, '40.00');
    assert.equal(cat.products[0].availableQty, 5);

    const quoteRes = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ items: [{ sku: 'NRD-001', quantity: 2 }], couponCode: 'WELCOME20' }),
    }).then((r) => r.json());
    assert.equal(quoteRes.quote.subtotal, '80.00');
    assert.equal(quoteRes.quote.discountAmount, '16.00');
    assert.equal(quoteRes.quote.shippingAmount, '6.50');
    assert.equal(quoteRes.quote.taxAmount, '12.16');
    assert.equal(quoteRes.quote.total, '82.66');

    // 6. Oversell attempt (qty 10 > stock 5) is blocked with 409
    const oversellRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'buyer@nordicroast.eu',
        firstName: 'Freja',
        lastName: 'Lind',
        shippingAddress: 'Torstrasse 1, Berlin',
        items: [{ sku: 'NRD-001', quantity: 10 }],
      }),
    });
    assert.equal(oversellRes.status, 409);

    // 7. Valid checkout creates order, decrements inventory 5 -> 3, and broadcasts SSE event
    const checkoutRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'buyer@nordicroast.eu',
        firstName: 'Freja',
        lastName: 'Lind',
        shippingAddress: 'Torstrasse 1, Berlin',
        couponCode: 'WELCOME20',
        items: [{ sku: 'NRD-001', quantity: 2 }],
      }),
    });
    assert.equal(checkoutRes.status, 201);
    const checkoutJson = await checkoutRes.json();
    assert.equal(checkoutJson.success, true);
    assert.equal(checkoutJson.quote.total, '82.66');
    const orderRef = checkoutJson.order.orderNumber;
    assert.ok(orderRef);

    const stockAfter = await server.commerce.inventory.getStock('NRD-001');
    assert.equal(Number(stockAfter.totalAvailable), 3);

    const recentEvents = server.store.listEventsSince(0, { limit: 50 });
    assert.ok(
      recentEvents.some(
        (e) => e.type === 'commerce.order.created' && e.payload?.source === 'storefront',
      ),
    );

    // 8. Privacy-safe order tracking succeeds for matching email and 404s for wrong email
    const okTrack = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(orderRef)}?email=${encodeURIComponent('buyer@nordicroast.eu')}`,
    );
    assert.equal(okTrack.status, 200);
    const tracked = await okTrack.json();
    assert.equal(tracked.order.orderNumber, orderRef);

    const badTrack = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(orderRef)}?email=${encodeURIComponent('attacker@evil.example')}`,
    );
    assert.equal(badTrack.status, 404);

    // 9. Maintenance mode blocks public checkout (503) while keeping catalog browsable (200)
    server.store.updateOperatorPolicy({ maintenanceMode: true }, 'test');
    const maintCheckout = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'buyer@nordicroast.eu',
        firstName: 'Freja',
        lastName: 'Lind',
        items: [{ sku: 'NRD-001', quantity: 1 }],
      }),
    });
    assert.equal(maintCheckout.status, 503);
    const maintBrowse = await fetch(`${info.url}/api/storefront/products`);
    assert.equal(maintBrowse.status, 200);
  } finally {
    await server.close();
  }
});

test('Shopify CSV migration API/CLI and 60-second stateset-server setup bootstrap live storefront stores', async () => {
  const adminToken = 'ss_srv_import_token_777';
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-wave21-'));
  const shopifyProductsPath = path.join(tmpDir, 'shopify-products.csv');
  const shopifyCustomersPath = path.join(tmpDir, 'shopify-customers.csv');

  const shopifyProductsCsv = [
    'Handle,Title,Body (HTML),Status,Option1 Value,Variant SKU,Variant Price,Variant Inventory Qty,Image Src,Image Alt Text',
    'uji-matcha,Uji Ceremonial Matcha,<p>Stone-ground ceremonial grade.</p>,active,30g Tin,UJI-30,1800,6,https://cdn.example.com/uji-matcha.jpg,Uji Ceremonial Matcha Tin',
    'bamboo-whisk,Chasen Bamboo Whisk,<p>80-prong handcrafted whisk.</p>,active,Default Title,WHISK-80,2400,10,https://cdn.example.com/whisk.jpg,Bamboo Matcha Whisk',
  ].join('\n');
  const shopifyCustomersCsv = [
    'First Name,Last Name,Email,Phone,Accepts Marketing',
    'Kenji,Takahashi,kenji@tokyomatcha.jp,+81-90-0000-0001,yes',
  ].join('\n');
  fs.writeFileSync(shopifyProductsPath, shopifyProductsCsv, 'utf8');
  fs.writeFileSync(shopifyCustomersPath, shopifyCustomersCsv, 'utf8');

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Import Test Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Preview-first CSV import via REST does not mutate DB
    const previewRes = await fetch(`${info.url}/api/commerce/import/csv`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({ entity: 'products', csv: shopifyProductsCsv }),
    });
    assert.equal(previewRes.status, 200);
    const previewJson = await previewRes.json();
    assert.equal(previewJson.dryRun, true);
    assert.equal(previewJson.format, 'shopify');
    assert.equal(previewJson.summary.wouldCreate, 2);
    const beforeCatalog = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.equal(beforeCatalog.products.length, 0);

    // 2. Import Shopify CSV via CLI (`stateset-server import products --apply`)
    const cliImportOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'import',
          'products',
          shopifyProductsPath,
          '--apply',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(cliImportOut.applied, true);
    assert.equal(cliImportOut.format, 'shopify');
    assert.equal(cliImportOut.summary.created, 2);

    // 3. Imported Shopify products are IMMEDIATELY live & purchasable on public /api/storefront/*
    const liveCat = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.equal(liveCat.products.length, 2);
    const matcha = liveCat.products.find((p) => p.sku === 'UJI-30');
    assert.ok(matcha);
    assert.equal(matcha.availableQty, 6);

    // 4. Re-importing with --on-conflict update syncs stock without duplicating products
    const updatedCsv = shopifyProductsCsv.replace('UJI-30,1800,6', 'UJI-30,1800,15');
    const syncRes = await fetch(`${info.url}/api/commerce/import/csv`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        entity: 'products',
        csv: updatedCsv,
        apply: true,
        onConflict: 'update',
      }),
    }).then((r) => r.json());
    assert.equal(syncRes.summary.updated, 2);
    const syncedStock = await server.commerce.inventory.getStock('UJI-30');
    assert.equal(Number(syncedStock.totalOnHand), 15);

    // 5. Turnkey `stateset-server setup` bootstraps strict kernel, JPY storefront, CSV imports & pairing code in 1 command
    const setupStateDir = path.join(tmpDir, 'tokyo-setup');
    const setupOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'setup',
          '--state-dir',
          setupStateDir,
          '--name',
          'Tokyo Matcha Co',
          '--currency',
          'JPY',
          '--locale',
          'ja-JP',
          '--tax-bps',
          '1000',
          '--shipping',
          '500',
          '--free-shipping',
          '5000',
          '--import-products',
          shopifyProductsPath,
          '--import-customers',
          shopifyCustomersPath,
          '--apply',
          '--json',
        ])
      ).stdout,
    );
    assert.equal(setupOut.success, true);
    assert.equal(setupOut.storefront.storeName, 'Tokyo Matcha Co');
    assert.equal(setupOut.storefront.currency, 'JPY');
    assert.equal(setupOut.storefront.taxRateBps, 1000);
    assert.equal(setupOut.kernel.initialized, true);
    assert.equal(setupOut.imports.products.summary.created, 2);
    assert.equal(setupOut.imports.customers.summary.created, 1);
    assert.ok(setupOut.pairing.code);
    assert.match(setupOut.pairing.deepLink, /^stateset-console:\/\/connect\?/);
    assert.ok(setupOut.endpoints.storefront.endsWith('/shop'));
    assert.ok(setupOut.endpoints.agentDiscovery.endsWith('/.well-known/agent-commerce.json'));

    // 6. Product photography (`Image Src`) from Shopify CSV is persisted during `setup` and updated on offline `import --on-conflict update`
    const setupStore = new ServerStateStore({ dbPath: path.join(setupStateDir, 'server.db') });
    try {
      const setupMedia = setupStore.getProductMedia('UJI-30');
      assert.equal(setupMedia?.imageUrl, 'https://cdn.example.com/uji-matcha.jpg');
      assert.equal(setupMedia?.altText, 'Uji Ceremonial Matcha Tin');
    } finally {
      setupStore.close();
    }

    const updatedMediaCsvPath = path.join(tmpDir, 'shopify-products-v2.csv');
    fs.writeFileSync(
      updatedMediaCsvPath,
      shopifyProductsCsv.replace(
        'https://cdn.example.com/uji-matcha.jpg',
        'https://cdn.example.com/uji-matcha-v2.jpg',
      ),
      'utf8',
    );
    const offlineUpdateOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'import',
          'products',
          updatedMediaCsvPath,
          '--db',
          setupOut.dbPath,
          '--state-dir',
          setupStateDir,
          '--on-conflict',
          'update',
          '--apply',
          '--json',
        ])
      ).stdout,
    );
    assert.equal(offlineUpdateOut.applied, true);
    assert.equal(offlineUpdateOut.summary.updated, 2);
    const updatedStore = new ServerStateStore({ dbPath: path.join(setupStateDir, 'server.db') });
    try {
      const refreshedMedia = updatedStore.getProductMedia('UJI-30');
      assert.equal(refreshedMedia?.imageUrl, 'https://cdn.example.com/uji-matcha-v2.jpg');
    } finally {
      updatedStore.close();
    }
  } finally {
    await server.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('Storefront checkout redeems gift cards, creates Stripe Checkout Sessions, enforces Idempotency-Key, and serves verifiable receipts', async () => {
  const adminToken = 'ss_srv_stripe_gc_token_888';
  const stripeCalls = [];

  // Spin up a local mock Stripe API server to verify real wire payload & auth headers
  const mockStripe = http.createServer((req, res) => {
    if (req.method !== 'POST' || req.url !== '/v1/checkout/sessions') {
      res.writeHead(404);
      res.end();
      return;
    }
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const form = new URLSearchParams(Buffer.concat(chunks).toString('utf8'));
      stripeCalls.push({
        url: req.url,
        auth: req.headers.authorization,
        idemKey: req.headers['idempotency-key'],
        unitAmount: form.get('line_items[0][price_data][unit_amount]'),
        currency: form.get('line_items[0][price_data][currency]'),
        orderId: form.get('payment_intent_data[metadata][order_id]'),
      });
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          id: `cs_test_${stripeCalls.length}`,
          url: `https://checkout.stripe.com/c/pay/cs_test_${stripeCalls.length}`,
        }),
      );
    });
  });

  await new Promise((resolve) => mockStripe.listen(0, '127.0.0.1', resolve));
  const stripePort = mockStripe.address().port;

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Apex Coffee',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    stripeSecretKey: 'sk_test_stateset_mock_key',
    stripeApiBaseUrl: `http://127.0.0.1:${stripePort}`,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Configure storefront for USD + 10% tax + stripe_checkout rail
    server.store.updateStorefrontConfig(
      {
        currency: 'USD',
        taxRateBps: 1000,
        shippingFlatRate: '0.00',
        paymentMode: 'stripe_checkout',
      },
      'test',
    );

    const prod = await server.commerce.products.create({
      name: 'Apex Grinder',
      variants: [{ sku: 'APX-GRD', name: 'Apex Grinder', price: 40.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'APX-GRD',
      name: 'Apex Grinder',
      initialQuantity: 5,
    });
    const gc = await server.commerce.giftCards.create({
      initialBalance: '25.00',
      currency: 'USD',
      recipientEmail: 'ada@apex.example',
    });

    // 2. Quote 2 units ($80 + $8 tax = $88) with $25 gift card -> $63.00 due
    const qRes = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'APX-GRD', quantity: 2 }],
        giftCardCode: gc.code,
      }),
    }).then((r) => r.json());
    assert.equal(qRes.quote.total, '88.00');
    assert.equal(qRes.quote.giftCardApplied, '25.00');
    assert.equal(qRes.quote.amountDue, '63.00');

    // 3. Checkout with Idempotency-Key charges gift card, creates Stripe Session for 6300 cents, and returns receipt digest
    const payload = {
      email: 'ada@apex.example',
      firstName: 'Ada',
      lastName: 'Lovelace',
      shippingAddress: '10 Downing St',
      giftCardCode: gc.code,
      items: [{ sku: 'APX-GRD', quantity: 2 }],
    };
    const first = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'idem-apex-001',
      },
      body: JSON.stringify(payload),
    });
    assert.equal(first.status, 201);
    const firstJson = await first.json();
    assert.equal(firstJson.payment.provider, 'stripe_checkout');
    assert.equal(firstJson.payment.sessionId, 'cs_test_1');
    assert.match(firstJson.payment.checkoutUrl, /checkout\.stripe\.com/);
    assert.equal(firstJson.giftCard.amountApplied, '25.00');
    assert.equal(firstJson.giftCard.balanceAfter, '0.00');
    assert.match(firstJson.receiptDigest, /^sha256:[0-9a-f]{64}$/);
    assert.equal(stripeCalls.length, 1);
    assert.equal(stripeCalls[0].unitAmount, '6300');
    assert.equal(stripeCalls[0].currency, 'usd');
    assert.equal(stripeCalls[0].orderId, firstJson.order.id);
    assert.equal(stripeCalls[0].auth, 'Bearer sk_test_stateset_mock_key');

    // 4. Exact idempotent retry replays original 201 without creating a second order or second Stripe session
    const replay = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'idem-apex-001',
      },
      body: JSON.stringify(payload),
    });
    assert.equal(replay.status, 201);
    assert.equal(replay.headers.get('x-idempotent-replay'), 'true');
    const replayJson = await replay.json();
    assert.equal(replayJson.order.id, firstJson.order.id);
    assert.equal(stripeCalls.length, 1);
    const stock = await server.commerce.inventory.getStock('APX-GRD');
    assert.equal(Number(stock.totalAvailable), 3);

    // 5. Reusing same Idempotency-Key with a DIFFERENT payload fails with 409 Conflict
    const conflict = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'idem-apex-001',
      },
      body: JSON.stringify({ ...payload, items: [{ sku: 'APX-GRD', quantity: 1 }] }),
    });
    assert.equal(conflict.status, 409);

    // 6. Printable CSP-nonce HTML receipt & JSON receipt enforce email verification
    const htmlReceipt = await fetch(`${info.url}${firstJson.receiptUrl}`);
    assert.equal(htmlReceipt.status, 200);
    assert.match(htmlReceipt.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const htmlText = await htmlReceipt.text();
    assert.match(htmlText, /Receipt SHA-256 Digest: sha256:/);
    assert.match(htmlText, /Apex Coffee/);

    const jsonReceipt = await fetch(`${info.url}${firstJson.receiptUrl}&format=json`).then((r) =>
      r.json(),
    );
    assert.match(jsonReceipt.receiptDigest, /^sha256:[0-9a-f]{64}$/);

    const badReceipt = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(firstJson.order.orderNumber)}/receipt?email=wrong@evil.example`,
    );
    assert.equal(badReceipt.status, 404);
  } finally {
    await server.close();
    await new Promise((resolve) => mockStripe.close(resolve));
  }
});

test('Storefront serves 8-language RTL i18n, SEO JSON-LD, /shop/p/:sku, /sitemap.xml, and self-service returns', async () => {
  const adminToken = 'ss_srv_wave24_token_4242';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Berlin Roastery',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    server.store.updateStorefrontConfig(
      {
        storeName: 'Berlin Roastery',
        currency: 'EUR',
        locale: 'de-DE',
      },
      'test',
    );

    const prod = await server.commerce.products.create({
      name: 'Berlin Espresso Blend',
      description: 'Dark roasted single-origin beans.',
      variants: [{ sku: 'BER-001', name: 'Berlin Espresso Blend', price: 22.5 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'BER-001',
      name: 'Berlin Espresso Blend',
      initialQuantity: 8,
    });

    // 1. Default /shop inherits de-DE language + Schema.org JSON-LD + OpenGraph
    const deHtml = await fetch(`${info.url}/shop`).then((r) => r.text());
    assert.match(deHtml, /<html lang="de" dir="ltr">/);
    assert.match(deHtml, /application\/ld\+json/);
    assert.match(deHtml, /"BER-001"/);
    assert.match(deHtml, /property="og:title"/);

    // 2. Explicit ?lang=ar renders Arabic RTL automatically
    const arHtml = await fetch(`${info.url}/shop?lang=ar`).then((r) => r.text());
    assert.match(arHtml, /<html lang="ar" dir="rtl">/);

    // 3. Dedicated shareable product landing page (/shop/p/:sku) + 404 for missing SKU
    const prodRes = await fetch(`${info.url}/shop/p/BER-001`);
    assert.equal(prodRes.status, 200);
    assert.match(prodRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const prodHtml = await prodRes.text();
    assert.match(prodHtml, /Berlin Espresso Blend/);
    assert.match(prodHtml, /\/shop\?add=BER-001/);
    assert.match(prodHtml, /schema\.org/);
    assert.equal((await fetch(`${info.url}/shop/p/MISSING-SKU`)).status, 404);

    // 4. /sitemap.xml and /robots.txt
    const sitemapRes = await fetch(`${info.url}/sitemap.xml`);
    assert.equal(sitemapRes.status, 200);
    assert.match(sitemapRes.headers.get('content-type') || '', /xml/);
    const sitemapXml = await sitemapRes.text();
    assert.match(sitemapXml, /\/shop\/p\/BER-001/);
    assert.match(sitemapXml, /\/\.well-known\/agent-commerce\.json/);

    const robotsTxt = await fetch(`${info.url}/robots.txt`).then((r) => r.text());
    assert.match(robotsTxt, /Allow: \/shop/);
    assert.match(robotsTxt, /Disallow: \/api\/server\//);

    // 5. Checkout -> return blocked before ship (422) -> ship -> self-service return creates Return + Escalation!
    const checkout = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'lena@berlin.de',
        firstName: 'Lena',
        lastName: 'Weber',
        shippingAddress: 'Alexanderplatz 5, Berlin',
        items: [{ sku: 'BER-001', quantity: 1 }],
      }),
    }).then((r) => r.json());
    const orderRef = checkout.order.orderNumber;

    const earlyRet = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(orderRef)}/return`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email: 'lena@berlin.de', reason: 'damaged' }),
      },
    );
    assert.equal(earlyRet.status, 422);

    await server.commerce.orders.ship(checkout.order.id, 'DHL-BER-99');

    const badEmailRet = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(orderRef)}/return`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email: 'spoof@evil.example', reason: 'damaged' }),
      },
    );
    assert.equal(badEmailRet.status, 404);

    const okRet = await fetch(
      `${info.url}/api/storefront/orders/${encodeURIComponent(orderRef)}/return`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email: 'lena@berlin.de', reason: 'damaged' }),
      },
    );
    assert.equal(okRet.status, 201);
    const retJson = await okRet.json();
    assert.equal(retJson.success, true);
    assert.equal(retJson.returnRequest.status, 'requested');
    assert.ok(retJson.escalationId);

    const esc = server.store.getEscalation(retJson.escalationId);
    assert.ok(esc);
    assert.equal(esc.type, 'customer_return');
  } finally {
    await server.close();
  }
});

test('Demo seed populates active subscription plans cleanly and Dashboard serves Storefront & Catalog Studio', async () => {
  const adminToken = 'ss_srv_wave25_token_5252';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Studio Demo Store',
    seedDemo: true,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Demo seed creates all 3 subscription plans with active status (no missing billingInterval failure)
    const plans = await server.commerce.subscriptions.listPlans();
    assert.ok(
      Array.isArray(plans) && plans.length >= 3,
      `Expected >= 3 seeded plans, got ${plans?.length}`,
    );
    assert.ok(plans.some((p) => p.name === 'Basic Monthly' && p.billingInterval === 'monthly'));
    assert.ok(plans.some((p) => p.name === 'Enterprise Annual' && p.billingInterval === 'yearly'));

    // 2. Dashboard HTML exposes Storefront Studio, Quick Product/Coupon Studio, and CSV Migration
    const dashRes = await fetch(`${info.url}/`);
    assert.equal(dashRes.status, 200);
    assert.match(dashRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const html = await dashRes.text();
    assert.match(html, /Global Storefront Studio/);
    assert.match(html, /id="sf-save-btn"/);
    assert.match(html, /id="sf-openapi-btn"/);
    assert.match(html, /data-tax-preset="eu-vat"/);
    assert.match(html, /id="ship-preset-global-btn"/);
    assert.match(html, /id="qp-create-btn"/);
    assert.match(html, /id="qc-create-btn"/);
    assert.match(html, /id="import-preview-btn"/);
  } finally {
    await server.close();
  }
});

test('Storefront awards loyalty points on checkout, verifies buyer reviews, and embeds AggregateRating SEO JSON-LD', async () => {
  const adminToken = 'ss_srv_wave26_token_6262';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Rewards Coffee Co',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Seed active product and 10 pts/$ loyalty program
    const prod = await server.commerce.products.create({
      name: 'Single Origin Ethiopia',
      variants: [{ sku: 'ETH-01', name: 'Single Origin Ethiopia', price: 35.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'ETH-01',
      name: 'Single Origin Ethiopia',
      initialQuantity: 10,
    });
    await server.commerce.loyalty.createProgram({
      name: 'Roaster Club',
      pointsPerDollar: 10,
    });

    // 2. Buyer checks out 2 units ($70.00) -> auto-enrolls & earns 700 loyalty points
    const checkout = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'maya@roaster.example',
        firstName: 'Maya',
        lastName: 'Lin',
        shippingAddress: '42 Roast Ave',
        items: [{ sku: 'ETH-01', quantity: 2 }],
      }),
    }).then((r) => r.json());
    assert.equal(checkout.success, true);
    assert.equal(checkout.loyalty.programName, 'Roaster Club');
    assert.equal(checkout.loyalty.pointsEarned, 700);
    assert.equal(checkout.loyalty.pointsBalance, 700);

    // 3. Privacy-safe loyalty lookup succeeds for matching email and 404s for wrong email
    const orderRef = checkout.order.orderNumber;
    const loyOk = await fetch(
      `${info.url}/api/storefront/loyalty?orderNumber=${encodeURIComponent(orderRef)}&email=${encodeURIComponent('maya@roaster.example')}`,
    ).then((r) => r.json());
    assert.equal(loyOk.enrolled, true);
    assert.equal(loyOk.pointsBalance, 700);

    const loyBad = await fetch(
      `${info.url}/api/storefront/loyalty?orderNumber=${encodeURIComponent(orderRef)}&email=other@evil.example`,
    );
    assert.equal(loyBad.status, 404);

    // 4. Verified buyer submits a 5-star review; non-buyer submits a 4-star review
    const rev1Res = await fetch(`${info.url}/api/storefront/products/ETH-01/reviews`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'maya@roaster.example',
        rating: 5,
        title: 'Bright floral notes',
        body: 'Best pour-over I have brewed all year.',
      }),
    });
    assert.equal(rev1Res.status, 201);
    const rev1 = await rev1Res.json();
    assert.equal(rev1.review.verifiedPurchase, true);
    assert.equal(rev1.review.status, 'pending');
    assert.ok(rev1.escalationId);

    const rev2Res = await fetch(`${info.url}/api/storefront/products/ETH-01/reviews`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'browser@guest.example',
        rating: 4,
        title: 'Smells great',
      }),
    });
    assert.equal(rev2Res.status, 201);
    const rev2 = await rev2Res.json();
    assert.equal(rev2.review.verifiedPurchase, false);

    // Pending reviews are NOT shown publicly before moderation approval
    const beforePub = await fetch(`${info.url}/api/storefront/products/ETH-01/reviews`).then((r) =>
      r.json(),
    );
    assert.equal(beforePub.reviews.length, 0);

    // 5. Operator approves buyer review -> immediately live on API, /shop catalog, and /shop/p/ETH-01 AggregateRating JSON-LD
    await server.commerce.reviews.update(rev1.review.id, { status: 'approved' });
    const afterPub = await fetch(`${info.url}/api/storefront/products/ETH-01/reviews`).then((r) =>
      r.json(),
    );
    assert.equal(afterPub.reviews.length, 1);
    assert.equal(afterPub.averageRating, 5);
    assert.equal(afterPub.reviews[0].verifiedPurchase, true);

    const cat = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.equal(cat.products[0].averageRating, 5);
    assert.equal(cat.products[0].reviewCount, 1);

    const prodHtml = await fetch(`${info.url}/shop/p/ETH-01`).then((r) => r.text());
    assert.match(prodHtml, /AggregateRating/);
    assert.match(prodHtml, /"ratingValue":"5\.0"/);
    assert.match(prodHtml, /Verified Buyer/);
    assert.match(prodHtml, /Bright floral notes/);
  } finally {
    await server.close();
  }
});

test('Storefront imports Shopify Image Src media, applies visual themes/banners, and syncs abandoned carts', async () => {
  const adminToken = 'ss_srv_wave27_token_7272';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Editorial Goods',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();

    // 1. Configure editorial theme + custom announcement banner
    const cfgRes = await fetch(`${info.url}/api/server/storefront`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${adminToken}` },
      body: JSON.stringify({
        theme: 'editorial',
        announcementText: 'Winter Studio Drop Live Now',
        logoUrl: 'https://cdn.example.com/logo.svg',
      }),
    });
    assert.equal(cfgRes.status, 200);

    // 2. Import Shopify CSV with Image Src -> automatically persists media & exposes on /shop & /shop/p/:sku
    const csv = [
      'Handle,Title,Body (HTML),Status,Option1 Value,Variant SKU,Variant Price,Variant Inventory Qty,Image Src,Image Alt Text',
      'linen-tote,Japanese Linen Tote,<p>Heavyweight woven linen.</p>,active,Natural,TOT-01,68.00,12,https://cdn.example.com/tote.jpg,Natural linen tote bag',
    ].join('\n');
    const imp = await fetch(`${info.url}/api/commerce/import/csv`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${adminToken}` },
      body: JSON.stringify({ entity: 'products', csv, apply: true }),
    });
    assert.equal(imp.status, 201);

    // 3. Reject unsafe javascript: media URL
    const badMedia = await fetch(`${info.url}/api/server/storefront/media/TOT-01`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${adminToken}` },
      body: JSON.stringify({ imageUrl: 'javascript:alert(1)' }),
    });
    assert.equal(badMedia.status, 400);

    // 4. Verify theme, announcement, logo, and image render on /shop, /api/storefront/products, and /shop/p/TOT-01
    const cat = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.equal(cat.products[0].imageUrl, 'https://cdn.example.com/tote.jpg');

    const shopHtml = await fetch(`${info.url}/shop`).then((r) => r.text());
    assert.match(shopHtml, /data-theme="editorial"/);
    assert.match(shopHtml, /Winter Studio Drop Live Now/);
    assert.match(shopHtml, /https:\/\/cdn\.example\.com\/logo\.svg/);

    const prodHtml = await fetch(`${info.url}/shop/p/TOT-01`).then((r) => r.text());
    assert.match(prodHtml, /property="og:image" content="https:\/\/cdn\.example\.com\/tote\.jpg"/);
    assert.match(prodHtml, /summary_large_image/);
    assert.match(prodHtml, /class="hero-img" src="https:\/\/cdn\.example\.com\/tote\.jpg"/);

    // 5. Server-side abandoned cart sync creates & updates an active commerce cart cleanly
    const sync1 = await fetch(`${info.url}/api/storefront/carts/sync`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'shopper@studio.example',
        items: [{ sku: 'TOT-01', quantity: 1 }],
      }),
    }).then((r) => r.json());
    assert.equal(sync1.success, true);
    assert.equal(sync1.subtotal, '68.00');

    const sync2 = await fetch(`${info.url}/api/storefront/carts/sync`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'shopper@studio.example',
        items: [{ sku: 'TOT-01', quantity: 2 }],
      }),
    }).then((r) => r.json());
    assert.equal(sync2.cartId, sync1.cartId);
    assert.equal(sync2.subtotal, '136.00');
  } finally {
    await server.close();
  }
});

test('Offline-first Retail POS (/pos) enforces auth, computes exact cash change, captures payment, and syncs live storefront stock', async () => {
  const adminToken = 'ss_srv_wave28_pos_token_8282';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Pop-Up Coffee Bar',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Barista', role: 'operator', token: adminToken }],
  });

  try {
    const info = await server.start();
    server.store.updateStorefrontConfig(
      { currency: 'USD', taxRateBps: 1000, shippingFlatRate: '9.99' },
      'test',
    );

    const prod = await server.commerce.products.create({
      name: 'Cold Brew Bottle',
      variants: [{ sku: 'CB-01', name: 'Cold Brew Bottle', price: 6.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'CB-01',
      name: 'Cold Brew Bottle',
      initialQuantity: 3,
    });

    // 1. GET /pos serves CSP-nonce-hardened register UI
    const posPage = await fetch(`${info.url}/pos`);
    assert.equal(posPage.status, 200);
    assert.match(posPage.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    assert.match(await posPage.text(), /POS Register/);

    // 2. Unauthenticated POS checkout is rejected with 401
    const unauth = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ items: [{ sku: 'CB-01', quantity: 1 }], paymentMethod: 'cash' }),
    });
    assert.equal(unauth.status, 401);

    // 3. Insufficient cash tender fails cleanly with 400 + exact shortfall (3 * $6 = $18 + 10% tax = $19.80, zero shipping!)
    const shortRes = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${adminToken}` },
      body: JSON.stringify({
        items: [{ sku: 'CB-01', quantity: 3 }],
        paymentMethod: 'cash',
        tenderedAmount: '15.00',
      }),
    });
    assert.equal(shortRes.status, 400);
    const shortJson = await shortRes.json();
    assert.equal(shortJson.cash.shortfall, '4.80');

    // 4. Complete in-person sale of all 3 bottles with $25 cash -> $5.20 change due, zero shipping, payment completed, /shop shows Sold Out!
    const saleRes = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${adminToken}` },
      body: JSON.stringify({
        items: [{ sku: 'CB-01', quantity: 3 }],
        paymentMethod: 'cash',
        tenderedAmount: '25.00',
      }),
    });
    assert.equal(saleRes.status, 201);
    const sale = await saleRes.json();
    assert.equal(sale.success, true);
    assert.equal(sale.quote.shippingAmount, '0.00');
    assert.equal(sale.quote.total, '19.80');
    assert.equal(sale.cash.changeDue, '5.20');
    assert.equal(sale.paymentRecord.status, 'completed');
    assert.match(sale.receiptDigest, /^sha256:[0-9a-f]{64}$/);

    // Cross-channel live stock check: /api/storefront/products immediately reflects 0 available (inStock: false)!
    const sfCat = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.equal(sfCat.products[0].availableQty, 0);
    assert.equal(sfCat.products[0].inStock, false);

    // Receipt URL works for the POS sale
    const rcpt = await fetch(`${info.url}${sale.receiptUrl}`);
    assert.equal(rcpt.status, 200);
  } finally {
    await server.close();
  }
});

test('Transactional email & automated cart recovery deliver order, shipment, return, and deduplicated cart emails via API + CLI', async () => {
  const adminToken = 'ss_srv_email_wave31_token';
  const webhookDeliveries = [];
  const mockEmailWebhook = http.createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8');
      if (raw) {
        webhookDeliveries.push({
          sig: req.headers['x-stateset-email-signature'],
          body: JSON.parse(raw),
        });
      }
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ id: `eml_wh_${webhookDeliveries.length}` }));
    });
  });
  await new Promise((r) => mockEmailWebhook.listen(0, '127.0.0.1', r));
  const emailHookUrl = `http://127.0.0.1:${mockEmailWebhook.address().port}/send`;

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Mail Craft Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    const prod = await server.commerce.products.create({
      name: 'Pour-Over Kettle',
      variants: [{ sku: 'KTL-01', name: 'Pour-Over Kettle', price: 65.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'KTL-01',
      name: 'Pour-Over Kettle',
      initialQuantity: 5,
    });

    // 1. Configure webhook email provider via CLI (`stateset-server email set`) and send test email
    const setOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'email',
          'set',
          '--provider',
          'webhook',
          '--from',
          'orders@mailcraft.example',
          '--url',
          emailHookUrl,
          '--api-key',
          'whsec_email_signing_key',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(setOut.success, true);
    assert.equal(setOut.email.configured, true);

    const testOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'email',
          'test',
          'ops@mailcraft.example',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(testOut.success, true);
    assert.equal(webhookDeliveries.length, 1);
    assert.match(webhookDeliveries[0].sig, /^sha256=[0-9a-f]{64}$/);

    // 2. Storefront checkout automatically dispatches an Order Confirmation email with SHA-256 receipt
    const ck = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'clara@mailcraft.example',
        firstName: 'Clara',
        lastName: 'Lin',
        shippingAddress: '10 Roast Way',
        items: [{ sku: 'KTL-01', quantity: 1 }],
      }),
    }).then((r) => r.json());
    assert.equal(ck.success, true);
    assert.ok(
      webhookDeliveries.some(
        (d) => d.body.template === 'order_confirmation' && d.body.to === 'clara@mailcraft.example',
      ),
    );

    // 3. Creating & shipping a shipment automatically dispatches Shipment Dispatched email
    const shp = await fetch(`${info.url}/api/commerce/shipments`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        orderId: ck.order.id,
        carrier: 'ups',
        trackingNumber: '1ZMAILCRAFT999',
        shipNow: true,
      }),
    }).then((r) => r.json());
    assert.equal(shp.success, true);
    assert.ok(
      webhookDeliveries.some(
        (d) => d.body.template === 'shipment_dispatched' && d.body.text.includes('1ZMAILCRAFT999'),
      ),
    );

    // 4. Sync an abandoned cart -> preview recovery (no email sent) -> apply recovery (sent once) -> second run deduplicates!
    await fetch(`${info.url}/api/storefront/carts/sync`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'abandoned@mailcraft.example',
        items: [{ sku: 'KTL-01', quantity: 1 }],
      }),
    });

    const previewRec = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'email',
          'recover-carts',
          '--min-age',
          '0',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(previewRec.dryRun, true);
    assert.equal(previewRec.eligibleCount, 1);

    const appliedRec = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'email',
          'recover-carts',
          '--min-age',
          '0',
          '--apply',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(appliedRec.dryRun, false);
    assert.equal(appliedRec.sentCount, 1);
    assert.ok(
      webhookDeliveries.some(
        (d) => d.body.template === 'cart_recovery' && d.body.to === 'abandoned@mailcraft.example',
      ),
    );

    // Cooldown prevents spamming the same cart twice
    const secondRec = await fetch(`${info.url}/api/server/email/recover-carts`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ apply: true, minAgeMinutes: 0 }),
    }).then((r) => r.json());
    assert.equal(secondRec.eligibleCount, 0);
    assert.equal(secondRec.sentCount, 0);
  } finally {
    await server.close();
    await new Promise((r) => mockEmailWebhook.close(r));
  }
});

test('First-party media uploads (/media/:file), multi-variant PDP, regional tax/shipping zones, POS idempotent replay, and Stripe Terminal work end-to-end', async () => {
  const adminToken = 'ss_srv_aplus_all_token';
  const stripeCalls = [];
  const mockStripe = http.createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const form = new URLSearchParams(Buffer.concat(chunks).toString('utf8'));
      stripeCalls.push({
        method: req.method,
        url: req.url,
        form: Object.fromEntries(form.entries()),
      });
      if (req.method === 'POST' && req.url === '/v1/terminal/connection_tokens') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ secret: 'pst_test_stateset_terminal_secret' }));
        return;
      }
      if (req.method === 'POST' && req.url === '/v1/payment_intents') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(
          JSON.stringify({
            id: 'pi_test_pos_123',
            client_secret: 'pi_test_pos_123_secret_xyz',
            status: 'requires_payment_method',
          }),
        );
        return;
      }
      res.writeHead(404);
      res.end();
    });
  });
  await new Promise((r) => mockStripe.listen(0, '127.0.0.1', r));
  const stripePort = mockStripe.address().port;

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Apex Omnichannel',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    stripeSecretKey: 'sk_test_terminal_key',
    stripeApiBaseUrl: `http://127.0.0.1:${stripePort}`,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Multi-variant product (Small & Large) + first-party PNG upload + SVG XSS rejection
    const prod = await server.commerce.products.create({
      name: 'Merino Crewneck',
      variants: [
        { sku: 'MER-S', name: 'Small / Navy', price: 80.0 },
        { sku: 'MER-L', name: 'Large / Navy', price: 85.0 },
      ],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'MER-S',
      name: 'Merino S',
      initialQuantity: 5,
    });
    await server.commerce.inventory.createItem({
      sku: 'MER-L',
      name: 'Merino L',
      initialQuantity: 5,
    });

    const png1x1 = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
      'base64',
    );
    const upRes = await fetch(`${info.url}/api/commerce/products/MER-S/image`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${adminToken}`,
        'Content-Type': 'image/png',
        'X-Image-Alt': 'Merino Small Navy',
      },
      body: png1x1,
    });
    assert.equal(upRes.status, 201);
    const upJson = await upRes.json();
    assert.match(upJson.media.imageUrl, /^\/media\/[a-f0-9]{24}\.png$/);

    // SVG upload is strictly rejected with 400
    const svgRes = await fetch(`${info.url}/api/commerce/products/MER-S/image`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${adminToken}`, 'Content-Type': 'image/svg+xml' },
      body: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>'),
    });
    assert.equal(svgRes.status, 400);

    // Public immutable /media/:file serves PNG with nosniff + long Cache-Control
    const mediaFetch = await fetch(`${info.url}${upJson.media.imageUrl}`);
    assert.equal(mediaFetch.status, 200);
    assert.equal(mediaFetch.headers.get('content-type'), 'image/png');
    assert.equal(mediaFetch.headers.get('x-content-type-options'), 'nosniff');
    assert.match(mediaFetch.headers.get('cache-control') || '', /immutable/);

    // Multi-variant PDP renders sibling variant links & uploaded media URL
    const pdpHtml = await fetch(`${info.url}/shop/p/MER-S`).then((r) => r.text());
    assert.match(pdpHtml, new RegExp(upJson.media.imageUrl.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
    assert.match(pdpHtml, /\/shop\/p\/MER-L/);

    // 2. Regional Tax Rules + Zone Shipping via CLI (`stateset-server tax` & `stateset-server shipping`)
    const taxOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'tax',
          'add',
          '--country',
          'US',
          '--region',
          'CA',
          '--tax-bps',
          '825',
          '--label',
          'California Sales Tax',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(taxOut.success, true);
    assert.equal(taxOut.rule.id, 'US:CA');

    const shipOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'shipping',
          'add',
          '--name',
          'US Domestic',
          '--countries',
          'US',
          '--shipping',
          '6.00',
          '--per-item',
          '2.00',
          '--free-shipping',
          '200.00',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(shipOut.success, true);

    // Quote for 1x MER-S ($80) to US-CA -> shipping $6 + $2 = $8.00, CA tax 8.25% of $80 = $6.60 -> total $94.60
    const caQuote = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'MER-S', quantity: 1 }],
        shippingCountry: 'US',
        shippingRegion: 'CA',
      }),
    }).then((r) => r.json());
    assert.equal(caQuote.quote.shippingAmount, '8.00');
    assert.equal(caQuote.quote.taxRateBps, 825);
    assert.equal(caQuote.quote.taxAmount, '6.60');
    assert.equal(caQuote.quote.taxLabel, 'California Sales Tax');
    assert.equal(caQuote.quote.total, '94.60');

    // 3. Offline POS Queue Replay Safety (Idempotency-Key never double-decrements inventory!)
    const posBody = JSON.stringify({
      items: [{ sku: 'MER-L', quantity: 2 }],
      paymentMethod: 'cash',
      tenderedAmount: '200.00',
    });
    const pos1 = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: { ...adminHeaders, 'Idempotency-Key': 'pos-offline-replay-001' },
      body: posBody,
    });
    assert.equal(pos1.status, 201);
    const pos1Json = await pos1.json();

    const pos2 = await fetch(`${info.url}/api/pos/checkout`, {
      method: 'POST',
      headers: { ...adminHeaders, 'Idempotency-Key': 'pos-offline-replay-001' },
      body: posBody,
    });
    assert.equal(pos2.status, 201);
    assert.equal(pos2.headers.get('x-idempotent-replay'), 'true');
    const pos2Json = await pos2.json();
    assert.equal(pos2Json.order.id, pos1Json.order.id);
    const stockAfterReplay = await server.commerce.inventory.getStock('MER-L');
    assert.equal(Number(stockAfterReplay.totalAvailable), 3); // 5 - 2 = 3 (NOT 1!)

    // 4. Card-Present Stripe Terminal Connection Token & PaymentIntent
    const termTok = await fetch(`${info.url}/api/pos/terminal/connection-token`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ location: 'tml_loc_flagship' }),
    }).then((r) => r.json());
    assert.equal(termTok.success, true);
    assert.equal(termTok.secret, 'pst_test_stateset_terminal_secret');

    const termPi = await fetch(`${info.url}/api/pos/terminal/payment-intent`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ amount: '85.00', currency: 'USD', description: 'Merino L POS' }),
    }).then((r) => r.json());
    assert.equal(termPi.success, true);
    assert.equal(termPi.paymentIntentId, 'pi_test_pos_123');
    assert.equal(termPi.amountMinor, 8500);
    assert.ok(
      stripeCalls.some(
        (c) =>
          c.url === '/v1/payment_intents' && c.form['payment_method_types[0]'] === 'card_present',
      ),
    );
  } finally {
    await server.close();
    await new Promise((r) => mockStripe.close(r));
  }
});

test('Passwordless Customer Account Portal (/api/storefront/auth/* & /account) supports OTP login, order/loyalty history, and IDOR-safe subscription pause/resume', async () => {
  const adminToken = 'ss_srv_cust_portal_token';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    serverName: 'Roasters Club',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    server.store.updateEmailConfig(
      { provider: 'capture', fromEmail: 'club@roasters.example' },
      'test',
    );

    // Seed product, active loyalty program, and a subscription for buyer + another customer (for IDOR check)
    const prod = await server.commerce.products.create({
      name: 'House Espresso',
      variants: [{ sku: 'ESP-1', name: 'House Espresso', price: 20.0 }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'ESP-1',
      name: 'House Espresso',
      initialQuantity: 10,
    });
    await server.commerce.loyalty.createProgram({ name: 'Roasters VIP', pointsPerDollar: 5 });

    const ck = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'maya@roasters.example',
        firstName: 'Maya',
        lastName: 'Chen',
        shippingAddress: '42 Bean St',
        items: [{ sku: 'ESP-1', quantity: 2 }],
      }),
    }).then((r) => r.json());
    assert.equal(ck.success, true);

    const maya = await server.commerce.customers.getByEmail('maya@roasters.example');
    const otherCust = await server.commerce.customers.create({
      email: 'other@roasters.example',
      firstName: 'Other',
      lastName: 'Buyer',
    });
    let plan = await server.commerce.subscriptions.createPlan({
      name: 'Monthly Coffee Box',
      price: 29.0,
      billingInterval: 'monthly',
    });
    plan = await server.commerce.subscriptions.activatePlan(plan.id);
    const mayaSub = await server.commerce.subscriptions.subscribe({
      customerId: maya.id,
      planId: plan.id,
    });
    const otherSub = await server.commerce.subscriptions.subscribe({
      customerId: otherCust.id,
      planId: plan.id,
    });

    // 1. Unauthenticated /api/storefront/account returns 401
    const unauthAcct = await fetch(`${info.url}/api/storefront/account`);
    assert.equal(unauthAcct.status, 401);

    // 2. Request 6-digit OTP -> extract captured code from SQLite email deliveries
    const reqRes = await fetch(`${info.url}/api/storefront/auth/request-code`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email: 'maya@roasters.example' }),
    });
    assert.equal(reqRes.status, 200);
    const deliveries = server.store.listEmailDeliveries({ limit: 10 });
    const otpMail = deliveries.find(
      (d) => d.template === 'customer_otp' && d.toEmail === 'maya@roasters.example',
    );
    assert.ok(otpMail);
    const codeMatch = /\b(\d{6})\b/.exec(otpMail.textPreview || '');
    assert.ok(codeMatch);
    const otpCode = codeMatch[1];

    // 3. Verify code -> sets HttpOnly cookie and returns sessionToken
    const verRes = await fetch(`${info.url}/api/storefront/auth/verify-code`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email: 'maya@roasters.example', code: otpCode }),
    });
    assert.equal(verRes.status, 200);
    assert.match(verRes.headers.get('set-cookie') || '', /stateset_sf_session=/);
    assert.match(verRes.headers.get('set-cookie') || '', /HttpOnly/);
    const verJson = await verRes.json();
    assert.equal(verJson.authenticated, true);
    const custHeaders = { 'X-Customer-Session': verJson.sessionToken };

    // 4. Fetch /api/storefront/account -> orders, loyalty points, and subscriptions populated!
    const acct = await fetch(`${info.url}/api/storefront/account`, { headers: custHeaders }).then(
      (r) => r.json(),
    );
    assert.equal(acct.authenticated, true);
    assert.equal(acct.orders.length, 1);
    assert.equal(acct.loyalty.pointsBalance, 200); // $40 * 5 pts/$
    assert.equal(acct.subscriptions.length, 1);
    assert.equal(acct.subscriptions[0].id, mayaSub.id);

    // 5. Self-service pause & resume own subscription works; touching another customer's subscription returns 404 (IDOR protection)
    const pauseRes = await fetch(
      `${info.url}/api/storefront/account/subscriptions/${encodeURIComponent(mayaSub.id)}/pause`,
      { method: 'POST', headers: custHeaders },
    ).then((r) => r.json());
    assert.equal(pauseRes.success, true);
    assert.equal(pauseRes.subscription.status, 'paused');

    const resumeRes = await fetch(
      `${info.url}/api/storefront/account/subscriptions/${encodeURIComponent(mayaSub.id)}/resume`,
      { method: 'POST', headers: custHeaders },
    ).then((r) => r.json());
    assert.equal(resumeRes.success, true);
    assert.equal(resumeRes.subscription.status, 'active');

    const idorRes = await fetch(
      `${info.url}/api/storefront/account/subscriptions/${encodeURIComponent(otherSub.id)}/pause`,
      { method: 'POST', headers: custHeaders },
    );
    assert.equal(idorRes.status, 404);

    // 6. Logout revokes customer session cleanly
    await fetch(`${info.url}/api/storefront/auth/logout`, { method: 'POST', headers: custHeaders });
    const afterLogout = await fetch(`${info.url}/api/storefront/account`, { headers: custHeaders });
    assert.equal(afterLogout.status, 401);

    // 7. Storefront OpenAPI 3.1 spec, 1-click privacy-safe cart recovery, and regional tax/shipping presets
    const openapi = await fetch(`${info.url}/api/storefront/openapi.json`).then((r) => r.json());
    assert.equal(openapi.openapi, '3.1.0');
    assert.ok(openapi.paths['/api/storefront/checkout']);
    assert.ok(openapi.paths['/api/storefront/account']);
    const manifest = await fetch(`${info.url}/.well-known/agent-commerce.json`).then((r) =>
      r.json(),
    );
    assert.ok(manifest.endpoints.openapi.endsWith('/api/storefront/openapi.json'));

    // Sync a cart then recover it via GET /api/storefront/carts/:id/recover (must NOT expose customer email PII!)
    const synced = await fetch(`${info.url}/api/storefront/carts/sync`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'private-buyer@roasters.example',
        items: [{ sku: 'ESP-1', quantity: 2 }],
      }),
    }).then((r) => r.json());
    const recovered = await fetch(
      `${info.url}/api/storefront/carts/${encodeURIComponent(synced.cartId)}/recover`,
    ).then((r) => r.json());
    assert.equal(recovered.items.length, 1);
    assert.equal(recovered.items[0].sku, 'ESP-1');
    assert.equal(recovered.items[0].quantity, 2);
    assert.equal(recovered.email, undefined);
    assert.equal(recovered.customerEmail, undefined);

    // Apply built-in EU VAT tax preset + Global Standard shipping preset via CLI
    const taxPreset = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'tax',
          'preset',
          'eu-vat',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(taxPreset.success, true);
    assert.ok(taxPreset.count >= 6);

    const shipPreset = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'shipping',
          'preset',
          'global-standard',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(shipPreset.success, true);
    assert.equal(shipPreset.count, 3);

    // Quote to Germany (DE) automatically applies EU shipping ($9.99) + 19% MwSt on goods + shipping!
    const deQuote = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'ESP-1', quantity: 2 }],
        shippingCountry: 'DE',
      }),
    }).then((r) => r.json());
    assert.equal(deQuote.quote.shippingAmount, '9.99');
    assert.equal(deQuote.quote.taxRateBps, 1900);
    assert.equal(deQuote.quote.taxAmount, '9.50'); // ($40.00 + $9.99) * 19% = $9.4981 -> $9.50
    assert.equal(deQuote.quote.total, '59.49');
  } finally {
    await server.close();
  }
});

test('Storefront subscriptions catalog/signup (/api/storefront/plans, /subscriptions) and printable Packing Slips work end-to-end', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'icommerce-subs-pack-'));
  const adminToken = 'ss_srv_subs_pack_admin_1234567890';
  const server = await createIcommerceServer({
    dbPath: path.join(tmpDir, 'store.db'),
    stateDir: path.join(tmpDir, 'state'),
    host: '127.0.0.1',
    port: 0,
    socketPath: null,
    serverName: 'Roasters <Club> & Co',
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = { Authorization: `Bearer ${adminToken}` };

    // Enable SQLite capture mailer to verify automatic subscription welcome emails
    await fetch(`${info.url}/api/server/email`, {
      method: 'PUT',
      headers: { ...adminHeaders, 'Content-Type': 'application/json' },
      body: JSON.stringify({ provider: 'capture', fromEmail: 'club@roasters.example' }),
    });

    // 1. Create active & draft plans and a physical order
    const activePlan = await server.commerce.subscriptions.createPlan({
      name: 'Single-Origin Monthly',
      description: 'Two bags of seasonal single-origin beans every month',
      billingInterval: 'monthly',
      price: 34.0,
      currency: 'USD',
    });
    await server.commerce.subscriptions.activatePlan(activePlan.id);
    await server.commerce.subscriptions.createPlan({
      name: 'Hidden Draft Plan',
      billingInterval: 'monthly',
      price: 99.0,
      currency: 'USD',
    });

    const prod = await server.commerce.products.create({
      name: 'Pour-Over <Kettle>',
      variants: [{ sku: 'KET-01', name: 'Matte Black', price: 68.0, isDefault: true }],
    });
    await server.commerce.products.activate(prod.id);
    await server.commerce.inventory.createItem({
      sku: 'KET-01',
      name: prod.name,
      initialQuantity: 10,
    });
    const cust = await server.commerce.customers.create({
      email: 'packer@roasters.example',
      firstName: 'Linus',
      lastName: 'Packer',
    });
    const order = await server.commerce.orders.create({
      customerId: cust.id,
      currency: 'USD',
      items: [
        {
          productId: prod.id,
          sku: 'KET-01',
          name: prod.name,
          quantity: 2,
          unitPrice: 68.0,
        },
      ],
    });

    // 2. Public GET /api/storefront/plans returns only active plans (excludes draft plans)
    const plansRes = await fetch(`${info.url}/api/storefront/plans`).then((r) => r.json());
    const foundActive = plansRes.plans.find((p) => p.id === activePlan.id);
    assert.ok(foundActive, 'Expected activated plan in /api/storefront/plans');
    assert.equal(foundActive.name, 'Single-Origin Monthly');
    assert.equal(
      plansRes.plans.some((p) => p.name === 'Hidden Draft Plan'),
      false,
      'Draft plans must never leak to /api/storefront/plans',
    );
    assert.equal(plansRes.checkoutAvailable, true);

    // 3. OpenAPI 3.1 + Interactive API Docs (/api/storefront/docs) + Agent Discovery + /shop UI
    const openapi = await fetch(`${info.url}/api/storefront/openapi.json`).then((r) => r.json());
    assert.ok(openapi.paths['/api/storefront/plans']);
    assert.ok(openapi.paths['/api/storefront/subscriptions']);
    assert.ok(openapi.paths['/api/storefront/gift-cards/balance']);

    const docsRes = await fetch(`${info.url}/api/storefront/docs`);
    assert.equal(docsRes.status, 200);
    assert.match(docsRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const docsHtml = await docsRes.text();
    assert.match(docsHtml, /Storefront API/);
    assert.match(docsHtml, /\/api\/storefront\/openapi\.json/);

    const manifest = await fetch(`${info.url}/.well-known/agent-commerce.json`).then((r) =>
      r.json(),
    );
    assert.ok(manifest.endpoints.apiDocs.endsWith('/api/storefront/docs'));
    assert.ok(manifest.endpoints.giftCardBalance.endsWith('/api/storefront/gift-cards/balance'));

    const shopHtml = await fetch(`${info.url}/shop`).then((r) => r.text());
    assert.match(shopHtml, /id="plans-section"/);
    assert.match(shopHtml, /Memberships &amp; Subscriptions/);
    assert.match(shopHtml, /id="check-giftcard-btn"/);
    assert.match(shopHtml, /href="\/api\/storefront\/docs"/);

    // 4. Idempotent POST /api/storefront/subscriptions enrolls shopper cleanly
    const subRes = await fetch(`${info.url}/api/storefront/subscriptions`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'sub-idem-001',
      },
      body: JSON.stringify({
        planId: activePlan.id,
        email: 'member@roasters.example',
        firstName: 'Maya',
        lastName: 'Lin',
      }),
    });
    assert.equal(subRes.status, 201);
    const subBody = await subRes.json();
    assert.equal(subBody.success, true);
    assert.ok(subBody.subscription.id);
    assert.equal(subBody.customer.email, 'member@roasters.example');

    // Exact replay returns the same subscription without duplicating
    const replayRes = await fetch(`${info.url}/api/storefront/subscriptions`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'sub-idem-001',
      },
      body: JSON.stringify({
        planId: activePlan.id,
        email: 'member@roasters.example',
      }),
    });
    assert.equal(replayRes.status, 201);
    const replayBody = await replayRes.json();
    assert.equal(replayBody.idempotentReplay, true);
    assert.equal(replayBody.subscription.id, subBody.subscription.id);

    // Conflicting Idempotency-Key payload returns 409
    const conflictRes = await fetch(`${info.url}/api/storefront/subscriptions`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Idempotency-Key': 'sub-idem-001',
      },
      body: JSON.stringify({
        planId: activePlan.id,
        email: 'different@roasters.example',
      }),
    });
    assert.equal(conflictRes.status, 409);

    // Unknown plan returns 404
    const missingPlan = await fetch(`${info.url}/api/storefront/subscriptions`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ planId: 'plan_missing', email: 'x@roasters.example' }),
    });
    assert.equal(missingPlan.status, 404);

    // Subscription welcome email captured automatically
    const emailStatus = await fetch(`${info.url}/api/server/email`, { headers: adminHeaders }).then(
      (r) => r.json(),
    );
    assert.ok(
      emailStatus.recentDeliveries.some(
        (d) => d.template === 'subscription_welcome' && d.toEmail === 'member@roasters.example',
      ),
    );

    // 4b. Public Gift Card balance lookup (constant-time, privacy-safe, 404 on unknown)
    const issuedGc = await fetch(`${info.url}/api/commerce/gift-cards`, {
      method: 'POST',
      headers: { ...adminHeaders, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        initialBalance: '75.00',
        currency: 'USD',
        recipientEmail: 'secret-owner@roasters.example',
      }),
    }).then((r) => r.json());
    const gcCode = issuedGc.giftCard?.code || issuedGc.code;
    assert.ok(gcCode);

    const gcCheck = await fetch(`${info.url}/api/storefront/gift-cards/balance`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: gcCode.toLowerCase() }),
    });
    assert.equal(gcCheck.status, 200);
    const gcBody = await gcCheck.json();
    assert.equal(gcBody.giftCard.currentBalance, '75.00');
    assert.equal(gcBody.giftCard.currency, 'USD');
    assert.equal(gcBody.giftCard.recipientEmail, undefined);

    const gcMiss = await fetch(`${info.url}/api/storefront/gift-cards/balance`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: 'NONEXISTENT-CODE-999' }),
    });
    assert.equal(gcMiss.status, 404);

    // 5. Printable Packing Slip enforces auth and escapes HTML safely
    const unauthSlip = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(order.id)}/packing-slip`,
    );
    assert.equal(unauthSlip.status, 401);

    const slipRes = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(order.id)}/packing-slip`,
      { headers: adminHeaders },
    );
    assert.equal(slipRes.status, 200);
    assert.match(slipRes.headers.get('content-type') || '', /text\/html/);
    assert.match(slipRes.headers.get('content-security-policy') || '', /script-src 'nonce-/);
    const slipHtml = await slipRes.text();
    assert.match(slipHtml, /PACKING SLIP/);
    assert.match(slipHtml, /Roasters &lt;Club&gt; &amp; Co/);
    assert.match(slipHtml, /Pour-Over &lt;Kettle&gt;/);
    assert.match(slipHtml, /KET-01/);
    assert.match(slipHtml, /Linus Packer/);
    assert.match(slipHtml, /Print Packing Slip/);

    // Dashboard exposes Packing Slip & API Docs buttons
    const dashHtml = await fetch(`${info.url}/`).then((r) => r.text());
    assert.match(dashHtml, /Packing Slip/);
    assert.match(dashHtml, /id="sf-docs-btn"/);
  } finally {
    await server.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('iCommerce Server powers Back-in-Stock restock alerts, /pay/:slug payment links, and CSV-synced /shop category filters', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-growth-'));
  const adminToken = 'ss_srv_growth_suite_token_909';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    stateDir: tmpDir,
    dbPath: path.join(tmpDir, 'store.db'),
    serverName: 'Kyoto Tea Studio',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // Enable SQLite capture email provider so back-in-stock notifications are captured deterministically
    await fetch(`${info.url}/api/server/email`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({ provider: 'capture', fromEmail: 'shop@kyototea.example' }),
    });

    // 1. Shopify CSV import populates product categories (`Type` column) + stock
    const shopifyCsv = [
      'Handle,Title,Body (HTML),Type,Variant SKU,Variant Price,Variant Inventory Qty,Status',
      'uji-matcha,Uji Ceremonial Matcha,First harvest,Matcha,UJI-30,38.00,15,active',
      'chawan-bowl,Handcrafted Chawan,Stoneware bowl,Ceramics,CHW-01,64.00,0,active',
    ].join('\n');
    const importRes = await fetch(`${info.url}/api/commerce/import/csv`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ entity: 'products', csv: shopifyCsv, apply: true }),
    });
    assert.equal(importRes.status, 201);
    const importData = await importRes.json();
    assert.equal(importData.applied, true);
    assert.equal(importData.summary.created, 2);

    // 2. Storefront catalog exposes sorted categories list and filters cleanly by ?category=
    const allCatalog = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.deepEqual(allCatalog.categories, ['Ceramics', 'Matcha']);
    assert.equal(allCatalog.products.length, 2);

    const teaOnly = await fetch(`${info.url}/api/storefront/products?category=matcha`).then((r) =>
      r.json(),
    );
    assert.equal(teaOnly.products.length, 1);
    assert.equal(teaOnly.products[0].sku, 'UJI-30');
    assert.equal(teaOnly.products[0].category, 'Matcha');
    assert.deepEqual(teaOnly.categories, ['Ceramics', 'Matcha']);

    // Operator can also update a SKU category directly via PUT /api/commerce/products/:sku/category
    const recatRes = await fetch(`${info.url}/api/commerce/products/CHW-01/category`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({ category: 'Teaware' }),
    });
    assert.equal(recatRes.status, 200);
    const updatedCats = await fetch(`${info.url}/api/storefront/products`).then((r) => r.json());
    assert.deepEqual(updatedCats.categories, ['Matcha', 'Teaware']);

    // 3. Back-in-Stock Alert signup on sold-out CHW-01 -> positive inventory adjust dispatches email once
    const subAlert = await fetch(`${info.url}/api/storefront/stock-alerts`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ sku: 'CHW-01', email: 'collector@kyototea.example' }),
    });
    assert.equal(subAlert.status, 201);
    const subAlertJson = await subAlert.json();
    assert.equal(subAlertJson.alert.status, 'waiting');

    const alertsCliBefore = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'stock-alerts',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(alertsCliBefore.waitingCount, 1);

    // Restock CHW-01 by +5 -> automatically dispatches back_in_stock email
    const restockRes = await fetch(`${info.url}/api/commerce/inventory/CHW-01/adjust`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ delta: 5, reason: 'Kiln firing batch #4' }),
    });
    assert.equal(restockRes.status, 200);
    const restockJson = await restockRes.json();
    assert.equal(restockJson.stockAlerts?.notifiedCount, 1);

    // Second positive adjust sends 0 duplicate notifications
    const restockAgain = await fetch(`${info.url}/api/commerce/inventory/CHW-01/adjust`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ delta: 3, reason: 'Batch #5' }),
    }).then((r) => r.json());
    assert.equal(restockAgain.stockAlerts?.notifiedCount, 0);

    const emailStatus = await fetch(`${info.url}/api/server/email`, { headers: adminHeaders }).then(
      (r) => r.json(),
    );
    const restockEmails = emailStatus.recentDeliveries.filter(
      (d) => d.template === 'back_in_stock' && d.toEmail === 'collector@kyototea.example',
    );
    assert.equal(restockEmails.length, 1);

    // 4. Shareable Payment Link lifecycle via CLI + /pay/:slug redirect + checkout conversion tracking
    const createdLink = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'pay-links',
          'create',
          '--title',
          'Kyoto Matcha Bundle',
          '--slug',
          'kyoto-bundle',
          '--sku',
          'UJI-30:2',
          '--max-uses',
          '1',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(createdLink.success, true);
    assert.equal(createdLink.paymentLink.slug, 'kyoto-bundle');
    assert.ok(createdLink.url.endsWith('/pay/kyoto-bundle'));

    // Public GET /pay/kyoto-bundle returns 302 -> /shop?payLink=kyoto-bundle & increments viewsCount
    const redirRes = await fetch(`${info.url}/pay/kyoto-bundle`, { redirect: 'manual' });
    assert.equal(redirRes.status, 302);
    assert.equal(redirRes.headers.get('location'), '/shop?payLink=kyoto-bundle');

    // Public GET /api/storefront/payment-links/kyoto-bundle resolves live catalog price & stock
    const linkData = await fetch(`${info.url}/api/storefront/payment-links/kyoto-bundle`).then(
      (r) => r.json(),
    );
    assert.equal(linkData.paymentLink.title, 'Kyoto Matcha Bundle');
    assert.equal(linkData.paymentLink.items.length, 1);
    assert.equal(linkData.paymentLink.items[0].sku, 'UJI-30');
    assert.equal(linkData.paymentLink.items[0].quantity, 2);
    assert.equal(linkData.paymentLink.items[0].unitPrice, '38.00');

    // Checkout with paymentLinkSlug increments usesCount -> exhausts maxUses=1
    const checkoutRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'pl-checkout-01' },
      body: JSON.stringify({
        email: 'vip@kyototea.example',
        firstName: 'Kenji',
        lastName: 'Sato',
        shippingAddress: '123 Tea St, Kyoto',
        paymentLinkSlug: 'kyoto-bundle',
        items: [{ sku: 'UJI-30', quantity: 2 }],
      }),
    });
    assert.equal(checkoutRes.status, 201);

    const linksList = await fetch(`${info.url}/api/server/payment-links`, {
      headers: adminHeaders,
    }).then((r) => r.json());
    const tracked = linksList.paymentLinks.find((l) => l.slug === 'kyoto-bundle');
    assert.equal(tracked.viewsCount, 1);
    assert.equal(tracked.usesCount, 1);

    // Once maxUses (1) is reached, GET /pay/kyoto-bundle returns 404
    const exhaustedRes = await fetch(`${info.url}/pay/kyoto-bundle`, { redirect: 'manual' });
    assert.equal(exhaustedRes.status, 404);

    // 5. OpenAPI 3.1, Agent Discovery, /shop HTML, and /dashboard HTML expose all new surfaces
    const [openapi, manifest, shopHtml, dashHtml] = await Promise.all([
      fetch(`${info.url}/api/storefront/openapi.json`).then((r) => r.json()),
      fetch(`${info.url}/.well-known/agent-commerce.json`).then((r) => r.json()),
      fetch(`${info.url}/shop`).then((r) => r.text()),
      fetch(`${info.url}/`).then((r) => r.text()),
    ]);
    assert.ok(openapi.paths['/api/storefront/stock-alerts']);
    assert.ok(openapi.paths['/api/storefront/payment-links/{slug}']);
    assert.ok(
      openapi.paths['/api/storefront/products'].get.parameters.some((p) => p.name === 'category'),
    );
    assert.ok(manifest.endpoints.stockAlerts.endsWith('/api/storefront/stock-alerts'));
    assert.ok(manifest.endpoints.paymentLink.endsWith('/pay/{slug}'));
    assert.equal(manifest.capabilities.backInStockAlerts, true);
    assert.equal(manifest.capabilities.shareablePaymentLinks, true);
    assert.match(shopHtml, /id="category-pills"/);
    assert.match(shopHtml, /\/api\/storefront\/stock-alerts/);
    assert.match(shopHtml, /\/api\/storefront\/payment-links\//);
    assert.match(dashHtml, /id="pl-create-btn"/);
    assert.match(dashHtml, /id="qp-cat"/);
  } finally {
    await server.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('Global Regional Launchpad configures all 12 world regions via setup --region, API/CLI, 18 languages, and tax-inclusive checkout', async () => {
  const setupDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-region-setup-'));
  const srvDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-region-srv-'));
  const adminToken = 'ss_srv_global_region_token_777';

  // 1. One-command `stateset-server setup --region dach` configures EUR, de-DE, tax-inclusive 19% MwSt, DACH tax & shipping zones
  const setupOut = JSON.parse(
    (
      await execFileAsync(process.execPath, [
        SERVER_BIN,
        'setup',
        '--region',
        'dach',
        '--name',
        'Berliner Kaffeerösterei',
        '--state-dir',
        setupDir,
        '--json',
      ])
    ).stdout,
  );
  assert.equal(setupOut.success, true);
  assert.equal(setupOut.region.id, 'dach');
  assert.equal(setupOut.storefront.currency, 'EUR');
  assert.equal(setupOut.storefront.locale, 'de-DE');
  assert.equal(setupOut.storefront.pricesIncludeTax, true);
  assert.equal(setupOut.region.taxRulesCount, 3);
  assert.equal(setupOut.region.shippingZonesCount, 3);

  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    stateDir: srvDir,
    dbPath: path.join(srvDir, 'store.db'),
    serverName: 'Global Demo Store',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 2. CLI `stateset-server regions ls` returns all 12 global regional launchpad packs
    const listOut = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'regions',
          'ls',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(listOut.total, 12);

    // 3. Apply DACH region live via CLI `stateset-server regions apply dach`
    const applyDach = JSON.parse(
      (
        await execFileAsync(process.execPath, [
          SERVER_BIN,
          'regions',
          'apply',
          'dach',
          '--server',
          info.url,
          '--token',
          adminToken,
          '--json',
        ])
      ).stdout,
    );
    assert.equal(applyDach.success, true);
    assert.equal(applyDach.storefront.currency, 'EUR');
    assert.equal(applyDach.storefront.pricesIncludeTax, true);

    // Create €119.00 product and verify tax-inclusive BigInt quote + checkout for DE (19% MwSt = €19.00 included, total €119.00 with free shipping >= €75)
    await fetch(`${info.url}/api/commerce/products`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        name: 'Espressomühle',
        sku: 'MUEHLE-01',
        price: '119.00',
        initialQuantity: 10,
        activate: true,
      }),
    });

    const quoteRes = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'MUEHLE-01', quantity: 1 }],
        shippingCountry: 'DE',
      }),
    }).then((r) => r.json());
    assert.equal(quoteRes.quote.currency, 'EUR');
    assert.equal(quoteRes.quote.pricesIncludeTax, true);
    assert.equal(quoteRes.quote.taxAmount, '19.00');
    assert.equal(quoteRes.quote.shippingAmount, '0.00');
    assert.equal(quoteRes.quote.total, '119.00');

    // 4. Verify 18-language storefront rendering across newly added Asian/European/African languages (ko, hi, id, th, vi, zh-tw, sw)
    const [koHtml, hiHtml, twHtml, swHtml, dashHtml] = await Promise.all([
      fetch(`${info.url}/shop?lang=ko`).then((r) => r.text()),
      fetch(`${info.url}/shop?lang=hi`).then((r) => r.text()),
      fetch(`${info.url}/shop?lang=zh-TW`).then((r) => r.text()),
      fetch(`${info.url}/shop?lang=sw`).then((r) => r.text()),
      fetch(`${info.url}/`).then((r) => r.text()),
    ]);
    assert.match(koHtml, /lang="ko"/);
    assert.match(koHtml, /장바구니/);
    assert.match(hiHtml, /lang="hi"/);
    assert.match(hiHtml, /चेकआउट/);
    assert.match(twHtml, /lang="zh-tw"/);
    assert.match(twHtml, /購物袋/);
    assert.match(swHtml, /lang="sw"/);
    assert.match(swHtml, /Kikapu/);
    assert.match(dashHtml, /id="reg-region-select"/);
    assert.match(dashHtml, /id="sf-tax-incl"/);

    // 5. Switch region live to Japan (0-decimal JPY, 10% tax-inclusive) and verify config updates
    const applyJp = await fetch(`${info.url}/api/server/regions/apply`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ region: 'japan' }),
    }).then((r) => r.json());
    assert.equal(applyJp.success, true);
    assert.equal(applyJp.storefront.currency, 'JPY');
    assert.equal(applyJp.storefront.locale, 'ja-JP');
    assert.equal(applyJp.storefront.pricesIncludeTax, true);
  } finally {
    await server.close();
    fs.rmSync(setupDir, { recursive: true, force: true });
    fs.rmSync(srvDir, { recursive: true, force: true });
  }
});

test('Zero-SaaS local payment rails (SEPA QR, COD cap, Pix, UPI) & regional compliance (EU Reverse Charge, ZATCA QR, India GST, UBL 2.1 E-Invoice) work end-to-end', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-waveb-'));
  const adminToken = 'ss_srv_waveb_compliance_token_888';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    stateDir: tmpDir,
    dbPath: path.join(tmpDir, 'store.db'),
    serverName: 'Global Commerce GmbH',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. DACH setup with SEPA GiroCode QR, COD (capped at €50), Net Invoice, and EU B2B Reverse Charge
    await fetch(`${info.url}/api/server/regions/apply`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ region: 'dach' }),
    });
    await fetch(`${info.url}/api/server/storefront`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({
        paymentMode: 'sepa_qr',
        paymentMethods: ['sepa_qr', 'net_invoice', 'cod'],
        codMaxAmount: '50.00',
        invoiceTermsDays: 30,
        bankPaymentConfig: {
          sepaIban: 'DE89370400440532013000',
          sepaBic: 'COBADEFFXXX',
          pixKey: 'vendas@global.com.br',
          upiVpa: 'store@okaxis',
        },
        compliance: {
          sellerCountry: 'DE',
          taxIdNumber: 'DE123456789',
          taxIdLabel: 'USt-IdNr.',
          impressumUrl: 'https://global.example/impressum',
          enableEuReverseCharge: true,
          collectBuyerTaxId: true,
        },
      }),
    });

    await fetch(`${info.url}/api/commerce/products`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({
        name: 'Industrial Grinder',
        sku: 'GRIND-100',
        price: '119.00',
        initialQuantity: 20,
        activate: true,
      }),
    });

    // EU cross-border B2B quote (DE seller -> FR buyer with valid FR VAT ID) zeroes VAT via Reverse Charge
    const rcQuote = await fetch(`${info.url}/api/storefront/quote`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        items: [{ sku: 'GRIND-100', quantity: 1 }],
        shippingCountry: 'FR',
        buyerTaxId: 'FR40303265045',
      }),
    }).then((r) => r.json());
    assert.equal(rcQuote.quote.taxRateBps, 0);
    assert.equal(rcQuote.quote.taxAmount, '0.00');
    assert.equal(rcQuote.quote.reverseChargeApplied, true);

    // COD over €50.00 cap is rejected cleanly with 400
    const codOverCap = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        email: 'buyer@berlin.de',
        firstName: 'Lukas',
        lastName: 'Weber',
        shippingCountry: 'DE',
        paymentMethod: 'cod',
        items: [{ sku: 'GRIND-100', quantity: 1 }],
      }),
    });
    assert.equal(codOverCap.status, 400);

    // SEPA GiroCode QR checkout succeeds and returns valid EPC069-12 QR payload
    const sepaRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'wb-sepa-01' },
      body: JSON.stringify({
        email: 'b2b@paris.fr',
        firstName: 'Claire',
        lastName: 'Moreau',
        shippingCountry: 'FR',
        buyerTaxId: 'FR40303265045',
        paymentMethod: 'sepa_qr',
        items: [{ sku: 'GRIND-100', quantity: 1 }],
      }),
    });
    assert.equal(sepaRes.status, 201);
    const sepaJson = await sepaRes.json();
    assert.equal(sepaJson.payment.provider, 'sepa_qr');
    assert.match(sepaJson.payment.qrPayload, /^BCD\n002\n1\nSCT\nCOBADEFFXXX/);
    assert.equal(sepaJson.compliance.reverseChargeApplied, true);
    assert.equal(sepaJson.compliance.sellerTaxId, 'DE123456789');

    // EN 16931 / UBL 2.1 / XRechnung E-Invoice XML endpoint enforces auth and returns valid XML
    const unauthXml = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(sepaJson.order.id)}/e-invoice`,
    );
    assert.equal(unauthXml.status, 401);

    const xmlRes = await fetch(
      `${info.url}/api/commerce/orders/${encodeURIComponent(sepaJson.order.id)}/e-invoice?buyerTaxId=FR40303265045`,
      { headers: adminHeaders },
    );
    assert.equal(xmlRes.status, 200);
    assert.match(xmlRes.headers.get('content-type') || '', /application\/xml/);
    const xmlText = await xmlRes.text();
    assert.match(xmlText, /xrechnung_3\.0/);
    assert.match(xmlText, /DE123456789/);
    assert.match(xmlText, /FR40303265045/);

    // 2. India UPI QR + intra-state CGST/SGST breakdown
    await fetch(`${info.url}/api/server/regions/apply`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ region: 'india' }),
    });
    await fetch(`${info.url}/api/server/storefront`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({
        paymentMode: 'upi_qr',
        paymentMethods: ['upi_qr', 'cod'],
        compliance: {
          sellerCountry: 'IN',
          sellerState: 'KA',
          taxIdNumber: '29ABCDE1234F1Z5',
          taxIdLabel: 'GSTIN',
        },
      }),
    });
    const upiCheckout = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'wb-upi-01' },
      body: JSON.stringify({
        email: 'aarav@bengaluru.in',
        firstName: 'Aarav',
        lastName: 'Sharma',
        shippingCountry: 'IN',
        shippingRegion: 'KA',
        paymentMethod: 'upi_qr',
        items: [{ sku: 'GRIND-100', quantity: 1 }],
      }),
    }).then((r) => r.json());
    assert.equal(upiCheckout.payment.provider, 'upi_qr');
    assert.match(upiCheckout.payment.qrPayload, /^upi:\/\/pay\?pa=store%40okaxis/);
    assert.equal(upiCheckout.compliance.indiaGstBreakdown.mode, 'intra_state');

    // 3. Saudi Arabia ZATCA Phase 1 TLV QR on checkout & printable HTML receipt
    await fetch(`${info.url}/api/server/regions/apply`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ region: 'mena' }),
    });
    await fetch(`${info.url}/api/server/storefront`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({
        paymentMode: 'cod',
        paymentMethods: ['cod'],
        codMaxAmount: null,
        compliance: {
          sellerCountry: 'SA',
          taxIdNumber: '310122393500003',
          taxIdLabel: 'VAT Number',
          enableZatcaQr: true,
        },
      }),
    });
    const saCheckout = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'wb-sa-01' },
      body: JSON.stringify({
        email: 'noura@riyadh.sa',
        firstName: 'Noura',
        lastName: 'Al-Saud',
        shippingCountry: 'SA',
        paymentMethod: 'cod',
        items: [{ sku: 'GRIND-100', quantity: 1 }],
      }),
    }).then((r) => r.json());
    assert.equal(saCheckout.payment.provider, 'cod');
    assert.ok(saCheckout.compliance.zatcaQrBase64);

    const saReceiptHtml = await fetch(`${info.url}${saCheckout.receiptUrl}`).then((r) => r.text());
    assert.match(saReceiptHtml, /310122393500003/);
    assert.match(saReceiptHtml, /ZATCA Phase 1 TLV QR/);

    // Verify /shop & /dashboard expose multi-method payment & E-Invoice XML controls
    const [shopHtml, dashHtml] = await Promise.all([
      fetch(`${info.url}/shop`).then((r) => r.text()),
      fetch(`${info.url}/`).then((r) => r.text()),
    ]);
    assert.match(shopHtml, /id="payment-method-select"/);
    assert.match(shopHtml, /id="buyer-tax-id-input"/);
    assert.match(dashHtml, /E-Invoice XML/);
  } finally {
    await server.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('Multi-currency BigInt FX display, WhatsApp/LINE messaging commerce, WooCommerce CSV import, and Paystack/Razorpay webhook reconciliation work end-to-end', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-wavec-'));
  const adminToken = 'ss_srv_wavec_global_token_555';
  const server = await createIcommerceServer({
    host: '127.0.0.1',
    port: 0,
    stateDir: tmpDir,
    dbPath: path.join(tmpDir, 'store.db'),
    serverName: 'Omnichannel World Market',
    seedDemo: false,
    allowApply: true,
    enableMcp: false,
    useLlm: false,
    bootstrapPrincipals: [{ name: 'Admin', role: 'admin', token: adminToken }],
  });

  try {
    const info = await server.start();
    const adminHeaders = {
      Authorization: `Bearer ${adminToken}`,
      'Content-Type': 'application/json',
    };

    // 1. Configure Multi-Currency FX Display + WhatsApp/LINE/Telegram Messaging Commerce + Phone-First Checkout
    await fetch(`${info.url}/api/server/storefront`, {
      method: 'PUT',
      headers: adminHeaders,
      body: JSON.stringify({
        currency: 'USD',
        displayCurrencies: { EUR: '0.92', JPY: '150', INR: '84.00' },
        messaging: {
          whatsappNumber: '+55 11 99999-8888',
          lineId: '@worldmarket',
          telegramHandle: '@worldmarketbot',
          phoneFirstCheckout: true,
        },
      }),
    });

    // 2. Import catalog directly from WooCommerce CSV (with European comma decimals!)
    const wooCsv = [
      'SKU,Name,Regular price,Stock,Categories,Published',
      'WOO-TEA,Oolong Reserve,"19,99",25,"Tea > Oolong",1',
    ].join('\n');
    const imp = await fetch(`${info.url}/api/commerce/import/csv`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ entity: 'products', csv: wooCsv, apply: true }),
    }).then((r) => r.json());
    assert.equal(imp.format, 'woocommerce');
    assert.equal(imp.summary.created, 1);

    // 3. Query /api/storefront/products?currency=JPY and verify pure-BigInt 0-decimal FX conversion (19.99 * 150 = 2998.5 -> 2999 JPY)
    const jpyCatalog = await fetch(`${info.url}/api/storefront/products?currency=JPY`).then((r) =>
      r.json(),
    );
    assert.equal(jpyCatalog.currency, 'USD');
    assert.equal(jpyCatalog.displayCurrency, 'JPY');
    assert.equal(jpyCatalog.products[0].price, '19.99');
    assert.equal(jpyCatalog.products[0].displayPrice, '2999');
    assert.equal(jpyCatalog.products[0].category, 'Tea');

    // 4. Register Paystack (HMAC-SHA512) & Razorpay (HMAC-SHA256) inbound webhooks with --reconcile
    await fetch(`${info.url}/api/server/webhooks`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ source: 'paystack', secret: 'ps_live_sec', reconcile: true }),
    });
    await fetch(`${info.url}/api/server/webhooks`, {
      method: 'POST',
      headers: adminHeaders,
      body: JSON.stringify({ source: 'razorpay', secret: 'rzp_live_sec', reconcile: true }),
    });

    // Create a checkout order via storefront
    const orderRes = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'wc-ord-1' },
      body: JSON.stringify({
        email: 'lagos@africa.example',
        firstName: 'Chidi',
        lastName: 'Okafor',
        phone: '+2348012345678',
        shippingAddress: 'Near Victoria Island Roundabout',
        items: [{ sku: 'WOO-TEA', quantity: 1 }],
      }),
    }).then((r) => r.json());
    assert.equal(orderRes.success, true);

    // Send signed Paystack charge.success webhook -> reconciles payment in SQLite
    const psRaw = JSON.stringify({
      id: 'evt_ps_001',
      event: 'charge.success',
      data: {
        id: 'ps_tx_1',
        amount: 1999,
        currency: 'USD',
        channel: 'mobile_money',
        metadata: { order_id: orderRes.order.id },
      },
    });
    const psSig = crypto.createHmac('sha512', 'ps_live_sec').update(psRaw).digest('hex');
    const psWh = await fetch(`${info.url}/api/webhooks/paystack`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'x-paystack-signature': psSig },
      body: psRaw,
    });
    assert.equal(psWh.status, 200);
    const psWhJson = await psWh.json();
    assert.equal(psWhJson.reconciliation.status, 'reconciled');
    assert.equal(psWhJson.reconciliation.amount, '19.99');

    // Send signed Razorpay payment.captured webhook on a second order
    const orderRes2 = await fetch(`${info.url}/api/storefront/checkout`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'wc-ord-2' },
      body: JSON.stringify({
        email: 'mumbai@india.example',
        firstName: 'Priya',
        lastName: 'Nair',
        items: [{ sku: 'WOO-TEA', quantity: 2 }],
      }),
    }).then((r) => r.json());
    const rzpRaw = JSON.stringify({
      id: 'evt_rzp_002',
      event: 'payment.captured',
      payload: {
        payment: {
          entity: {
            id: 'pay_rzp_002',
            amount: 3998,
            currency: 'USD',
            method: 'upi',
            notes: { order_id: orderRes2.order.id },
          },
        },
      },
    });
    const rzpSig = crypto.createHmac('sha256', 'rzp_live_sec').update(rzpRaw).digest('hex');
    const rzpWh = await fetch(`${info.url}/api/webhooks/razorpay`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'x-razorpay-signature': rzpSig },
      body: rzpRaw,
    });
    assert.equal(rzpWh.status, 200);
    const rzpWhJson = await rzpWh.json();
    assert.equal(rzpWhJson.reconciliation.status, 'reconciled');
    assert.equal(rzpWhJson.reconciliation.amount, '39.98');

    // 5. Verify /shop HTML, /api/storefront/config, OpenAPI 3.1, and Agent Discovery expose FX + Messaging + Adapters
    const [cfg, manifest, openapi, shopHtml] = await Promise.all([
      fetch(`${info.url}/api/storefront/config`).then((r) => r.json()),
      fetch(`${info.url}/.well-known/agent-commerce.json`).then((r) => r.json()),
      fetch(`${info.url}/api/storefront/openapi.json`).then((r) => r.json()),
      fetch(`${info.url}/shop`).then((r) => r.text()),
    ]);
    assert.equal(cfg.regionalPaymentAdapters.length, 10);
    assert.equal(cfg.messaging.whatsappNumber, '5511999998888');
    assert.equal(manifest.capabilities.multiCurrencyDisplay, true);
    assert.equal(manifest.capabilities.messagingCommerce, true);
    assert.ok(
      openapi.paths['/api/storefront/products'].get.parameters.some((p) => p.name === 'currency'),
    );
    assert.match(shopHtml, /id="currency-select"/);
    assert.match(shopHtml, /id="whatsapp-order-btn"/);
    assert.match(shopHtml, /id="phone-input"/);
  } finally {
    await server.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
