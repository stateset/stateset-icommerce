#!/usr/bin/env bash
set -euo pipefail

MODE="${POSTGRES_PARITY_MODE:-all}"
DRY_RUN="${DRY_RUN:-0}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [[ -z "${POSTGRES_URL:-}" && -z "${DATABASE_URL:-}" ]]; then
  echo "error: set POSTGRES_URL or DATABASE_URL for postgres parity tests" >&2
  exit 1
fi

if [[ -z "${POSTGRES_URL:-}" ]]; then
  export POSTGRES_URL="${DATABASE_URL}"
fi

if [[ -z "${DATABASE_URL:-}" ]]; then
  export DATABASE_URL="${POSTGRES_URL}"
fi

run_cmd() {
  echo "+ $*"
  if [[ "${DRY_RUN}" == "1" ]]; then
    return 0
  fi
  "$@"
}

# Auto-discover postgres_*.rs integration tests so a new test file can never
# silently escape the parity matrix. Saga-feature tests follow the
# postgres_saga* naming convention and run in their own lane.
discover_tests() {
  local dir="$1"
  local include_pattern="$2"
  local exclude_pattern="${3:-}"

  local names
  names="$(find "${dir}" -maxdepth 1 -name "${include_pattern}.rs" -exec basename {} .rs \; | sort)"
  if [[ -n "${exclude_pattern}" ]]; then
    names="$(printf '%s\n' "${names}" | grep -Ev "^(${exclude_pattern})$" || true)"
  fi

  if [[ -z "${names}" ]]; then
    echo "error: no tests matching '${include_pattern}' found in ${dir}" >&2
    exit 1
  fi
  printf '%s\n' "${names}"
}

run_db_postgres() {
  run_cmd cargo test --locked -p stateset-db --no-default-features --features postgres --lib postgres_inventory_transitions_match_lean
  local tests
  mapfile -t tests < <(discover_tests "${REPO_ROOT}/crates/stateset-db/tests" 'postgres_*' 'postgres_saga.*|postgres_schema_parity_gate')

  for test_name in "${tests[@]}"; do
    run_cmd cargo test --locked -p stateset-db --no-default-features --features postgres --test "${test_name}"
  done

  # Cross-backend SQLite-vs-PostgreSQL structural schema parity gate requires both features.
  run_cmd cargo test --locked -p stateset-db --features sqlite,postgres --test postgres_schema_parity_gate
}

run_db_postgres_saga() {
  # postgres_migrations carries saga-gated migration coverage (the
  # `stateset-db/saga` feature registers the 035_sagas schema), so it runs in
  # this lane too. The coordinator itself lives in the stateset-saga crate
  # since 1.37.0; every postgres_saga* test there is discovered automatically.
  run_cmd cargo test --locked -p stateset-db --no-default-features --features postgres,saga --test postgres_migrations

  mapfile -t saga_tests < <(find "${REPO_ROOT}/crates/stateset-saga/tests" -maxdepth 1 -name 'postgres_saga*.rs' -exec basename {} .rs \; | sort)
  if [[ ${#saga_tests[@]} -eq 0 ]]; then
    echo "error: no postgres_saga* tests found in crates/stateset-saga/tests" >&2
    exit 1
  fi
  run_cmd cargo test --locked -p stateset-saga --lib
  for test_name in "${saga_tests[@]}"; do
    run_cmd cargo test --locked -p stateset-saga --test "${test_name}"
  done
}

run_embedded_postgres() {
  local tests
  mapfile -t tests < <(discover_tests "${REPO_ROOT}/crates/stateset-embedded/tests" '*postgres*')

  for test_name in "${tests[@]}"; do
    run_cmd cargo test --locked -p stateset-embedded --features postgres --test "${test_name}"
  done
}

run_http_multitenant_stress() {
  run_cmd cargo test --locked -p stateset-http --test multitenant_pool_stress
}

case "${MODE}" in
  db-postgres)
    run_db_postgres
    ;;
  db-postgres-saga)
    run_db_postgres_saga
    ;;
  embedded-postgres)
    run_embedded_postgres
    ;;
  http-multitenant-stress)
    run_http_multitenant_stress
    ;;
  all)
    run_db_postgres
    run_db_postgres_saga
    run_embedded_postgres
    run_http_multitenant_stress
    ;;
  *)
    echo "error: unsupported POSTGRES_PARITY_MODE '${MODE}'" >&2
    echo "valid values: db-postgres, db-postgres-saga, embedded-postgres, http-multitenant-stress, all" >&2
    exit 1
    ;;
esac
