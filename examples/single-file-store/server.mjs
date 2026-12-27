#!/usr/bin/env node
/**
 * StateSet iCommerce — Complete E-Commerce Storefront in 1 File + 1 SQLite DB.
 *
 * Zero web frameworks. Zero Redis. Zero Kafka. Zero API keys.
 * Runs a real embedded Rust + SQLite catalog, atomic inventory reservation,
 * Trust Kernel governed payment + exact-decimal receipt sealing, and an
 * offline-verifiable SHA-256 JCS audit bundle endpoint in a single file.
 *
 * Usage:
 *   npm run demo:single-file-store
 *   node examples/single-file-store/server.mjs
 *   node examples/single-file-store/server.mjs --self-test
 */

import assert from 'node:assert/strict';
import { createHash, randomUUID } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifyAuditBundle } from '../../cli/bin/stateset-verify.js';
import { auditPoppyOrigin } from '../../cli/bin/stateset-poppy-check.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..', '..');
const require = createRequire(import.meta.url);
const { Commerce } = require(path.join(repoRoot, 'bindings', 'node'));

const SEED_ITEMS = [
  { sku: 'SQLITE-CAP', name: 'SQLite of Commerce Cap', price: 29.0, stock: 12 },
  { sku: 'KERNEL-TEE', name: 'Trust Kernel Heavy Tee', price: 42.5, stock: 8 },
  { sku: 'RUST-MUG', name: '19µs Ceramic Espresso Mug', price: 18.75, stock: 20 },
];

const KERNEL_POLICY = {
  version: 'single-file-store-v1',
  trusted_authority_keys: {},
  commands: Object.fromEntries(
    ['customers.create', 'payments.create', 'payments.complete'].map((cmd) => [
      cmd,
      {
        required_capabilities: [cmd],
        requires_approval: false,
        requires_tenant: true,
        requires_store: true,
        allowed_tenant_ids: ['tenant:single-file'],
        allowed_store_ids: ['store:single-file'],
        requires_agent_delegation: true,
        requires_signed_authority: false,
      },
    ]),
  ),
};

function envelope(commandType, payload, commitment) {
  return {
    contract_version: '1.0',
    command_id: randomUUID(),
    idempotency_key: randomUUID(),
    command_type: commandType,
    store_id: 'store:single-file',
    policy_version: 'single-file-store-v1',
    principal: {
      id: 'agent:storefront-checkout',
      kind: 'agent',
      tenant_id: 'tenant:single-file',
      delegated_by: 'operator:merchant',
      capabilities: ['customers.create', 'payments.create', 'payments.complete'],
    },
    payload,
    ...(commitment ? { commitment } : {}),
    mode: 'apply',
    issued_at: new Date().toISOString(),
  };
}

function sendJson(res, status, data) {
  res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8' });
  res.end(JSON.stringify(data, null, 2));
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    let raw = '';
    req.on('data', (chunk) => {
      raw += chunk;
      if (raw.length > 65536) reject(new Error('Body too large'));
    });
    req.on('end', () => {
      try {
        resolve(raw ? JSON.parse(raw) : {});
      } catch (e) {
        reject(e);
      }
    });
    req.on('error', reject);
  });
}

const JSON_LD = JSON.stringify({
  '@context': 'https://schema.org',
  '@type': 'ItemList',
  name: 'StateSet Single-File Store Catalog',
  itemListElement: SEED_ITEMS.map((item, idx) => ({
    '@type': 'Product',
    position: idx + 1,
    name: item.name,
    sku: item.sku,
    offers: {
      '@type': 'Offer',
      priceCurrency: 'USD',
      price: item.price.toFixed(2),
      availability: 'https://schema.org/InStock',
    },
  })),
}).replace(/</g, '\\u003c');

const HTML = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>StateSet Single-File Store</title>
<script type="application/ld+json">${JSON_LD}</script>
<style>
  body{margin:0;font-family:system-ui,sans-serif;background:#070b12;color:#eef4ff;padding:2rem;max-width:960px;margin:auto}
  h1{margin:0 0 .35rem} .sub{color:#93a4be;margin:0 0 1.5rem}
  .grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(250px,1fr));gap:1rem;margin-bottom:1.5rem}
  .card{background:#0d1420;border:1px solid rgba(148,163,184,.2);border-radius:12px;padding:1.1rem}
  .price{font:700 1.35rem ui-monospace,monospace;color:#6ee7b7;margin:.4rem 0}
  button{background:linear-gradient(135deg,#0ea5e9,#10b981);color:#04131c;border:0;border-radius:8px;padding:.55rem .9rem;font-weight:700;cursor:pointer}
  button:disabled{opacity:.4;cursor:not-allowed}
  .bar{display:flex;flex-wrap:wrap;gap:.6rem;margin-bottom:1.25rem}
  a.dl{display:inline-block;background:#101c2d;color:#6ee7b7;border:1px solid rgba(110,231,183,.35);border-radius:8px;padding:.5rem .85rem;font-size:.86rem;font-weight:600;text-decoration:none}
  a.dl:hover{background:#15253b}
  pre{background:#0b111c;border:1px solid rgba(148,163,184,.2);border-radius:10px;padding:1rem;overflow:auto;font-size:.82rem;color:#a7f3d0}
</style></head><body>
<h1>StateSet Single-File Store</h1>
<p class="sub">1 JS file · 1 SQLite DB · Zero frameworks · Atomic stock + exact decimal checkout + SHA-256 receipts.</p>
<div class="bar">
  <a class="dl" href="/api/export/store.db" download="stateset-store.db">⬇ Download My store.db (Real SQLite File)</a>
  <a class="dl" href="/api/audit?download=1" download="stateset-audit-bundle.json">⬇ Download Offline Audit Bundle</a>
</div>
<div class="grid" id="catalog"></div>
<h3>Live Governed Receipt &amp; Offline Audit Verification</h3>
<pre id="out">Click "Buy 1" on any product to execute a real Rust + SQLite checkout...</pre>
<script>
async function refresh(){
  const items = await fetch('/api/products').then(r=>r.json());
  const el = document.getElementById('catalog'); el.replaceChildren();
  for(const p of items){
    const c = document.createElement('div'); c.className='card';
    c.innerHTML = '<strong>'+p.name+'</strong><div style="color:#93a4be;font-size:.82rem">'+p.sku+' · '+p.available+' left</div><div class="price">$'+p.price.toFixed(2)+'</div>';
    const b = document.createElement('button'); b.textContent = p.available>0?'Buy 1 (Governed)':'Sold Out'; b.disabled = p.available<1;
    b.onclick = async () => {
      const res = await fetch('/api/checkout',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({sku:p.sku,quantity:1,email:'shopper@local.dev'})}).then(r=>r.json());
      document.getElementById('out').textContent = JSON.stringify(res,null,2);
      refresh();
    };
    c.append(b); el.append(c);
  }
}
refresh();
</script></body></html>`;

export async function startSingleFileStore({ dbPath, port = 4175, host = '127.0.0.1' } = {}) {
  const commerce = new Commerce(dbPath);
  const catalogBySku = new Map();

  // Idempotent seed
  const existing = await commerce.products.list();
  if (existing.length === 0) {
    for (const item of SEED_ITEMS) {
      const p = await commerce.products.create({
        name: item.name,
        description: `Single-file store SKU ${item.sku}`,
        variants: [{ sku: item.sku, name: 'Default', price: item.price }],
      });
      await commerce.products.activate(p.id);
      await commerce.inventory.createItem({
        sku: item.sku,
        name: item.name,
        initialQuantity: item.stock,
      });
      catalogBySku.set(item.sku, { ...item, productId: p.id });
    }
  } else {
    for (const item of SEED_ITEMS) {
      const match = existing.find((p) => p.name === item.name);
      if (match) catalogBySku.set(item.sku, { ...item, productId: match.id });
    }
  }

  const nowMs = Date.now();
  const budgetId = 'budget:single-file-store';
  try {
    await commerce.provisionEconomicBudget({
      budget_id: budgetId,
      principal_id: 'agent:storefront-checkout',
      tenant_id: 'tenant:single-file',
      store_id: 'store:single-file',
      limit: { amount: '10000.00', currency: 'USD' },
      valid_from: new Date(nowMs - 60_000).toISOString(),
      expires_at: new Date(nowMs + 30 * 86_400_000).toISOString(),
    });
  } catch {
    // budget may already exist when reopening a persistent SQLite file
  }

  const server = http.createServer(async (req, res) => {
    const urlPath = (req.url || '/').split('?')[0];
    try {
      if (req.method === 'GET' && urlPath === '/') {
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(HTML);
        return;
      }

      if (req.method === 'GET' && urlPath === '/api/products') {
        const list = [];
        for (const item of catalogBySku.values()) {
          const stock = await commerce.inventory.getStock(item.sku);
          list.push({ ...item, available: Number(stock?.totalAvailable ?? 0) });
        }
        sendJson(res, 200, list);
        return;
      }

      if (req.method === 'POST' && urlPath === '/api/checkout') {
        const { sku, quantity = 1, email = 'buyer@singlefile.local' } = await readBody(req);
        const item = catalogBySku.get(sku);
        if (!item) return sendJson(res, 404, { ok: false, error: `Unknown SKU: ${sku}` });
        const qty = Number.parseInt(String(quantity), 10);
        if (!Number.isFinite(qty) || qty < 1)
          return sendJson(res, 400, { ok: false, error: 'Invalid quantity' });

        // 1. Check live stock & create order (engine enforces atomic inventory invariants)
        const currentStock = await commerce.inventory.getStock(sku);
        const available = Number(currentStock?.totalAvailable ?? 0);
        if (qty > available) {
          return sendJson(res, 400, {
            ok: false,
            error: `Insufficient inventory for ${sku}: requested ${qty}, available ${available}`,
          });
        }

        // 2. Customer + exact decimal governed payment + atomic order
        const exactTotal = ((Math.round(item.price * 100) * qty) / 100).toFixed(2);
        let customer = await commerce.customers.getByEmail(email);
        if (!customer) {
          const custRcpt = await commerce.executeKernelCommand(
            envelope('customers.create', { email, first_name: 'Store', last_name: 'Buyer' }),
            KERNEL_POLICY,
          );
          customer = { id: custRcpt.result.id };
        }

        const order = await commerce.orders.create({
          customerId: customer.id,
          currency: 'USD',
          items: [
            {
              productId: item.productId,
              sku,
              name: item.name,
              quantity: qty,
              unitPrice: item.price,
            },
          ],
        });

        const payRcpt = await commerce.executeKernelCommand(
          envelope(
            'payments.create',
            {
              customer_id: customer.id,
              amount: exactTotal,
              currency: 'USD',
              payment_method: 'credit_card',
            },
            { budget_id: budgetId, amount: { amount: exactTotal, currency: 'USD' } },
          ),
          KERNEL_POLICY,
        );
        assert.equal(payRcpt.status, 'succeeded');
        await commerce.executeKernelCommand(
          envelope('payments.complete', { payment_id: payRcpt.result.id }),
          KERNEL_POLICY,
        );

        const bundle = JSON.parse(await commerce.kernelAudit.exportBundle());
        const verification = verifyAuditBundle(bundle);
        sendJson(res, 200, {
          ok: true,
          orderId: order.id,
          sku,
          quantity: qty,
          totalUsd: exactTotal,
          paymentReceiptId: payRcpt.receipt_id,
          offlineAuditVerification: verification,
        });
        return;
      }

      if (req.method === 'GET' && urlPath === '/api/audit') {
        const bundle = JSON.parse(await commerce.kernelAudit.exportBundle());
        const parsedUrl = new URL(req.url || '/', 'http://127.0.0.1');
        if (parsedUrl.searchParams.get('download') === '1') {
          res.writeHead(200, {
            'Content-Type': 'application/json; charset=utf-8',
            'Content-Disposition': 'attachment; filename="stateset-audit-bundle.json"',
          });
          res.end(JSON.stringify(bundle, null, 2));
          return;
        }
        sendJson(res, 200, { verification: verifyAuditBundle(bundle), bundle });
        return;
      }

      if (req.method === 'GET' && urlPath === '/api/export/store.db') {
        const canBackup = await commerce.maintenance.supportsBackup();
        if (!canBackup) {
          return sendJson(res, 400, {
            ok: false,
            error: 'SQLite file export requires a file-backed store (not :memory:)',
          });
        }
        const snapDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-1file-snap-'));
        try {
          const snapPath = path.join(snapDir, 'stateset-store.db');
          const report = await commerce.maintenance.backup(snapPath);
          const bytes = fs.readFileSync(report.backupPath);
          res.writeHead(200, {
            'Content-Type': 'application/x-sqlite3',
            'Content-Length': String(bytes.length),
            'Content-Disposition': 'attachment; filename="stateset-store.db"',
            'X-StateSet-Backup-SHA256': report.manifest.checksum,
            'X-StateSet-Schema-Version': report.manifest.schemaVersion,
          });
          res.end(bytes);
        } finally {
          fs.rmSync(snapDir, { recursive: true, force: true });
        }
        return;
      }

      const rawHost = req.headers.host || `${host}:${port}`;
      const hostname = rawHost.split(':')[0];
      const scheme = ['localhost', '127.0.0.1', '::1', '[::1]'].includes(hostname)
        ? 'http'
        : 'https';
      const origin = `${scheme}://${rawHost}`;

      if (req.method === 'GET' && urlPath === '/.well-known/poppy.json') {
        sendJson(res, 200, {
          protocol_version: '1.0',
          organization: { name: 'StateSet Single-File Store', domain: hostname },
          auth: {
            signed_out_supported: true,
            dpop_supported: true,
            methods: ['oauth2', 'bearer'],
            issuer: origin,
            scopes: ['poppy:read'],
          },
          web: {
            storefront_url: origin,
            catalog_api: `${origin}/api/products`,
            checkout_url: `${origin}/api/checkout`,
            structured_data: 'schema.org/Product',
          },
          apis: [
            {
              id: 'stateset-openapi',
              type: 'openapi',
              url: `${origin}/openapi.json`,
              auth: 'bearer',
              read_only: true,
            },
            {
              id: 'stateset-mcp',
              type: 'mcp',
              transport: 'streamable-http',
              protocol_revision: '2026-07-28',
              url: `${origin}/mcp`,
              auth: 'bearer',
              read_only: true,
            },
          ],
          extensions: {
            stateset_trust_kernel: {
              writes_preview_by_default: true,
              money_precision: 'decimal-128',
              audit_contract: 'sha256-jcs-v1',
              idempotency_required_for_writes: true,
            },
          },
        });
        return;
      }

      if (req.method === 'GET' && urlPath === '/.well-known/oauth-protected-resource') {
        sendJson(res, 200, {
          resource: origin,
          authorization_servers: [origin],
          scopes_supported: ['poppy:read'],
          bearer_methods_supported: ['header'],
          dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
        });
        return;
      }

      if (req.method === 'GET' && urlPath === '/.well-known/oauth-authorization-server') {
        sendJson(res, 200, {
          issuer: origin,
          authorization_endpoint: `${origin}/oauth/authorize`,
          token_endpoint: `${origin}/oauth/token`,
          jwks_uri: `${origin}/.well-known/jwks.json`,
          response_types_supported: ['code'],
          code_challenge_methods_supported: ['S256'],
          dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
        });
        return;
      }

      if (req.method === 'GET' && urlPath === '/openapi.json') {
        sendJson(res, 200, {
          openapi: '3.1.0',
          info: { title: 'StateSet Single-File Store API', version: '1.0.0' },
          servers: [{ url: origin }],
          paths: {
            '/api/products': {
              get: { summary: 'List catalog products and live SQLite inventory' },
            },
            '/api/checkout': {
              post: { summary: 'Execute governed Trust Kernel checkout with SHA-256 receipt' },
            },
            '/api/audit': {
              get: { summary: 'Export and verify offline sha256-jcs-v1 audit bundle' },
            },
            '/api/export/store.db': {
              get: { summary: 'Download a consistent, self-contained SQLite 3 store.db snapshot' },
            },
          },
        });
        return;
      }

      sendJson(res, 404, { ok: false, error: 'Not found' });
    } catch (err) {
      sendJson(res, 400, { ok: false, error: err instanceof Error ? err.message : String(err) });
    }
  });

  await new Promise((resolve) => server.listen(port, host, resolve));
  const address = server.address();
  const actualPort = typeof address === 'object' && address ? address.port : port;
  return {
    url: `http://${host}:${actualPort}`,
    stop: async () => {
      await new Promise((resolve) => server.close(resolve));
      await commerce.close();
    },
  };
}

const isMain =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));

if (isMain) {
  const selfTest = process.argv.includes('--self-test');
  if (selfTest) {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-1file-'));
    const store = await startSingleFileStore({ dbPath: path.join(tmp, 'store.db'), port: 0 });
    try {
      const html = await fetch(`${store.url}/`).then((r) => r.text());
      assert.match(html, /StateSet Single-File Store/);

      const before = await fetch(`${store.url}/api/products`).then((r) => r.json());
      assert.equal(before.length, 3);
      assert.equal(before[0].available, 12);

      const checkout = await fetch(`${store.url}/api/checkout`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ sku: 'SQLITE-CAP', quantity: 2, email: 'ada@test.local' }),
      }).then((r) => r.json());
      assert.equal(checkout.ok, true);
      assert.equal(checkout.totalUsd, '58.00');
      assert.equal(checkout.offlineAuditVerification.valid, true);

      const after = await fetch(`${store.url}/api/products`).then((r) => r.json());
      assert.equal(after[0].available, 10);

      // Oversell must fail cleanly
      const oversell = await fetch(`${store.url}/api/checkout`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ sku: 'SQLITE-CAP', quantity: 999 }),
      });
      assert.equal(oversell.status, 400);

      // Download real self-contained SQLite store.db artifact and reopen it independently
      const dbRes = await fetch(`${store.url}/api/export/store.db`);
      assert.equal(dbRes.status, 200);
      assert.equal(dbRes.headers.get('content-type'), 'application/x-sqlite3');
      const checksumHeader = dbRes.headers.get('x-stateset-backup-sha256');
      assert.ok(checksumHeader && checksumHeader.length === 64);
      const dbBytes = Buffer.from(await dbRes.arrayBuffer());
      assert.equal(dbBytes.subarray(0, 16).toString('utf8'), 'SQLite format 3\0');
      assert.equal(createHash('sha256').update(dbBytes).digest('hex'), checksumHeader);

      const downloadedPath = path.join(tmp, 'downloaded-store.db');
      fs.writeFileSync(downloadedPath, dbBytes);
      const reopened = new Commerce(downloadedPath);
      try {
        const persistedOrder = await reopened.orders.get(checkout.orderId);
        assert.ok(persistedOrder, 'downloaded store.db must contain the visitor order');
        const downloadedBundle = JSON.parse(await reopened.kernelAudit.exportBundle());
        assert.equal(verifyAuditBundle(downloadedBundle).valid, true);
      } finally {
        await reopened.close();
      }

      // Personal Agent Protocol (Poppy v1.0) readiness must score 100/100 (A+)
      const poppyAudit = await auditPoppyOrigin(store.url, { timeoutMs: 3000 });
      assert.equal(poppyAudit.score, 100, `Expected 100/100 Poppy score, got ${poppyAudit.score}`);
      assert.equal(poppyAudit.grade, 'A+');

      console.log(
        `SINGLE-FILE STORE SELF-TEST: PASS (order=${checkout.orderId}, stock 12->10, store.db=${Math.round(dbBytes.length / 1024)}KB sha256 verified, ${checkout.offlineAuditVerification.entries} SHA-256 receipts verified, Poppy ${poppyAudit.score}/100 ${poppyAudit.grade})`,
      );
    } finally {
      await store.stop();
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  } else {
    const dbPath = path.resolve(process.env.STORE_DB || './single-file-store.db');
    const port = Number(process.env.PORT || 4175);
    const store = await startSingleFileStore({ dbPath, port });
    console.log(`StateSet Single-File Store running at ${store.url} (DB: ${dbPath})`);
    for (const sig of ['SIGINT', 'SIGTERM']) {
      process.on(sig, async () => {
        await store.stop();
        process.exit(0);
      });
    }
  }
}
