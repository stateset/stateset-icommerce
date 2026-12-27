#!/usr/bin/env bash
set -euo pipefail

# Cross-Interface Business Outcomes Conformance Suite
# Runs bindings/test-vectors/business-outcomes-v1.json identically across:
#   1. Rust (stateset-embedded)
#   2. Node (@stateset/embedded)
#   3. Governed MCP (@stateset/cli strict Trust Kernel)
#   4. Python (stateset_embedded)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

echo "=== [1/4] Rust (stateset-embedded) conformance ==="
cargo test -p stateset-embedded --test business_outcomes_conformance

echo "=== [2/4] Node (@stateset/embedded) conformance ==="
node --test bindings/node/test/business-outcomes-conformance.js

echo "=== [3/4] Governed MCP (@stateset/cli strict Trust Kernel) conformance ==="
node --test cli/test/unit/business-outcomes-mcp-conformance.test.js

echo "=== [4/4] Python (stateset_embedded) conformance ==="
if [ -x "bindings/python/.venv/bin/python" ] && bindings/python/.venv/bin/python -m pytest --version >/dev/null 2>&1; then
  bindings/python/.venv/bin/python -m pytest bindings/python/tests/test_business_outcomes_conformance.py
elif command -v python3 >/dev/null 2>&1 && python3 -m pytest --version >/dev/null 2>&1; then
  PYTHONPATH="$ROOT_DIR/bindings/python/python" python3 -m pytest bindings/python/tests/test_business_outcomes_conformance.py
elif command -v pytest >/dev/null 2>&1; then
  PYTHONPATH="$ROOT_DIR/bindings/python/python" pytest bindings/python/tests/test_business_outcomes_conformance.py
else
  echo "pytest not installed; skipping Python conformance" >&2
  exit 1
fi

echo "=== Cross-Interface Conformance: 4/4 surfaces PASSED (Rust, Node, Governed MCP, Python) ==="
