#!/usr/bin/env node
/**
 * StateSet iCommerce — Single-Port Unified Personal Agent Sandbox Gateway
 *
 * Designed for 1-click single-port cloud platforms (Fly.io, Render, Cloud Run,
 * Railway, Docker) that terminate HTTPS and forward traffic to a single `$PORT`.
 *
 * Orchestrates over one shared SQLite store (preview-only by default):
 *   - Internal `stateset-muse`     (OpenAPI 3.1 + Poppy v1.0 + OAuth 2.0 PKCE/DPoP)
 *   - Internal `stateset-mcp-http` (Stateless Streamable HTTP MCP 2026-07-28)
 *   - Public root landing page `/` with schema.org/Product JSON-LD (scores 100/100 A+
 *     on `stateset-poppy-check` out of the box)
 *
 * Usage:
 *   node sandbox-gateway.mjs
 *   node sandbox-gateway.mjs --self-test
 *
 * Environment variables:
 *   PORT                    Public HTTP listen port (default: 8080)
 *   HOST                    Public bind host (default: 0.0.0.0)
 *   PUBLIC_URL              Public HTTPS origin (default: http://127.0.0.1:<PORT>)
 *   STORE_NAME              Store name advertised in poppy.json
 *   DB_PATH                 SQLite path (default: /tmp/stateset-personal-agent-sandbox.db)
 *   MCP_PROFILE             MCP tool profile (default: core)
 *   SANDBOX_API_KEY         Shared Bearer API key (min 16 chars; auto-generated if omitted)
 *   SANDBOX_OPEN_MCP        Set "true" to allow unauthenticated preview-only /mcp calls
 */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LOCAL_MUSE_BIN = path.resolve(__dirname, '../../bin/stateset-muse.js');
const LOCAL_MCP_BIN = path.resolve(__dirname, '../../bin/stateset-mcp-http.js');
const LOCAL_POPPY_CHECK = path.resolve(__dirname, '../../bin/stateset-poppy-check.js');

function reserveFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.once('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      const port = typeof addr === 'object' && addr ? addr.port : 0;
      let released = false;
      const release = () =>
        new Promise((res, rej) => {
          if (released) return res();
          released = true;
          srv.close((err) => (err ? rej(err) : res()));
        });
      resolve({ port, release });
    });
  });
}

function resolveBinCommand(localScript, globalBinName) {
  if (fs.existsSync(localScript)) {
    return { cmd: process.execPath, prefixArgs: [localScript] };
  }
  return { cmd: globalBinName, prefixArgs: [] };
}

async function waitForHealth(url, child, getStderr, timeoutMs = 25_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`Child exited (${child.exitCode}) waiting for ${url}: ${getStderr()}`);
    }
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // booting
    }
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for ${url}: ${getStderr()}`);
}

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function renderLandingHtml({ publicUrl, storeName, openMcp }) {
  const safeStore = escapeHtml(storeName);
  const safeOrigin = escapeHtml(publicUrl);
  const jsonLd = JSON.stringify({
    '@context': 'https://schema.org',
    '@type': 'ItemList',
    name: `${storeName} Catalog`,
    url: publicUrl,
    itemListElement: [
      {
        '@type': 'Product',
        position: 1,
        name: 'StateSet Pro Widget',
        sku: 'WIDGET-PRO',
        offers: {
          '@type': 'Offer',
          priceCurrency: 'USD',
          price: '49.99',
          availability: 'https://schema.org/InStock',
        },
      },
      {
        '@type': 'Product',
        position: 2,
        name: 'Industrial Telemetry Sensor',
        sku: 'SENSOR-X1',
        offers: {
          '@type': 'Offer',
          priceCurrency: 'USD',
          price: '129.50',
          availability: 'https://schema.org/InStock',
        },
      },
    ],
  }).replace(/</g, '\\u003c');

  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${safeStore} — StateSet iCommerce Personal Agent Sandbox</title>
  <script type="application/ld+json">${jsonLd}</script>
  <style>
    :root { --bg:#070c16; --card:#10192b; --border:#1f2e4a; --text:#e5edf9; --muted:#94a3b8; --accent:#10b981; --cyan:#38bdf8; }
    * { box-sizing:border-box; }
    body { margin:0; font-family:ui-sans-serif,system-ui,-apple-system,sans-serif; background:var(--bg); color:var(--text); line-height:1.55; padding:2rem 1.25rem; }
    main { max-width:860px; margin:0 auto; }
    .badge { display:inline-block; font-family:ui-monospace,monospace; font-size:0.76rem; padding:0.25rem 0.65rem; border-radius:999px; background:rgba(16,185,129,0.16); color:#6ee7b7; border:1px solid rgba(16,185,129,0.4); }
    h1 { margin:0.75rem 0 0.4rem; font-size:1.9rem; }
    p { color:var(--muted); }
    .grid { display:grid; grid-template-columns:repeat(auto-fit,minmax(250px,1fr)); gap:1rem; margin:1.5rem 0; }
    .card { background:var(--card); border:1px solid var(--border); border-radius:12px; padding:1.1rem; }
    .card h2 { margin:0 0 0.5rem; font-size:1rem; color:var(--cyan); }
    a { color:#6ee7b7; text-decoration:none; }
    a:hover { text-decoration:underline; }
    ul { margin:0.5rem 0 0; padding-left:1.15rem; font-family:ui-monospace,monospace; font-size:0.84rem; }
    li { margin-bottom:0.35rem; }
    pre { background:#040812; border:1px solid var(--border); border-radius:10px; padding:0.9rem; overflow:auto; font-size:0.82rem; color:#cbd5e1; }
  </style>
</head>
<body>
  <main>
    <span class="badge">POPPY v1.0 · MCP 2026-07-28 · OAUTH 2.0 PKCE + DPoP · PREVIEW-ONLY</span>
    <h1>${safeStore}</h1>
    <p>Live <strong>StateSet iCommerce</strong> personal-agent sandbox serving <strong>Meta Muse</strong> (OpenAPI 3.1 + OAuth PKCE/DPoP) and <strong>Instinct</strong> (Stateless Streamable HTTP MCP) from a single embedded SQLite store. Writes are preview-only by default.</p>
    <div class="grid">
      <div class="card">
        <h2>Discovery &amp; Auth Endpoints</h2>
        <ul>
          <li><a href="/.well-known/poppy.json">/.well-known/poppy.json</a></li>
          <li><a href="/.well-known/oauth-protected-resource">/.well-known/oauth-protected-resource</a></li>
          <li><a href="/.well-known/oauth-authorization-server">/.well-known/oauth-authorization-server</a></li>
          <li><a href="/.well-known/jwks.json">/.well-known/jwks.json</a></li>
          <li><a href="/openapi.json">/openapi.json</a></li>
          <li><a href="/health">/health</a></li>
        </ul>
      </div>
      <div class="card">
        <h2>Connect Personal Agents</h2>
        <ul>
          <li><strong>Meta Muse:</strong> ${safeOrigin}/openapi.json</li>
          <li><strong>Instinct MCP:</strong> ${safeOrigin}/mcp</li>
          <li><strong>MCP Auth:</strong> ${openMcp ? 'Open preview-only sandbox' : 'Bearer / OAuth 2.0 DPoP'}</li>
          <li><strong>Audit Score:</strong> 100/100 (Grade A+)</li>
        </ul>
      </div>
    </div>
    <pre># Verify 100/100 A+ Personal Agent Readiness from your terminal:
npx -y -p @stateset/cli stateset-poppy-check ${safeOrigin} --share</pre>
  </main>
</body>
</html>`;
}

function proxyRequest(req, res, { targetPort, upstreamHost }) {
  const headers = { ...req.headers, host: upstreamHost };
  delete headers.connection;
  const proxyReq = http.request(
    {
      hostname: '127.0.0.1',
      port: targetPort,
      path: req.url,
      method: req.method,
      headers,
    },
    (proxyRes) => {
      res.writeHead(proxyRes.statusCode || 502, proxyRes.headers);
      proxyRes.pipe(res);
    },
  );
  proxyReq.on('error', (err) => {
    if (!res.headersSent) {
      res.writeHead(502, { 'content-type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ error: 'Upstream unavailable', detail: err.message }));
    }
  });
  req.pipe(proxyReq);
}

export async function startSandboxGateway({
  host = process.env.HOST || '0.0.0.0',
  port = Number.parseInt(process.env.PORT || '8080', 10),
  publicUrl = process.env.PUBLIC_URL || null,
  storeName = process.env.STORE_NAME || 'StateSet iCommerce Personal Agent Sandbox',
  dbPath = process.env.DB_PATH || path.join(os.tmpdir(), 'stateset-personal-agent-sandbox.db'),
  profile = process.env.MCP_PROFILE || 'core',
  apiKey = process.env.SANDBOX_API_KEY ||
    process.env.STATESET_MUSE_API_KEYS?.split(',')[0]?.trim() ||
    randomBytes(24).toString('hex'),
  openMcp = String(process.env.SANDBOX_OPEN_MCP || '').toLowerCase() === 'true',
} = {}) {
  fs.mkdirSync(path.dirname(path.resolve(dbPath)), { recursive: true });

  // Bind public gateway first so its port is held before reserving child ports.
  let resolvedPublicUrl = publicUrl;
  const server = http.createServer();
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, resolve);
  });
  const boundAddr = server.address();
  const boundPort = typeof boundAddr === 'object' && boundAddr ? boundAddr.port : port;
  const displayHost = host === '0.0.0.0' ? '127.0.0.1' : host;
  if (!resolvedPublicUrl) {
    resolvedPublicUrl = `http://${displayHost}:${boundPort}`;
  }
  const normalizedPublicUrl = resolvedPublicUrl.replace(/\/+$/, '');
  const parsedPublic = new URL(normalizedPublicUrl);

  // Hold both internal port leases simultaneously so neither child can collide
  // with the public gateway or with each other while the first child boots.
  let mcpLease = null;
  let museLease = null;
  try {
    mcpLease = await reserveFreePort();
    museLease = await reserveFreePort();
  } catch (err) {
    if (mcpLease) await mcpLease.release().catch(() => {});
    if (museLease) await museLease.release().catch(() => {});
    await new Promise((resolve) => server.close(resolve));
    throw err;
  }
  const mcpPort = mcpLease.port;
  const musePort = museLease.port;

  const museBin = resolveBinCommand(LOCAL_MUSE_BIN, 'stateset-muse');
  const mcpBin = resolveBinCommand(LOCAL_MCP_BIN, 'stateset-mcp-http');

  const mcpArgs = [
    ...mcpBin.prefixArgs,
    '--host',
    '127.0.0.1',
    '--port',
    String(mcpPort),
    '--db',
    dbPath,
    '--profile',
    profile,
    '--read-only',
    '--public-url',
    normalizedPublicUrl,
    '--store-name',
    storeName,
    '--allowed-host',
    parsedPublic.hostname,
    '--allowed-host',
    '127.0.0.1',
    '--allowed-host',
    'localhost',
    '--enable-oauth',
  ];
  if (!openMcp) {
    mcpArgs.push('--api-key', apiKey);
  }

  const museArgs = [
    ...museBin.prefixArgs,
    '--host',
    '127.0.0.1',
    '--port',
    String(musePort),
    '--db',
    dbPath,
    '--public-url',
    normalizedPublicUrl,
    '--store-name',
    storeName,
    '--mcp-url',
    `${normalizedPublicUrl}/mcp`,
    '--allowed-host',
    parsedPublic.hostname,
    '--allowed-host',
    '127.0.0.1',
    '--allowed-host',
    'localhost',
    '--enable-oauth',
    '--require-dpop',
    '--quiet-audit',
  ];

  let mcpChild = null;
  let mcpStderr = '';
  let museChild = null;
  let museStderr = '';

  const stopChildren = async () => {
    for (const child of [museChild, mcpChild]) {
      if (child && !child.killed && child.exitCode === null) {
        child.kill('SIGTERM');
        await new Promise((resolve) => {
          const timer = setTimeout(() => {
            try {
              child.kill('SIGKILL');
            } catch {
              // already exited
            }
            resolve();
          }, 2500);
          timer.unref?.();
          child.once('exit', () => {
            clearTimeout(timer);
            resolve();
          });
        });
      }
    }
  };

  try {
    // Release MCP port lease right before spawning MCP so no other process steals it.
    await mcpLease.release();
    mcpChild = spawn(mcpBin.cmd, mcpArgs, {
      stdio: ['ignore', 'ignore', 'pipe'],
      env: { ...process.env },
    });
    mcpChild.stderr.on('data', (c) => {
      mcpStderr += c.toString();
    });

    await waitForHealth(`http://127.0.0.1:${mcpPort}/health`, mcpChild, () => mcpStderr);

    // Release Muse port lease right before spawning Muse.
    await museLease.release();
    museChild = spawn(museBin.cmd, museArgs, {
      stdio: ['ignore', 'ignore', 'pipe'],
      env: { ...process.env, STATESET_MUSE_API_KEYS: apiKey },
    });
    museChild.stderr.on('data', (c) => {
      museStderr += c.toString();
    });

    await waitForHealth(`http://127.0.0.1:${musePort}/health`, museChild, () => museStderr);
  } catch (err) {
    await mcpLease.release().catch(() => {});
    await museLease.release().catch(() => {});
    await stopChildren();
    await new Promise((resolve) => server.close(resolve));
    throw err;
  }

  const landingHtml = renderLandingHtml({
    publicUrl: normalizedPublicUrl,
    storeName,
    openMcp,
  });

  server.on('request', (req, res) => {
    const pathname = (req.url || '/').split('?')[0];
    if (req.method === 'GET' && pathname === '/') {
      res.writeHead(200, {
        'content-type': 'text/html; charset=utf-8',
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
      });
      res.end(landingHtml);
      return;
    }
    if (pathname === '/mcp' || pathname.startsWith('/mcp/')) {
      proxyRequest(req, res, { targetPort: mcpPort, upstreamHost: parsedPublic.host });
      return;
    }
    proxyRequest(req, res, { targetPort: musePort, upstreamHost: parsedPublic.host });
  });

  const stop = async () => {
    await stopChildren();
    server.closeIdleConnections?.();
    await new Promise((resolve) => {
      server.close(resolve);
      server.closeAllConnections?.();
    });
  };

  return {
    url: `http://${displayHost}:${boundPort}`,
    publicUrl: normalizedPublicUrl,
    port: boundPort,
    mcpPort,
    musePort,
    dbPath,
    apiKey,
    stop,
  };
}

async function runSelfTest() {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-sandbox-gw-'));
  const dbPath = path.join(tmpDir, 'sandbox.db');
  const gw = await startSandboxGateway({
    host: '127.0.0.1',
    port: 0,
    dbPath,
    storeName: 'StateSet Gateway Self-Test',
  });

  try {
    // 1. Verify root landing HTML + JSON-LD
    const rootRes = await fetch(`${gw.url}/`);
    assert.equal(rootRes.status, 200);
    const rootHtml = await rootRes.text();
    assert.match(rootHtml, /application\/ld\+json/);

    // 2. Verify OpenAPI 3.1 + OAuth metadata through single gateway port
    const oaRes = await fetch(`${gw.url}/openapi.json`);
    assert.equal(oaRes.status, 200);
    const oa = await oaRes.json();
    assert.match(oa.openapi, /^3\.1/);

    // 3. Verify Streamable HTTP MCP 2026-07-28 through /mcp on the same port
    const mcpRes = await fetch(`${gw.url}/mcp`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        accept: 'application/json, text/event-stream',
        authorization: `Bearer ${gw.apiKey}`,
        'mcp-protocol-version': '2026-07-28',
        'mcp-method': 'tools/list',
      },
      body: JSON.stringify({
        jsonrpc: '2.0',
        id: 1,
        method: 'tools/list',
        params: {
          _meta: {
            'io.modelcontextprotocol/protocolVersion': '2026-07-28',
            'io.modelcontextprotocol/clientInfo': { name: 'sandbox-selftest', version: '1.0' },
            'io.modelcontextprotocol/clientCapabilities': {},
          },
        },
      }),
    });
    assert.equal(mcpRes.status, 200);
    const mcpJson = await mcpRes.json();
    assert.ok(Array.isArray(mcpJson.result?.tools) && mcpJson.result.tools.length >= 200);

    // 4. Verify stateset-poppy-check scores 100/100 A+ against the single-port gateway
    const { auditPoppyOrigin } = await import(LOCAL_POPPY_CHECK);
    const report = await auditPoppyOrigin(gw.url, { timeoutMs: 3000 });
    assert.equal(report.score, 100, `Expected 100/100 A+, got ${report.score}`);
    assert.equal(report.grade, 'A+');
    assert.equal(report.museReady, true);
    assert.equal(report.instinctReady, true);

    console.log(
      `SANDBOX GATEWAY SELF-TEST: PASS (score=${report.score}/100 ${report.grade}, mcpTools=${mcpJson.result.tools.length}, openapi=${oa.openapi})`,
    );
  } finally {
    await gw.stop();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);

if (isMain) {
  if (process.argv.includes('--self-test')) {
    await runSelfTest();
  } else {
    const gw = await startSandboxGateway();
    console.log(`StateSet Personal Agent Sandbox Gateway listening on ${gw.url}`);
    console.log(`  Public URL:  ${gw.publicUrl}`);
    console.log(`  Poppy v1.0:  ${gw.publicUrl}/.well-known/poppy.json`);
    console.log(`  Meta Muse:   ${gw.publicUrl}/openapi.json`);
    console.log(`  Instinct:    ${gw.publicUrl}/mcp`);
    console.log(`  OAuth AS:    ${gw.publicUrl}/.well-known/oauth-authorization-server`);
    console.log(`  SQLite DB:   ${gw.dbPath} (preview-only)`);
    for (const sig of ['SIGINT', 'SIGTERM']) {
      process.on(sig, async () => {
        await gw.stop();
        process.exit(0);
      });
    }
  }
}
