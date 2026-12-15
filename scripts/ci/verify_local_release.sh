#!/usr/bin/env bash
set -euo pipefail

# Local full-stack release verification gate for StateSet iCommerce.
# Runs Rust formatting/check/kernel tests, CNSA 2.0 CBOM strict check,
# MCP API coverage, core tier smoke sweep, kernel governance, inventory,
# doc-tool-refs, and workflow checks deterministically in one command.

export RUSTC_WRAPPER=""

echo "==> 1/7 Rust formatting & kernel checks"
cargo fmt -p stateset-db -p stateset-core -p stateset-sync -- --check
cargo check -p stateset-core -p stateset-sync --lib
cargo check -p stateset-db --all-features --lib
cargo test -p stateset-db --lib kernel::run::tests
cargo test -p stateset-db --test sqlite_kernel_finance_money_binding

echo "==> 2/7 CNSA 2.0 CBOM strict mode check"
node cli/bin/stateset-verify.js --crypto-inventory --cnsa2-strict --json | node -e '
const d = JSON.parse(require("fs").readFileSync(0, "utf8"));
if (d.summary.score < 95) {
  console.error("CBOM strict score below A+ threshold:", d.summary);
  process.exit(1);
}
console.log("CBOM strict passed:", d.summary.score + "/100 (" + d.summary.grade + ")");
'

echo "==> 3/7 Core CLI unit & E2E suites (VES sync, live edge-to-hub E2E, NSR approvers, CNSA 2.0, read tools)"
node --test \
  cli/test/unit/server-ves-sync.test.js \
  cli/test/integration/server-ves-sync-e2e.test.js \
  cli/test/unit/kernel-v23-approvers.test.js \
  cli/test/unit/cnsa2-strict-mode.test.js \
  cli/test/unit/mcp-v23-read-tools.test.js

echo "==> 4/7 MCP API coverage & tool registry suite"
npm --prefix cli run test:api-coverage

echo "==> 5/7 MCP core tier fresh-store smoke sweep"
node --test cli/test/integration/mcp-tool-tiers.test.js

echo "==> 6/7 Kernel mutation governance (100%)"
node ./scripts/ci/check_kernel_coverage.mjs

echo "==> 7/7 Workspace inventory, doc refs, and workflow graphs"
npm run check:workspace-inventory
npm run check:doc-tool-refs
npm run check:workflows

echo "==> ALL LOCAL RELEASE GATES PASSED"
