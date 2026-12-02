#!/usr/bin/env node
/**
 * stateset-mcp-canonical — Ultra-compact 9-tool MCP server (8 canonical economic
 * verbs + progressive catalog discovery) with built-in spend guardrails.
 *
 * Usage:
 *   stateset-mcp-canonical --db ./store.db
 *   stateset-mcp-canonical --db ./store.db --apply --autonomous-max 250 --hard-max 1000
 */

import { parseArgs } from 'node:util';
import { runMain } from '../src/graceful-shutdown.js';
import { CLI_VERSION } from '../src/config.js';

const HELP = `
StateSet Canonical Commerce MCP Server (stdio or Streamable HTTP, 9 tools)  v${CLI_VERSION}

Usage:
  stateset-mcp-canonical [options]
  stateset-mcp-canonical --http --port 8091 [options]

Options:
  --db <path>                SQLite database path (default: ./store.db, env DB_PATH)
  --apply                    Enable mutating verbs (default: preview-only)
  --http                     Serve over MCP Streamable HTTP (/mcp, /health) instead of stdio
  --host <addr>              HTTP bind host (default: 127.0.0.1; loopback-only by default)
  --port <num>               HTTP bind port (default: 8091)
  --allow-remote             Allow non-loopback HTTP bind (requires --token)
  --token <secret>           Bearer / X-API-Key token protecting /mcp
  --autonomous-max <amount>  Exact-decimal autonomous spend limit; above requires approval
  --hard-max <amount>        Exact-decimal hard spend cap; above is denied fail-closed
  --approvals-dir <dir>      Persist escalated approval requests to this directory
  --webhook-url <url>        Optional Slack or generic webhook URL for approval escalations
  --webhook-format <fmt>     generic | slack (default: generic)
  --studio-url <url>         Studio callback base URL (e.g. http://127.0.0.1:4173)
  --webhook-secret-env <var> Env var holding HMAC secret (default: STATESET_APPROVAL_SECRET)
  --agent-id <id>            Operator-owned agent identity (default: agent:mcp-canonical)
  --principal-id <id>        Delegating principal identity (default: operator:local)
  --strict-protocol          Serve ONLY MCP 2026-07-28; reject 2025-era clients
  -v, --version              Show version
  -h, --help                 Show this help
`;

async function main() {
  const { values } = parseArgs({
    options: {
      db: { type: 'string' },
      apply: { type: 'boolean', default: false },
      http: { type: 'boolean', default: false },
      host: { type: 'string', default: '127.0.0.1' },
      port: { type: 'string', default: '8091' },
      'allow-remote': { type: 'boolean', default: false },
      token: { type: 'string' },
      'autonomous-max': { type: 'string' },
      'hard-max': { type: 'string' },
      'approvals-dir': { type: 'string' },
      'webhook-url': { type: 'string' },
      'webhook-format': { type: 'string', default: 'generic' },
      'studio-url': { type: 'string' },
      'webhook-secret-env': { type: 'string', default: 'STATESET_APPROVAL_SECRET' },
      'agent-id': { type: 'string', default: 'agent:mcp-canonical' },
      'principal-id': { type: 'string', default: 'operator:local' },
      'strict-protocol': { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'v', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });

  if (values.version) {
    console.log(`stateset-mcp-canonical v${CLI_VERSION}`);
    process.exit(0);
  }
  if (values.help) {
    console.error(HELP);
    process.exit(0);
  }

  const [{ Commerce }, { createCanonicalMcpServer, createCanonicalMcpHttpServer }] =
    await Promise.all([import('@stateset/embedded'), import('../src/mcp/canonical-mcp-server.js')]);

  const dbPath = values.db || process.env.DB_PATH || './store.db';
  const commerce = new Commerce(dbPath);

  let onApprovalRequired = null;
  if (values['approvals-dir'] || values['webhook-url']) {
    const [
      pathMod,
      cryptoMod,
      {
        ApprovalQueue,
        ApprovalChain,
        ApprovalTier,
        ApprovalWebhookNotifier,
        GovernedApprovalBridge,
      },
    ] = await Promise.all([
      import('node:path'),
      import('node:crypto'),
      import('../src/approvals/index.js'),
    ]);
    const queue = new ApprovalQueue({
      storePath: values['approvals-dir'] ? pathMod.resolve(values['approvals-dir']) : null,
    });
    queue.registerChain(
      new ApprovalChain({
        name: 'Canonical MCP Escalation',
        domain: 'orders',
        tiers: [
          new ApprovalTier({
            level: 1,
            name: 'Operator',
            approvers: [values['principal-id']],
            requiredApprovals: 1,
          }),
        ],
      }),
    );
    const secret =
      process.env[values['webhook-secret-env']] || cryptoMod.randomBytes(32).toString('hex');
    const notifier = values['webhook-url']
      ? new ApprovalWebhookNotifier({
          url: values['webhook-url'],
          format: values['webhook-format'] === 'slack' ? 'slack' : 'generic',
          signingSecret: secret,
          callbackBaseUrl: values['studio-url'] || null,
          defaultApproverId: values['principal-id'],
        })
      : null;
    const bridge = new GovernedApprovalBridge({ queue, signingSecret: secret, notifier });
    onApprovalRequired = async (verb, ctx) =>
      bridge.suspendAction({
        domain: 'orders',
        title: `MCP ${verb} (${ctx.currency} ${ctx.amount})`,
        description: `Agent ${ctx.agentId} requested ${verb} above autonomous spend limit`,
        amount: ctx.amount ? Number(ctx.amount) : null,
        requestedBy: ctx.agentId,
        actionPayload: { verb, input: ctx.input, idempotencyKey: ctx.idempotencyKey },
      });
  }

  if (values.http) {
    const port = Number.parseInt(values.port, 10);
    if (!Number.isFinite(port) || port < 0 || port > 65535) {
      console.error(`Invalid --port: ${values.port}`);
      process.exit(2);
    }
    const server = createCanonicalMcpHttpServer({
      commerce,
      host: values.host,
      port,
      allowRemote: values['allow-remote'],
      authToken: values.token || null,
      strictProtocol: values['strict-protocol'],
      allowApply: values.apply,
      agentId: values['agent-id'],
      principalId: values['principal-id'],
      autonomousMax: values['autonomous-max'] ?? null,
      hardMax: values['hard-max'] ?? null,
      onApprovalRequired,
    });
    const info = await server.start();
    console.error(
      `[stateset-mcp-canonical] serving 9 canonical tools over Streamable HTTP at ${info.mcpUrl} (db: ${dbPath}, writes: ${
        values.apply ? 'ENABLED' : 'preview-only'
      })`,
    );
    return;
  }

  const { serveStdio } = await import('@modelcontextprotocol/server/stdio');

  serveStdio(
    () =>
      createCanonicalMcpServer({
        commerce,
        allowApply: values.apply,
        agentId: values['agent-id'],
        principalId: values['principal-id'],
        autonomousMax: values['autonomous-max'] ?? null,
        hardMax: values['hard-max'] ?? null,
        onApprovalRequired,
      }),
    {
      legacy: values['strict-protocol'] ? 'reject' : 'serve',
      onerror: (error) => console.error(`[stateset-mcp-canonical] ${error.message}`),
    },
  );

  console.error(
    `[stateset-mcp-canonical] serving 9 canonical tools over stdio (db: ${dbPath}, writes: ${
      values.apply ? 'ENABLED' : 'preview-only'
    })`,
  );
}

runMain('stateset-mcp-canonical', main);
