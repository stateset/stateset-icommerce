#!/usr/bin/env node
/**
 * Zero-dependency local server for the StateSet iCommerce Interactive Playground.
 *
 * Serves:
 *   /         → playground/
 *   /atlas/   → examples/agentic-3d-atlas/
 *
 * Usage:
 *   npm run playground
 *   node playground/serve.mjs
 */

import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const atlasDir = path.join(repoRoot, 'examples', 'agentic-3d-atlas');
const PORT = Number(process.env.PORT || 4174);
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

function serveStatic(baseDir, relPath, res) {
  const safeRel = relPath === '' || relPath.endsWith('/') ? `${relPath}index.html` : relPath;
  const fullPath = path.resolve(baseDir, safeRel);
  if (!fullPath.startsWith(baseDir) || !fs.existsSync(fullPath) || fs.statSync(fullPath).isDirectory()) {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
    return;
  }
  const ext = path.extname(fullPath);
  res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
  fs.createReadStream(fullPath).pipe(res);
}

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];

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

server.listen(PORT, HOST, () => {
  console.log(`StateSet iCommerce Interactive Playground → http://${HOST}:${PORT}`);
  console.log(`3D Agentic Commerce Architecture Atlas  → http://${HOST}:${PORT}/atlas/`);
});
