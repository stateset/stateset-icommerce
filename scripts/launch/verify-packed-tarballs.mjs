#!/usr/bin/env node
/**
 * StateSet iCommerce — Offline Packed npm Tarball Consumer Verification
 *
 * Packs BOTH `@stateset/cli` and `create-stateset-app` via `npm pack`, extracts
 * the resulting `.tgz` tarballs into completely isolated `/tmp` directories
 * outside the repository, and exercises all flagship launch CLIs and storefront
 * scaffolding directly from the packed tarballs.
 *
 * Catches missing `package.json` `files` entries, broken relative imports
 * escaping package boundaries, missing shebangs, or accidental secrets before
 * `npm publish`.
 *
 * Usage:
 *   node scripts/launch/verify-packed-tarballs.mjs
 */

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');

const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-tarball-smoke-'));
const npmCacheDir = path.join(tmpRoot, 'npm-cache');
fs.mkdirSync(npmCacheDir, { recursive: true });

const baseEnv = {
  ...process.env,
  npm_config_cache: npmCacheDir,
};

function run(cmd, args, { cwd, env = baseEnv } = {}) {
  return execFileSync(cmd, args, {
    cwd,
    env,
    encoding: 'utf8',
    timeout: 120_000,
    maxBuffer: 16 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

try {
  // 1. Pack @stateset/cli and create-stateset-app
  const packDir = path.join(tmpRoot, 'packs');
  fs.mkdirSync(packDir, { recursive: true });

  const [cliPack] = JSON.parse(
    run('npm', ['pack', '--ignore-scripts', '--json', '--pack-destination', packDir], {
      cwd: path.join(repoRoot, 'cli'),
    }),
  );
  const [csaPack] = JSON.parse(
    run('npm', ['pack', '--ignore-scripts', '--json', '--pack-destination', packDir], {
      cwd: path.join(repoRoot, 'packages/create-stateset-app'),
    }),
  );

  const cliFiles = new Set(cliPack.files.map((f) => f.path));
  const csaFiles = new Set(csaPack.files.map((f) => f.path));

  for (const required of [
    'bin/stateset-demo.js',
    'bin/stateset-dev.js',
    'bin/stateset-install-mcp.js',
    'bin/stateset-mcp-http.js',
    'bin/stateset-migrate.js',
    'bin/stateset-muse.js',
    'bin/stateset-poppy-check.js',
    'bin/stateset-studio.js',
    'bin/stateset-verify.js',
    'src/connectors/poppy.js',
    'src/connectors/oauth-broker.js',
    'src/connectors/muse.js',
    'src/dev-stack.js',
    'src/studio/server.js',
    'deploy/personal-agents/sandbox-gateway.mjs',
    'deploy/personal-agents/Dockerfile',
    'deploy/personal-agents/fly.toml',
    'deploy/personal-agents/render.yaml',
  ]) {
    assert.ok(cliFiles.has(required), `@stateset/cli tarball missing ${required}`);
  }

  for (const required of [
    'templates/storefront/lib/poppy.js',
    'templates/storefront/lib/stripe-checkout.js',
    'templates/storefront/app/.well-known/poppy.json/route.ts',
    'templates/storefront/app/products/[slug]/page.tsx',
  ]) {
    assert.ok(csaFiles.has(required), `create-stateset-app tarball missing ${required}`);
  }

  // Ensure zero secrets or SQLite DB artifacts leaked into tarballs
  for (const file of cliPack.files) {
    assert.ok(
      !file.path.includes('secrets/') &&
        !file.path.endsWith('.db') &&
        !file.path.endsWith('.sqlite') &&
        !file.path.endsWith('.tgz'),
      `Forbidden file packed into @stateset/cli tarball: ${file.path}`,
    );
  }

  // 2. Extract @stateset/cli into an isolated directory outside the monorepo
  const cliExtract = path.join(tmpRoot, 'cli-extracted');
  fs.mkdirSync(cliExtract, { recursive: true });
  run('tar', ['-xzf', path.join(packDir, cliPack.filename), '-C', cliExtract]);
  const cliPkgDir = path.join(cliExtract, 'package');

  // Verify every declared bin has a valid node shebang
  const cliManifest = JSON.parse(fs.readFileSync(path.join(cliPkgDir, 'package.json'), 'utf8'));
  for (const [binName, relPath] of Object.entries(cliManifest.bin)) {
    const absBin = path.join(cliPkgDir, relPath);
    assert.ok(fs.existsSync(absBin), `Packed bin missing: ${binName} -> ${relPath}`);
    const firstLine = fs.readFileSync(absBin, 'utf8').split('\n')[0];
    assert.ok(
      firstLine.startsWith('#!/usr/bin/env node'),
      `Packed bin ${binName} missing node shebang: ${firstLine}`,
    );
  }

  // Symlink workspace runtime node_modules (zero relative imports outside cliPkgDir)
  fs.symlinkSync(
    path.join(repoRoot, 'cli/node_modules'),
    path.join(cliPkgDir, 'node_modules'),
    'dir',
  );

  // Execute flagship launch CLIs directly from the extracted tarball
  const demoOut = JSON.parse(
    run(process.execPath, [path.join(cliPkgDir, 'bin/stateset-demo.js'), '--self-test', '--json'], {
      cwd: tmpRoot,
    }),
  );
  assert.equal(demoOut.ok, true);
  assert.equal(demoOut.kernel.attacksBlocked, 3);
  assert.equal(demoOut.audit.tamperReason, 'hash_chain_mismatch');

  const poppyOut = JSON.parse(
    run(
      process.execPath,
      [path.join(cliPkgDir, 'bin/stateset-poppy-check.js'), '--self-test', '--json'],
      { cwd: tmpRoot },
    ),
  );
  assert.equal(poppyOut.score, 100);
  assert.equal(poppyOut.grade, 'A+');

  const installOut = JSON.parse(
    run(
      process.execPath,
      [
        path.join(cliPkgDir, 'bin/stateset-install-mcp.js'),
        '--client',
        'instinct',
        '--public-url',
        'https://tarball.example.com',
        '--json',
      ],
      { cwd: tmpRoot },
    ),
  );
  assert.equal(installOut.ok, true);

  for (const binFile of [
    'bin/stateset-verify.js',
    'bin/stateset-dev.js',
    'bin/stateset-studio.js',
    'bin/stateset-muse.js',
    'bin/stateset-mcp-http.js',
  ]) {
    const res = spawnSync(process.execPath, [path.join(cliPkgDir, binFile), '--help'], {
      cwd: tmpRoot,
      env: baseEnv,
      encoding: 'utf8',
      timeout: 30_000,
    });
    assert.equal(res.status, 0, `${binFile} --help exited ${res.status}: ${res.stderr}`);
    const combined = `${res.stdout || ''}${res.stderr || ''}`;
    assert.ok(combined.length > 40, `Unexpected empty --help from ${binFile}`);
  }

  const gwOut = run(
    process.execPath,
    [path.join(cliPkgDir, 'deploy/personal-agents/sandbox-gateway.mjs'), '--self-test'],
    { cwd: tmpRoot },
  ).trim();
  assert.match(gwOut, /SANDBOX GATEWAY SELF-TEST: PASS.*score=100\/100 A\+/);

  // 3. Extract create-stateset-app and scaffold a real storefront from the packed tarball
  const csaExtract = path.join(tmpRoot, 'csa-extracted');
  fs.mkdirSync(csaExtract, { recursive: true });
  run('tar', ['-xzf', path.join(packDir, csaPack.filename), '-C', csaExtract]);
  const csaPkgDir = path.join(csaExtract, 'package');

  const scaffoldParent = path.join(tmpRoot, 'scaffold-out');
  fs.mkdirSync(scaffoldParent, { recursive: true });
  run(
    process.execPath,
    [
      path.join(csaPkgDir, 'bin/create-stateset-app.js'),
      'tarball-store',
      '--yes',
      '--skip-install',
    ],
    { cwd: scaffoldParent },
  );
  const scaffoldDir = path.join(scaffoldParent, 'tarball-store');
  for (const rel of [
    'package.json',
    'lib/poppy.js',
    'lib/stripe-checkout.js',
    'app/.well-known/poppy.json/route.ts',
    'app/products/[slug]/page.tsx',
  ]) {
    assert.ok(fs.existsSync(path.join(scaffoldDir, rel)), `Scaffold missing ${rel}`);
  }

  console.log(
    `PACKED TARBALL CONSUMER SMOKE: PASS (@stateset/cli ${cliPack.files.length} files + create-stateset-app ${csaPack.files.length} files verified outside repo)`,
  );
} finally {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
}
