#!/usr/bin/env node
/**
 * Local & Hosted Interactive Playground server for StateSet iCommerce.
 *
 * Serves:
 *   /                 → playground/
 *   /atlas/           → examples/agentic-3d-atlas/
 *   /api/demo-store.db → On-demand real SQLite 3 store file seeded with
 *                        products, inventory, an order, a governed payment,
 *                        a balanced double-entry GL journal entry, and sealed
 *                        SHA-256 Trust Kernel receipts that visitors can
 *                        download and keep.
 *
 * Usage:
 *   npm run playground
 *   node playground/serve.mjs
 *   node playground/serve.mjs --self-test
 */

import assert from 'node:assert/strict';
import { createHash, randomUUID } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const atlasDir = path.join(repoRoot, 'examples', 'agentic-3d-atlas');
const require = createRequire(import.meta.url);

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
};

function loadEmbedded() {
  try {
    return require(path.join(repoRoot, 'bindings', 'node'));
  } catch {
    return require('@stateset/embedded');
  }
}

/**
 * Mint a fresh, self-contained SQLite 3 store file seeded with a real catalog,
 * order, governed payment receipt, and balanced double-entry GL journal entry.
 */
export async function buildDownloadableDemoStore() {
  const { Commerce } = loadEmbedded();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-playground-db-'));
  const dbPath = path.join(dir, 'live.db');
  const snapPath = path.join(dir, 'stateset-demo-store.db');
  const commerce = new Commerce(dbPath);
  try {
    const items = [
      { sku: 'SQLITE-CAP', name: 'SQLite of Commerce Cap', price: 29.0, stock: 25 },
      { sku: 'KERNEL-TEE', name: 'Trust Kernel Heavy Tee', price: 42.5, stock: 18 },
      { sku: 'RUST-MUG', name: '19µs Ceramic Espresso Mug', price: 18.75, stock: 40 },
    ];
    const products = [];
    for (const item of items) {
      const product = await commerce.products.create({
        name: item.name,
        description: `Playground starter SKU ${item.sku}`,
        variants: [{ sku: item.sku, name: 'Default', price: item.price }],
      });
      await commerce.products.activate(product.id);
      await commerce.inventory.createItem({
        sku: item.sku,
        name: item.name,
        initialQuantity: item.stock,
      });
      products.push({ ...item, id: product.id });
    }

    const caps = ['customers.create', 'payments.create', 'payments.complete'];
    const policy = {
      version: 'playground-v1',
      trusted_authority_keys: {},
      commands: Object.fromEntries(
        caps.map((cap) => [
          cap,
          {
            required_capabilities: [cap],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: ['tenant:playground'],
            allowed_store_ids: ['store:playground'],
            requires_agent_delegation: true,
            requires_signed_authority: false,
          },
        ]),
      ),
    };
    const nowMs = Date.now();
    await commerce.provisionEconomicBudget({
      budget_id: 'budget:playground',
      principal_id: 'agent:playground',
      tenant_id: 'tenant:playground',
      store_id: 'store:playground',
      limit: { amount: '500.00', currency: 'USD' },
      valid_from: new Date(nowMs - 60_000).toISOString(),
      expires_at: new Date(nowMs + 30 * 86_400_000).toISOString(),
    });

    const runKernel = (commandType, payload, commitment) =>
      commerce.executeKernelCommand(
        {
          contract_version: '1.0',
          command_id: randomUUID(),
          idempotency_key: randomUUID(),
          command_type: commandType,
          store_id: 'store:playground',
          policy_version: 'playground-v1',
          principal: {
            id: 'agent:playground',
            kind: 'agent',
            tenant_id: 'tenant:playground',
            delegated_by: 'operator:playground',
            capabilities: caps,
          },
          payload,
          ...(commitment ? { commitment } : {}),
          mode: 'apply',
          issued_at: new Date().toISOString(),
        },
        policy,
      );

    const cust = await runKernel('customers.create', {
      email: 'visitor@stateset.local',
      first_name: 'Playground',
      last_name: 'Builder',
    });
    const order = await commerce.orders.create({
      customerId: cust.result.id,
      currency: 'USD',
      items: [
        {
          productId: products[0].id,
          sku: products[0].sku,
          name: products[0].name,
          quantity: 1,
          unitPriceExact: '29.00',
        },
        {
          productId: products[1].id,
          sku: products[1].sku,
          name: products[1].name,
          quantity: 1,
          unitPriceExact: '42.50',
        },
      ],
    });
    const pay = await runKernel(
      'payments.create',
      {
        order_id: order.id,
        customer_id: cust.result.id,
        amount: '71.50',
        currency: 'USD',
        payment_method: 'credit_card',
      },
      { budget_id: 'budget:playground', amount: { amount: '71.50', currency: 'USD' } },
    );
    await runKernel('payments.complete', { payment_id: pay.result.id });

    // Post balanced double-entry GL journal entry for the $71.50 order
    const accounts = await commerce.generalLedger.initializeChartOfAccounts();
    const cashAcc = accounts.find((a) => a.accountNumber === '1010');
    const revAcc = accounts.find((a) => a.accountNumber === '4010');
    const year = new Date().getUTCFullYear();
    const period = await commerce.generalLedger.createPeriod({
      periodName: `FY${year}-PLAYGROUND`,
      fiscalYear: year,
      periodNumber: 1,
      startDate: `${year}-01-01`,
      endDate: `${year}-12-31`,
    });
    await commerce.generalLedger.openPeriod(period.id);
    await commerce.generalLedger.createJournalEntry({
      entryDate: new Date().toISOString().slice(0, 10),
      description: `Playground Order ${order.orderNumber} settled`,
      lines: [
        { accountId: cashAcc.id, debitAmount: '71.50', description: 'Cash settled' },
        { accountId: revAcc.id, creditAmount: '71.50', description: 'Sales revenue' },
      ],
      autoPost: true,
    });

    const report = await commerce.maintenance.backup(snapPath);
    const bytes = fs.readFileSync(report.backupPath);
    return { bytes, manifest: report.manifest };
  } finally {
    await commerce.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

function serveStatic(baseDir, relPath, res) {
  const safeRel = relPath === '' || relPath.endsWith('/') ? `${relPath}index.html` : relPath;
  const fullPath = path.resolve(baseDir, safeRel);
  if (
    !fullPath.startsWith(baseDir) ||
    !fs.existsSync(fullPath) ||
    fs.statSync(fullPath).isDirectory()
  ) {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
    return;
  }
  const ext = path.extname(fullPath);
  res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
  fs.createReadStream(fullPath).pipe(res);
}

export function createPlaygroundServer() {
  return http.createServer(async (req, res) => {
    const urlPath = (req.url || '/').split('?')[0];

    if (req.method === 'GET' && urlPath === '/api/demo-store.db') {
      try {
        const { bytes, manifest } = await buildDownloadableDemoStore();
        res.writeHead(200, {
          'Content-Type': 'application/x-sqlite3',
          'Content-Length': String(bytes.length),
          'Content-Disposition': 'attachment; filename="stateset-demo-store.db"',
          'X-StateSet-Backup-SHA256': manifest.checksum,
          'X-StateSet-Schema-Version': manifest.schemaVersion,
        });
        res.end(bytes);
      } catch (err) {
        res.writeHead(500, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ ok: false, error: err instanceof Error ? err.message : String(err) }));
      }
      return;
    }

    if (urlPath === '/atlas') {
      res.writeHead(301, { Location: '/atlas/' });
      res.end();
      return;
    }

    if (urlPath.startsWith('/atlas/')) {
      serveStatic(atlasDir, urlPath.slice('/atlas/'.length), res);
      return;
    }

    serveStatic(__dirname, urlPath.replace(/^\/+/, ''), res);
  });
}

const isMain =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));

if (isMain) {
  const writeIdx = process.argv.indexOf('--write-demo-store');
  if (writeIdx !== -1) {
    const outPath = path.resolve(process.argv[writeIdx + 1] || 'stateset-demo-store.db');
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    const { bytes, manifest } = await buildDownloadableDemoStore();
    fs.writeFileSync(outPath, bytes);
    console.log(
      `Wrote ${outPath} (${Math.round(bytes.length / 1024)}KB, sha256=${manifest.checksum})`,
    );
  } else if (process.argv.includes('--self-test')) {
    const server = createPlaygroundServer();
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const port = server.address().port;
    const base = `http://127.0.0.1:${port}`;
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pg-test-'));
    try {
      const html = await fetch(`${base}/`).then((r) => r.text());
      assert.match(html, /StateSet iCommerce/);
      assert.match(html, /id="downloadStoreBtn"/);
      const appJs = await fetch(`${base}/app.js`).then((r) => r.text());
      assert.match(appJs, /\.\/api\/demo-store\.db/);

      const dbRes = await fetch(`${base}/api/demo-store.db`);
      assert.equal(dbRes.status, 200);
      assert.equal(dbRes.headers.get('content-type'), 'application/x-sqlite3');
      const sha = dbRes.headers.get('x-stateset-backup-sha256');
      const bytes = Buffer.from(await dbRes.arrayBuffer());
      assert.equal(bytes.subarray(0, 16).toString('utf8'), 'SQLite format 3\0');
      assert.equal(createHash('sha256').update(bytes).digest('hex'), sha);

      const filePath = path.join(tmp, 'stateset-demo-store.db');
      fs.writeFileSync(filePath, bytes);
      const { Commerce, KernelAudit } = loadEmbedded();
      const reopened = new Commerce(filePath);
      try {
        assert.equal((await reopened.products.list()).length, 3);
        assert.equal((await reopened.orders.list()).length, 1);
        const year = new Date().getUTCFullYear();
        const tb = await reopened.generalLedger.getTrialBalance(`${year}-12-31`);
        assert.equal(tb.isBalanced, true);
        assert.equal(tb.totalDebitsExact, '71.50');
        const bundleJson = await reopened.kernelAudit.exportBundle();
        assert.equal(JSON.parse(await KernelAudit.verifyBundle(bundleJson)).valid, true);
      } finally {
        await reopened.close();
      }
      console.log(
        `PLAYGROUND SELF-TEST: PASS (stateset-demo-store.db=${Math.round(bytes.length / 1024)}KB, 3 SKUs, 1 order, $71.50 balanced GL, SHA-256 audit chain verified)`,
      );
    } finally {
      await new Promise((resolve) => server.close(resolve));
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  } else {
    const PORT = Number(process.env.PORT || 4174);
    const HOST = process.env.HOST || '127.0.0.1';
    const server = createPlaygroundServer();
    server.listen(PORT, HOST, () => {
      console.log(`StateSet iCommerce Interactive Playground → http://${HOST}:${PORT}`);
      console.log(`Downloadable Real SQLite Store          → http://${HOST}:${PORT}/api/demo-store.db`);
      console.log(`3D Agentic Commerce Architecture Atlas  → http://${HOST}:${PORT}/atlas/`);
    });
  }
}
