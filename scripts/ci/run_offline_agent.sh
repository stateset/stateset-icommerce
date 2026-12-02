#!/usr/bin/env bash
# Build the Node binding from this commit, then run the offline agent demo
# with no network connectivity. Set SKIP_EMBEDDED_BUILD=1 to reuse an
# already built bindings/node/*.node (local escape hatch; CI always builds).
# Set REQUIRE_NETNS=1 to fail instead of falling back when no network
# namespace is available (CI sets this).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${REPO_ROOT}"

if [[ "${SKIP_EMBEDDED_BUILD:-0}" != "1" ]]; then
  npm --prefix bindings/node ci
  # Measure carry against the shipping artifact: `build` uses the
  # release-node profile (fat LTO, symbol stripping). The debug build is
  # roughly an order of magnitude larger and is never published.
  npm --prefix bindings/node run build
fi

if unshare -rn true 2>/dev/null; then
  echo "running offline demo in an isolated network namespace"
  unshare -rn node examples/offline-agent/demo.mjs --self-test
elif [[ "${REQUIRE_NETNS:-0}" == "1" ]]; then
  echo "error: unshare -rn unavailable and REQUIRE_NETNS=1" >&2
  exit 1
else
  echo "warning: unshare -rn unavailable; running without network isolation" >&2
  node examples/offline-agent/demo.mjs --self-test
fi
