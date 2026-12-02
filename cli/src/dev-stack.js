/**
 * Unified 60-Second Local Dev Stack (`stateset-dev`)
 *
 * Seeds an embedded SQLite commerce store (catalog, inventory, customers,
 * sample order, General Ledger Chart of Accounts + open current accounting
 * period) and orchestrates:
 *   - `stateset-mcp-http` (Stateless Streamable HTTP MCP, protocol 2026-07-28)
 *   - `stateset-studio`   (Local Operator Control Console & Receipt Verifier)
 *
 * Loopback-only by default (127.0.0.1) with clean teardown on SIGINT/SIGTERM.
 */

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MCP_HTTP_BIN = path.resolve(__dirname, '../bin/stateset-mcp-http.js');
const STUDIO_BIN = path.resolve(__dirname, '../bin/stateset-studio.js');

const SEED_CATALOG = [
  { sku: 'WIDGET-PRO', name: 'StateSet Pro Widget', price: 49.99, qty: 100 },
  { sku: 'SENSOR-X1', name: 'Industrial Telemetry Sensor', price: 129.5, qty: 50 },
  { sku: 'HUB-EDGE', name: 'Local Edge Commerce Hub', price: 249.0, qty: 25 },
];

const SEED_CUSTOMERS = [
  { email: 'ada@stateset.dev', firstName: 'Ada', lastName: 'Lovelace' },
  { email: 'grace@stateset.dev', firstName: 'Grace', lastName: 'Hopper' },
];

/**
 * Idempotently seed a SQLite store with sample catalog, inventory, customers,
 * and an initialized General Ledger with an open period for the current month.
 *
 * @param {Object} commerce
 */
export async function seedDevStore(commerce) {
  const existingProducts = await commerce.products.list();
  const createdProducts = [];
  if (existingProducts.length === 0) {
    for (const item of SEED_CATALOG) {
      const product = await commerce.products.create({
        name: item.name,
        description: `Demo catalog item (${item.sku})`,
        variants: [{ sku: item.sku, price: item.price, isDefault: true }],
      });
      await commerce.products.activate?.(product.id);
      await commerce.inventory.createItem({
        sku: item.sku,
        name: item.name,
        initialQuantity: item.qty,
      });
      createdProducts.push({ product, sku: item.sku, price: item.price, name: item.name });
    }
  }

  const existingCustomers = await commerce.customers.list();
  const createdCustomers = [];
  if (existingCustomers.length === 0) {
    for (const c of SEED_CUSTOMERS) {
      const created = await commerce.customers.create(c);
      createdCustomers.push(created);
    }
  }

  const existingOrders = await commerce.orders.list();
  let seededOrders = 0;
  if (existingOrders.length === 0 && createdCustomers.length > 0 && createdProducts.length > 0) {
    const first = createdProducts[0];
    await commerce.orders.create({
      customerId: createdCustomers[0].id,
      currency: 'USD',
      items: [
        {
          productId: first.product.id,
          sku: first.sku,
          name: first.name,
          quantity: 2,
          unitPrice: first.price,
        },
      ],
    });
    seededOrders = 1;
  }

  let glAccounts = 0;
  let openPeriodName = null;
  if (typeof commerce.generalLedger?.listAccounts === 'function') {
    const accounts = await commerce.generalLedger.listAccounts();
    if (
      accounts.length === 0 &&
      typeof commerce.generalLedger.initializeChartOfAccounts === 'function'
    ) {
      const init = await commerce.generalLedger.initializeChartOfAccounts();
      glAccounts = init.length;
    } else {
      glAccounts = accounts.length;
    }
    if (typeof commerce.generalLedger.createPeriod === 'function') {
      const now = new Date();
      const year = now.getUTCFullYear();
      const month = now.getUTCMonth() + 1;
      const startDate = `${year}-${String(month).padStart(2, '0')}-01`;
      const lastDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
      const endDate = `${year}-${String(month).padStart(2, '0')}-${String(lastDay).padStart(2, '0')}`;
      openPeriodName = `${year}-${String(month).padStart(2, '0')}`;
      try {
        const period = await commerce.generalLedger.createPeriod({
          periodName: openPeriodName,
          fiscalYear: year,
          periodNumber: month,
          startDate,
          endDate,
        });
        await commerce.generalLedger.openPeriod(period.id);
      } catch {
        // Period already exists on a restarted DB
      }
    }
  }

  return {
    products: existingProducts.length || createdProducts.length,
    customers: existingCustomers.length || createdCustomers.length,
    orders: existingOrders.length || seededOrders,
    glAccounts,
    openPeriodName,
  };
}

/**
 * Generate ready-to-paste connection snippets for MCP clients, personal agents
 * (Instinct & Meta Muse via Poppy v1.0), and SDKs.
 */
export function buildConnectionSnippets({ mcpUrl, studioUrl, dbPath }) {
  const poppyUrl = `${mcpUrl}/.well-known/poppy.json`;
  return {
    mcpUrl,
    studioUrl,
    poppyUrl,
    dbPath,
    claudeDesktopConfig: {
      mcpServers: {
        'stateset-dev': { url: `${mcpUrl}/mcp` },
      },
    },
    instinctConfig: {
      mcpUrl: `${mcpUrl}/mcp`,
      poppyDiscoveryUrl: poppyUrl,
      protocolRevision: '2026-07-28',
    },
    curlHealth: `curl -s ${mcpUrl}/health`,
    curlPoppy: `curl -s ${poppyUrl}`,
    poppyCheckCmd: `npx -y -p @stateset/cli stateset-poppy-check ${mcpUrl}`,
    museConnectorCmd: `npx -y -p @stateset/cli stateset-muse --db ${JSON.stringify(dbPath)} --public-url ${mcpUrl} --enable-oauth`,
    nodeSnippet: `import { Commerce } from '@stateset/embedded';\nconst commerce = new Commerce(${JSON.stringify(dbPath)});`,
    pythonSnippet: `from stateset_embedded import Commerce\ncommerce = Commerce(${JSON.stringify(dbPath)})`,
    goSnippet: `commerce, err := stateset.New(${JSON.stringify(dbPath)})`,
  };
}

async function waitForUrl(url, child, getStderr, timeoutMs = 30_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`Child process exited (${child.exitCode}): ${getStderr()}`);
    }
    try {
      const res = await fetch(url);
      if (res.ok) return true;
    } catch {
      // still starting
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`Timed out waiting for ${url}: ${getStderr()}`);
}

/**
 * Boot the unified local dev stack (seeded SQLite + MCP HTTP + Studio).
 */
export async function startDevStack({
  Commerce,
  dbPath,
  host = '127.0.0.1',
  mcpPort = 8090,
  studioPort = 4780,
  seed = true,
  profile = 'core',
  apply = false,
  enableOauth = false,
  requireDpop = false,
  kernelPolicy = null,
  kernelPrincipal = null,
  kernelStoreId = null,
}) {
  fs.mkdirSync(path.dirname(path.resolve(dbPath)), { recursive: true });

  let seedSummary = null;
  if (seed) {
    const commerce = new Commerce(dbPath);
    try {
      seedSummary = await seedDevStore(commerce);
    } finally {
      await commerce.close?.();
    }
  }

  const mcpUrl = `http://${host}:${mcpPort}`;
  const studioUrl = `http://${host}:${studioPort}`;
  const poppyUrl = `${mcpUrl}/.well-known/poppy.json`;

  const mcpArgs = [
    MCP_HTTP_BIN,
    '--host',
    host,
    '--port',
    String(mcpPort),
    '--db',
    dbPath,
    '--profile',
    profile,
    '--no-seed',
  ];
  if (apply) {
    mcpArgs.push('--apply');
    if (kernelPolicy) mcpArgs.push('--kernel-policy', kernelPolicy);
    if (kernelPrincipal) mcpArgs.push('--kernel-principal', kernelPrincipal);
    if (kernelStoreId) mcpArgs.push('--kernel-store-id', kernelStoreId);
  }
  if (enableOauth) {
    mcpArgs.push('--enable-oauth', '--public-url', mcpUrl);
    if (requireDpop) mcpArgs.push('--require-dpop');
  }

  const studioArgs = [
    STUDIO_BIN,
    '--host',
    host,
    '--port',
    String(studioPort),
    '--db',
    dbPath,
    '--mcp-url',
    mcpUrl,
  ];

  const mcpChild = spawn(process.execPath, mcpArgs, { stdio: ['ignore', 'pipe', 'pipe'] });
  const studioChild = spawn(process.execPath, studioArgs, { stdio: ['ignore', 'pipe', 'pipe'] });

  let mcpStderr = '';
  let studioStderr = '';
  mcpChild.stderr.on('data', (c) => {
    mcpStderr += c.toString();
  });
  studioChild.stderr.on('data', (c) => {
    studioStderr += c.toString();
  });

  const stop = async () => {
    for (const child of [mcpChild, studioChild]) {
      if (child && !child.killed && child.exitCode === null) {
        child.kill('SIGTERM');
        await new Promise((resolve) => {
          child.once('exit', resolve);
          setTimeout(resolve, 2500);
        });
      }
    }
  };

  try {
    await Promise.all([
      waitForUrl(`${mcpUrl}/health`, mcpChild, () => mcpStderr),
      waitForUrl(`${studioUrl}/api/health`, studioChild, () => studioStderr),
    ]);
  } catch (err) {
    await stop();
    throw err;
  }

  return {
    mcpUrl,
    studioUrl,
    poppyUrl,
    dbPath,
    seedSummary,
    snippets: buildConnectionSnippets({ mcpUrl, studioUrl, dbPath }),
    stop,
  };
}
