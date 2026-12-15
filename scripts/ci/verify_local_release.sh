#!/usr/bin/env bash
set -euo pipefail

# Local full-stack release verification gate for StateSet iCommerce.
# Runs Rust formatting/check/kernel tests, CNSA 2.0 CBOM strict check,
# MCP API coverage, core tier smoke sweep, kernel governance, inventory,
# doc-tool-refs, and workflow checks deterministically in one command.

export RUSTC_WRAPPER=""

echo "==> 1/7 Rust formatting, safety/metadata audits & kernel checks"
cargo fmt -p stateset-db -p stateset-core -p stateset-sync -p stateset-icp-client -p stateset-saga -- --check
python3 -c '
import glob, os, re, sys

# 1. Production panic-free audit across 15 core crates
panic_crates = (
    "stateset-a2a", "stateset-crypto", "stateset-db", "stateset-ffi",
    "stateset-http", "stateset-icp-client", "stateset-icp-iut", "stateset-jobs",
    "stateset-macros", "stateset-migrations", "stateset-observability",
    "stateset-policy", "stateset-saga", "stateset-sdk", "stateset-sync",
)
bad_panics = []
for crate in panic_crates:
    for path in sorted(glob.glob(f"crates/{crate}/src/**/*.rs", recursive=True)):
        if "/tests/" in path or path.endswith("_test.rs") or path.endswith("tests.rs"):
            continue
        lines = open(path).read().split("#[cfg(test)]")[0].splitlines()
        for i, line in enumerate(lines, 1):
            s = line.strip()
            if s.startswith("//") or s.startswith("*"):
                continue
            for pat in (r"\.unwrap\(", r"\.expect\(", r"\bpanic!\(", r"\btodo!\("):
                if re.search(pat, s):
                    bad_panics.append(f"{path}:{i}: {s}")
if bad_panics:
    print("Production panic-free audit failed:", *bad_panics, sep="\n", file=sys.stderr)
    sys.exit(1)

# 2. Zero-unsafe audit across all 22 non-FFI crates
bad_unsafe = []
for d in sorted(glob.glob("crates/*")):
    if not os.path.isfile(os.path.join(d, "Cargo.toml")):
        continue
    name = os.path.basename(d)
    if name == "stateset-ffi":
        continue
    for path in sorted(glob.glob(f"{d}/src/**/*.rs", recursive=True)):
        lines = open(path).read().split("#[cfg(test)]")[0].splitlines()
        for i, line in enumerate(lines, 1):
            s = line.strip()
            if s.startswith("//") or s.startswith("*"):
                continue
            if re.search(r"\bunsafe\s*(\{|fn\b|impl\b|trait\b)", s):
                bad_unsafe.append(f"{path}:{i}: {s}")
if bad_unsafe:
    print("Zero-unsafe audit failed:", *bad_unsafe, sep="\n", file=sys.stderr)
    sys.exit(1)

# 3. 23-crate README & Cargo.toml publish metadata audit
bad_meta = []
for d in sorted(glob.glob("crates/*")):
    if not os.path.isfile(os.path.join(d, "Cargo.toml")):
        continue
    name = os.path.basename(d)
    toml = open(os.path.join(d, "Cargo.toml")).read()
    pub = not bool(re.search(r"publish\s*=\s*false", toml))
    if not os.path.isfile(os.path.join(d, "README.md")):
        bad_meta.append(f"{name}: missing README.md")
    if pub:
        if not re.search(r"^\s*readme\s*=", toml, re.M):
            bad_meta.append(f"{name}: missing readme in Cargo.toml")
        if not re.search(r"^\s*keywords(\.workspace)?\s*=", toml, re.M):
            bad_meta.append(f"{name}: missing keywords in Cargo.toml")
        if not re.search(r"^\s*categories(\.workspace)?\s*=", toml, re.M):
            bad_meta.append(f"{name}: missing categories in Cargo.toml")
if bad_meta:
    print("Crate README/metadata audit failed:", *bad_meta, sep="\n", file=sys.stderr)
    sys.exit(1)

print("Rust audits passed: 15/15 panic-free, 22/22 non-FFI zero-unsafe, 23/23 README & metadata complete")
'
cargo check -p stateset-core -p stateset-sync --lib
cargo check -p stateset-db --all-features --lib
cargo test -p stateset-icp-client --lib
cargo test -p stateset-db --lib kernel::run::tests
cargo test -p stateset-db --lib kernel::state_proof::tests
cargo test -p stateset-db --test sqlite_kernel_finance_money_binding
cargo test -p stateset-db --test sqlite_verifiable_state_proof
cargo test --manifest-path bindings/wasm/Cargo.toml --lib ves_outbox::tests
if [[ -n "${POSTGRES_URL:-${DATABASE_URL:-}}" ]]; then
  echo "==> 1b/7 Live PostgreSQL kernel parity suites"
  cargo test -p stateset-db --features postgres --test postgres_kernel_finance_money_binding --test postgres_kernel_round8
fi

echo "==> 2/7 CNSA 2.0 CBOM strict mode check (100/100 A+)"
node cli/bin/stateset-verify.js --crypto-inventory --cnsa2-strict --json | node -e '
const d = JSON.parse(require("fs").readFileSync(0, "utf8"));
if (d.summary.score < 100) {
  console.error("CBOM strict score below 100/100 A+ threshold:", d.summary);
  process.exit(1);
}
console.log("CBOM strict passed:", d.summary.score + "/100 (" + d.summary.grade + ")");
'

echo "==> 3/7 Core CLI unit & E2E suites (VES sync, live edge-to-hub E2E, B2B federation, autonomous swarm, host-effects, NSR approvers, CNSA 2.0, read tools, binding codegen)"
node --test \
  cli/test/unit/server-ves-sync.test.js \
  cli/test/integration/server-ves-sync-e2e.test.js \
  cli/test/integration/b2b-federation-e2e.test.js \
  cli/test/unit/autonomous-swarm.test.js \
  cli/test/integration/kernel-host-effects-reconcile.test.js \
  cli/test/unit/state-proof-verify.test.js \
  cli/test/integration/state-proof-quorum-e2e.test.js \
  cli/test/unit/kernel-v23-approvers.test.js \
  cli/test/unit/cnsa2-strict-mode.test.js \
  cli/test/unit/mcp-v23-read-tools.test.js \
  cli/test/unit/mcp-http-security.test.js \
  cli/test/unit/mcp-spec-primitives.test.js \
  bindings/generator/generate.test.mjs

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
