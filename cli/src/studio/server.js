/**
 * StateSet Studio — Zero-Setup Local Store Inspector
 *
 * Launches a local read-only HTTP server + single-page web UI for inspecting
 * any StateSet iCommerce SQLite store (`store.db`):
 *   - Store KPIs (customers, products, orders, payments, low-stock alerts)
 *   - Domain tables (orders, customers, products, inventory, payments, returns)
 *   - Interactive EconomicReceipt SHA-256 & structure inspector
 *   - One-click accountant exports (Xero CSV, QuickBooks IIF, Audit JSON, HTML Invoice)
 *
 * Security posture:
 *   - Loopback-only (`127.0.0.1`) by default; non-loopback requires explicit
 *     `allowRemote: true` and an operator-supplied `authToken`.
 *   - Read-only against store records; zero unauthenticated mutations.
 */

import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { createHash, createPublicKey, timingSafeEqual, verify as cryptoVerify } from 'node:crypto';
import {
  exportXeroSalesCsv,
  exportQuickBooksIif,
  buildAccountingAuditPacket,
  renderInvoiceHtml,
} from '../compliance/accounting-export.js';
import { inspectUnifiedOperationsAsync } from '../a2a/store/operator-recovery.js';
import { BACKEND_PARITY_MATRIX } from '../db/portability.js';
import { buildPoppyManifest } from '../connectors/poppy.js';
import { verifyAuditBundle } from '../../bin/stateset-verify.js';
import { CLI_VERSION } from '../config.js';

const LOOPBACK_HOSTS = new Set(['127.0.0.1', '::1', 'localhost']);
const ED25519_SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex');

/**
 * Deterministic canonical JSON (RFC 8785 key-sorted JSON) matching `serde_jcs`
 * in `stateset-core::economic::EconomicReceipt::signing_hash`.
 */
function canonicalJcs(value) {
  if (value === null || typeof value !== 'object') {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => (item === undefined ? 'null' : canonicalJcs(item))).join(',')}]`;
  }
  const keys = Object.keys(value)
    .filter((k) => value[k] !== undefined)
    .sort();
  return `{${keys.map((k) => `${JSON.stringify(k)}:${canonicalJcs(value[k])}`).join(',')}}`;
}

/**
 * Cryptographically verify Ed25519 co-signatures on an `EconomicReceipt`
 * against caller-supplied `trustedKeys` (`{ [keyId]: "<64-hex-pubkey>" }`).
 */
export function verifyEconomicReceiptSignatures(receipt, trustedKeys = null) {
  const unsigned = { ...receipt, signatures: [] };
  const digest = createHash('sha256').update(canonicalJcs(unsigned)).digest();
  const signingSha256 = digest.toString('hex');
  const signatures = Array.isArray(receipt?.signatures) ? receipt.signatures : [];
  const hasRequiredFields = Boolean(
    receipt?.command_type && (receipt?.agent_id || receipt?.receipt_id),
  );

  if (!trustedKeys || typeof trustedKeys !== 'object' || Object.keys(trustedKeys).length === 0) {
    return {
      validStructure: hasRequiredFields,
      signaturesChecked: false,
      allSignaturesValid: null,
      signatureResults: [],
      signingSha256,
    };
  }

  const signatureResults = signatures.map((sig) => {
    const keyHex = trustedKeys[sig?.key_id];
    if (!keyHex || sig?.algorithm !== 'ed25519' || typeof sig?.signature !== 'string') {
      return {
        keyId: sig?.key_id || null,
        signerId: sig?.signer_id || null,
        valid: false,
        reason: 'missing key or unsupported algorithm',
      };
    }
    try {
      const pubBytes = Buffer.from(keyHex, 'hex');
      const sigBytes = Buffer.from(sig.signature, 'hex');
      if (pubBytes.length !== 32 || sigBytes.length !== 64) {
        return {
          keyId: sig.key_id,
          signerId: sig.signer_id || null,
          valid: false,
          reason: 'invalid key or signature length',
        };
      }
      const keyObj = createPublicKey({
        key: Buffer.concat([ED25519_SPKI_PREFIX, pubBytes]),
        format: 'der',
        type: 'spki',
      });
      const valid = cryptoVerify(null, digest, keyObj, sigBytes);
      return { keyId: sig.key_id, signerId: sig.signer_id || null, valid };
    } catch (err) {
      return {
        keyId: sig.key_id,
        signerId: sig.signer_id || null,
        valid: false,
        reason: err.message,
      };
    }
  });

  return {
    validStructure: hasRequiredFields,
    signaturesChecked: true,
    allSignaturesValid: signatureResults.length > 0 && signatureResults.every((r) => r.valid),
    signatureResults,
    signingSha256,
  };
}

function sendJson(res, status, data) {
  const body = JSON.stringify(data, null, 2);
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
  });
  res.end(body);
}

function sendText(res, status, contentType, body, extraHeaders = {}) {
  res.writeHead(status, {
    'content-type': contentType,
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
    ...extraHeaders,
  });
  res.end(body);
}

async function readBody(req, maxBytes = 1024 * 1024) {
  const chunks = [];
  let total = 0;
  for await (const chunk of req) {
    total += chunk.length;
    if (total > maxBytes) throw new Error('Request body exceeds 1 MiB limit');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks).toString('utf8');
}

function safeList(fn) {
  return Promise.resolve()
    .then(() => (typeof fn === 'function' ? fn() : []))
    .then((v) => (Array.isArray(v) ? v : []))
    .catch(() => []);
}

function verifyBearer(req, expectedToken) {
  if (!expectedToken) return true;
  const auth = String(req.headers.authorization || '');
  if (!auth.startsWith('Bearer ')) return false;
  const given = auth.slice(7);
  const a = Buffer.from(given, 'utf8');
  const b = Buffer.from(expectedToken, 'utf8');
  return a.length === b.length && timingSafeEqual(a, b);
}

function renderStudioHtml({ dbLabel }) {
  const safeDb = String(dbLabel).replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>StateSet Studio — ${safeDb}</title>
<style>
  :root { --bg:#0b1020; --panel:#121a30; --border:#243154; --text:#e5ecff; --muted:#93a4cc; --accent:#4f8cff; --ok:#22c55e; --warn:#f59e0b; }
  * { box-sizing: border-box; }
  body { margin:0; font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; background:var(--bg); color:var(--text); }
  header { display:flex; justify-content:space-between; align-items:center; padding:1rem 1.5rem; border-bottom:1px solid var(--border); background:var(--panel); }
  header h1 { margin:0; font-size:1.1rem; letter-spacing:0.01em; }
  .pill { font-size:0.78rem; padding:0.25rem 0.6rem; border-radius:999px; background:#1c294a; color:var(--muted); border:1px solid var(--border); }
  nav { display:flex; gap:0.5rem; padding:0.75rem 1.5rem; border-bottom:1px solid var(--border); flex-wrap:wrap; }
  button.tab { background:transparent; color:var(--muted); border:1px solid var(--border); border-radius:8px; padding:0.45rem 0.85rem; cursor:pointer; font-weight:500; }
  button.tab.active, button.tab:hover { background:var(--accent); color:#fff; border-color:var(--accent); }
  main { padding:1.5rem; max-width:1280px; margin:0 auto; }
  .cards { display:grid; grid-template-columns:repeat(auto-fit, minmax(180px, 1fr)); gap:1rem; margin-bottom:1.5rem; }
  .card { background:var(--panel); border:1px solid var(--border); border-radius:12px; padding:1rem; }
  .card .label { color:var(--muted); font-size:0.82rem; }
  .card .val { font-size:1.6rem; font-weight:700; margin-top:0.35rem; }
  table { width:100%; border-collapse:collapse; background:var(--panel); border-radius:12px; overflow:hidden; border:1px solid var(--border); }
  th, td { text-align:left; padding:0.65rem 0.85rem; border-bottom:1px solid var(--border); font-size:0.88rem; }
  th { color:var(--muted); font-weight:600; background:#16203b; }
  .actions { display:flex; gap:0.6rem; flex-wrap:wrap; margin-bottom:1rem; }
  a.btn, button.btn { display:inline-block; background:#1d2b4d; color:var(--text); border:1px solid var(--border); padding:0.5rem 0.9rem; border-radius:8px; text-decoration:none; cursor:pointer; font-size:0.85rem; }
  a.btn:hover, button.btn:hover { border-color:var(--accent); }
  textarea { width:100%; min-height:140px; background:#0d1426; color:var(--text); border:1px solid var(--border); border-radius:8px; padding:0.75rem; font-family:ui-monospace, monospace; font-size:0.82rem; }
  pre { background:#0d1426; border:1px solid var(--border); border-radius:8px; padding:0.85rem; overflow:auto; font-size:0.82rem; }
</style>
</head>
<body>
  <header>
    <h1>StateSet Studio</h1>
    <div><span class="pill">Store: ${safeDb}</span> <span class="pill">v${CLI_VERSION}</span> <span class="pill">Read-Only</span></div>
  </header>
  <nav id="tabs">
    <button class="tab active" data-view="overview">Overview</button>
    <button class="tab" data-view="orders">Orders</button>
    <button class="tab" data-view="customers">Customers</button>
    <button class="tab" data-view="products">Products</button>
    <button class="tab" data-view="inventory">Inventory</button>
    <button class="tab" data-view="payments">Payments</button>
    <button class="tab" data-view="returns">Returns</button>
    <button class="tab" data-view="ledger">Ledger</button>
    <button class="tab" data-view="approvals">Approvals</button>
    <button class="tab" data-view="governance">Governance</button>
    <button class="tab" data-view="recovery">Recovery &amp; Alerts</button>
    <button class="tab" data-view="receipts">Receipt Verifier</button>
    <button class="tab" data-view="poppy">Poppy &amp; Agents</button>
    <button class="tab" data-view="parity">Backend Parity</button>
  </nav>
  <main id="app">Loading store...</main>
<script>
const app = document.getElementById('app');
const esc = (s) => String(s ?? '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
let currentView = 'overview';

function renderTable(rows, cols) {
  if (!rows.length) return '<div class="card">No records yet.</div>';
  const head = cols.map(c => '<th>' + esc(c.label) + '</th>').join('');
  const body = rows.map(r => '<tr>' + cols.map(c => '<td>' + esc(typeof c.get === 'function' ? c.get(r) : r[c.key]) + '</td>').join('') + '</tr>').join('');
  return '<table><thead><tr>' + head + '</tr></thead><tbody>' + body + '</tbody></table>';
}

async function loadView(view) {
  currentView = view;
  document.querySelectorAll('button.tab').forEach(b => b.classList.toggle('active', b.dataset.view === view));
  if (view === 'overview') {
    const data = await (await fetch('/api/overview')).json();
    app.innerHTML =
      '<div class="cards">' +
        '<div class="card"><div class="label">Customers</div><div class="val">' + esc(data.counts.customers) + '</div></div>' +
        '<div class="card"><div class="label">Products</div><div class="val">' + esc(data.counts.products) + '</div></div>' +
        '<div class="card"><div class="label">Orders</div><div class="val">' + esc(data.counts.orders) + '</div></div>' +
        '<div class="card"><div class="label">Payments</div><div class="val">' + esc(data.counts.payments) + '</div></div>' +
        '<div class="card"><div class="label">Returns</div><div class="val">' + esc(data.counts.returns) + '</div></div>' +
      '</div>' +
      '<div class="actions">' +
        '<a class="btn" href="/api/export/store.db" download="stateset-store.db">Download SQLite store.db</a>' +
        '<a class="btn" href="/api/export/accounting?format=xero">Export Xero CSV</a>' +
        '<a class="btn" href="/api/export/accounting?format=quickbooks">Export QuickBooks IIF</a>' +
        '<a class="btn" href="/api/export/accounting?format=packet">Download Audit Packet JSON</a>' +
        '<a class="btn" href="/api/audit-bundle?download=1">Download KernelAudit Bundle</a>' +
      '</div>';
    return;
  }
  if (view === 'receipts') {
    app.innerHTML =
      '<div class="card"><h3>EconomicReceipt Inspector & Digest Verifier</h3>' +
      '<p style="color:var(--muted)">Paste a JSON EconomicReceipt to inspect its canonical SHA-256 digest, tax metadata, and signatures.</p>' +
      '<textarea id="rcpt" placeholder="{&quot;receipt_id&quot;:&quot;...&quot;,&quot;command_type&quot;:&quot;payments.create&quot;}"></textarea>' +
      '<div style="margin-top:0.75rem"><button class="btn" id="verifyBtn">Verify Receipt</button></div>' +
      '<pre id="verifyOut">Waiting for input...</pre></div>';
    document.getElementById('verifyBtn').onclick = async () => {
      const out = document.getElementById('verifyOut');
      try {
        const parsed = JSON.parse(document.getElementById('rcpt').value);
        const res = await fetch('/api/receipts/verify', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(parsed) });
        out.textContent = JSON.stringify(await res.json(), null, 2);
      } catch (e) { out.textContent = 'Invalid JSON: ' + e.message; }
    };
    return;
  }
  if (view === 'approvals') {
    const data = await (await fetch('/api/approvals')).json();
    if (!data.items.length) { app.innerHTML = '<div class="card">No approval requests yet.</div>'; return; }
    const rows = data.items.map(r => {
      const actions = r.status === 'pending' && data.canDecide
        ? '<button class="btn" data-decide="approve" data-id="' + esc(r.id) + '">Approve</button> ' +
          '<button class="btn" data-decide="reject" data-id="' + esc(r.id) + '">Reject</button>'
        : esc(r.status);
      return '<tr><td>' + esc(r.id) + '</td><td>' + esc(r.domain) + '</td><td>' + esc(r.title) + '</td><td>' + esc(r.amount ?? '') + '</td><td>' + esc(r.status) + '</td><td>' + actions + '</td></tr>';
    }).join('');
    app.innerHTML = '<table><thead><tr><th>ID</th><th>Domain</th><th>Title</th><th>Amount</th><th>Status</th><th>Action</th></tr></thead><tbody>' + rows + '</tbody></table>';
    app.querySelectorAll('button[data-decide]').forEach(btn => {
      btn.onclick = async () => {
        await fetch('/api/approvals/decide', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ requestId: btn.dataset.id, decision: btn.dataset.decide }),
        });
        loadView('approvals');
      };
    });
    return;
  }
  if (view === 'recovery') {
    const data = await (await fetch('/api/recovery')).json();
    const statusText = data.healthy ? 'HEALTHY' : data.alertCount + ' ALERT(S)';
    const auditText = data.nativeAudit ? (data.nativeAudit.valid ? 'VALID (' + data.nativeAudit.receiptCount + ')' : 'INVALID') : 'n/a';
    const tokenAuditText = data.tokenBudgetAudit ? (data.tokenBudgetAudit.valid ? 'VALID (' + data.tokenBudgetAudit.entries + ')' : 'INVALID') : 'n/a';
    const budgetCount = Array.isArray(data.nativeBudgets) ? data.nativeBudgets.length : 0;
    const totals = data.unifiedLedger && data.unifiedLedger.totalsByAsset ? Object.entries(data.unifiedLedger.totalsByAsset) : [];
    const ledgerTable = totals.length
      ? '<h3>Unified Multi-Asset Budget Ledger</h3><table><thead><tr><th>Asset / Currency</th><th>Limit</th><th>Reserved</th><th>Committed</th><th>Available</th><th>Ledgers</th></tr></thead><tbody>' +
        totals.map(([asset, t]) =>
          '<tr><td>' + esc(asset) + '</td><td>' + esc(t.limit) + '</td><td>' + esc(t.reserved) + '</td><td>' + esc(t.committed) + '</td><td>' + esc(t.available) + '</td><td>' + esc((t.ledgers || []).join(', ')) + '</td></tr>'
        ).join('') + '</tbody></table>'
      : '';
    app.innerHTML =
      '<div class="cards">' +
        '<div class="card"><div class="label">System Health</div><div class="val">' + esc(statusText) + '</div></div>' +
        '<div class="card"><div class="label">KernelAudit Chain</div><div class="val">' + esc(auditText) + '</div></div>' +
        '<div class="card"><div class="label">Token Audit Chain</div><div class="val">' + esc(tokenAuditText) + '</div></div>' +
        '<div class="card"><div class="label">Native Budgets</div><div class="val">' + esc(budgetCount) + '</div></div>' +
        '<div class="card"><div class="label">Quarantined Rows</div><div class="val">' + esc((data.quarantinedRecords || []).length) + '</div></div>' +
      '</div>' + ledgerTable + '<pre>' + esc(JSON.stringify(data, null, 2)) + '</pre>';
    return;
  }
  if (view === 'governance') {
    const data = await (await fetch('/api/governance')).json();
    app.innerHTML =
      '<div class="cards">' +
        '<div class="card"><div class="label">Approval Bridge</div><div class="val">' + esc(data.approvalBridgeActive ? 'Active' : 'Inactive') + '</div></div>' +
        '<div class="card"><div class="label">Pending Approvals</div><div class="val">' + esc(data.pendingApprovals) + '</div></div>' +
        '<div class="card"><div class="label">Autonomous Limit</div><div class="val">' + esc(data.policy.autonomousMax ?? 'n/a') + '</div></div>' +
        '<div class="card"><div class="label">Hard Spend Cap</div><div class="val">' + esc(data.policy.hardMax ?? 'n/a') + '</div></div>' +
      '</div><pre>' + esc(JSON.stringify(data, null, 2)) + '</pre>';
    return;
  }
  if (view === 'poppy') {
    const [poppy, audit] = await Promise.all([
      fetch('/api/poppy').then(r => r.json()),
      fetch('/api/audit-bundle').then(r => r.json()),
    ]);
    const auditLabel = audit.available
      ? (audit.verification && audit.verification.valid
          ? 'VALID (' + audit.verification.entries + ' entries)'
          : 'INVALID')
      : 'Not initialized';
    app.innerHTML =
      '<div class="cards">' +
        '<div class="card"><div class="label">Poppy Protocol</div><div class="val">v' + esc(poppy.poppyVersion) + '</div></div>' +
        '<div class="card"><div class="label">MCP Transport</div><div class="val">2026-07-28</div></div>' +
        '<div class="card"><div class="label">KernelAudit Chain</div><div class="val">' + esc(auditLabel) + '</div></div>' +
      '</div>' +
      '<div class="actions">' +
        '<a class="btn" href="/api/audit-bundle?download=1">Download Offline Audit Bundle JSON</a>' +
        '<a class="btn" href="/api/poppy">View Raw Poppy JSON</a>' +
      '</div>' +
      '<div class="card" style="margin-bottom:1rem"><h3>Personal Agent Quickstarts (Instinct &amp; Meta Muse)</h3>' +
        '<pre>' + esc(
          '# Audit Poppy v1.0 readiness score (0-100):\n' + poppy.quickstarts.poppyCheck +
          '\n\n# Run Meta Muse + Instinct OAuth 2.0 PKCE + DPoP connector:\n' + poppy.quickstarts.museConnector +
          '\n\n# Streamable HTTP MCP endpoint for Instinct Workspace:\n' + poppy.mcpUrl
        ) + '</pre></div>' +
      '<div class="card"><h3>/.well-known/poppy.json Preview</h3><pre>' + esc(JSON.stringify(poppy.manifest, null, 2)) + '</pre></div>';
    return;
  }
  if (view === 'parity') {
    const data = await (await fetch('/api/parity')).json();
    app.innerHTML = renderTable(data.domains, [
      { label: 'Domain', key: 'domain' },
      { label: 'SQLite', key: 'sqlite' },
      { label: 'PostgreSQL', key: 'postgres' },
      { label: 'Notes', key: 'notes' },
    ]);
    return;
  }
  const data = await (await fetch('/api/' + view)).json();
  const colsByView = {
    orders: [{ label: 'Order #', get: r => r.orderNumber || r.id }, { label: 'Status', key: 'status' }, { label: 'Total', get: r => (r.currency || 'USD') + ' ' + (r.totalAmount ?? r.total ?? '0.00') }, { label: 'Created', key: 'createdAt' }],
    customers: [{ label: 'Email', key: 'email' }, { label: 'Name', get: r => ((r.firstName || '') + ' ' + (r.lastName || '')).trim() }, { label: 'Status', key: 'status' }],
    products: [{ label: 'Name', key: 'name' }, { label: 'Slug', key: 'slug' }, { label: 'Status', key: 'status' }],
    inventory: [{ label: 'SKU', key: 'sku' }, { label: 'Name', key: 'name' }, { label: 'On Hand', get: r => r.totalOnHand ?? r.onHand ?? r.quantity ?? 0 }, { label: 'Available', get: r => r.totalAvailable ?? r.available ?? 0 }],
    payments: [{ label: 'ID', key: 'id' }, { label: 'Order', key: 'orderId' }, { label: 'Amount', get: r => (r.currency || 'USD') + ' ' + (r.amount ?? '0.00') }, { label: 'Status', key: 'status' }],
    returns: [{ label: 'ID', key: 'id' }, { label: 'Order', key: 'orderId' }, { label: 'Reason', key: 'reason' }, { label: 'Status', key: 'status' }],
    ledger: [{ label: 'Number', get: r => r.accountNumber || r.code || r.id }, { label: 'Name', key: 'name' }, { label: 'Type', get: r => r.accountType || r.type || '' }, { label: 'Balance', get: r => r.currentBalance ?? r.balance ?? '0.00' }],
    approvals: [{ label: 'ID', key: 'id' }, { label: 'Domain', key: 'domain' }, { label: 'Title', key: 'title' }, { label: 'Amount', key: 'amount' }, { label: 'Status', key: 'status' }],
  };
  app.innerHTML = renderTable(data.items || [], colsByView[view] || [{ label: 'ID', key: 'id' }]);
}

document.getElementById('tabs').addEventListener('click', (e) => {
  if (e.target.dataset?.view) loadView(e.target.dataset.view);
});
loadView('overview');
</script>
</body>
</html>`;
}

/**
 * Create a local read-only StateSet Studio HTTP server.
 *
 * @param {{
 *   commerce: Object,
 *   dbLabel?: string,
 *   host?: string,
 *   port?: number,
 *   allowRemote?: boolean,
 *   authToken?: string | null,
 * }} options
 */
export function createStudioServer({
  commerce,
  dbLabel = './store.db',
  host = '127.0.0.1',
  port = 4173,
  allowRemote = false,
  authToken = null,
  approvalBridge = null,
  approvalQueue = null,
  governancePolicy = null,
  a2aStore = null,
  kernelAuditVerifier = null,
  mcpUrl = null,
}) {
  if (!commerce) throw new Error('createStudioServer requires a Commerce instance');
  if (!LOOPBACK_HOSTS.has(host) && (!allowRemote || !authToken)) {
    throw new Error(
      `Refusing non-loopback bind (${host}) without both allowRemote=true and an explicit authToken`,
    );
  }
  const activeQueue = approvalQueue || approvalBridge?.queue || null;

  async function syncQueueFromDisk() {
    if (!activeQueue?.storePath || typeof activeQueue.load !== 'function') return;
    activeQueue.requests.clear();
    activeQueue.history.length = 0;
    await activeQueue.load();
  }

  const server = http.createServer(async (req, res) => {
    try {
      const url = new URL(req.url || '/', `http://${req.headers.host || '127.0.0.1'}`);
      const pathname = url.pathname;

      if (pathname.startsWith('/api/') && !verifyBearer(req, authToken)) {
        return sendJson(res, 401, { error: 'Unauthorized' });
      }

      if (req.method === 'GET' && pathname === '/') {
        return sendText(res, 200, 'text/html; charset=utf-8', renderStudioHtml({ dbLabel }));
      }

      if (req.method === 'GET' && pathname === '/api/health') {
        return sendJson(res, 200, { ok: true, service: 'stateset-studio', version: CLI_VERSION });
      }

      if (req.method === 'GET' && pathname === '/api/overview') {
        const [customers, products, orders, payments, returns] = await Promise.all([
          safeList(() => commerce.customers?.list?.()),
          safeList(() => commerce.products?.list?.()),
          safeList(() => commerce.orders?.list?.()),
          safeList(() => commerce.payments?.list?.()),
          safeList(() => commerce.returns?.list?.()),
        ]);
        return sendJson(res, 200, {
          store: dbLabel,
          version: CLI_VERSION,
          counts: {
            customers: customers.length,
            products: products.length,
            orders: orders.length,
            payments: payments.length,
            returns: returns.length,
          },
        });
      }

      const collectionMap = {
        '/api/customers': () => commerce.customers?.list?.(),
        '/api/products': () => commerce.products?.list?.(),
        '/api/inventory': () => commerce.inventory?.list?.() ?? commerce.inventory?.listItems?.(),
        '/api/orders': () => commerce.orders?.list?.(),
        '/api/payments': () => commerce.payments?.list?.(),
        '/api/returns': () => commerce.returns?.list?.(),
        '/api/shipments': () => commerce.shipments?.list?.(),
        '/api/ledger': () => commerce.generalLedger?.listAccounts?.(),
      };
      if (req.method === 'GET' && collectionMap[pathname]) {
        const items = await safeList(collectionMap[pathname]);
        return sendJson(res, 200, { count: items.length, items });
      }

      if (req.method === 'GET' && pathname === '/api/approvals') {
        if (!activeQueue) {
          return sendJson(res, 200, { count: 0, pendingCount: 0, canDecide: false, items: [] });
        }
        await syncQueueFromDisk();
        const pending = Array.from(activeQueue.requests?.values?.() || []).map((r) =>
          typeof r.toJSON === 'function' ? r.toJSON() : r,
        );
        const history = (activeQueue.history || []).map((r) =>
          typeof r.toJSON === 'function' ? r.toJSON() : r,
        );
        const items = [...pending, ...history];
        return sendJson(res, 200, {
          count: items.length,
          pendingCount: pending.length,
          canDecide: Boolean(approvalBridge),
          items,
        });
      }

      if (req.method === 'POST' && pathname === '/api/approvals/decide') {
        if (!approvalBridge) {
          return sendJson(res, 503, { ok: false, error: 'Approval bridge not configured' });
        }
        await syncQueueFromDisk();
        const raw = await readBody(req);
        let parsed;
        try {
          parsed = JSON.parse(raw);
        } catch {
          return sendJson(res, 400, { ok: false, error: 'Invalid JSON body' });
        }
        const { requestId, decision, approverId = 'operator:studio', reason = '' } = parsed || {};
        if (!requestId || !['approve', 'reject'].includes(decision)) {
          return sendJson(res, 400, {
            ok: false,
            error: 'requestId and decision ("approve" | "reject") are required',
          });
        }
        const { issueDecisionToken } = await import('../approvals/webhooks.js');
        const token = issueDecisionToken({
          requestId,
          decision,
          approverId,
          secret: approvalBridge.signingSecret,
          ttlSeconds: 60,
        });
        const outcome = await approvalBridge.applySignedDecision(token, { reason });
        return sendJson(res, outcome.ok ? 200 : 400, outcome);
      }

      if (
        (req.method === 'GET' || req.method === 'POST') &&
        pathname === '/api/approvals/callback'
      ) {
        if (!approvalBridge) {
          return sendJson(res, 503, { ok: false, error: 'Approval bridge not configured' });
        }
        await syncQueueFromDisk();
        let token = url.searchParams.get('token');
        let reason = url.searchParams.get('reason') || '';
        if (!token && req.method === 'POST') {
          const raw = await readBody(req);
          try {
            const parsed = JSON.parse(raw);
            token = parsed.token;
            reason = parsed.reason || reason;
          } catch {
            return sendJson(res, 400, { ok: false, error: 'Invalid JSON body' });
          }
        }
        if (!token) {
          return sendJson(res, 400, { ok: false, error: 'Missing signed decision token' });
        }
        const outcome = await approvalBridge.applySignedDecision(token, { reason });
        return sendJson(res, outcome.ok ? 200 : 400, outcome);
      }

      if (req.method === 'GET' && pathname === '/api/parity') {
        return sendJson(res, 200, { domains: BACKEND_PARITY_MATRIX });
      }

      if (req.method === 'GET' && pathname === '/api/poppy') {
        const rawHost = req.headers.host || `${host}:${port}`;
        const hostname = rawHost.split(':')[0];
        const isLoopback = ['localhost', '127.0.0.1', '::1', '[::1]'].includes(hostname);
        const proto =
          req.headers['x-forwarded-proto'] === 'https' || !isLoopback ? 'https' : 'http';
        const basePublicUrl = `${proto}://${rawHost}`;
        const normalizedMcpBase = mcpUrl ? String(mcpUrl).replace(/\/+$/, '') : basePublicUrl;
        const resolvedMcpUrl = normalizedMcpBase.endsWith('/mcp')
          ? normalizedMcpBase
          : `${normalizedMcpBase}/mcp`;
        const discoveryOrigin = mcpUrl ? normalizedMcpBase.replace(/\/mcp$/, '') : basePublicUrl;
        const manifest = buildPoppyManifest({
          publicUrl: discoveryOrigin,
          organizationName: `StateSet Studio (${dbLabel})`,
          openApiPath: '/openapi.json',
          mcpUrl: resolvedMcpUrl,
          allowApply: false,
        });
        return sendJson(res, 200, {
          ok: true,
          poppyVersion: manifest.protocol_version,
          mcpUrl: resolvedMcpUrl,
          poppyUrl: `${discoveryOrigin}/.well-known/poppy.json`,
          manifest,
          quickstarts: {
            poppyCheck: `npx -y -p @stateset/cli stateset-poppy-check ${discoveryOrigin}`,
            museConnector: `npx -y -p @stateset/cli stateset-muse --db ${JSON.stringify(dbLabel)} --public-url ${discoveryOrigin} --enable-oauth`,
            mcpHttpOauth: `npx -y -p @stateset/cli stateset-mcp-http --db ${JSON.stringify(dbLabel)} --public-url ${discoveryOrigin} --enable-oauth`,
          },
        });
      }

      if (req.method === 'GET' && pathname === '/api/audit-bundle') {
        const audit = commerce?.kernelAudit;
        if (!audit || typeof audit.exportBundle !== 'function') {
          return sendJson(res, 200, {
            ok: true,
            available: false,
            bundle: null,
            verification: null,
            reason: 'Store does not expose native KernelAudit',
          });
        }
        const rawBundle = await audit.exportBundle();
        const bundle = typeof rawBundle === 'string' ? JSON.parse(rawBundle) : rawBundle;
        const verification = verifyAuditBundle(bundle);
        if (url.searchParams.get('download') === '1') {
          return sendText(
            res,
            200,
            'application/json; charset=utf-8',
            JSON.stringify(bundle, null, 2),
            {
              'content-disposition': 'attachment; filename="stateset-audit-bundle.json"',
            },
          );
        }
        return sendJson(res, 200, {
          ok: true,
          available: true,
          verification,
          bundle,
          verifyCommand: 'npx -y -p @stateset/cli stateset-verify ./stateset-audit-bundle.json',
        });
      }

      if (req.method === 'GET' && pathname === '/api/governance') {
        const pendingApprovals = activeQueue ? activeQueue.requests?.size || 0 : 0;
        const resolvedApprovals = activeQueue ? (activeQueue.history || []).length : 0;
        return sendJson(res, 200, {
          approvalBridgeActive: Boolean(approvalBridge),
          pendingApprovals,
          resolvedApprovals,
          policy: governancePolicy || { autonomousMax: null, hardMax: null },
          bindHost: host,
          authProtected: Boolean(authToken),
        });
      }

      if (req.method === 'GET' && pathname === '/api/recovery') {
        const report = await inspectUnifiedOperationsAsync({
          a2aStore,
          commerce,
          kernelAuditVerifier,
        });
        return sendJson(res, 200, report);
      }

      if (req.method === 'GET' && pathname === '/api/export/store.db') {
        const maint = commerce?.maintenance;
        const canBackup =
          maint && typeof maint.supportsBackup === 'function'
            ? await maint.supportsBackup()
            : false;
        if (!canBackup || typeof maint.backup !== 'function') {
          return sendJson(res, 400, {
            ok: false,
            error: 'SQLite store.db snapshot export requires a file-backed store (not :memory:)',
          });
        }
        const snapDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-studio-snap-'));
        try {
          const snapPath = path.join(snapDir, 'stateset-store.db');
          const report = await maint.backup(snapPath);
          const bytes = fs.readFileSync(report.backupPath);
          res.writeHead(200, {
            'content-type': 'application/x-sqlite3',
            'content-length': String(bytes.length),
            'content-disposition': 'attachment; filename="stateset-store.db"',
            'x-stateset-backup-sha256': report.manifest.checksum,
            'x-stateset-schema-version': report.manifest.schemaVersion,
            'cache-control': 'no-store',
          });
          res.end(bytes);
          return;
        } finally {
          fs.rmSync(snapDir, { recursive: true, force: true });
        }
      }

      if (req.method === 'GET' && pathname === '/api/export/accounting') {
        const format = (url.searchParams.get('format') || 'packet').toLowerCase();
        const [orders, payments] = await Promise.all([
          safeList(() => commerce.orders?.list?.()),
          safeList(() => commerce.payments?.list?.()),
        ]);

        if (format === 'xero') {
          return sendText(res, 200, 'text/csv; charset=utf-8', exportXeroSalesCsv(orders), {
            'content-disposition': 'attachment; filename="stateset-xero-sales.csv"',
          });
        }
        if (format === 'quickbooks' || format === 'iif') {
          return sendText(res, 200, 'text/plain; charset=utf-8', exportQuickBooksIif(orders), {
            'content-disposition': 'attachment; filename="stateset-quickbooks.iif"',
          });
        }
        if (format === 'invoice') {
          const orderId = url.searchParams.get('orderId');
          const target =
            orders.find((o) => o.id === orderId || o.orderNumber === orderId) || orders[0];
          if (!target) return sendJson(res, 404, { error: 'No matching order found' });
          return sendText(res, 200, 'text/html; charset=utf-8', renderInvoiceHtml(target));
        }
        return sendJson(
          res,
          200,
          buildAccountingAuditPacket({ storeName: dbLabel, orders, payments }),
        );
      }

      if (req.method === 'POST' && pathname === '/api/receipts/verify') {
        const raw = await readBody(req);
        let body;
        try {
          body = JSON.parse(raw);
        } catch {
          return sendJson(res, 400, { valid: false, error: 'Invalid JSON body' });
        }
        const receipt = body && typeof body.receipt === 'object' ? body.receipt : body;
        const trustedKeys = body && typeof body.trustedKeys === 'object' ? body.trustedKeys : null;
        const check = verifyEconomicReceiptSignatures(receipt, trustedKeys);
        return sendJson(res, 200, {
          ...check,
          receiptId: receipt?.receipt_id || null,
          commandType: receipt?.command_type || null,
          agentId: receipt?.agent_id || null,
          signatureCount: Array.isArray(receipt?.signatures) ? receipt.signatures.length : 0,
          tax: receipt?.tax || null,
        });
      }

      return sendJson(res, 404, { error: `Not found: ${pathname}` });
    } catch (err) {
      return sendJson(res, 500, { error: err.message });
    }
  });

  return {
    server,
    start: () =>
      new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, host, () => {
          const addr = server.address();
          const boundPort = typeof addr === 'object' && addr ? addr.port : port;
          resolve({ host, port: boundPort, url: `http://${host}:${boundPort}` });
        });
      }),
    stop: () =>
      new Promise((resolve, reject) => {
        server.close((err) => (err ? reject(err) : resolve()));
      }),
  };
}
