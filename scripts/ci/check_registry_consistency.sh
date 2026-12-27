#!/usr/bin/env bash
# Compare the latest `v*` tag against every public registry we publish to.
#
#   scripts/ci/check_registry_consistency.sh [--version 2.0.0] [--report PATH]
#
# v1.31.0 and v1.32.0 were tagged with only `v*`, so crates.io moved to 1.32.0
# while npm and PyPI silently stayed on 1.30.0 for two releases. Nothing noticed
# until a user did. This is the thing that notices: it runs daily, compares the
# tag against what each registry actually serves, and exits non-zero on drift so
# the workflow can open the "Registry drift" issue.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
REPORT_PATH="${REGISTRY_CONSISTENCY_REPORT:-${ROOT_DIR}/artifacts/registry-consistency/report.md}"
USER_AGENT='stateset-icommerce release-consistency (https://github.com/stateset/stateset-icommerce)'

usage() {
  cat <<'EOF'
Usage: check_registry_consistency.sh [options]

Fails when a published registry version does not match the latest v* tag.

Options:
  --version VERSION   Expected version (default: latest v* tag reachable here).
  --report PATH       Markdown report destination
                      (default: artifacts/registry-consistency/report.md).
  -h, --help          Show this help message.
EOF
}

expected=""

while (($# > 0)); do
  case "$1" in
    --version)
      [[ $# -ge 2 ]] || {
        echo "missing value for --version" >&2
        exit 2
      }
      expected="${2#v}"
      shift 2
      ;;
    --report)
      [[ $# -ge 2 ]] || {
        echo "missing value for --report" >&2
        exit 2
      }
      REPORT_PATH="$2"
      shift 2
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

cd "$ROOT_DIR"

if [[ -z "$expected" ]]; then
  expected="$(git tag --list 'v[0-9]*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | head -n1 || true)"
  expected="${expected#v}"
fi

if [[ ! "$expected" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "::error::Could not determine the expected release version (no v* tag found?)" >&2
  exit 2
fi

# Read a string field out of a JSON API response. Registries answer with an
# error page often enough that "unreachable" has to be distinguishable from
# "drifted": a failure here is reported as unreachable, never as a match.
json_field() {
  local url="$1" path="$2" body
  body="$(curl -fsSL --max-time 30 --retry 3 --retry-delay 5 -H "User-Agent: ${USER_AGENT}" "$url" 2>/dev/null)" || return 1
  printf '%s' "$body" | node -e '
    let raw = "";
    process.stdin.on("data", (chunk) => { raw += chunk; });
    process.stdin.on("end", () => {
      try {
        let value = JSON.parse(raw);
        for (const key of process.argv[1].split(".")) {
          value = value === null || value === undefined ? undefined : value[key];
        }
        if (typeof value !== "string") { process.exit(1); }
        process.stdout.write(value);
      } catch {
        process.exit(1);
      }
    });
  ' "$path"
}

npm_version() {
  local package="$1" attempt output
  for attempt in 1 2 3; do
    # A dist-tag alone is insufficient. Verify the exact install pin is in
    # the registry as well, independently of the package's latest version.
    if output="$(npm view "$package" version versions --json 2>/dev/null | node -e '
      try {
        const {version, versions} = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
        const target = process.argv[1];
        if (typeof version !== "string" || !version || !Array.isArray(versions)) process.exit(1);
        process.stdout.write(versions.includes(target) ? version : version + " (missing " + target + ")");
      } catch {
        process.exit(1);
      }
    ' "$expected")" && [[ -n "$output" ]]; then
      printf '%s' "$output"
      return 0
    fi
    sleep $((attempt * 5))
  done
  return 1
}

declare -a rows=()
declare -a drifted=()
declare -a unreachable=()

record() {
  local surface="$1" published="$2" state="$3"
  rows+=("| ${surface} | ${expected} | ${published} | ${state} |")
}

check() {
  local surface="$1" published="$2" ok="$3"
  if ((ok != 0)); then
    unreachable+=("$surface")
    record "$surface" "unreachable" "unreachable"
    echo "UNREACHABLE ${surface}"
    return
  fi
  if [[ "$published" != "$expected" ]]; then
    drifted+=("${surface} serves ${published}, tag is ${expected}")
    record "$surface" "$published" "**drifted**"
    echo "DRIFT       ${surface}: ${published} != ${expected}"
    return
  fi
  record "$surface" "$published" "ok"
  echo "ok          ${surface}: ${published}"
}

echo "==> Expected release version: ${expected}"

# A tag does not imply a successful publish. Record tag failures separately
# so a registry outage never prompts an operator to replace an existing tag.
declare -a tag_errors=()
base="$(git rev-parse -q --verify "refs/tags/v${expected}^{commit}" || true)"
for tag in "v${expected}" "cli-v${expected}" "py-v${expected}"; do
  sha="$(git rev-parse -q --verify "refs/tags/${tag}^{commit}" || true)"
  if [[ -z "$sha" ]]; then
    tag_errors+=("Missing tag \`${tag}\` (fetch all release tags before checking locally)")
  elif [[ -n "$base" && "$sha" != "$base" ]]; then
    tag_errors+=("Tag \`${tag}\` resolves to \`${sha}\`, expected \`${base}\`")
  fi
done

# Read the platform list from the release, not the tip of the default branch.
# Never execute any code from the tagged tree.
platforms=""
if [[ -n "$base" ]]; then
  if ! platforms="$(git show "${base}:bindings/node/package.json" | node -e '
    const pkg = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const entries = Object.entries(pkg.optionalDependencies ?? {});
    if (pkg.version !== process.argv[1] || entries.length === 0) process.exit(1);
    for (const [name, version] of entries) {
      if (!/^@stateset\/embedded-[a-z0-9-]+$/.test(name) || version !== pkg.version) process.exit(1);
    }
    console.log(entries.map(([name]) => name).sort().join("\n"));
  ' "$expected")"; then
    tag_errors+=("Cannot verify the tagged native package names and exact versions")
    platforms=""
  fi
fi
packages=('@stateset/cli' '@stateset/embedded' 'create-stateset-app')
if [[ -n "$platforms" ]]; then
  while IFS= read -r package; do
    packages+=("$package")
  done <<< "$platforms"
fi

for package in "${packages[@]}"; do
  published=""
  status=0
  published="$(npm_version "$package")" || status=$?
  check "npm ${package}" "$published" "$status"
done

published=""
status=0
published="$(json_field 'https://pypi.org/pypi/stateset-embedded/json' 'info.version')" || status=$?
check "PyPI stateset-embedded" "$published" "$status"

for crate in stateset-embedded stateset-sdk; do
  published=""
  status=0
  published="$(json_field "https://crates.io/api/v1/crates/${crate}" 'crate.max_version')" || status=$?
  check "crates.io ${crate}" "$published" "$status"
done

mkdir -p "$(dirname "$REPORT_PATH")"
{
  echo "# Registry drift"
  echo ''
  echo "Latest \`v*\` tag: **${expected}**"
  echo ''
  echo '| Surface | Expected | Published | Status |'
  echo '| --- | --- | --- | --- |'
  printf '%s\n' "${rows[@]}"
  echo ''
  if ((${#tag_errors[@]} == 0 && ${#drifted[@]} == 0 && ${#unreachable[@]} == 0)); then
    echo "All registries serve ${expected}."
  else
    for entry in "${tag_errors[@]}"; do
      echo "- Release: ${entry}"
    done
    for entry in ${drifted[@]+"${drifted[@]}"}; do
      echo "- Drift: ${entry}"
    done
    for entry in ${unreachable[@]+"${unreachable[@]}"}; do
      echo "- Unreachable: ${entry}"
    done
    cat <<'GUIDANCE'

Inspect the release tags and the corresponding Actions runs. If all three
tags already resolve to the same commit, recover the failed check or missing
publish job at that commit. Keep release guards enabled and do not move
existing tags. Retry unreachable registry checks before deciding to publish.
After publication, verify clean installs and run the strict binding lock check.
GUIDANCE
  fi
  echo ''
  echo "_Generated $(date -u +'%Y-%m-%dT%H:%M:%SZ')_"
} >"$REPORT_PATH"

echo "==> Report written to ${REPORT_PATH}"

if ((${#tag_errors[@]} > 0 || ${#drifted[@]} > 0 || ${#unreachable[@]} > 0)); then
  echo "::error::Registry drift detected against ${expected}" >&2
  exit 1
fi

echo "All registries serve ${expected}."
