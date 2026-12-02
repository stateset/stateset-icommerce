#!/usr/bin/env node
// Local zero-dependency static server + live repository telemetry endpoint
// for the StateSet iCommerce 3D Agentic Commerce Architecture Atlas.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');
const PORT = Number(process.env.PORT || 4173);
const HOST = process.env.HOST || '127.0.0.1';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
};

function readLiveTelemetry() {
  const result = {
    version: '1.40.1',
    mcpTotal: 1007,
    governedCommands: 37,
    agents: 20,
    source: 'live-repo',
  };
  try {
    const pkg = JSON.parse(fs.readFileSync(path.join(repoRoot, 'package.json'), 'utf8'));
    if (pkg.version) result.version = pkg.version;
  } catch {}
  try {
    const ag = JSON.parse(
      fs.readFileSync(path.join(repoRoot, 'artifacts/compatibility/agent-inventory.json'), 'utf8')
    );
    if (ag?.summary?.totalAgents) result.agents = ag.summary.totalAgents;
    if (ag?.summary?.commerceMcpTools) result.mcpTotal = ag.summary.commerceMcpTools;
  } catch {}
  try {
    const kb = JSON.parse(
      fs.readFileSync(path.join(repoRoot, 'artifacts/compatibility/kernel-mutation-boundary.json'), 'utf8')
    );
    if (kb?.summary?.governed) result.governedCommands = kb.summary.governed;
  } catch {}
  return result;
}

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];

  if (urlPath === '/api/telemetry') {
    res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' });
    res.end(JSON.stringify(readLiveTelemetry()));
    return;
  }

  const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
  const fullPath = path.resolve(__dirname, rel);
  if (!fullPath.startsWith(__dirname) || !fs.existsSync(fullPath) || fs.statSync(fullPath).isDirectory()) {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
    return;
  }

  const ext = path.extname(fullPath);
  res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
  fs.createReadStream(fullPath).pipe(res);
});

server.listen(PORT, HOST, () => {
  console.log(`StateSet iCommerce 3D Atlas running at http://${HOST}:${PORT}`);
});
