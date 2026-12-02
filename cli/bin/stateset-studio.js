#!/usr/bin/env node
/**
 * stateset-studio — Zero-setup local web inspector for any StateSet SQLite store.
 *
 * Usage:
 *   stateset-studio --db ./store.db
 *   stateset studio --db ./store.db --port 4173
 */

import path from 'node:path';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';
import { installShutdownHandlers } from '../src/graceful-shutdown.js';

installShutdownHandlers('stateset-studio');

const HELP = `
stateset-studio - Zero-setup local inspector for StateSet iCommerce stores

Usage:
  stateset-studio [options]
  stateset studio [options]

Options:
  --db <path>                 SQLite store path (default: ./store.db)
  --a2a-db <path>             Optional A2A SQLite store path for Recovery & Alerts inspection
  --demo                      Launch a seeded in-memory demo store with sample orders & approval
  --host <addr>               Bind address (default: 127.0.0.1; loopback-only by default)
  --port <num>                HTTP port (default: 4173)
  --allow-remote              Allow non-loopback bind (requires --token)
  --token <secret>            Bearer token protecting /api/* routes
  --approvals-dir <dir>       Optional persistent approval queue directory
  --webhook-url <url>         Optional Slack or generic webhook URL for approvals
  --webhook-format <fmt>      generic | slack (default: generic)
  --webhook-secret-env <var>  Env var holding HMAC secret (default: STATESET_APPROVAL_SECRET)
  --autonomous-max <amount>   Display configured autonomous spend threshold in Governance view
  --hard-max <amount>         Display configured hard spend cap in Governance view
  --mcp-url <url>             Optional companion MCP HTTP base URL surfaced in /api/poppy
  -v, --version               Show version
  -h, --help                  Show this help
`;

const { values } = parseArgs({
  options: {
    db: { type: 'string', default: './store.db' },
    'a2a-db': { type: 'string' },
    demo: { type: 'boolean', default: false },
    host: { type: 'string', default: '127.0.0.1' },
    port: { type: 'string', default: '4173' },
    'allow-remote': { type: 'boolean', default: false },
    token: { type: 'string' },
    'approvals-dir': { type: 'string' },
    'webhook-url': { type: 'string' },
    'webhook-format': { type: 'string', default: 'generic' },
    'webhook-secret-env': { type: 'string', default: 'STATESET_APPROVAL_SECRET' },
    'autonomous-max': { type: 'string' },
    'hard-max': { type: 'string' },
    'mcp-url': { type: 'string' },
    version: { type: 'boolean', short: 'v', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  allowPositionals: true,
});

if (values.version) {
  console.log(`stateset-studio v${CLI_VERSION}`);
  process.exit(0);
}
if (values.help) {
  console.log(HELP);
  process.exit(0);
}

const port = Number.parseInt(values.port, 10);
if (!Number.isFinite(port) || port < 0 || port > 65535) {
  console.error(`Invalid --port: ${values.port}`);
  process.exit(2);
}

const { Commerce, KernelAudit } = await import('@stateset/embedded');
const { createStudioServer } = await import('../src/studio/server.js');
const { randomBytes } = await import('node:crypto');

let a2aStore = null;
if (values['a2a-db']) {
  const { A2AStore } = await import('../src/a2a/store.js');
  a2aStore = new A2AStore({ dbPath: path.resolve(values['a2a-db']) });
  a2aStore.init();
}

let approvalBridge = null;
const enableApprovals = Boolean(values.demo || values['approvals-dir'] || values['webhook-url']);
if (enableApprovals) {
  const {
    ApprovalQueue,
    ApprovalChain,
    ApprovalTier,
    ApprovalWebhookNotifier,
    GovernedApprovalBridge,
  } = await import('../src/approvals/index.js');
  const queue = new ApprovalQueue({
    storePath: values['approvals-dir'] ? path.resolve(values['approvals-dir']) : null,
  });
  queue.registerChain(
    new ApprovalChain({
      name: 'Studio Escalation',
      domain: 'orders',
      tiers: [
        new ApprovalTier({
          level: 1,
          name: 'Finance Operator',
          approvers: ['operator:studio'],
          requiredApprovals: 1,
        }),
      ],
    }),
  );
  const secret = process.env[values['webhook-secret-env']] || randomBytes(32).toString('hex');
  const notifier = values['webhook-url']
    ? new ApprovalWebhookNotifier({
        url: values['webhook-url'],
        format: values['webhook-format'] === 'slack' ? 'slack' : 'generic',
        signingSecret: secret,
        callbackBaseUrl: `http://${values.host}:${port}`,
      })
    : null;
  approvalBridge = new GovernedApprovalBridge({ queue, signingSecret: secret, notifier });
}

const dbPath = values.demo || values.db === ':memory:' ? ':memory:' : path.resolve(values.db);
const commerce = new Commerce(dbPath);

if (values.demo) {
  const cust = await commerce.customers.create({
    email: 'ada@demo.stateset.local',
    firstName: 'Ada',
    lastName: 'Lovelace',
    acceptsMarketing: false,
  });
  const prod = await commerce.products.create({
    name: 'Analytical Engine DevKit',
    description: 'Demo SKU seeded by stateset studio --demo',
    variants: [{ sku: 'DEMO-AE-01', name: 'Analytical Engine DevKit', price: 149.0 }],
  });
  await commerce.products.update(prod.id, { status: 'active' });
  await commerce.inventory.createItem({
    sku: 'DEMO-AE-01',
    name: 'Analytical Engine DevKit',
    initialQuantity: 25,
  });
  const order = await commerce.orders.create({
    customerId: cust.id,
    items: [{ sku: 'DEMO-AE-01', name: 'Analytical Engine DevKit', quantity: 2, unitPrice: 149.0 }],
    currency: 'USD',
  });
  const payment = await commerce.payments.create({
    orderId: order.id,
    customerId: cust.id,
    amount: 298.0,
    currency: 'USD',
    paymentMethod: 'credit_card',
  });
  await commerce.payments.markCompleted(payment.id);
  if (approvalBridge) {
    await approvalBridge.suspendAction({
      domain: 'orders',
      title: 'Agent procurement order ($650.00)',
      description: 'Exceeds $250.00 autonomous limit; click Approve to release.',
      amount: 650,
      requestedBy: 'agent:procurement-demo',
      actionPayload: { sku: 'DEMO-AE-01', quantity: 4 },
      resumeFn: async (payload) => ({ released: true, ...payload }),
    });
  }
}

const studio = createStudioServer({
  commerce,
  dbLabel: values.demo ? ':memory: (demo)' : values.db,
  host: values.host,
  port,
  allowRemote: values['allow-remote'],
  authToken: values.token || null,
  approvalBridge,
  a2aStore,
  kernelAuditVerifier: KernelAudit || null,
  mcpUrl: values['mcp-url'] || null,
  governancePolicy:
    values.demo || values['autonomous-max'] || values['hard-max']
      ? {
          autonomousMax: values['autonomous-max'] ?? (values.demo ? '250.00' : null),
          hardMax: values['hard-max'] ?? (values.demo ? '1000.00' : null),
        }
      : null,
});

const info = await studio.start();
console.log(`StateSet Studio running at ${info.url} (store: ${dbPath})`);
console.log('Press Ctrl+C to stop.');
