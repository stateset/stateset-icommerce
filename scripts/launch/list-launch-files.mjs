#!/usr/bin/env node
/**
 * StateSet iCommerce — Launch & Personal-Agent File Selector
 *
 * Cleanly separates the Viral Launch, Interactive Playground, Poppy v1.0,
 * Instinct, Meta Muse, and OAuth/DPoP changes from unrelated branch work
 * (such as ERP work on `feat/erp-fix-plan`).
 *
 * Preview-only by default (never mutates git index unless `--stage --apply` is passed).
 *
 * Usage:
 *   node scripts/launch/list-launch-files.mjs
 *   node scripts/launch/list-launch-files.mjs --json
 *   node scripts/launch/list-launch-files.mjs --stage                     # preview git add (dedicated files)
 *   node scripts/launch/list-launch-files.mjs --stage --include-shared    # preview including README/package/inventory
 *   node scripts/launch/list-launch-files.mjs --stage --include-shared --apply
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');

const LAUNCH_PATH_PREFIXES = [
  '.github/ISSUE_TEMPLATE/red-team-report.yml',
  '.github/workflows/pages.yml',
  'cli/bin/stateset-demo.js',
  'cli/bin/stateset-dev.js',
  'cli/bin/stateset-install-mcp.js',
  'cli/bin/stateset-mcp-http.js',
  'cli/bin/stateset-migrate.js',
  'cli/bin/stateset-muse.js',
  'cli/bin/stateset-poppy-check.js',
  'cli/bin/stateset-studio.js',
  'cli/bin/stateset.js',
  'cli/deploy/muse/submission.example.json',
  'cli/deploy/personal-agents/',
  'cli/src/connectors/muse.js',
  'cli/src/connectors/oauth-broker.js',
  'cli/src/connectors/poppy.js',
  'cli/src/dev-stack.js',
  'cli/src/studio/server.js',
  'cli/test/integration/mcp-http-oauth-dpop.test.js',
  'cli/test/integration/oauth-muse-e2e.test.js',
  'cli/test/integration/poppy-muse-instinct.test.js',
  'cli/test/unit/dev-stack.test.js',
  'cli/test/unit/oauth-broker.test.js',
  'cli/test/unit/poppy-protocol.test.js',
  'cli/test/unit/stateset-demo.test.js',
  'cli/test/unit/stateset-install-mcp.test.js',
  'cli/test/unit/stateset-poppy-check.test.js',
  'cli/test/unit/studio-poppy-audit.test.js',
  'crates/stateset-http/src/route_policy.rs',
  'crates/stateset-http/src/routes/health.rs',
  'docs/assets/',
  'docs/launch/',
  'docs/src/comparisons.md',
  'docs/src/guides/instinct-and-muse.md',
  'docs/src/security/http-authz.md',
  'examples/agent-skill/',
  'examples/agentic-3d-atlas/app.js',
  'examples/agentic-3d-atlas/index.html',
  'examples/benchmarks/laptop-bench.mjs',
  'examples/github-action-audit-verify/',
  'examples/github-action-poppy-check/',
  'examples/personal-agent-commerce/',
  'examples/poppy-middleware/',
  'examples/red-team-challenge/',
  'examples/single-file-store/',
  'examples/verify-python/',
  'llms.txt',
  'packages/create-stateset-app/templates/storefront/app/.well-known/',
  'packages/create-stateset-app/templates/storefront/app/products/',
  'packages/create-stateset-app/templates/storefront/lib/poppy.js',
  'packages/create-stateset-app/templates/storefront/lib/stripe-checkout.js',
  'packages/create-stateset-app/test/poppy-discovery.test.js',
  'playground/',
  'scripts/launch/',
];

const SHARED_LAUNCH_FILES = new Set([
  'README.md',
  'package.json',
  'cli/package.json',
  'cli/README.md',
  'bindings/node/README.md',
  'bindings/python/README.md',
  'crates/stateset-sdk/README.md',
  'docs/src/index.md',
  'docs/src/SUMMARY.md',
  'examples/README.md',
  'artifacts/compatibility/workspace-inventory.json',
  'docs/src/appendix/workspace-inventory.md',
]);

function isLaunchPath(relPath) {
  return LAUNCH_PATH_PREFIXES.some((prefix) =>
    prefix.endsWith('/') ? relPath.startsWith(prefix) : relPath === prefix,
  );
}

function getDirtyFiles() {
  const out = execFileSync('git', ['status', '--porcelain=v1', '-uall'], {
    cwd: repoRoot,
    encoding: 'utf8',
    maxBuffer: 10 * 1024 * 1024,
  });
  return out
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const status = line.slice(0, 2);
      const rawPath = line.slice(3);
      const file = rawPath.includes(' -> ') ? rawPath.split(' -> ').pop() : rawPath;
      return { status, file };
    });
}

const args = new Set(process.argv.slice(2));
const includeShared = args.has('--include-shared');
const dirty = getDirtyFiles();
const dedicatedFiles = dirty.filter(
  (entry) => isLaunchPath(entry.file) && fs.existsSync(path.join(repoRoot, entry.file)),
);
const sharedFiles = dirty.filter(
  (entry) => SHARED_LAUNCH_FILES.has(entry.file) && fs.existsSync(path.join(repoRoot, entry.file)),
);
const otherFiles = dirty.filter(
  (entry) => !isLaunchPath(entry.file) && !SHARED_LAUNCH_FILES.has(entry.file),
);
const selectedFiles = includeShared ? [...dedicatedFiles, ...sharedFiles] : dedicatedFiles;

if (args.has('--json')) {
  console.log(
    JSON.stringify(
      {
        ok: true,
        dedicatedLaunchCount: dedicatedFiles.length,
        sharedLaunchCount: sharedFiles.length,
        totalLaunchCount: dedicatedFiles.length + sharedFiles.length,
        otherBranchChangesCount: otherFiles.length,
        dedicatedLaunchFiles: dedicatedFiles.map((f) => f.file),
        sharedLaunchFiles: sharedFiles.map((f) => f.file),
      },
      null,
      2,
    ),
  );
  process.exit(0);
}

console.log(
  `\nStateSet Launch & Personal-Agent Surface (${dedicatedFiles.length} dedicated + ${sharedFiles.length} shared = ${dedicatedFiles.length + sharedFiles.length} files; ${otherFiles.length} other branch files untouched)\n`,
);
for (const entry of dedicatedFiles) {
  console.log(`  ${entry.status} ${entry.file}`);
}
if (sharedFiles.length > 0) {
  console.log(`\nShared root/package/doc files (pass --include-shared to include):`);
  for (const entry of sharedFiles) {
    console.log(`  ${entry.status} ${entry.file}`);
  }
}

if (args.has('--stage')) {
  if (!args.has('--apply')) {
    console.log(
      `\n[PREVIEW] Would stage ${selectedFiles.length} file(s). Re-run with \`--stage${includeShared ? ' --include-shared' : ''} --apply\` to stage.`,
    );
  } else if (selectedFiles.length > 0) {
    execFileSync('git', ['add', '--', ...selectedFiles.map((f) => f.file)], {
      cwd: repoRoot,
      stdio: 'inherit',
    });
    console.log(`\nStaged ${selectedFiles.length} launch/personal-agent files.`);
  }
}
console.log('');
