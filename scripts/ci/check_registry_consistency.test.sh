#!/usr/bin/env bash
# Exercise the real tag lookup in a private repository and stub the registries.
set -euo pipefail
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{scripts/ci,bin,bindings/node}
cp "$(dirname "$0")/check_registry_consistency.sh" "$tmp/scripts/ci/"
cd "$tmp"
git init --quiet
git config user.email fixture@example.invalid
git config user.name Fixture
cat >bindings/node/package.json <<'JSON'
{"version":"2.9.0","optionalDependencies":{"@stateset/embedded-linux-x64-gnu":"2.9.0"}}
JSON
git add bindings/node/package.json
git commit --quiet -m release
git tag v2.9.0
git tag cli-v2.9.0
git tag -a py-v2.9.0 -m python
# Rolling forward the checkout must not change which platforms are checked.
echo '{}' > bindings/node/package.json
git commit --quiet -am next

cat >bin/npm <<'STUB'
#!/usr/bin/env bash
[[ "$1" == view && "$3" == version && "$4" == versions && "$5" == --json ]] || exit 1
case "$2" in
  @stateset/embedded-linux-x64-gnu)
    printf '{"version":"%s","versions":["%s"]}\n' "${PLATFORM_VERSION:-2.9.0}" "${PLATFORM_PIN:-2.9.0}" ;;
  @stateset/cli|@stateset/embedded|create-stateset-app)
    echo '{"version":"2.9.0","versions":["2.9.0"]}' ;;
  *) exit 1 ;;
esac
STUB
cat >bin/curl <<'STUB'
#!/usr/bin/env bash
case "${!#}" in
  */stateset-sdk) [[ -z "${SDK_OFFLINE:-}" ]] || exit 1 ;;
esac
echo '{"info":{"version":"2.9.0"},"crate":{"max_version":"2.9.0"}}'
STUB
chmod +x bin/npm bin/curl
export PATH="$tmp/bin:$PATH"
check() { bash scripts/ci/check_registry_consistency.sh --report report.md; }
fails_with() {
  rm -f report.md
  if check; then
    echo "Expected failure containing $1" >&2
    exit 1
  fi
  grep -Fq -- "$1" report.md
}
check
grep -Fq 'All registries serve 2.9.0' report.md
PLATFORM_VERSION=1.40.0 fails_with '@stateset/embedded-linux-x64-gnu serves 1.40.0'
grep -Fq 'do not move' report.md
PLATFORM_PIN=1.40.0 fails_with '@stateset/embedded-linux-x64-gnu serves 2.9.0 (missing 2.9.0)'
SDK_OFFLINE=1 fails_with 'Unreachable: crates.io stateset-sdk'
git tag -d py-v2.9.0
fails_with 'Missing tag `py-v2.9.0`'
git tag py-v2.9.0 HEAD
fails_with 'Tag `py-v2.9.0` resolves to'
echo 'Registry consistency tests passed'
