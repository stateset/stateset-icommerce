#!/usr/bin/env node
/**
 * StateSet iCommerce — Claude Desktop Extension (`.mcpb`) Packager & Verifier
 *
 * Validates version parity across `cli/package.json`, `server.json`,
 * `extensions/mcpb/manifest.json`, and `extensions/mcpb/server/index.js`,
 * then builds and verifies a clean `.mcpb` zip archive ready for submission
 * to the Claude Desktop Extensions directory.
 *
 * Usage:
 *   node scripts/launch/build-mcpb.mjs --self-test
 *   node scripts/launch/build-mcpb.mjs --out ./dist/stateset-icommerce.mcpb
 */

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');

const { values } = parseArgs({
  options: {
    out: { type: 'string' },
    'self-test': { type: 'boolean', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  strict: true,
});

if (values.help) {
  console.log(`Usage: node scripts/launch/build-mcpb.mjs [--out <path.mcpb>] [--self-test]`);
  process.exit(0);
}

const cliPkg = JSON.parse(fs.readFileSync(path.join(repoRoot, 'cli/package.json'), 'utf8'));
const serverJson = JSON.parse(fs.readFileSync(path.join(repoRoot, 'server.json'), 'utf8'));
const mcpbDir = path.join(repoRoot, 'extensions/mcpb');
const manifestPath = path.join(mcpbDir, 'manifest.json');
const entryPath = path.join(mcpbDir, 'server/index.js');

const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
assert.equal(
  manifest.version,
  cliPkg.version,
  `mcpb manifest version (${manifest.version}) !== cli/package.json (${cliPkg.version})`,
);
assert.equal(
  serverJson.version,
  cliPkg.version,
  `server.json version (${serverJson.version}) !== cli/package.json (${cliPkg.version})`,
);
assert.equal(manifest.server?.entry_point, 'server/index.js');

// Syntax-check server/index.js and verify exact @stateset/cli version pin
execFileSync(process.execPath, ['--check', entryPath], { stdio: 'pipe' });
const entrySource = fs.readFileSync(entryPath, 'utf8');
assert.ok(
  entrySource.includes(`@stateset/cli@${manifest.version}`),
  `extensions/mcpb/server/index.js must pin @stateset/cli@${manifest.version}`,
);

const tmpDir = values['self-test']
  ? fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcpb-'))
  : null;
const outFile = values.out
  ? path.resolve(values.out)
  : tmpDir
    ? path.join(tmpDir, `stateset-icommerce-${manifest.version}.mcpb`)
    : path.join(repoRoot, `stateset-icommerce-${manifest.version}.mcpb`);

try {
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  // Build deterministic zip archive using Python stdlib zipfile
  execFileSync(
    'python3',
    [
      '-c',
      [
        'import json, sys, zipfile',
        'src_dir, out_path = sys.argv[1], sys.argv[2]',
        'entries = ["manifest.json", "server/index.js"]',
        'with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:',
        '    for rel in entries:',
        '        zf.write(f"{src_dir}/{rel}", arcname=rel)',
        'with zipfile.ZipFile(out_path, "r") as zf:',
        '    names = sorted(zf.namelist())',
        '    assert names == sorted(entries), f"Unexpected archive entries: {names}"',
        '    parsed = json.loads(zf.read("manifest.json").decode("utf-8"))',
        '    assert parsed["name"] == "stateset-icommerce"',
      ].join('\n'),
      mcpbDir,
      outFile,
    ],
    { stdio: 'pipe' },
  );

  const bytes = fs.statSync(outFile).size;
  assert.ok(bytes > 300, `Unexpected tiny .mcpb archive (${bytes} bytes)`);
  console.log(
    `MCPB BUNDLE BUILD: PASS (${manifest.name}@${manifest.version}, ${bytes} bytes${values['self-test'] ? ', self-test cleaned up' : ` -> ${outFile}`})`,
  );
} finally {
  if (tmpDir) {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}
