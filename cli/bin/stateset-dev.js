#!/usr/bin/env node
/**
 * StateSet iCommerce Unified Local Dev Stack (`stateset-dev`)
 *
 * One-command 60-second onboarding: creates/seeds a local SQLite commerce store
 * (catalog, inventory, customers, sample order, General Ledger CoA + open period)
 * and boots Streamable HTTP MCP (2026-07-28) + StateSet Studio side by side.
 */

import path from 'node:path';
import { parseArgs } from 'node:util';
import { Commerce } from '@stateset/embedded';
import { CLI_VERSION } from '../src/config.js';
import { startDevStack } from '../src/dev-stack.js';

const HELP = `
StateSet iCommerce Unified Local Dev Stack  v${CLI_VERSION}

USAGE:
  stateset-dev [options]

OPTIONS:
  --db <path>          SQLite store path (default: ./stateset-dev.db)
  --host <host>        Bind host (default: 127.0.0.1)
  --mcp-port <port>          MCP Streamable HTTP port (default: 8090)
  --studio-port <port>       StateSet Studio dashboard port (default: 4780)
  --profile <name>           MCP tool profile (default: core)
  --apply                    Enable governed/mutable MCP writes (preview-only by default)
  --enable-oauth             Enable embedded OAuth 2.0 PKCE + DPoP broker on MCP HTTP
  --require-dpop             Require RFC 9449 DPoP proof on OAuth-protected MCP requests
  --kernel-policy <path>     Operator-owned kernel policy JSON (enables strict governed mode)
  --kernel-principal <path>  Operator-owned kernel principal JSON
  --kernel-store-id <id>     Store ID bound to strict kernel commands
  --no-seed                  Start with an empty database
  --self-test                Boot stack, verify health endpoints, print JSON, and exit cleanly
  --json                     Print connection info as JSON
  -h, --help                 Show this help
`;

const { values } = parseArgs({
  options: {
    db: { type: 'string', default: './stateset-dev.db' },
    host: { type: 'string', default: '127.0.0.1' },
    'mcp-port': { type: 'string', default: '8090' },
    'studio-port': { type: 'string', default: '4780' },
    profile: { type: 'string', default: 'core' },
    apply: { type: 'boolean', default: false },
    'enable-oauth': { type: 'boolean', default: false },
    'require-dpop': { type: 'boolean', default: false },
    'kernel-policy': { type: 'string' },
    'kernel-principal': { type: 'string' },
    'kernel-store-id': { type: 'string' },
    'no-seed': { type: 'boolean', default: false },
    'self-test': { type: 'boolean', default: false },
    json: { type: 'boolean', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  strict: true,
});

if (values.help) {
  console.log(HELP);
  process.exit(0);
}

const stack = await startDevStack({
  Commerce,
  dbPath: path.resolve(values.db),
  host: values.host,
  mcpPort: Number.parseInt(values['mcp-port'], 10),
  studioPort: Number.parseInt(values['studio-port'], 10),
  seed: !values['no-seed'],
  profile: values.profile,
  apply: values.apply,
  enableOauth: values['enable-oauth'],
  requireDpop: values['require-dpop'],
  kernelPolicy: values['kernel-policy'] ? path.resolve(values['kernel-policy']) : null,
  kernelPrincipal: values['kernel-principal'] ? path.resolve(values['kernel-principal']) : null,
  kernelStoreId: values['kernel-store-id'] || null,
});

if (values.json || values['self-test']) {
  console.log(
    JSON.stringify(
      {
        ok: true,
        version: CLI_VERSION,
        dbPath: stack.dbPath,
        mcpUrl: stack.mcpUrl,
        poppyUrl: stack.poppyUrl,
        studioUrl: stack.studioUrl,
        seedSummary: stack.seedSummary,
        snippets: stack.snippets,
      },
      null,
      2,
    ),
  );
} else {
  console.log(`\nStateSet iCommerce Dev Stack v${CLI_VERSION} ready!\n`);
  console.log(`  Store DB:   ${stack.dbPath}`);
  console.log(
    `  MCP HTTP:   ${stack.mcpUrl}/mcp  (protocol 2026-07-28, health: ${stack.mcpUrl}/health)`,
  );
  console.log(`  Poppy v1.0: ${stack.poppyUrl}  (Instinct & Meta Muse discovery)`);
  console.log(`  Studio UI:  ${stack.studioUrl}`);
  if (stack.seedSummary) {
    console.log(
      `  Seeded:     ${stack.seedSummary.products} products, ${stack.seedSummary.customers} customers, ${stack.seedSummary.orders} order, ${stack.seedSummary.glAccounts} GL accounts (open period ${stack.seedSummary.openPeriodName})`,
    );
  }
  console.log('\nClaude Desktop / Cursor MCP config:');
  console.log(JSON.stringify(stack.snippets.claudeDesktopConfig, null, 2));
  console.log(`\nCheck Poppy readiness score:\n  ${stack.snippets.poppyCheckCmd}`);
  console.log('\nPress Ctrl+C to stop.');
}

if (values['self-test']) {
  await stack.stop();
  process.exit(0);
}

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, async () => {
    await stack.stop();
    process.exit(0);
  });
}
