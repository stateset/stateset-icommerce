#!/usr/bin/env node
/**
 * stateset-install-mcp — One-command MCP auto-installer for Claude Desktop,
 * Cursor, VS Code, Windsurf, Claude Code, and OpenAI Codex.
 *
 * Preview-only by default (prints exact target path and config change without
 * touching disk). Pass `--apply` to create a timestamped backup and write.
 *
 * Usage:
 *   stateset-install-mcp --client cursor
 *   stateset-install-mcp --client cursor --apply
 *   stateset-install-mcp --all --apply
 *   stateset-install-mcp --client claude-desktop --strict --apply
 *   stateset-install-mcp --client cursor --uninstall --apply
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';

const SERVER_NAME = 'stateset-commerce';

const HELP = `
stateset-install-mcp v${CLI_VERSION} — One-command MCP setup for StateSet iCommerce

Writes zero files until you pass --apply (preview-only by default).

Usage:
  stateset-install-mcp [options]
  stateset install-mcp [options]

Options:
  --client <name>        Target client: claude-desktop | cursor | vscode |
                         windsurf | claude-code | codex | instinct | muse
  --all                  Target every auto-detected local client on this machine
  --public-url <origin>  Public HTTPS origin for remote clients (instinct, muse)
  --db <path>            SQLite store path (default: ./store.db)
  --profile <name>       MCP tool profile: core | checkout | finance |
                         operations | agents | all (default: core)
  --strict               Include --apply + operator-owned kernel policy flags
  --policy <path>        Kernel policy JSON path (default: ./kernel-policy.json)
  --principal <path>     Kernel principal JSON path (default: ./kernel-principal.json)
  --store-id <id>        Kernel store ID (default: store:production)
  --config-path <path>   Override target config file path (single client)
  --uninstall            Remove the "${SERVER_NAME}" entry instead of adding it
  --apply                Write changes to disk (creates .bak backup first)
  --json                 Emit structured JSON report
  -v, --version          Show version
  -h, --help             Show this help
`;

export function buildMcpArgs({
  db = './store.db',
  profile = 'core',
  strict = false,
  policy = './kernel-policy.json',
  principal = './kernel-principal.json',
  storeId = 'store:production',
} = {}) {
  const args = ['-y', '-p', '@stateset/cli', 'stateset-mcp', '--db', db, '--profile', profile];
  if (strict) {
    args.push(
      '--apply',
      '--kernel-policy',
      policy,
      '--kernel-principal',
      principal,
      '--kernel-store-id',
      storeId,
    );
  }
  return args;
}

export function resolveClientPaths({
  platform = process.platform,
  home = os.homedir(),
  env = process.env,
  cwd = process.cwd(),
} = {}) {
  const appData = env.APPDATA || path.join(home, 'AppData', 'Roaming');

  const claudeDesktop =
    platform === 'darwin'
      ? path.join(home, 'Library', 'Application Support', 'Claude', 'claude_desktop_config.json')
      : platform === 'win32'
        ? path.join(appData, 'Claude', 'claude_desktop_config.json')
        : path.join(home, '.config', 'Claude', 'claude_desktop_config.json');

  return {
    'claude-desktop': {
      label: 'Claude Desktop',
      format: 'json',
      rootKey: 'mcpServers',
      path: claudeDesktop,
    },
    cursor: {
      label: 'Cursor',
      format: 'json',
      rootKey: 'mcpServers',
      path: path.join(home, '.cursor', 'mcp.json'),
    },
    vscode: {
      label: 'VS Code (workspace)',
      format: 'json',
      rootKey: 'servers',
      includeType: 'stdio',
      path: path.join(cwd, '.vscode', 'mcp.json'),
    },
    windsurf: {
      label: 'Windsurf',
      format: 'json',
      rootKey: 'mcpServers',
      path: path.join(home, '.codeium', 'windsurf', 'mcp_config.json'),
    },
    'claude-code': {
      label: 'Claude Code',
      format: 'json',
      rootKey: 'mcpServers',
      path: path.join(home, '.claude.json'),
    },
    codex: {
      label: 'OpenAI Codex',
      format: 'toml',
      path: path.join(home, '.codex', 'config.toml'),
    },
    instinct: {
      label: 'Instinct (Remote Streamable HTTP MCP)',
      format: 'remote-guide',
      portalUrl: 'https://app.instinct.com/workspace',
      path: null,
    },
    muse: {
      label: 'Meta Muse (Connector Platform · OpenAPI + Poppy v1.0)',
      format: 'remote-guide',
      portalUrl: 'https://muse.ai/platform',
      path: null,
    },
  };
}

export function detectInstalledClients(clientMap) {
  const detected = [];
  for (const [id, info] of Object.entries(clientMap)) {
    if (!info.path) continue;
    const dir = path.dirname(info.path);
    if (fs.existsSync(info.path) || (id !== 'vscode' && fs.existsSync(dir))) {
      detected.push(id);
    }
  }
  return detected;
}

function escapeTomlString(str) {
  return JSON.stringify(String(str));
}

export function renderCodexTomlBlock(args) {
  const argsList = args.map(escapeTomlString).join(', ');
  return [`[mcp_servers.${SERVER_NAME}]`, `command = "npx"`, `args = [${argsList}]`].join('\n');
}

export function upsertCodexToml(existing, args, { uninstall = false } = {}) {
  const sectionHeader = `[mcp_servers.${SERVER_NAME}]`;
  const lines = existing ? existing.split(/\r?\n/) : [];
  const out = [];
  let skipping = false;

  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed === sectionHeader) {
      skipping = true;
      continue;
    }
    if (skipping && trimmed.startsWith('[')) {
      skipping = false;
    }
    if (!skipping) {
      out.push(line);
    }
  }

  // Trim trailing blank lines cleanly
  while (out.length > 0 && out[out.length - 1].trim() === '') {
    out.pop();
  }

  if (!uninstall) {
    if (out.length > 0) out.push('');
    out.push(renderCodexTomlBlock(args));
  }

  return out.length > 0 ? `${out.join('\n')}\n` : '';
}

export function planClientUpdate(clientInfo, args, { uninstall = false } = {}) {
  const filePath = clientInfo.path;
  const exists = fs.existsSync(filePath);
  const previousContent = exists ? fs.readFileSync(filePath, 'utf8') : '';

  if (clientInfo.format === 'toml') {
    const nextContent = upsertCodexToml(previousContent, args, { uninstall });
    const changed = previousContent !== nextContent;
    return {
      filePath,
      exists,
      changed,
      action: uninstall ? (changed ? 'remove' : 'noop') : changed ? 'upsert' : 'noop',
      previousContent,
      nextContent,
    };
  }

  let parsed = {};
  if (exists && previousContent.trim() !== '') {
    parsed = JSON.parse(previousContent);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error(`Config file ${filePath} must contain a JSON object`);
    }
  }

  const rootKey = clientInfo.rootKey;
  const container =
    parsed[rootKey] && typeof parsed[rootKey] === 'object' && !Array.isArray(parsed[rootKey])
      ? { ...parsed[rootKey] }
      : {};

  if (uninstall) {
    delete container[SERVER_NAME];
  } else {
    const entry = { command: 'npx', args };
    if (clientInfo.includeType) {
      entry.type = clientInfo.includeType;
    }
    container[SERVER_NAME] = entry;
  }

  const nextObj = { ...parsed, [rootKey]: container };
  const nextContent = `${JSON.stringify(nextObj, null, 2)}\n`;
  const changed = previousContent !== nextContent;

  return {
    filePath,
    exists,
    changed,
    action: uninstall ? (changed ? 'remove' : 'noop') : changed ? 'upsert' : 'noop',
    previousContent,
    nextContent,
  };
}

export function applyClientPlan(plan) {
  if (!plan.changed) {
    return { written: false, backupPath: null };
  }
  const dir = path.dirname(plan.filePath);
  fs.mkdirSync(dir, { recursive: true });

  let backupPath = null;
  if (plan.exists) {
    backupPath = `${plan.filePath}.bak.${Date.now()}`;
    fs.copyFileSync(plan.filePath, backupPath);
  }
  fs.writeFileSync(plan.filePath, plan.nextContent, 'utf8');
  return { written: true, backupPath };
}

export function buildRemoteGuide({
  client,
  publicUrl = 'https://commerce.example.com',
  db = './store.db',
  profile = 'core',
  strict = false,
  policy = './kernel-policy.json',
  principal = './kernel-principal.json',
  storeId = 'store:production',
} = {}) {
  const origin = new URL(publicUrl).origin;
  const strictFlags = strict
    ? ` --apply --kernel-policy ${policy} --kernel-principal ${principal} --kernel-store-id ${storeId}`
    : '';
  if (client === 'instinct') {
    return {
      portalUrl: 'https://app.instinct.com/workspace',
      endpointUrl: `${origin}/mcp`,
      poppyUrl: `${origin}/.well-known/poppy.json`,
      transport: 'streamable-http',
      authHeader: 'Authorization: Bearer <YOUR_STATESET_API_KEY>',
      startCommand: `npx -y -p @stateset/cli stateset-mcp-http --host 0.0.0.0 --port 8090 --db ${db} --profile ${profile} --public-url ${origin} --allowed-host ${new URL(origin).hostname} --api-key-file /run/secrets/stateset-mcp-keys.txt${strictFlags}`,
    };
  }
  return {
    portalUrl: 'https://muse.ai/platform',
    endpointUrl: `${origin}/openapi.json`,
    poppyUrl: `${origin}/.well-known/poppy.json`,
    transport: 'openapi-3.1',
    authHeader: 'Authorization: Bearer <YOUR_STATESET_API_KEY>',
    startCommand: `npx -y -p @stateset/cli stateset-muse --host 0.0.0.0 --port 8092 --db ${db} --public-url ${origin} --api-key-file /run/secrets/muse-keys.txt${strictFlags}`,
  };
}

export function runInstallMcp({
  clients = [],
  all = false,
  publicUrl = 'https://commerce.example.com',
  db = './store.db',
  profile = 'core',
  strict = false,
  policy = './kernel-policy.json',
  principal = './kernel-principal.json',
  storeId = 'store:production',
  configPath = null,
  uninstall = false,
  apply = false,
  clientMap = resolveClientPaths(),
} = {}) {
  let targets = [...clients];
  if (all) {
    const detected = detectInstalledClients(clientMap);
    targets = detected.length > 0 ? detected : ['cursor', 'claude-desktop'];
  }
  if (targets.length === 0) {
    const detected = detectInstalledClients(clientMap);
    targets = detected.length > 0 ? detected : ['claude-desktop', 'cursor', 'vscode'];
  }

  const uniqueTargets = [...new Set(targets)];
  if (configPath && uniqueTargets.length !== 1) {
    throw new Error('--config-path can only be used with a single --client');
  }

  const args = buildMcpArgs({ db, profile, strict, policy, principal, storeId });
  const results = [];

  for (const id of uniqueTargets) {
    const baseInfo = clientMap[id];
    if (!baseInfo) {
      throw new Error(`Unknown client "${id}". Supported: ${Object.keys(clientMap).join(', ')}`);
    }
    if (baseInfo.format === 'remote-guide') {
      const guide = buildRemoteGuide({
        client: id,
        publicUrl,
        db,
        profile,
        strict,
        policy,
        principal,
        storeId,
      });
      results.push({
        client: id,
        label: baseInfo.label,
        filePath: null,
        mode: 'remote-guide',
        action: 'guide',
        changed: false,
        written: false,
        backupPath: null,
        remoteGuide: guide,
      });
      continue;
    }
    const info = configPath ? { ...baseInfo, path: path.resolve(configPath) } : baseInfo;
    const plan = planClientUpdate(info, args, { uninstall });

    let applied = { written: false, backupPath: null };
    if (apply && plan.changed) {
      applied = applyClientPlan(plan);
    }

    results.push({
      client: id,
      label: info.label,
      filePath: plan.filePath,
      mode: apply ? 'apply' : 'preview',
      action: plan.action,
      changed: plan.changed,
      written: applied.written,
      backupPath: applied.backupPath,
      previewConfig: plan.nextContent,
    });
  }

  return {
    ok: true,
    version: CLI_VERSION,
    serverName: SERVER_NAME,
    mode: apply ? 'apply' : 'preview',
    strict,
    profile,
    db,
    args,
    results,
  };
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);

if (isMain) {
  const { values } = parseArgs({
    options: {
      client: { type: 'string', multiple: true },
      all: { type: 'boolean', default: false },
      'public-url': { type: 'string', default: 'https://commerce.example.com' },
      db: { type: 'string', default: './store.db' },
      profile: { type: 'string', default: 'core' },
      strict: { type: 'boolean', default: false },
      policy: { type: 'string', default: './kernel-policy.json' },
      principal: { type: 'string', default: './kernel-principal.json' },
      'store-id': { type: 'string', default: 'store:production' },
      'config-path': { type: 'string' },
      uninstall: { type: 'boolean', default: false },
      apply: { type: 'boolean', default: false },
      json: { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'v', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
    strict: true,
  });

  if (values.version) {
    console.log(`stateset-install-mcp v${CLI_VERSION}`);
    process.exit(0);
  }
  if (values.help) {
    console.log(HELP);
    process.exit(0);
  }

  const report = runInstallMcp({
    clients: values.client || [],
    all: values.all,
    publicUrl: values['public-url'],
    db: values.db,
    profile: values.profile,
    strict: values.strict,
    policy: values.policy,
    principal: values.principal,
    storeId: values['store-id'],
    configPath: values['config-path'] || null,
    uninstall: values.uninstall,
    apply: values.apply,
  });

  if (values.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    const modeTag = report.mode === 'apply' ? 'APPLIED' : 'PREVIEW ONLY (pass --apply to write)';
    console.log(`\nStateSet iCommerce MCP Installer v${CLI_VERSION} — ${modeTag}\n`);
    for (const r of report.results) {
      if (r.remoteGuide) {
        console.log(`  [${r.label}]`);
        console.log(`    Portal:    ${r.remoteGuide.portalUrl}`);
        console.log(`    Endpoint:  ${r.remoteGuide.endpointUrl}`);
        console.log(`    Poppy:     ${r.remoteGuide.poppyUrl}`);
        console.log(`    Auth:      ${r.remoteGuide.authHeader}`);
        console.log(`    Start cmd: ${r.remoteGuide.startCommand}`);
        continue;
      }
      const status = r.written
        ? `WRITTEN${r.backupPath ? ` (backup: ${r.backupPath})` : ''}`
        : r.changed
          ? `WOULD ${r.action.toUpperCase()}`
          : 'ALREADY UP TO DATE';
      console.log(`  [${r.label}] ${status}`);
      console.log(`    Path: ${r.filePath}`);
    }
    if (report.mode === 'preview') {
      console.log(
        `\nPreview safety: writes are disabled until you pass --apply.\n` +
          `Also works in Claude Code directly:\n` +
          `  claude mcp add ${SERVER_NAME} -- npx ${report.args.join(' ')}\n`,
      );
    } else {
      console.log('\nRestart your MCP client(s) to load StateSet iCommerce tools.\n');
    }
  }
}
