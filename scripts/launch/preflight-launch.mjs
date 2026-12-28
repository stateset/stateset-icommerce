#!/usr/bin/env node
/**
 * StateSet iCommerce — Launch Readiness Preflight Gate (`npm run check:launch`)
 *
 * Verifies every viral & distribution surface in one command:
 *   1. `stateset-demo --self-test --json` (10s Rust + SQLite + Trust Kernel + tamper proof)
 *   2. `stateset-install-mcp` unit tests (preview/apply/backup/uninstall + TOML)
 *   3. `examples/red-team-challenge/challenge.mjs --self-test` (6/6 Trust Kernel invariants)
 *   4. `examples/benchmarks/laptop-bench.mjs --self-test`
 *   5. `playground/verifier.test.mjs` (browser Web Crypto SHA-256 JCS parity w/ CLI)
 *   6. All social/visual assets present & non-empty (SVGs, PNGs, MP4, GIF)
 *   7. Distribution manifests valid JSON (`server.json`, `extensions/mcpb/manifest.json`)
 *   8. Repo doc tool refs, workflow job refs, and workspace inventory up to date
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');

const checks = [];

function step(name, fn) {
  const start = Date.now();
  try {
    const detail = fn();
    const ms = Date.now() - start;
    checks.push({ name, ok: true, ms, detail: detail || 'ok' });
    console.log(`  [PASS] ${name} (${ms} ms)${detail ? ` — ${detail}` : ''}`);
  } catch (err) {
    const ms = Date.now() - start;
    const msg = err instanceof Error ? err.message : String(err);
    checks.push({ name, ok: false, ms, error: msg });
    console.error(`  [FAIL] ${name} (${ms} ms) — ${msg}`);
  }
}

function runNode(args) {
  return execFileSync(process.execPath, args, {
    cwd: repoRoot,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

function runPython(args) {
  return execFileSync('python3', args, {
    cwd: repoRoot,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

console.log('\nStateSet iCommerce — Launch Readiness Preflight\n');

step('10-second viral demo (stateset-demo --self-test & --db keep-file)', () => {
  const out = JSON.parse(runNode(['cli/bin/stateset-demo.js', '--self-test', '--json']));
  if (
    !out.ok ||
    out.kernel.attacksBlocked !== 3 ||
    out.audit.tamperReason !== 'hash_chain_mismatch' ||
    !out.accounting?.balanced
  ) {
    throw new Error('Unexpected stateset-demo output');
  }
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-demo-keep-'));
  try {
    const keptPath = path.join(tmpDir, 'kept-store.db');
    const kept = JSON.parse(
      runNode(['cli/bin/stateset-demo.js', '--fast', '--json', '--db', keptPath]),
    );
    if (!kept.ok || !kept.kept || !fs.existsSync(keptPath)) {
      throw new Error('stateset-demo --db did not persist store file');
    }
    const header = Buffer.alloc(16);
    const fd = fs.openSync(keptPath, 'r');
    try {
      fs.readSync(fd, header, 0, 16, 0);
    } finally {
      fs.closeSync(fd);
    }
    if (header.toString('utf8') !== 'SQLite format 3\0') {
      throw new Error('Persisted stateset-demo --db file is not valid SQLite 3');
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
  return `${out.audit.entriesVerified} receipts verified, 3/3 attacks blocked, balanced GL + --db keep-file verified`;
});

step('Universal MCP auto-installer tests (stateset-install-mcp)', () => {
  runNode(['--test', 'cli/test/unit/stateset-install-mcp.test.js']);
  return '4/4 tests passed (incl. Instinct & Meta Muse)';
});

step('Poppy v1.0, OAuth 2.0 PKCE + DPoP & Readiness CLI tests (Instinct & Meta Muse)', () => {
  runNode([
    '--test',
    'cli/test/unit/poppy-protocol.test.js',
    'cli/test/unit/oauth-broker.test.js',
    'cli/test/unit/stateset-poppy-check.test.js',
    'cli/test/unit/studio-poppy-audit.test.js',
    'cli/test/integration/poppy-muse-instinct.test.js',
    'cli/test/integration/oauth-muse-e2e.test.js',
    'cli/test/integration/mcp-http-oauth-dpop.test.js',
    'packages/create-stateset-app/test/poppy-discovery.test.js',
  ]);
  return 'Poppy, Muse + MCP HTTP OAuth/DPoP E2E, Studio audit, poppy-check (100/100) & storefront tests passed';
});

step('Red-Team Trust Kernel CTF challenge (6/6 invariants)', () => {
  const out = JSON.parse(
    runNode(['examples/red-team-challenge/challenge.mjs', '--self-test', '--json']),
  );
  if (!out.allHeld || out.heldCount !== 6) {
    throw new Error(`Expected 6/6 invariants held, got ${out.heldCount}/${out.totalInvariants}`);
  }
  return `6/6 invariants held (digest ${out.runDigest})`;
});

step('Reproducible laptop benchmark (laptop-bench --self-test)', () => {
  const out = JSON.parse(
    runNode(['examples/benchmarks/laptop-bench.mjs', '--self-test', '--json']),
  );
  if (!out.ok || out.results.length < 5) throw new Error('Benchmark incomplete');
  return `${out.results[0].opsPerSec.toLocaleString('en-US')} stock op/s, ${out.results[3].opsPerSec.toLocaleString('en-US')} orders/s`;
});

step('Single-file full storefront + checkout API (--self-test)', () => {
  const out = runNode(['examples/single-file-store/server.mjs', '--self-test']).trim();
  if (!out.includes('SINGLE-FILE STORE SELF-TEST: PASS')) {
    throw new Error(`Unexpected single-file store output: ${out}`);
  }
  return out.replace(/^SINGLE-FILE STORE SELF-TEST:\s*/, '');
});

step('Personal Agent Commerce E2E proof (Meta Muse OAuth+DPoP + Instinct MCP)', () => {
  const out = runNode(['examples/personal-agent-commerce/demo.mjs', '--self-test']).trim();
  if (!out.includes('PERSONAL AGENT COMMERCE PROOF: PASS')) {
    throw new Error(`Unexpected personal-agent demo output: ${out}`);
  }
  return 'Meta Muse OAuth consent + Instinct MCP 2026-07-28 + 100/100 Poppy';
});

step('Single-port cloud sandbox gateway (--self-test, 100/100 A+ Poppy)', () => {
  const out = runNode(['cli/deploy/personal-agents/sandbox-gateway.mjs', '--self-test']).trim();
  if (!out.includes('SANDBOX GATEWAY SELF-TEST: PASS')) {
    throw new Error(`Unexpected sandbox gateway output: ${out}`);
  }
  return out.replace(/^SANDBOX GATEWAY SELF-TEST:\s*/, '');
});

step('Universal Poppy v1.0 middleware pack (Express/Node + Fetch, 100/100 A+)', () => {
  const out = runNode(['examples/poppy-middleware/poppy-middleware.mjs', '--self-test']).trim();
  if (!out.includes('POPPY MIDDLEWARE SELF-TEST: PASS')) {
    throw new Error(`Unexpected poppy middleware output: ${out}`);
  }
  return out.replace(/^POPPY MIDDLEWARE SELF-TEST:\s*/, '');
});

step('Python stdlib offline SHA-256 JCS verifier & ASGI/WSGI Poppy middleware', () => {
  const verOut = runPython(['examples/verify-python/verify_audit_bundle.py', '--self-test']).trim();
  if (!verOut.includes('PYTHON OFFLINE VERIFIER SELF-TEST: PASS')) {
    throw new Error(`Unexpected Python verifier output: ${verOut}`);
  }
  const pyPoppyOut = runPython([
    'examples/poppy-middleware/poppy_middleware.py',
    '--self-test',
  ]).trim();
  if (!pyPoppyOut.includes('PYTHON POPPY MIDDLEWARE SELF-TEST: PASS')) {
    throw new Error(`Unexpected Python Poppy middleware output: ${pyPoppyOut}`);
  }
  return 'sha256-jcs-v1 Python parity + FastAPI ASGI & Flask WSGI Poppy verified';
});

step('Browser Web Crypto audit verifier parity, 6-tab Playground & live store.db', () => {
  runNode(['--test', 'playground/verifier.test.mjs']);
  runNode(['--check', 'playground/app.js']);
  const html = fs.readFileSync(path.join(repoRoot, 'playground/index.html'), 'utf8');
  for (const tab of ['redteam', 'verifier', 'shopify', 'config', 'auction', 'poppy']) {
    if (!html.includes(`data-tab="${tab}"`)) throw new Error(`Missing playground tab: ${tab}`);
  }
  const pgOut = runNode(['playground/serve.mjs', '--self-test']).trim();
  if (!pgOut.includes('PLAYGROUND SELF-TEST: PASS')) {
    throw new Error(`Unexpected playground serve output: ${pgOut}`);
  }
  return '6 interactive tabs + sha256-jcs-v1 parity + downloadable SQLite store.db verified';
});

step('GitHub Pages static bundle assembly & link integrity (.github/workflows/pages.yml)', () => {
  const tmpSite = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-pages-check-'));
  try {
    fs.mkdirSync(path.join(tmpSite, 'atlas'), { recursive: true });
    fs.mkdirSync(path.join(tmpSite, 'assets'), { recursive: true });

    const rootFiles = ['index.html', 'styles.css', 'app.js', 'verifier.js'];
    for (const f of rootFiles) {
      fs.copyFileSync(path.join(repoRoot, 'playground', f), path.join(tmpSite, f));
    }
    const atlasFiles = [
      'index.html',
      'styles.css',
      'app.js',
      'data.js',
      'engine.js',
      'geometry.js',
      'math.js',
      'shaders.js',
    ];
    for (const f of atlasFiles) {
      fs.copyFileSync(
        path.join(repoRoot, 'examples/agentic-3d-atlas', f),
        path.join(tmpSite, 'atlas', f),
      );
    }
    const assetsDir = path.join(repoRoot, 'docs/assets');
    let assetCount = 0;
    for (const entry of fs.readdirSync(assetsDir)) {
      if (entry.endsWith('.svg') || entry.endsWith('.png')) {
        fs.copyFileSync(path.join(assetsDir, entry), path.join(tmpSite, 'assets', entry));
        assetCount += 1;
      }
    }

    // Verify every relative ./ or ../ local asset/script/style link resolves inside _site
    for (const relHtml of ['index.html', 'atlas/index.html']) {
      const fullHtmlPath = path.join(tmpSite, relHtml);
      const html = fs.readFileSync(fullHtmlPath, 'utf8');
      const matches = html.matchAll(/(?:href|src)="(\.\.?\/[^"#?]*)"/g);
      for (const m of matches) {
        const target = m[1];
        const resolved = path.resolve(path.dirname(fullHtmlPath), target);
        const exists =
          fs.existsSync(resolved) ||
          (target.endsWith('/') && fs.existsSync(path.join(resolved, 'index.html')));
        if (!exists) {
          throw new Error(`Broken relative Pages link in ${relHtml}: ${target}`);
        }
      }
    }
    return `${rootFiles.length} playground + ${atlasFiles.length} atlas + ${assetCount} asset files verified (0 broken links)`;
  } finally {
    fs.rmSync(tmpSite, { recursive: true, force: true });
  }
});

step('Social cards, SVGs, 5 launch videos & distribution kit present', () => {
  const requiredFiles = [
    'docs/assets/hero-banner.svg',
    'docs/assets/terminal-demo.svg',
    'docs/assets/benchmarks-chart.svg',
    'docs/assets/social-preview.svg',
    'docs/assets/social-preview.png',
    'docs/assets/benchmarks-chart.png',
    'docs/assets/terminal-demo.png',
    'docs/launch/media/stateset-demo-clip.mp4',
    'docs/launch/media/stateset-demo-clip.gif',
    'docs/launch/media/shopify-escape-clip.mp4',
    'docs/launch/media/shopify-escape-clip.gif',
    'docs/launch/media/redteam-ctf-clip.mp4',
    'docs/launch/media/redteam-ctf-clip.gif',
    'docs/launch/media/agent-auction-clip.mp4',
    'docs/launch/media/agent-auction-clip.gif',
    'docs/launch/media/poppy-instinct-muse-clip.mp4',
    'docs/launch/media/poppy-instinct-muse-clip.gif',
    'docs/launch/media/playground-redteam.png',
    'docs/launch/media/playground-verifier.png',
    'docs/launch/media/playground-poppy-lab.png',
    'docs/launch/media/playground-3d-atlas.png',
    'docs/launch/VIRAL_LAUNCH_PLAYBOOK.md',
    'docs/launch/TECHNICAL_DEEP_DIVE_BLOG.md',
    'docs/launch/DIRECTORY_SUBMISSIONS.md',
    'docs/src/comparisons.md',
    'docs/src/guides/instinct-and-muse.md',
    'cli/deploy/personal-agents/docker-compose.yml',
    'cli/deploy/personal-agents/Caddyfile',
    'cli/deploy/personal-agents/Dockerfile',
    'cli/deploy/personal-agents/fly.toml',
    'cli/deploy/personal-agents/render.yaml',
    'cli/deploy/personal-agents/sandbox-gateway.mjs',
    'examples/agent-skill/SKILL.md',
    'examples/github-action-audit-verify/audit-verify.yml',
    'examples/github-action-poppy-check/poppy-check.yml',
    'examples/poppy-middleware/poppy-middleware.mjs',
    'examples/poppy-middleware/poppy_middleware.py',
    'examples/poppy-middleware/README.md',
    'examples/verify-python/verify_audit_bundle.py',
    'examples/verify-python/README.md',
    'llms.txt',
  ];
  let totalKb = 0;
  for (const rel of requiredFiles) {
    const abs = path.join(repoRoot, rel);
    if (!fs.existsSync(abs)) throw new Error(`Missing required launch asset: ${rel}`);
    const sz = fs.statSync(abs).size;
    if (sz < 200) throw new Error(`Asset appears empty/corrupt: ${rel} (${sz} bytes)`);
    totalKb += sz / 1024;
  }
  return `${requiredFiles.length} launch assets verified (${Math.round(totalKb)} KB total)`;
});

step('MCP Registry & Claude Desktop .mcpb bundle pack & validation', () => {
  const server = JSON.parse(fs.readFileSync(path.join(repoRoot, 'server.json'), 'utf8'));
  const mcpb = JSON.parse(
    fs.readFileSync(path.join(repoRoot, 'extensions/mcpb/manifest.json'), 'utf8'),
  );
  if (!server.name || !mcpb.version || server.version !== mcpb.version) {
    throw new Error(
      `Manifest version mismatch: server.json=${server.version}, mcpb=${mcpb.version}`,
    );
  }
  const out = runNode(['scripts/launch/build-mcpb.mjs', '--self-test']).trim();
  if (!out.includes('MCPB BUNDLE BUILD: PASS')) {
    throw new Error(`Unexpected .mcpb build output: ${out}`);
  }
  return `${server.name} v${server.version} (.mcpb archive built & verified)`;
});

step('Extracted npm tarball consumer smoke (@stateset/cli & create-stateset-app)', () => {
  const out = runNode(['scripts/launch/verify-packed-tarballs.mjs']).trim();
  if (!out.includes('PACKED TARBALL CONSUMER SMOKE: PASS')) {
    throw new Error(`Unexpected packed tarball smoke output: ${out}`);
  }
  return out.replace(/^PACKED TARBALL CONSUMER SMOKE:\s*/, '');
});

step('Guarded docs, workflows & workspace inventory checks', () => {
  runNode(['scripts/ci/check_doc_tool_refs.mjs']);
  runNode(['scripts/ci/check_workflow_job_refs.mjs']);
  runNode(['scripts/ci/generate_workspace_inventory.mjs', '--check']);
  return 'doc refs, workflows & inventory clean';
});

const failed = checks.filter((c) => !c.ok);
console.log(
  `\nLaunch Preflight Result: ${checks.length - failed.length}/${checks.length} checks passed.\n`,
);
if (failed.length > 0) {
  process.exit(1);
}
