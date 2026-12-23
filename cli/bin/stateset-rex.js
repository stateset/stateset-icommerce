#!/usr/bin/env node

/**
 * StateSet iCommerce × Superlogical Rex Blocks CLI (`stateset-rex`).
 *
 * Bridges StateSet's embedded commerce engine, Trust Kernel approvals, durable
 * outbox, audit chain, live non-terminal data views (`session.open_items`), and
 * cross-block selection context with Superlogical Rex Blocks, OSC 7501 Program
 * Status, OSC 7577 Program Resume, and Rex Lua custom actions/UI (`stateset.lua`).
 */

import path from 'node:path';
import { parseArgs } from 'node:util';
import chalk from 'chalk';

import { CLI_VERSION } from '../src/config.js';
import { runMain } from '../src/graceful-shutdown.js';
import {
  ProgramStatusReporter,
  REX_DATA_DATASETS,
  REX_DATA_GROUPS,
  REX_PLAYBOOK_CATEGORIES,
  WORKSPACE_PRESETS,
  buildOsc7501Id,
  buildRexSupportDossier,
  createRexBlockLifecycle,
  decideRexApproval,
  diagnoseRexIntegration,
  exportRexDataViews,
  formatRexContextPrompt,
  getRexAttention,
  getRexOutboxHealth,
  getRexPlaybook,
  inspectRexNeighborBlocks,
  installRexPlugin,
  launchRexWorkspace,
  listRexApprovals,
  listRexBlockCreators,
  listRexDeadLetters,
  listRexOrders,
  listRexPlaybooks,
  openInRexBlock,
  redriveRexDeadLetter,
  resolveRexViewsDir,
  runRexPlaybook,
  sanitizeOsc7501Segment,
  verifyRexAuditChain,
} from '../src/rex/index.js';

const HELP = `
${chalk.bold(`StateSet iCommerce × Superlogical Rex Blocks v${CLI_VERSION}`)}
Native multi-block layouts, non-terminal data views, cross-block selection
context for AI agents, OSC 7501 live status, and OSC 7577 program resume.

${chalk.dim('USAGE:')}
  stateset-rex <command> [subcommand] [options]

${chalk.dim('SETUP & WORKSPACE:')}
  ${chalk.yellow('init')} [--dir <path>] [--apply] [--force]
                             Preview or install stateset.lua & watch-commerce.lua into Rex config
  ${chalk.yellow('workspace')} [--preset data|finance|support|swarm|edi|storefront|full|compact|mcp] [--session <id>] [--apply]
                             Preview or launch a multi-block StateSet Commerce window in Rex
  ${chalk.yellow('watch')} [--interval <sec>] [--export-views]
                             Run a live Rex governance monitor block (emits OSC 7501 & 7577)
  ${chalk.yellow('status')} [--emit-test]       Inspect Rex block environment, OSC 7501/7577 readiness & store health
  ${chalk.yellow('doctor')}                     Run end-to-end diagnostics on Rex CLI, Lua module & store

${chalk.dim('NON-TERMINAL BLOCKS & CROSS-BLOCK AGENT CONTEXT:')}
  ${chalk.yellow('export-views')} [--only <ds>] [--out-dir <dir>]
                             Materialize live exact-decimal CSV + JSON commerce views for Rex blocks
  ${chalk.yellow('open')} [<dataset|group|dir|path>] [--apply]
                             Export live store data (orders, inventory, low-stock, bills, invoices,
                             trial-balance, carts, edi, audit-receipts, finance, ops, support, forensics)
                             and open it beside you via Rex session.open_items
  ${chalk.yellow('context')} [--prompt]         Inspect sibling Rex blocks, X12 EDI selections & hydrate live store entities
  ${chalk.yellow('explain')} [<target>] [--from-context] [--write-view]
                             Build an exact-decimal order/customer support dossier (optionally from Rex selection)
  ${chalk.yellow('playbooks')} [list|show|run] [<id|1..100>] [--category <cat>] [--search <q>] [--apply]
                             Browse, inspect, or run all 100 executable Rex × iCommerce workflows
  ${chalk.yellow('creators')}                   List registered terminal & non-terminal Rex block creators

${chalk.dim('GOVERNANCE & STORE BRIDGE (USED BY stateset.lua ACTIONS):')}
  ${chalk.yellow('approvals list')} [--status pending|all]
                             List Trust Kernel approval requests
  ${chalk.yellow('approvals approve')} <id> --by <operator> [--note <text>] [--apply]
                             Preview or approve a pending Trust Kernel approval request
  ${chalk.yellow('approvals deny')} <id> --by <operator> [--note <text>] [--apply]
                             Preview or deny a pending Trust Kernel approval request
  ${chalk.yellow('outbox health')}              Show durable outbox delivery health counts
  ${chalk.yellow('outbox dead-letters')}        List dead-lettered outbox events
  ${chalk.yellow('outbox redrive')} <id> [--reset-attempts] [--apply]
                             Preview or redrive a dead-lettered outbox event
  ${chalk.yellow('orders')} [--limit <n>]       List recent orders
  ${chalk.yellow('attention')}                  Show aggregated approvals, outbox DLQ, low stock & returns
  ${chalk.yellow('audit verify')}               Verify cryptographic Trust Kernel audit chain integrity

${chalk.dim('OPTIONS:')}
  --db <path>                Path to SQLite store (default: ./store.db)
  --dir <path>               Rex config directory override (default: $XDG_CONFIG_HOME/rex or ~/.config/rex)
  --out-dir <path>           Output directory for materialized live CSV/JSON views
  --only <datasets>          Comma-separated datasets or groups (${REX_DATA_DATASETS.join(',')} | ${Object.keys(REX_DATA_GROUPS).join(',')})
  --from-context             Resolve target for explain from active neighboring Rex block selection
  --write-view               Materialize support-dossier.json inside .stateset-rex/views/ for Rex viewer blocks
  --category <cat>           Filter playbooks by category (${REX_PLAYBOOK_CATEGORIES.map((c) => c.id).join(',')})
  --search <query>           Filter playbooks by keyword, tool, or dataset name
  --format <csv|json>        File format for open (default: csv)
  --with <flavor>            Explicit Rex block flavor for session.open_items (e.g. com.example.table.grid)
  --direction <h|v>          Split direction for open: horizontal (default) or vertical
  --server-url <url>         iCommerce Server URL for stateset.lua (default: http://127.0.0.1:3847)
  --server-port <n>          Server port for workspace preset (default: 3847)
  --mcp-port <n>             MCP HTTP port for workspace preset (default: 8090)
  --operator <id>            Default operator identity written into stateset.lua (default: operator:rex)
  --by <operator>            Operator identity for approvals approve/deny (fail-closed non-self-approval)
  --note <text>              Optional decision note for approvals approve/deny
  --status <state>           Filter for approvals list: pending, approved, denied, expired, all
  --preset <name>            Workspace preset: ${WORKSPACE_PRESETS.join(', ')} (default: full)
  --session <id>             Target Rex session ID/name
  --block <id>               Explicit current/opener Rex block ID (defaults to $REX_BLOCK)
  --interval <sec>           Poll interval in seconds for watch (default: 5)
  --export-views             Keep materialized CSV/JSON views refreshed on each watch poll
  --prompt                   Print compact agent-ready [Rex Workspace Context] block for context
  --limit <n>                Maximum rows to return (default: 50)
  --reset-attempts           Reset attempt counter when redriving a dead-lettered outbox event
  --write-blocks             Enable --apply inside spawned workspace server/chat blocks
  --strict                   Enable --strict kernel mode on spawned workspace server block
  --emit-test                Emit a live OSC 7501 working -> done test pulse during status
  --force                    Overwrite existing stateset.lua / watch-commerce.lua during init --apply
  --apply                    Apply writes (default is preview-only)
  --json                     Output machine-readable JSON
  -V, --version              Print version
  -h, --help                 Show this help

${chalk.dim('EXAMPLES:')}
  stateset-rex init --db ./store.db --operator operator:dom --apply
  stateset-rex workspace --db ./store.db --preset data --apply
  stateset-rex open orders --db ./store.db --apply
  stateset-rex context --db ./store.db --prompt
  stateset-rex watch --db ./store.db --export-views
  stateset-rex approvals approve <id> --by operator:dom --note "Verified" --apply
`;

async function openCommerce(dbPath) {
  const { Commerce } = await import('@stateset/embedded');
  return new Commerce(dbPath === ':memory:' ? ':memory:' : path.resolve(dbPath));
}

function printJson(value) {
  console.log(JSON.stringify(value, null, 2));
}

async function cmdInit(values) {
  const res = installRexPlugin({
    configDir: values.dir || null,
    dbPath: values.db || './store.db',
    serverUrl: values['server-url'] || 'http://127.0.0.1:3847',
    operator: values.operator || 'operator:rex',
    force: Boolean(values.force),
    apply: Boolean(values.apply),
  });

  if (values.json) {
    printJson(res);
    return;
  }

  console.log('');
  console.log(
    chalk.bold(
      `  StateSet × Rex Blocks Plugin — ${res.dryRun ? chalk.yellow('PREVIEW') : chalk.green('INSTALLED')}`,
    ),
  );
  console.log(`  ${chalk.dim('Config Dir:')} ${res.configDir}`);
  for (const file of res.files) {
    console.log(`  ${chalk.dim('File:')}       ${file.path} (${file.action}, ${file.bytes} bytes)`);
  }
  console.log('');
  console.log(chalk.dim('  Add to ~/.config/rex/init.lua:'));
  for (const line of res.initLuaSnippet.split('\n')) {
    console.log(`    ${chalk.cyan(line)}`);
  }
  console.log('');
  if (res.dryRun) {
    console.log(chalk.yellow('  Preview only — re-run with --apply to write these files.'));
  } else {
    console.log(chalk.dim('  Validate & reload Rex config:'));
    console.log(`    ${chalk.green('rex config check && rex config reload')}`);
  }
  console.log('');
}

async function cmdWorkspace(values) {
  const serverPort = values['server-port'] ? Number.parseInt(values['server-port'], 10) : 3847;
  const mcpPort = values['mcp-port'] ? Number.parseInt(values['mcp-port'], 10) : 8090;
  const res = await launchRexWorkspace({
    dbPath: values.db || './store.db',
    preset: values.preset || 'full',
    serverPort: Number.isInteger(serverPort) ? serverPort : 3847,
    mcpPort: Number.isInteger(mcpPort) ? mcpPort : 8090,
    sessionId: values.session || null,
    apply: Boolean(values.apply),
    allowWriteBlocks: Boolean(values['write-blocks']),
    strict: Boolean(values.strict),
  });

  if (values.json) {
    printJson(res);
    return;
  }

  console.log('');
  console.log(
    chalk.bold(
      `  ${res.plan.title} — ${res.dryRun ? chalk.yellow('PREVIEW') : chalk.green('LAUNCHED')}`,
    ),
  );
  console.log(`  ${chalk.dim('Store DB:')} ${res.plan.dbPath}`);
  console.log(`  ${chalk.dim('Preset:')}   ${res.plan.preset}`);
  if (res.plan.openNonTerminalViews) {
    console.log(`  ${chalk.dim('Data Dir:')} ${res.plan.viewsDir} (opened via session.open_items)`);
  }
  console.log(`  ${chalk.dim('Blocks:')}`);
  for (const blk of res.plan.blocks) {
    const cmdText = blk.command ? blk.command.join(' ') : '(interactive shell)';
    console.log(`    - ${chalk.cyan(blk.label)} [${blk.flavor}]: ${cmdText}`);
  }
  if (res.dryRun) {
    console.log('');
    console.log(chalk.yellow('  Preview only — re-run with --apply to open this layout in Rex.'));
  } else if (res.stdout) {
    console.log(`  ${chalk.dim('Rex output:')} ${res.stdout}`);
  }
  console.log('');
}

async function cmdExportViews(values) {
  const dbPath = values.db || './store.db';
  const commerce = await openCommerce(dbPath);
  const res = await exportRexDataViews(commerce, {
    dbPath,
    outDir: values['out-dir'] || null,
    only: values.only || null,
    limit: values.limit ? Number.parseInt(values.limit, 10) : 200,
  });

  if (values.json) {
    printJson(res);
    return;
  }

  console.log('');
  console.log(chalk.bold(`  Exported Live Commerce Views for Rex Blocks`));
  console.log(`  ${chalk.dim('Views Dir:')} ${res.viewsDir}`);
  console.log(`  ${chalk.dim('Manifest:')}  ${res.manifestPath}`);
  for (const [name, count] of Object.entries(res.counts)) {
    console.log(`    - ${chalk.cyan(name)}: ${count}`);
  }
  console.log('');
}

async function cmdOpen(positionals, values) {
  const target = positionals[1] || 'dir';
  const dbPath = values.db || './store.db';
  const commerce = await openCommerce(dbPath);
  const direction =
    values.direction === 'vertical' || values.direction === 'v' ? 'vertical' : 'horizontal';
  const res = await openInRexBlock({
    commerce,
    dbPath,
    target,
    format: values.format === 'json' ? 'json' : 'csv',
    outDir: values['out-dir'] || null,
    sessionId: values.session || null,
    openerBlockId: values.block || null,
    withFlavor: values.with || null,
    direction,
    apply: Boolean(values.apply),
  });

  if (values.json) {
    printJson(res);
    return;
  }

  console.log('');
  console.log(
    chalk.bold(
      `  Rex Non-Terminal Block Open (${res.target}) — ${res.dryRun ? chalk.yellow('PREVIEW') : chalk.green('OPENED')}`,
    ),
  );
  for (const item of res.items) {
    console.log(`  ${chalk.dim('Item:')}      ${item}`);
  }
  console.log(`  ${chalk.dim('Method:')}    ${res.request.method}`);
  if (res.dryRun) {
    console.log(chalk.yellow('  Preview only — re-run with --apply to open this block in Rex.'));
  }
  console.log('');
}

async function cmdContext(values) {
  const dbPath = values.db || './store.db';
  let commerce = null;
  try {
    commerce = await openCommerce(dbPath);
  } catch {
    // Allow inspecting Rex neighbor blocks even without an existing store DB.
  }

  const snapshot = await inspectRexNeighborBlocks({
    sessionId: values.session || null,
    currentBlockId: values.block || null,
    commerce,
  });

  if (values.json) {
    printJson(snapshot);
    return;
  }

  const promptBlock = formatRexContextPrompt(snapshot);
  if (values.prompt) {
    if (promptBlock) console.log(promptBlock);
    return;
  }

  if (!snapshot.available) {
    console.log(chalk.yellow(`Rex context unavailable: ${snapshot.error || 'no active session'}`));
    return;
  }

  console.log('');
  console.log(chalk.bold(`  Rex Window Context (session=${snapshot.sessionId})`));
  console.log(`  ${chalk.dim('Neighbors:')} ${snapshot.neighbors.length}`);
  for (const blk of snapshot.neighbors) {
    const kind = blk.isNonTerminal ? chalk.cyan(blk.flavor || blk.creator) : chalk.dim('terminal');
    console.log(`    - ${blk.label} [${kind}] (${blk.blockId})`);
    if (blk.state && Object.keys(blk.state).length > 0) {
      console.log(`      ${chalk.dim(JSON.stringify(blk.state).slice(0, 240))}`);
    }
  }
  if (snapshot.selectedFiles.length > 0) {
    console.log(`  ${chalk.dim('Selected files:')} ${snapshot.selectedFiles.join(', ')}`);
  }
  if (promptBlock) {
    console.log('');
    console.log(promptBlock);
  }
  console.log('');
}

async function cmdCreators(values) {
  const res = await listRexBlockCreators();
  if (values.json) {
    printJson(res);
    return;
  }
  if (!res.ok) {
    console.log(chalk.yellow(`Could not query Rex block creators: ${res.error}`));
    return;
  }
  console.log('');
  console.log(
    chalk.bold(
      `  Rex Block Creators (${res.creators.length} total, ${res.nonTerminalCreators.length} non-terminal)`,
    ),
  );
  for (const creator of res.creators) {
    const name = creator.name || creator.creator || 'unknown';
    const tag =
      name === 'com.superlogical.terminal' ? chalk.dim('terminal') : chalk.cyan('non-terminal');
    console.log(`    - ${name} [${tag}]${creator.plugin ? ` plugin=${creator.plugin}` : ''}`);
  }
  console.log('');
}

async function cmdDoctor(values) {
  const report = diagnoseRexIntegration({
    dbPath: values.db || './store.db',
    configDir: values.dir || null,
  });

  if (values.json) {
    printJson(report);
    return;
  }

  console.log('');
  console.log(
    chalk.bold(
      `  StateSet × Rex Doctor — ${report.ready ? chalk.green('READY') : chalk.yellow('ACTION REQUIRED')}`,
    ),
  );
  for (const check of report.checks) {
    const badge = check.ok
      ? chalk.green('PASS')
      : check.required
        ? chalk.red('FAIL')
        : chalk.yellow('INFO');
    console.log(`  ${badge}  ${check.label}: ${check.detail}`);
  }
  console.log('');
}

async function cmdStatus(values) {
  const report = diagnoseRexIntegration({
    dbPath: values.db || './store.db',
    configDir: values.dir || null,
  });

  let attention = null;
  let outbox = null;
  if (values.db === ':memory:' || report.checks.find((c) => c.id === 'store_db')?.ok) {
    try {
      const commerce = await openCommerce(values.db || './store.db');
      [attention, outbox] = await Promise.all([
        getRexAttention(commerce),
        getRexOutboxHealth(commerce),
      ]);
    } catch {
      // Store may not be initialized yet.
    }
  }

  let emittedTest = false;
  if (values['emit-test'] && !values.json) {
    const reporter = new ProgramStatusReporter({ app: 'stateset-rex' });
    reporter.working('Testing OSC 7501', 'StateSet Rex integration check', { progress: 50 });
    reporter.done('OSC 7501 ready', 'StateSet Rex status check passed');
    emittedTest = reporter.enabled;
  }

  const out = {
    version: CLI_VERSION,
    ready: report.ready,
    environment: report.environment,
    cli: report.cli,
    paths: report.paths,
    attention,
    outbox: outbox?.health ?? null,
    emittedTest,
  };

  if (values.json) {
    printJson(out);
    return;
  }

  console.log('');
  console.log(chalk.bold(`  StateSet × Rex Status (v${CLI_VERSION})`));
  console.log(
    `  ${chalk.dim('In Rex Block:')}   ${report.environment.inRex ? chalk.green(`yes (${report.environment.blockId || 'active'})`) : 'no'}`,
  );
  console.log(
    `  ${chalk.dim('OSC 7501 TTY:')}   ${report.environment.osc7501Ready ? chalk.green('ready') : 'non-TTY'}`,
  );
  console.log(
    `  ${chalk.dim('OSC 7577 Token:')} ${report.environment.hasResumeToken ? chalk.green('present') : 'not set'}`,
  );
  console.log(
    `  ${chalk.dim('Rex CLI:')}        ${report.cli.installed ? chalk.green(`${report.cli.version || 'installed'} (API rev ${report.cli.apiRevision ?? '?'})`) : chalk.red('not installed')}`,
  );
  console.log(`  ${chalk.dim('Store DB:')}       ${report.paths.dbPath}`);
  if (attention) {
    console.log(
      `  ${chalk.dim('Attention:')}      ${attention.healthy ? chalk.green('0 alerts') : chalk.yellow(`${attention.totalAttention} alert(s)`)} (approvals=${attention.counts.pendingApprovals}, dlq=${attention.counts.outboxDeadLetters}, lowStock=${attention.counts.lowStock}, returns=${attention.counts.pendingReturns})`,
    );
  }
  if (outbox?.health) {
    console.log(
      `  ${chalk.dim('Outbox:')}         ready=${outbox.health.ready} leased=${outbox.health.leased} delayed=${outbox.health.delayed} dlq=${outbox.health.deadLettered} published=${outbox.health.published}`,
    );
  }
  console.log('');
}

async function cmdWatch(values) {
  const dbPath = path.resolve(values.db || './store.db');
  const intervalSec = Math.max(1, Number(values.interval) || 5);
  const exportViews = Boolean(values['export-views']);
  const commerce = await openCommerce(dbPath);

  const resumeArgv = ['stateset-rex', 'watch', '--db', dbPath, '--interval', String(intervalSec)];
  if (exportViews) resumeArgv.push('--export-views');

  const lifecycle = createRexBlockLifecycle({
    app: 'stateset-rex',
    resumeArgv,
    cwd: path.dirname(dbPath),
    enabled: !values.json && Boolean(process.stderr?.isTTY || process.stdout?.isTTY),
  });

  const trackedApprovals = new Set();
  let dlqActive = false;

  const pollOnce = async () => {
    const [approvalsRes, attention, outboxRes] = await Promise.all([
      listRexApprovals(commerce, { status: 'pending', limit: 25 }),
      getRexAttention(commerce),
      getRexOutboxHealth(commerce),
    ]);

    let viewsMeta = null;
    if (exportViews) {
      viewsMeta = await exportRexDataViews(commerce, {
        dbPath,
        outDir: values['out-dir'] || null,
      });
    }

    const nextApprovalIds = new Set();
    for (const req of approvalsRes.approvals) {
      const childId = buildOsc7501Id('approvals', sanitizeOsc7501Segment(req.id));
      nextApprovalIds.add(childId);
      const amt = req.amountExact
        ? ` (${req.amountExact}${req.currency ? ` ${req.currency}` : ''})`
        : '';
      lifecycle.status.blocked(
        'permission',
        `Approve ${req.commandType}${amt}`,
        `by ${req.requestedBy}${req.reason ? ` — ${req.reason}` : ''}`,
        { id: childId },
      );
    }
    for (const stale of [...trackedApprovals]) {
      if (!nextApprovalIds.has(stale)) {
        lifecycle.status.clear(stale);
        trackedApprovals.delete(stale);
      }
    }
    for (const id of nextApprovalIds) trackedApprovals.add(id);

    const dlqCount = Number(outboxRes.health?.deadLettered ?? 0);
    if (dlqCount > 0) {
      dlqActive = true;
      lifecycle.status.error(
        `Outbox DLQ (${dlqCount})`,
        `${dlqCount} dead-lettered event(s) in ${path.basename(dbPath)}`,
        'outbox/dlq',
      );
    } else if (dlqActive) {
      dlqActive = false;
      lifecycle.status.clear('outbox/dlq');
    }

    lifecycle.status.idle(
      `Governance Watch (${path.basename(dbPath)})`,
      `approvals=${attention.counts.pendingApprovals} dlq=${dlqCount} lowStock=${attention.counts.lowStock}`,
    );

    if (values.json) {
      console.log(
        JSON.stringify({
          timestamp: new Date().toISOString(),
          dbPath,
          attention,
          outbox: outboxRes.health,
          pendingApprovals: approvalsRes.approvals,
          ...(viewsMeta ? { viewsDir: viewsMeta.viewsDir } : {}),
        }),
      );
      return;
    }

    if (process.stdout.isTTY) {
      process.stdout.write('\x1b[2J\x1b[H');
    }
    console.log(chalk.bold(`StateSet Governance Watch — ${path.basename(dbPath)}`));
    console.log(chalk.dim(`Updated ${new Date().toISOString()} (poll every ${intervalSec}s)`));
    if (viewsMeta) {
      console.log(chalk.dim(`Live views synced -> ${viewsMeta.viewsDir}`));
    }
    console.log('');
    console.log(
      `  Pending Approvals: ${attention.counts.pendingApprovals > 0 ? chalk.yellow.bold(String(attention.counts.pendingApprovals)) : chalk.green('0')}`,
    );
    console.log(
      `  Outbox DLQ:        ${dlqCount > 0 ? chalk.red.bold(String(dlqCount)) : chalk.green('0')} (ready=${outboxRes.health?.ready ?? 0}, published=${outboxRes.health?.published ?? 0})`,
    );
    console.log(`  Low-Stock SKUs:    ${attention.counts.lowStock}`);
    console.log(`  Pending Returns:   ${attention.counts.pendingReturns}`);
    if (approvalsRes.approvals.length > 0) {
      console.log('');
      console.log(chalk.yellow.bold('  Pending Approval Queue:'));
      for (const req of approvalsRes.approvals.slice(0, 10)) {
        const amt = req.amountExact ? `${req.amountExact} ${req.currency || ''}`.trim() : 'n/a';
        console.log(
          `    - ${req.id.slice(0, 12)}  ${req.commandType}  ${amt}  by ${req.requestedBy}`,
        );
      }
      console.log(
        chalk.dim(
          '    Use Rex Cmd+K -> "StateSet: Review Pending Approvals" or stateset-rex approvals approve',
        ),
      );
    }
  };

  await pollOnce();

  const timer = setInterval(() => {
    void pollOnce().catch((err) => {
      lifecycle.status.error('Watch poll error', err instanceof Error ? err.message : String(err));
    });
  }, intervalSec * 1000);

  activeCleanup = async (signal) => {
    clearInterval(timer);
    lifecycle.shutdown(signal);
  };

  await new Promise(() => {});
}

async function cmdApprovals(positionals, values) {
  const action = (positionals[1] || 'list').toLowerCase();
  const commerce = await openCommerce(values.db || './store.db');

  if (action === 'list' || action === 'ls') {
    const res = await listRexApprovals(commerce, {
      status: values.status || 'pending',
      limit: values.limit ? Number.parseInt(values.limit, 10) : 50,
    });
    if (values.json) {
      printJson(res);
      return;
    }
    if (res.count === 0) {
      console.log(`No ${res.status} approval requests found.`);
      return;
    }
    for (const req of res.approvals) {
      const amt = req.amountExact ? `${req.amountExact} ${req.currency || ''}`.trim() : '-';
      console.log(`${req.id}  [${req.status}]  ${req.commandType}  ${amt}  by=${req.requestedBy}`);
    }
    return;
  }

  if (action === 'approve' || action === 'deny') {
    const id = positionals[2];
    const res = await decideRexApproval(commerce, {
      id,
      decision: action,
      decidedBy: values.by || '',
      note: values.note || null,
      apply: Boolean(values.apply),
    });
    if (values.json) {
      printJson(res);
      return;
    }
    if (res.dryRun) {
      console.log(
        chalk.yellow(
          `PREVIEW: would ${action} approval ${res.approval.id} (${res.approval.commandType}) as ${res.decidedBy}. Re-run with --apply to commit.`,
        ),
      );
    } else {
      console.log(
        chalk.green(
          `${action === 'approve' ? 'Approved' : 'Denied'} ${res.approval.id} -> status=${res.status}`,
        ),
      );
    }
    return;
  }

  throw new Error(`Unknown approvals subcommand "${action}". Expected: list, approve, deny.`);
}

async function cmdOutbox(positionals, values) {
  const action = (positionals[1] || 'health').toLowerCase();
  const commerce = await openCommerce(values.db || './store.db');

  if (action === 'health') {
    const res = await getRexOutboxHealth(commerce);
    if (values.json) {
      printJson(res);
      return;
    }
    const h = res.health || {};
    console.log(
      `Outbox health: ready=${h.ready ?? 0} leased=${h.leased ?? 0} delayed=${h.delayed ?? 0} deadLettered=${h.deadLettered ?? 0} published=${h.published ?? 0}`,
    );
    return;
  }

  if (action === 'dead-letters' || action === 'dlq') {
    const res = await listRexDeadLetters(commerce, {
      limit: values.limit ? Number.parseInt(values.limit, 10) : 50,
    });
    if (values.json) {
      printJson(res);
      return;
    }
    if (res.count === 0) {
      console.log('No dead-lettered outbox events.');
      return;
    }
    for (const ev of res.deadLetters) {
      console.log(
        `${ev.id}  ${ev.eventType}  [${ev.aggregateType}:${ev.aggregateId}]  attempts=${ev.attempts}  error=${ev.lastError || ''}`,
      );
    }
    return;
  }

  if (action === 'redrive') {
    const id = positionals[2];
    const res = await redriveRexDeadLetter(commerce, {
      id,
      resetAttempts: Boolean(values['reset-attempts']),
      apply: Boolean(values.apply),
    });
    if (values.json) {
      printJson(res);
      return;
    }
    if (res.dryRun) {
      console.log(
        chalk.yellow(
          `PREVIEW: would redrive dead-letter event ${res.event.id} (${res.event.eventType}). Re-run with --apply to commit.`,
        ),
      );
    } else {
      console.log(chalk.green(`Redriven outbox event ${res.event.id} (redriven=${res.redriven})`));
    }
    return;
  }

  throw new Error(
    `Unknown outbox subcommand "${action}". Expected: health, dead-letters, redrive.`,
  );
}

async function cmdOrders(values) {
  const commerce = await openCommerce(values.db || './store.db');
  const res = await listRexOrders(commerce, {
    limit: values.limit ? Number.parseInt(values.limit, 10) : 25,
  });
  if (values.json) {
    printJson(res);
    return;
  }
  if (res.count === 0) {
    console.log('No orders found.');
    return;
  }
  for (const ord of res.orders) {
    console.log(
      `${ord.orderNumber || ord.id}  [${ord.status}]  ${ord.totalAmountExact ?? ord.totalAmount ?? '0.00'} ${ord.currency || 'USD'}`,
    );
  }
}

async function cmdAttention(values) {
  const commerce = await openCommerce(values.db || './store.db');
  const res = await getRexAttention(commerce);
  if (values.json) {
    printJson(res);
    return;
  }
  if (res.healthy) {
    console.log(chalk.green('Store healthy — 0 attention items.'));
    return;
  }
  for (const item of res.items) {
    console.log(`[${item.severity.toUpperCase()}] ${item.label}: ${item.count} (${item.summary})`);
  }
}

async function cmdExplain(positionals, values) {
  const dbPath = values.db || './store.db';
  const commerce = await openCommerce(dbPath);
  let target = positionals[1] || null;

  if (!target && values['from-context']) {
    const snapshot = await inspectRexNeighborBlocks({
      sessionId: values.session || null,
      currentBlockId: values.block || null,
      commerce,
    });
    const h = snapshot?.hydratedEntities || {};
    target =
      h.orders?.[0]?.id ||
      h.orders?.[0]?.orderNumber ||
      h.customers?.[0]?.id ||
      h.customers?.[0]?.email ||
      h.returns?.[0]?.orderId ||
      h.invoices?.[0]?.customerId ||
      null;
  }

  if (!target) {
    throw new Error(
      'Explain requires an order ID/number, customer ID/email, or --from-context with an active Rex selection.',
    );
  }

  const viewsDir = resolveRexViewsDir(dbPath, values['out-dir'] || null);
  const dossier = await buildRexSupportDossier(commerce, {
    target,
    viewsDir,
    writeView: Boolean(values['write-view']),
  });

  if (values.json) {
    printJson(dossier);
    return;
  }

  if (!dossier.found) {
    console.log(chalk.yellow(dossier.error || `No order or customer found for "${target}".`));
    process.exitCode = 1;
    return;
  }

  console.log('');
  console.log(chalk.bold(`  StateSet Support Dossier (${dossier.subjectType})`));
  if (dossier.order) {
    console.log(
      `  ${chalk.dim('Order:')}     ${dossier.order.orderNumber || dossier.order.id} [${dossier.order.status}] ${dossier.order.totalAmount} ${dossier.order.currency}`,
    );
    console.log(
      `  ${chalk.dim('Payment:')}   ${dossier.order.paymentStatus || 'unknown'} (${dossier.order.payments.length} payment(s), ${dossier.order.shipments.length} shipment(s), ${dossier.order.returns.length} return(s))`,
    );
  }
  if (dossier.customer) {
    console.log(
      `  ${chalk.dim('Customer:')}  ${dossier.customer.name || 'n/a'} <${dossier.customer.email || 'n/a'}>`,
    );
    console.log(
      `  ${chalk.dim('History:')}   ${dossier.customer.orderCount} order(s), lifetime=${dossier.customer.lifetimeSpend}, credit=${dossier.customer.storeCreditBalance}, openReturns=${dossier.customer.openReturnCount}`,
    );
  }
  if (dossier.filePath) {
    console.log(`  ${chalk.dim('View File:')} ${dossier.filePath}`);
  }
  console.log('');
}

async function cmdPlaybooks(positionals, values) {
  const action = (positionals[1] || 'list').toLowerCase();

  if (action === 'list' || action === 'ls') {
    const playbooks = listRexPlaybooks({
      category: values.category || null,
      search: values.search || null,
    });
    if (values.json) {
      printJson({
        total: playbooks.length,
        categories: REX_PLAYBOOK_CATEGORIES,
        playbooks,
      });
      return;
    }
    console.log('');
    console.log(chalk.bold(`  StateSet × Rex Playbooks (${playbooks.length})`));
    for (const pb of playbooks) {
      const badge = pb.requiresApply ? chalk.yellow('write') : chalk.green('read');
      console.log(
        `  #${String(pb.number).padStart(3, ' ')}  ${chalk.cyan(pb.id.padEnd(32))} [${badge}]  ${pb.title}`,
      );
    }
    console.log('');
    return;
  }

  if (action === 'show' || action === 'get') {
    const id = positionals[2];
    const pb = getRexPlaybook(id);
    if (!pb) {
      throw new Error(`Unknown playbook "${id}". Pass 1..100 or a playbook ID.`);
    }
    if (values.json) {
      printJson(pb);
      return;
    }
    console.log('');
    console.log(chalk.bold(`  #${pb.number} ${pb.title} (${pb.id})`));
    console.log(`  ${chalk.dim('Category:')} ${pb.category}`);
    console.log(`  ${chalk.dim('Summary:')}  ${pb.summary}`);
    console.log(`  ${chalk.dim('Preset:')}   ${pb.preset}`);
    console.log(`  ${chalk.dim('Agent:')}    ${pb.agent}`);
    console.log(`  ${chalk.dim('Views:')}    ${pb.views.join(', ')}`);
    console.log(`  ${chalk.dim('Tools:')}    ${pb.tools.join(', ')}`);
    console.log(
      `  ${chalk.dim('Posture:')}  ${pb.requiresApply ? 'preview-first (--apply to mutate)' : 'read-only'}`,
    );
    console.log(`  ${chalk.dim('Prompt:')}   ${pb.promptTemplate}`);
    console.log('');
    return;
  }

  if (action === 'run') {
    const id = positionals[2];
    const dbPath = values.db || './store.db';
    const commerce = await openCommerce(dbPath);
    const direction =
      values.direction === 'vertical' || values.direction === 'v' ? 'vertical' : 'horizontal';
    const outcome = await runRexPlaybook(commerce, id, {
      dbPath,
      outDir: values['out-dir'] || null,
      format: values.format === 'json' ? 'json' : 'csv',
      sessionId: values.session || null,
      openerBlockId: values.block || null,
      direction,
      apply: Boolean(values.apply),
    });
    if (values.json) {
      printJson(outcome);
      return;
    }
    console.log('');
    console.log(
      chalk.bold(
        `  Playbook #${outcome.playbook.number}: ${outcome.playbook.title} — ${outcome.dryRun ? chalk.yellow('PREVIEW') : chalk.green('LAUNCHED')}`,
      ),
    );
    console.log(`  ${chalk.dim('Views:')}  ${outcome.views.join(', ')}`);
    console.log(`  ${chalk.dim('Agent:')}  ${outcome.playbook.agent}`);
    console.log(`  ${chalk.dim('Prompt:')} ${outcome.prompt}`);
    if (outcome.dryRun) {
      console.log(chalk.yellow('  Preview only — re-run with --apply to open views in Rex.'));
    }
    console.log('');
    return;
  }

  // Allow shorthand `stateset-rex playbooks 42` -> show
  const direct = getRexPlaybook(action);
  if (direct) {
    if (values.json) {
      printJson(direct);
    } else {
      console.log(`#${direct.number} ${direct.id} — ${direct.title}: ${direct.summary}`);
    }
    return;
  }

  throw new Error(`Unknown playbooks subcommand "${action}". Expected: list, show, run.`);
}

async function cmdAudit(positionals, values) {
  const action = (positionals[1] || 'verify').toLowerCase();
  if (action !== 'verify') {
    throw new Error(`Unknown audit subcommand "${action}". Expected: verify.`);
  }
  const commerce = await openCommerce(values.db || './store.db');
  const res = await verifyRexAuditChain(commerce);
  if (values.json) {
    printJson(res);
    return;
  }
  if (res.valid) {
    console.log(chalk.green(`Audit chain VALID (${res.entriesChecked} entries checked).`));
  } else {
    console.log(chalk.red(`Audit chain INVALID: ${res.error || 'integrity error'}`));
    process.exitCode = 1;
  }
}

async function main() {
  const { values, positionals } = parseArgs({
    options: {
      db: { type: 'string' },
      dir: { type: 'string' },
      'out-dir': { type: 'string' },
      only: { type: 'string' },
      format: { type: 'string' },
      with: { type: 'string' },
      direction: { type: 'string' },
      'server-url': { type: 'string' },
      'server-port': { type: 'string' },
      'mcp-port': { type: 'string' },
      operator: { type: 'string' },
      by: { type: 'string' },
      note: { type: 'string' },
      status: { type: 'string' },
      preset: { type: 'string' },
      session: { type: 'string' },
      block: { type: 'string' },
      interval: { type: 'string' },
      'export-views': { type: 'boolean', default: false },
      'from-context': { type: 'boolean', default: false },
      'write-view': { type: 'boolean', default: false },
      category: { type: 'string' },
      search: { type: 'string' },
      prompt: { type: 'boolean', default: false },
      limit: { type: 'string' },
      'reset-attempts': { type: 'boolean', default: false },
      'write-blocks': { type: 'boolean', default: false },
      strict: { type: 'boolean', default: false },
      'emit-test': { type: 'boolean', default: false },
      force: { type: 'boolean', default: false },
      apply: { type: 'boolean', default: false },
      json: { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'V', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
    allowPositionals: true,
  });

  if (values.version) {
    console.log(`stateset-rex v${CLI_VERSION}`);
    return;
  }

  if (values.help || positionals.length === 0) {
    console.log(HELP);
    return;
  }

  const command = positionals[0].toLowerCase();
  switch (command) {
    case 'init':
      await cmdInit(values);
      return;
    case 'workspace':
      await cmdWorkspace(values);
      return;
    case 'watch':
      await cmdWatch(values);
      return;
    case 'status':
      await cmdStatus(values);
      return;
    case 'doctor':
      await cmdDoctor(values);
      return;
    case 'export-views':
      await cmdExportViews(values);
      return;
    case 'open':
      await cmdOpen(positionals, values);
      return;
    case 'context':
      await cmdContext(values);
      return;
    case 'explain':
      await cmdExplain(positionals, values);
      return;
    case 'playbooks':
    case 'playbook':
      await cmdPlaybooks(positionals, values);
      return;
    case 'creators':
      await cmdCreators(values);
      return;
    case 'approvals':
      await cmdApprovals(positionals, values);
      return;
    case 'outbox':
      await cmdOutbox(positionals, values);
      return;
    case 'orders':
      await cmdOrders(values);
      return;
    case 'attention':
      await cmdAttention(values);
      return;
    case 'audit':
      await cmdAudit(positionals, values);
      return;
    default:
      throw new Error(`Unknown command "${command}". Run \`stateset-rex --help\` for usage.`);
  }
}

let activeCleanup = null;
runMain('stateset-rex', main, {
  cleanup: async (signal) => {
    if (activeCleanup) {
      await activeCleanup(signal);
    }
  },
});
