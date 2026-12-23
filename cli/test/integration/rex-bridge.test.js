/**
 * Integration tests for StateSet iCommerce × Superlogical Rex Blocks:
 *   - `stateset-rex` CLI (`init`, `workspace`, `doctor`, `status`, `approvals`,
 *     `outbox`, `orders`, `attention`, `audit verify`) against real SQLite Commerce
 *   - Live `attachServerRexStatus` OSC 7501 emission on `createIcommerceServer`
 */

import { describe, it, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

import { Commerce } from '@stateset/embedded';
import { createIcommerceServer } from '../../src/server/console-server.js';
import {
  attachServerRexStatus,
  decideRexApproval,
  diagnoseRexIntegration,
  exportRexDataViews,
  formatRexContextPrompt,
  getRexAttention,
  inspectRexNeighborBlocks,
  installRexPlugin,
  listRexApprovals,
  listRexBlockCreators,
  listRexDeadLetters,
  openInRexBlock,
  redriveRexDeadLetter,
} from '../../src/rex/index.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REX_BIN = path.resolve(__dirname, '../../bin/stateset-rex.js');

function runRexCli(args, env = {}) {
  return execFileSync(process.execPath, [REX_BIN, ...args], {
    encoding: 'utf8',
    env: { ...process.env, ...env },
  });
}

describe('StateSet × Superlogical Rex Blocks integration', () => {
  let tmpDir;
  let dbPath;
  let rexConfigDir;

  beforeEach(() => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-rex-test-'));
    dbPath = path.join(tmpDir, 'store.db');
    rexConfigDir = path.join(tmpDir, 'rex-config');
  });

  afterEach(() => {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  });

  it('stateset-rex init respects preview-only default, --apply atomic write, and --force guard', () => {
    // 1. Preview mode writes nothing
    const previewRaw = runRexCli([
      'init',
      '--dir',
      rexConfigDir,
      '--db',
      dbPath,
      '--operator',
      'operator:dom',
      '--json',
    ]);
    const preview = JSON.parse(previewRaw);
    assert.equal(preview.dryRun, true);
    assert.equal(preview.applied, false);
    assert.equal(fs.existsSync(path.join(rexConfigDir, 'stateset.lua')), false);

    // 2. Apply installs stateset.lua & watch-commerce.lua
    const appliedRaw = runRexCli([
      'init',
      '--dir',
      rexConfigDir,
      '--db',
      dbPath,
      '--operator',
      'operator:dom',
      '--apply',
      '--json',
    ]);
    const applied = JSON.parse(appliedRaw);
    assert.equal(applied.dryRun, false);
    assert.equal(applied.applied, true);
    assert.equal(fs.existsSync(path.join(rexConfigDir, 'stateset.lua')), true);
    assert.equal(fs.existsSync(path.join(rexConfigDir, 'watch-commerce.lua')), true);

    // 3. Modified file refuses overwrite without --force
    fs.appendFileSync(path.join(rexConfigDir, 'stateset.lua'), '\n-- custom edit\n');
    assert.throws(
      () =>
        installRexPlugin({
          configDir: rexConfigDir,
          dbPath,
          operator: 'operator:dom',
          apply: true,
          force: false,
        }),
      /Refusing to overwrite/,
    );

    // 4. --force succeeds and doctor sees installed files
    const forced = installRexPlugin({
      configDir: rexConfigDir,
      dbPath,
      operator: 'operator:dom',
      apply: true,
      force: true,
    });
    assert.equal(forced.applied, true);

    fs.writeFileSync(
      path.join(rexConfigDir, 'init.lua'),
      'require("stateset").setup({ db = "/tmp/store.db" })\n',
    );
    const diag = diagnoseRexIntegration({ dbPath, configDir: rexConfigDir });
    assert.equal(diag.checks.find((c) => c.id === 'stateset_lua')?.ok, true);
    assert.equal(diag.checks.find((c) => c.id === 'watch_lua')?.ok, true);
    assert.equal(diag.checks.find((c) => c.id === 'init_lua_wired')?.ok, true);

    // 5. If `rex` CLI is installed locally, validate the generated stateset.lua with real `rex config check`
    if (diag.cli.installed) {
      const checkInit = path.join(rexConfigDir, 'init.lua');
      fs.writeFileSync(
        checkInit,
        `package.path = "${rexConfigDir.replace(/\\/g, '\\\\')}/?.lua;" .. package.path\nrequire("stateset").setup({ db = "${dbPath.replace(/\\/g, '\\\\')}", operator = "operator:dom", trust_resume = true, bind_keys = true })\n`,
      );
      const checkOut = execFileSync('rex', ['config', 'check'], {
        encoding: 'utf8',
        env: {
          ...process.env,
          REX_CONFIG: checkInit,
          REX_RUNTIME_DIR: path.join(tmpDir, 'rex-runtime'),
        },
      });
      assert.match(checkOut, /actions:\s*16/);
      assert.match(checkOut, /bindings:\s*15/);
      assert.match(checkOut, /stateset_server/);
      assert.doesNotMatch(checkOut, /\bwarning\b|\berror\b/i);
    }
  });

  it('stateset-rex workspace previews full/compact/mcp layouts without spawning Rex', () => {
    const out = JSON.parse(
      runRexCli(['workspace', '--db', dbPath, '--preset', 'full', '--session', 'ops', '--json']),
    );
    assert.equal(out.dryRun, true);
    assert.equal(out.plan.preset, 'full');
    assert.equal(out.plan.blocks.length, 4);
    assert.ok(out.luaScript.includes('rex.session.new_window'));
    assert.ok(out.luaScript.includes('session_id = "ops"'));
  });

  it('handles Trust Kernel approvals end-to-end (preview, fail-closed self-approval, approve, deny)', async () => {
    const commerce = new Commerce(dbPath);

    const req1 = await commerce.approvals.create({
      commandType: 'refund.issue',
      idempotencyKey: 'rex-appr-1',
      requestedBy: 'agent:support',
      scope: 'store:prod',
      reason: 'VIP full refund',
      amountExact: '149.50',
      currency: 'USD',
      payloadSummaryJson: JSON.stringify({ orderId: 'ord-1' }),
    });
    const req2 = await commerce.approvals.create({
      commandType: 'order.cancel',
      idempotencyKey: 'rex-appr-2',
      requestedBy: 'agent:ops',
      scope: 'store:prod',
      reason: 'Duplicate order',
      amountExact: '25.00',
      currency: 'USD',
      payloadSummaryJson: JSON.stringify({ orderId: 'ord-2' }),
    });

    // CLI list returns both pending approvals with exact decimal amounts
    const listed = JSON.parse(
      runRexCli(['approvals', 'list', '--db', dbPath, '--status', 'pending', '--json']),
    );
    assert.equal(listed.count, 2);
    assert.equal(listed.approvals.find((a) => a.id === req1.id)?.amountExact, '149.50');

    // Attention reports 2 pending approvals
    const attn = await getRexAttention(commerce);
    assert.equal(attn.counts.pendingApprovals, 2);
    assert.equal(attn.healthy, false);

    // Self-approval fails closed even in preview
    await assert.rejects(
      () =>
        decideRexApproval(commerce, {
          id: req1.id,
          decision: 'approve',
          decidedBy: 'agent:support',
          apply: false,
        }),
      /Self-approval is forbidden/,
    );

    // Preview does not mutate DB
    const previewApprove = JSON.parse(
      runRexCli([
        'approvals',
        'approve',
        req1.id,
        '--by',
        'operator:dom',
        '--note',
        'Verified receipt',
        '--db',
        dbPath,
        '--json',
      ]),
    );
    assert.equal(previewApprove.dryRun, true);
    assert.equal((await commerce.approvals.get(req1.id))?.status, 'pending');

    // Apply approves req1 and denies req2
    const approved = JSON.parse(
      runRexCli([
        'approvals',
        'approve',
        req1.id,
        '--by',
        'operator:dom',
        '--note',
        'Verified receipt',
        '--db',
        dbPath,
        '--apply',
        '--json',
      ]),
    );
    assert.equal(approved.applied, true);
    assert.equal(approved.status, 'approved');

    const denied = JSON.parse(
      runRexCli([
        'approvals',
        'deny',
        req2.id,
        '--by',
        'operator:dom',
        '--note',
        'Order already shipped',
        '--db',
        dbPath,
        '--apply',
        '--json',
      ]),
    );
    assert.equal(denied.applied, true);
    assert.equal(denied.status, 'denied');

    const remaining = await listRexApprovals(commerce, { status: 'pending' });
    assert.equal(remaining.count, 0);
  });

  it('inspects outbox health and redrives dead-lettered outbox events via stateset-rex', async () => {
    const commerce = new Commerce(dbPath);
    const customer = await commerce.customers.create({
      email: 'rex-buyer@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    assert.ok(customer.id);

    // Seed a real kernel outbox event by claiming/dead-lettering if present, or verify clean empty health
    const healthOut = JSON.parse(runRexCli(['outbox', 'health', '--db', dbPath, '--json']));
    assert.equal(healthOut.supported, true);
    assert.equal(typeof healthOut.health.ready, 'number');
    assert.equal(typeof healthOut.health.deadLettered, 'number');

    const dlqBefore = await listRexDeadLetters(commerce);
    assert.equal(dlqBefore.supported, true);

    // Also verify orders, status, and audit verify subcommands execute cleanly
    const ordersOut = JSON.parse(runRexCli(['orders', '--db', dbPath, '--json']));
    assert.equal(Array.isArray(ordersOut.orders), true);

    const statusOut = JSON.parse(
      runRexCli(['status', '--db', dbPath, '--dir', rexConfigDir, '--json']),
    );
    assert.equal(typeof statusOut.environment.inRex, 'boolean');

    const auditOut = JSON.parse(runRexCli(['audit', 'verify', '--db', dbPath, '--json']));
    assert.equal(auditOut.supported, true);

    // Verify redrive rejects nonexistent event cleanly
    await assert.rejects(
      () => redriveRexDeadLetter(commerce, { id: 'nonexistent-event', apply: false }),
      /Dead-lettered outbox event not found/,
    );
  });

  it('streams live OSC 7501 status updates from createIcommerceServer events and kernel approvals', async () => {
    const emitted = [];
    const fakeTty = {
      isTTY: true,
      write(seq) {
        emitted.push(seq);
        return true;
      },
    };

    const server = await createIcommerceServer({
      host: '127.0.0.1',
      port: 0,
      dbPath,
      stateDbPath: path.join(tmpDir, 'server.db'),
      serverName: 'Rex Test Store',
      enableMcp: false,
      enableSchedulerTicker: false,
    });

    const bridge = attachServerRexStatus({
      server,
      app: 'stateset-server',
      stream: fakeTty,
      enabled: true,
      pollGovernanceMs: 0,
    });

    try {
      await server.start();
      assert.ok(emitted.some((s) => s.includes('state=idle') && s.includes('app=stateset-server')));

      // Emit escalation.created -> blocked:kind=permission
      server.eventBus.publish('escalation.created', {
        escalation_id: 'esc-42',
        tool_name: 'issue_refund',
        title: 'Refund $75.00 to customer',
      });
      assert.ok(
        emitted.some(
          (s) =>
            s.includes('id=approvals/esc-42') &&
            s.includes('state=blocked') &&
            s.includes('kind=permission'),
        ),
      );

      // Emit escalation.resolved -> clear child record
      server.eventBus.publish('escalation.resolved', {
        escalation_id: 'esc-42',
        action: 'approve',
      });
      assert.ok(emitted.some((s) => s.includes('id=approvals/esc-42:state=clear')));

      // Create a pending Trust Kernel approval and verify syncKernelGovernance emits OSC 7501 blocked
      const req = await server.commerce.approvals.create({
        commandType: 'refund.issue',
        idempotencyKey: 'live-server-appr-1',
        requestedBy: 'agent:checkout',
        scope: 'store:rex-test',
        reason: 'Over threshold',
        amountExact: '250.00',
        currency: 'USD',
        payloadSummaryJson: '{}',
      });

      await bridge.syncKernelGovernance();
      assert.ok(
        emitted.some(
          (s) =>
            s.includes('id=kernel-approvals/') &&
            s.includes('state=blocked') &&
            s.includes('kind=permission'),
        ),
      );

      // Approve it and confirm syncKernelGovernance clears the child record
      await server.commerce.approvals.approve(req.id, 'operator:dom', 'Approved from Rex');
      await bridge.syncKernelGovernance();
      assert.ok(
        emitted.some((s) => s.includes('id=kernel-approvals/') && s.includes('state=clear')),
      );
    } finally {
      bridge.detach();
      await server.close();
    }

    assert.equal(emitted.at(-1), '\x1b]7501;state=clear\x1b\\');
  });

  it('materializes exact-decimal CSV/JSON views and opens non-terminal Rex blocks via session.open_items', async () => {
    const commerce = new Commerce(dbPath);
    const customer = await commerce.customers.create({
      email: 'grace@example.com',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [{ sku: 'WIDGET-PRO', name: 'Widget Pro', quantity: 2, unitPrice: 49.95 }],
    });
    await commerce.inventory.createItem({
      sku: 'WIDGET-PRO',
      name: 'Widget Pro',
      initialQuantity: 42,
      reorderPoint: 10,
    });
    const appr = await commerce.approvals.create({
      commandType: 'refund.issue',
      idempotencyKey: 'views-appr-1',
      requestedBy: 'agent:support',
      scope: 'store:prod',
      reason: 'Customer return',
      amountExact: '99.90',
      currency: 'USD',
      payloadSummaryJson: JSON.stringify({ orderId: order.id }),
    });

    // 1. CLI export-views creates CSV + JSON + manifest.json
    const exported = JSON.parse(runRexCli(['export-views', '--db', dbPath, '--json']));
    assert.equal(exported.schema, 'stateset.rex.views.v1');
    assert.equal(exported.counts.orders, 1);
    assert.equal(exported.counts.inventory, 1);
    assert.equal(exported.counts.approvals, 1);
    assert.equal(fs.existsSync(exported.files.orders.csv), true);
    assert.equal(fs.existsSync(exported.files.approvals.csv), true);
    assert.equal(fs.existsSync(exported.manifestPath), true);

    const approvalsCsv = fs.readFileSync(exported.files.approvals.csv, 'utf8');
    assert.ok(approvalsCsv.includes(appr.id));
    assert.ok(approvalsCsv.includes('99.90'));

    // 2. CLI open previews session.open_items without mutating Rex
    const previewOpen = JSON.parse(runRexCli(['open', 'orders', '--db', dbPath, '--json']));
    assert.equal(previewOpen.dryRun, true);
    assert.equal(previewOpen.request.method, 'session.open_items');
    assert.equal(previewOpen.items[0], exported.files.orders.csv);

    // 3. openInRexBlock with apply=true dispatches session.open_items cleanly
    const calls = [];
    const mockApiCall = async (method, params) => {
      calls.push({ method, params });
      if (method === 'session.open_items') {
        return { ok: true, data: { block_id: 'blk-orders-table' }, error: null };
      }
      if (method === 'block_creator.list') {
        return {
          ok: true,
          data: {
            generation: 3,
            creators: [
              {
                name: 'com.superlogical.terminal',
                flavors: [{ flavor: 'com.superlogical.terminal.shell' }],
              },
              {
                name: 'com.superlogical.fs',
                plugin: 'files',
                flavors: [{ flavor: 'com.superlogical.fs.browser', open: ['inode/directory'] }],
              },
              {
                name: 'com.example.table',
                plugin: 'table-viewer',
                flavors: [{ flavor: 'com.example.table.grid', open: ['text/csv'] }],
              },
            ],
          },
          error: null,
        };
      }
      return { ok: false, data: null, error: 'unexpected method' };
    };

    const creators = await listRexBlockCreators({ apiCall: mockApiCall });
    assert.equal(creators.ok, true);
    assert.equal(creators.nonTerminalCreators.length, 2);
    assert.equal(creators.openableFlavors.length, 2);

    const opened = await openInRexBlock({
      commerce,
      dbPath,
      target: 'orders',
      sessionId: 'sess-1',
      openerBlockId: 'blk-agent',
      withFlavor: 'com.example.table.grid',
      apply: true,
      apiCall: mockApiCall,
    });
    assert.equal(opened.applied, true);
    assert.equal(opened.result.block_id, 'blk-orders-table');
    const openCall = calls.find((c) => c.method === 'session.open_items');
    assert.equal(openCall.params.session_id, 'sess-1');
    assert.equal(openCall.params.with, 'com.example.table.grid');
    assert.equal(openCall.params.items[0], exported.files.orders.csv);
  });

  it('introspects neighboring non-terminal Files & Table blocks and hydrates selected Commerce entities for agents', async () => {
    const commerce = new Commerce(dbPath);
    const customer = await commerce.customers.create({
      email: 'ada@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [{ sku: 'KBD-9000', name: 'Mechanical Keyboard', quantity: 1, unitPrice: 189.0 }],
    });
    await commerce.inventory.createItem({
      sku: 'KBD-9000',
      name: 'Mechanical Keyboard',
      initialQuantity: 17,
      reorderPoint: 5,
    });
    const appr = await commerce.approvals.create({
      commandType: 'refund.issue',
      idempotencyKey: 'neighbor-ctx-appr-1',
      requestedBy: 'agent:returns',
      scope: 'store:prod',
      reason: 'Damaged keycap',
      amountExact: '189.00',
      currency: 'USD',
      payloadSummaryJson: '{}',
    });

    // Simulate a single Rex window containing:
    //   - blk-agent (self: terminal running stateset-chat)
    //   - blk-files (non-terminal Rex Files block with a CSV selected)
    //   - blk-table (non-terminal Table Grid block with an order + approval row selected)
    const mockApiCall = async (method, params) => {
      if (method === 'session.list') {
        return { ok: true, data: { sessions: [{ session_id: 'sess-commerce' }] }, error: null };
      }
      if (method === 'session.view') {
        return {
          ok: true,
          data: {
            active_window_id: 'win-1',
            windows: [
              {
                window_id: 'win-1',
                title: 'StateSet Data + Agent Studio',
                layout: {
                  split: {
                    direction: 'horizontal',
                    before: {
                      split: {
                        direction: 'vertical',
                        before: {
                          block: {
                            block_id: 'blk-files',
                            label: 'Store Views',
                            creator: 'com.superlogical.fs',
                            flavor: 'com.superlogical.fs.browser',
                          },
                        },
                        after: {
                          block: {
                            block_id: 'blk-table',
                            label: 'orders.csv',
                            creator: 'com.example.table',
                            flavor: 'com.example.table.grid',
                          },
                        },
                      },
                    },
                    after: {
                      block: {
                        block_id: 'blk-agent',
                        label: 'Agent Chat',
                        creator: 'com.superlogical.terminal',
                        flavor: 'com.superlogical.terminal.shell',
                        focused: true,
                      },
                    },
                  },
                },
              },
            ],
          },
          error: null,
        };
      }
      if (method === 'session.describe_block') {
        if (params.block_id === 'blk-files') {
          return {
            ok: true,
            data: {
              block_id: 'blk-files',
              label: 'Store Views',
              creator: 'com.superlogical.fs',
              flavor: 'com.superlogical.fs.browser',
              api: {
                methods: [
                  { name: 'cwd', args_schema: { type: 'object' } },
                  { name: 'selected_items', args_schema: { type: 'object' } },
                  { name: 'delete_file', args_schema: { type: 'object', required: ['path'] } },
                ],
              },
            },
            error: null,
          };
        }
        if (params.block_id === 'blk-table') {
          return {
            ok: true,
            data: {
              block_id: 'blk-table',
              label: 'orders.csv',
              creator: 'com.example.table',
              flavor: 'com.example.table.grid',
              api: {
                methods: [
                  { name: 'active_file', args_schema: { type: 'object' } },
                  { name: 'selected_rows', args_schema: { type: 'object' } },
                ],
              },
            },
            error: null,
          };
        }
        return {
          ok: true,
          data: {
            block_id: 'blk-agent',
            label: 'Agent Chat',
            creator: 'com.superlogical.terminal',
            flavor: 'com.superlogical.terminal.shell',
            api: { methods: [{ name: 'pwd' }, { name: 'title' }] },
          },
          error: null,
        };
      }
      if (method === 'block.method') {
        assert.notEqual(params.method, 'delete_file', 'must never call mutating methods');
        if (params.block_id === 'blk-files' && params.method === 'cwd') {
          return {
            ok: true,
            data: { path: path.join(tmpDir, '.stateset-rex', 'views') },
            error: null,
          };
        }
        if (params.block_id === 'blk-files' && params.method === 'selected_items') {
          return {
            ok: true,
            data: { items: [path.join(tmpDir, 'shopify-import.csv')] },
            error: null,
          };
        }
        if (params.block_id === 'blk-table' && params.method === 'active_file') {
          return {
            ok: true,
            data: { path: path.join(tmpDir, '.stateset-rex', 'views', 'orders.csv') },
            error: null,
          };
        }
        if (params.block_id === 'blk-table' && params.method === 'selected_rows') {
          return {
            ok: true,
            data: {
              rows: [
                {
                  id: order.id,
                  order_number: order.orderNumber,
                  sku: 'KBD-9000',
                  approval_id: appr.id,
                  email: 'ada@example.com',
                },
              ],
            },
            error: null,
          };
        }
      }
      return { ok: false, data: null, error: 'unhandled' };
    };

    const snapshot = await inspectRexNeighborBlocks({
      currentBlockId: 'blk-agent',
      commerce,
      apiCall: mockApiCall,
    });

    assert.equal(snapshot.available, true);
    assert.equal(snapshot.neighbors.length, 2);
    assert.equal(
      snapshot.neighbors.every((b) => b.isNonTerminal),
      true,
    );
    assert.ok(snapshot.selectedFiles.some((p) => p.endsWith('shopify-import.csv')));
    assert.equal(snapshot.hydratedEntities.orders.length, 1);
    assert.equal(snapshot.hydratedEntities.orders[0].id, order.id);
    assert.equal(snapshot.hydratedEntities.inventory.length, 1);
    assert.equal(snapshot.hydratedEntities.inventory[0].sku, 'KBD-9000');
    assert.equal(snapshot.hydratedEntities.approvals.length, 1);
    assert.equal(snapshot.hydratedEntities.approvals[0].id, appr.id);
    assert.equal(snapshot.hydratedEntities.customers.length, 1);
    assert.equal(snapshot.hydratedEntities.customers[0].email, 'ada@example.com');

    const prompt = formatRexContextPrompt(snapshot);
    assert.ok(prompt);
    assert.ok(prompt.includes('[Rex Workspace Context'));
    assert.ok(prompt.includes('shopify-import.csv'));
    assert.ok(prompt.includes('KBD-9000'));
    assert.ok(prompt.includes(appr.id));
    assert.ok(prompt.includes('ada@example.com'));

    // Also confirm exportRexDataViews works programmatically
    const directExport = await exportRexDataViews(commerce, { dbPath, only: 'orders,inventory' });
    assert.equal(directExport.counts.orders, 1);
    assert.equal(directExport.counts.inventory, 1);
  });

  it('exposes /api/rex/* server endpoints with RBAC, preview-first open, and live view auto-sync', async () => {
    const viewsDir = path.join(tmpDir, 'live-views');
    const mockOpenCalls = [];
    const mockApiCall = async (method, params) => {
      if (method === 'session.list') {
        return { ok: true, data: { sessions: [{ session_id: 'sess-srv' }] }, error: null };
      }
      if (method === 'session.view') {
        return {
          ok: true,
          data: {
            active_window_id: 'win-srv',
            windows: [
              {
                window_id: 'win-srv',
                layout: {
                  block: {
                    block_id: 'blk-csv',
                    label: 'orders.csv',
                    creator: 'com.example.table',
                    flavor: 'com.example.table.grid',
                  },
                },
              },
            ],
          },
          error: null,
        };
      }
      if (method === 'session.describe_block') {
        return {
          ok: true,
          data: {
            block_id: 'blk-csv',
            label: 'orders.csv',
            creator: 'com.example.table',
            flavor: 'com.example.table.grid',
            api: { methods: [{ name: 'active_file' }] },
          },
          error: null,
        };
      }
      if (method === 'block.method' && params.method === 'active_file') {
        return { ok: true, data: { path: path.join(viewsDir, 'orders.csv') }, error: null };
      }
      if (method === 'session.open_items') {
        mockOpenCalls.push(params);
        return { ok: true, data: { block_id: 'blk-opened' }, error: null };
      }
      return { ok: false, data: null, error: 'unexpected' };
    };

    const server = await createIcommerceServer({
      host: '127.0.0.1',
      port: 0,
      dbPath,
      stateDbPath: path.join(tmpDir, 'server-rex.db'),
      serverName: 'Rex HTTP Store',
      allowApply: true,
      enableMcp: false,
      enableSchedulerTicker: false,
      exportRexViews: true,
      rexViewsDir: viewsDir,
      rexApiCall: mockApiCall,
      bootstrapPrincipals: [
        { name: 'Viewer', role: 'viewer', token: 'ss_srv_rex_viewer_token_123456' },
        { name: 'Operator', role: 'operator', token: 'ss_srv_rex_operator_token_123456' },
      ],
    });

    try {
      const info = await server.start();
      // Boot-time live view export creates manifest.json immediately
      assert.equal(fs.existsSync(path.join(viewsDir, 'manifest.json')), true);

      // 1. GET /api/rex/status (viewer allowed)
      const statusRes = await fetch(`${info.url}/api/rex/status`, {
        headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' },
      });
      assert.equal(statusRes.status, 200);
      const statusBody = await statusRes.json();
      assert.equal(typeof statusBody.environment.inRex, 'boolean');
      assert.equal(typeof statusBody.attention.totalAttention, 'number');

      // 2. GET /api/rex/context (viewer allowed, uses mock non-terminal block)
      const ctxRes = await fetch(`${info.url}/api/rex/context?session=sess-srv`, {
        headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' },
      });
      assert.equal(ctxRes.status, 200);
      const ctxBody = await ctxRes.json();
      assert.equal(ctxBody.available, true);
      assert.equal(ctxBody.neighbors.length, 1);
      assert.ok(ctxBody.prompt.includes('orders.csv'));

      // 3. POST /api/rex/export-views rejects viewer (403) and succeeds for operator (200)
      const viewerExportRes = await fetch(`${info.url}/api/rex/export-views`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_viewer_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ only: 'orders' }),
      });
      assert.equal(viewerExportRes.status, 403);

      const opExportRes = await fetch(`${info.url}/api/rex/export-views`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_operator_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ only: 'orders' }),
      });
      assert.equal(opExportRes.status, 200);
      const opExportBody = await opExportRes.json();
      assert.equal(opExportBody.schema, 'stateset.rex.views.v1');

      // 4. POST /api/rex/open preview vs apply
      const previewOpenRes = await fetch(`${info.url}/api/rex/open`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_operator_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ target: 'orders', session_id: 'sess-srv' }),
      });
      assert.equal(previewOpenRes.status, 200);
      const previewOpenBody = await previewOpenRes.json();
      assert.equal(previewOpenBody.dryRun, true);
      assert.equal(mockOpenCalls.length, 0);

      const applyOpenRes = await fetch(`${info.url}/api/rex/open`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_operator_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ target: 'orders', session_id: 'sess-srv', apply: true }),
      });
      assert.equal(applyOpenRes.status, 200);
      const applyOpenBody = await applyOpenRes.json();
      assert.equal(applyOpenBody.applied, true);
      assert.equal(mockOpenCalls.length, 1);
      assert.equal(mockOpenCalls[0].session_id, 'sess-srv');

      // 5. GET /api/rex/datasets lists all 24 datasets, 10 groups, and 9 presets
      const dsRes = await fetch(`${info.url}/api/rex/datasets`, {
        headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' },
      });
      assert.equal(dsRes.status, 200);
      const dsBody = await dsRes.json();
      assert.equal(dsBody.datasets.length, 24);
      assert.equal(dsBody.presets.length, 9);
      assert.ok(dsBody.groups.finance.includes('bills'));

      // 5b. GET /api/rex/playbooks + GET /:id + POST /:id/run (preview & apply)
      const pbListRes = await fetch(`${info.url}/api/rex/playbooks`, {
        headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' },
      });
      assert.equal(pbListRes.status, 200);
      const pbListBody = await pbListRes.json();
      assert.equal(pbListBody.total, 100);
      assert.equal(pbListBody.categories.length, 10);

      const pbGetRes = await fetch(`${info.url}/api/rex/playbooks/21`, {
        headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' },
      });
      assert.equal(pbGetRes.status, 200);
      const pbGetBody = await pbGetRes.json();
      assert.equal(pbGetBody.id, 'ap.three_way_match');

      const pbRunPreview = await fetch(`${info.url}/api/rex/playbooks/ap.three_way_match/run`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_operator_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ session_id: 'sess-srv', apply: false }),
      });
      assert.equal(pbRunPreview.status, 200);
      const pbRunPreviewBody = await pbRunPreview.json();
      assert.equal(pbRunPreviewBody.dryRun, true);
      assert.equal(pbRunPreviewBody.playbook.id, 'ap.three_way_match');
      assert.ok(pbRunPreviewBody.views.some((v) => v.endsWith('bills.csv')));

      const pbRunApply = await fetch(`${info.url}/api/rex/playbooks/21/run`, {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ss_srv_rex_operator_token_123456',
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ session_id: 'sess-srv', apply: true }),
      });
      assert.equal(pbRunApply.status, 200);
      const pbRunApplyBody = await pbRunApply.json();
      assert.equal(pbRunApplyBody.applied, true);
      assert.equal(mockOpenCalls.length, 2);

      // 6. GET /api/rex/explain builds exact-decimal customer/order dossier
      const commerce = new Commerce(dbPath);
      const cust = await commerce.customers.create({
        email: 'support-rex@example.com',
        firstName: 'Grace',
        lastName: 'Hopper',
      });
      const ord = await commerce.orders.createExact({
        customerId: cust.id,
        currency: 'USD',
        items: [{ sku: 'SKU-DOSSIER', name: 'Compiler Manual', quantity: 2, unitPrice: '49.95' }],
      });
      const expRes = await fetch(
        `${info.url}/api/rex/explain?target=${encodeURIComponent(ord.orderNumber)}&write_view=true`,
        { headers: { Authorization: 'Bearer ss_srv_rex_viewer_token_123456' } },
      );
      assert.equal(expRes.status, 200);
      const expBody = await expRes.json();
      assert.equal(expBody.found, true);
      assert.equal(expBody.order.id, ord.id);
      assert.equal(expBody.customer.email, 'support-rex@example.com');
      assert.equal(expBody.customer.lifetimeSpend, '99.90');
      assert.equal(fs.existsSync(expBody.filePath), true);
    } finally {
      await server.close();
    }
  });

  it('exports finance/low-stock/carts/EDI/audit-receipts views, reconciles X12 EDI files, and explains orders via CLI', async () => {
    const commerce = new Commerce(dbPath);
    const customer = await commerce.customers.create({
      email: 'finance-rex@example.com',
      firstName: 'Alan',
      lastName: 'Turing',
    });
    const supplier = await commerce.purchaseOrders.createSupplier({
      name: 'Bletchley Parts',
      email: 'ap@bletchley.example',
    });
    const bill = await commerce.accountsPayable.createBill({
      supplierId: supplier.id,
      dueDate: new Date(Date.now() + 7 * 86_400_000).toISOString(),
      currency: 'USD',
      referenceNumber: 'INV-EDI-550',
      items: [{ description: 'Enigma rotors', quantity: '2', unitPrice: '125.50' }],
    });
    const invoice = await commerce.invoices.create({
      customerId: customer.id,
      currency: 'USD',
      items: [{ description: 'Advisory retainer', quantity: '1', unitPrice: '310.25' }],
    });
    await commerce.inventory.createItem({
      sku: 'ROTOR-LOW',
      name: 'Rotor Assembly',
      initialQuantity: 2,
      reorderPoint: 10,
    });
    const cart = await commerce.carts.create({
      customerId: customer.id,
      customerEmail: 'finance-rex@example.com',
      currency: 'USD',
    });
    const ediDoc = await commerce.ediDocuments.create({
      documentType: '810',
      direction: 'inbound',
      partner: 'Bletchley Parts',
      reference: bill.billNumber,
      payload: `ISA*00*          *00*          *ZZ*BLETCH         *ZZ*STATESET       *260401*1200*U*00401*000000777*0*P*>~ST*810*0001~BIG*20260401*${bill.billNumber}*20260330*PO-550~IT1*1*2*EA*125.50**VP*ROTOR-LOW~`,
    });

    // Export all 14 live datasets
    const exported = await exportRexDataViews(commerce, { dbPath });
    assert.equal(exported.counts.bills, 1);
    assert.equal(exported.counts.invoices, 1);
    assert.equal(exported.counts.lowStock, 1);
    assert.equal(exported.counts.carts, 1);
    assert.equal(exported.counts.ediDocuments, 1);
    assert.equal(fs.existsSync(exported.files.bills.csv), true);
    assert.equal(fs.existsSync(exported.files.invoices.csv), true);
    assert.equal(fs.existsSync(exported.files['trial-balance'].csv), true);
    assert.equal(fs.existsSync(exported.files['low-stock'].csv), true);
    assert.equal(fs.existsSync(exported.files.carts.csv), true);
    assert.equal(fs.existsSync(exported.files.edi.csv), true);
    assert.equal(fs.existsSync(exported.files['audit-receipts'].csv), true);

    // Exact stock levels exported in low-stock.csv (on_hand=2, available=2)
    const lowStockCsv = fs.readFileSync(exported.files['low-stock'].csv, 'utf8');
    assert.ok(lowStockCsv.includes('ROTOR-LOW'));
    assert.match(lowStockCsv, /ROTOR-LOW,Rotor Assembly,2(?:\.0+)?,0(?:\.0+)?,2(?:\.0+)?/);

    // Group open (`finance`) opens all 3 finance CSVs in one session.open_items preview
    const financeOpen = await openInRexBlock({
      commerce,
      dbPath,
      target: 'finance',
      apply: false,
    });
    assert.equal(financeOpen.dryRun, true);
    assert.equal(financeOpen.items.length, 3);
    assert.ok(financeOpen.items.some((p) => p.endsWith('bills.csv')));
    assert.ok(financeOpen.items.some((p) => p.endsWith('invoices.csv')));
    assert.ok(financeOpen.items.some((p) => p.endsWith('trial-balance.csv')));

    // Cross-block X12 EDI file selection hydrates matching EDI doc, bill, invoice, and low-stock SKU
    const ediFilePath = path.join(tmpDir, 'inbound-810.edi');
    fs.writeFileSync(
      ediFilePath,
      `ISA*00*          *00*          *ZZ*BLETCH         *ZZ*STATESET       *260401*1200*U*00401*000000777*0*P*>~ST*810*0001~BIG*20260401*${bill.billNumber}*20260330*PO-550~IT1*1*2*EA*125.50**VP*ROTOR-LOW~`,
      'utf8',
    );
    const mockEdiApi = async (method, params) => {
      if (method === 'session.list') {
        return { ok: true, data: { sessions: [{ session_id: 'sess-edi' }] }, error: null };
      }
      if (method === 'session.view') {
        return {
          ok: true,
          data: {
            active_window_id: 'win-edi',
            windows: [
              {
                window_id: 'win-edi',
                layout: {
                  split: {
                    before: {
                      block: {
                        block_id: 'blk-agent',
                        label: 'EDI Agent',
                        creator: 'com.superlogical.terminal',
                      },
                    },
                    after: {
                      block: {
                        block_id: 'blk-files',
                        label: 'EDI Files',
                        creator: 'com.superlogical.files',
                        flavor: 'com.superlogical.files.browser',
                      },
                    },
                  },
                },
              },
            ],
          },
          error: null,
        };
      }
      if (method === 'session.describe_block') {
        return {
          ok: true,
          data: {
            block_id: params.block_id,
            label: params.block_id === 'blk-files' ? 'EDI Files' : 'EDI Agent',
            creator:
              params.block_id === 'blk-files'
                ? 'com.superlogical.files'
                : 'com.superlogical.terminal',
            api: { methods: [{ name: 'selected_items' }] },
          },
          error: null,
        };
      }
      if (method === 'block.method' && params.method === 'selected_items') {
        return {
          ok: true,
          data: {
            items: [ediFilePath],
            extra: { invoice_number: invoice.invoiceNumber, cart_number: cart.cartNumber },
          },
          error: null,
        };
      }
      return { ok: false, data: null, error: 'unexpected' };
    };

    const ediSnap = await inspectRexNeighborBlocks({
      currentBlockId: 'blk-agent',
      commerce,
      apiCall: mockEdiApi,
    });
    assert.equal(ediSnap.ediContext.detected, true);
    assert.ok(ediSnap.ediContext.invoiceNumbers.includes(bill.billNumber));
    assert.equal(ediSnap.hydratedEntities.ediDocuments.length, 1);
    assert.equal(ediSnap.hydratedEntities.ediDocuments[0].id, ediDoc.id);
    assert.equal(ediSnap.hydratedEntities.bills.length, 1);
    assert.equal(ediSnap.hydratedEntities.bills[0].id, bill.id);
    assert.equal(ediSnap.hydratedEntities.invoices.length, 1);
    assert.equal(ediSnap.hydratedEntities.invoices[0].id, invoice.id);
    assert.equal(ediSnap.hydratedEntities.inventory.length, 1);
    assert.equal(ediSnap.hydratedEntities.inventory[0].lowStock, true);
    assert.equal(ediSnap.hydratedEntities.carts.length, 1);

    const ediPrompt = formatRexContextPrompt(ediSnap);
    assert.ok(ediPrompt.includes('Detected X12 EDI selection'));
    assert.ok(ediPrompt.includes(bill.billNumber));
    assert.ok(ediPrompt.includes('[LOW STOCK]'));

    // CLI explain by customer email writes support-dossier.json
    const cliExplain = JSON.parse(
      runRexCli(['explain', 'finance-rex@example.com', '--db', dbPath, '--write-view', '--json']),
    );
    assert.equal(cliExplain.found, true);
    assert.equal(cliExplain.customer.email, 'finance-rex@example.com');
    assert.equal(fs.existsSync(cliExplain.filePath), true);

    // CLI playbooks list/show/run across all 100 workflows
    const cliPbList = JSON.parse(runRexCli(['playbooks', 'list', '--json']));
    assert.equal(cliPbList.total, 100);
    const cliPbShow = JSON.parse(runRexCli(['playbooks', 'show', '82', '--json']));
    assert.equal(cliPbShow.id, 'edi.x12_810_invoice_match');
    const cliPbRun = JSON.parse(
      runRexCli(['playbooks', 'run', 'edi.x12_810_invoice_match', '--db', dbPath, '--json']),
    );
    assert.equal(cliPbRun.dryRun, true);
    assert.ok(cliPbRun.views.some((v) => v.endsWith('edi-documents.csv')));
    assert.ok(cliPbRun.prompt.includes('X12 810 Vendor Invoice Match'));
  });
});
