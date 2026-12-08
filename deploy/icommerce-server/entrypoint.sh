#!/usr/bin/env bash
set -euo pipefail

STATE_DIR="${STATESET_SERVER_STATE_DIR:-/data/state}"
DB_PATH="${STATESET_DB_PATH:-/data/store.db}"
HOST="${STATESET_HOST:-0.0.0.0}"
PORT="${STATESET_PORT:-3847}"

mkdir -p "${STATE_DIR}"

if [ "${STATESET_STRICT:-true}" = "true" ] && [ -z "${STATESET_KERNEL_POLICY:-}" ]; then
  if [ ! -f "${STATE_DIR}/kernel/kernel-policy.json" ]; then
    INIT_ARGS=(init --strict --state-dir "${STATE_DIR}")
    [ -n "${STATESET_TENANT_ID:-}" ] && INIT_ARGS+=(--tenant-id "${STATESET_TENANT_ID}")
    [ -n "${STATESET_KERNEL_STORE_ID:-}" ] && INIT_ARGS+=(--kernel-store-id "${STATESET_KERNEL_STORE_ID}")
    [ -n "${STATESET_AGENT_ID:-}" ] && INIT_ARGS+=(--agent-id "${STATESET_AGENT_ID}")
    [ -n "${STATESET_MAX_REFUND:-}" ] && INIT_ARGS+=(--max-refund "${STATESET_MAX_REFUND}")
    [ -n "${STATESET_MAX_CREDIT:-}" ] && INIT_ARGS+=(--max-credit "${STATESET_MAX_CREDIT}")
    [ -n "${STATESET_MAX_GIFT_CARD:-}" ] && INIT_ARGS+=(--max-gift-card "${STATESET_MAX_GIFT_CARD}")
    stateset-server "${INIT_ARGS[@]}"
  fi
fi

ARGS=(
  run
  --state-dir "${STATE_DIR}"
  --db "${DB_PATH}"
  --host "${HOST}"
  --port "${PORT}"
  --socket none
)

[ -n "${STATESET_SERVER_NAME:-}" ] && ARGS+=(--name "${STATESET_SERVER_NAME}")
[ -n "${STATESET_PROFILE:-}" ] && ARGS+=(--profile "${STATESET_PROFILE}")
[ -n "${STATESET_DOMAINS:-}" ] && ARGS+=(--domains "${STATESET_DOMAINS}")
[ -n "${STATESET_PUBLIC_URL:-}" ] && ARGS+=(--public-url "${STATESET_PUBLIC_URL}")
[ -n "${STATESET_PUSH_RELAY_URL:-}" ] && ARGS+=(--push-relay-url "${STATESET_PUSH_RELAY_URL}")
[ -n "${STATESET_BACKUP_INTERVAL_HOURS:-}" ] && ARGS+=(--backup-interval-hours "${STATESET_BACKUP_INTERVAL_HOURS}")
[ -n "${STATESET_BACKUP_RETAIN:-}" ] && ARGS+=(--backup-retain "${STATESET_BACKUP_RETAIN}")

if [ "${STATESET_APPLY:-false}" = "true" ]; then
  ARGS+=(--apply)
fi
if [ "${STATESET_STRICT:-true}" = "true" ]; then
  ARGS+=(--strict)
fi
if [ "${STATESET_SEED:-false}" = "true" ]; then
  ARGS+=(--seed)
fi
if [ "${STATESET_TAILSCALE_AUTH:-false}" = "true" ]; then
  ARGS+=(--tailscale-auth)
fi

exec stateset-server "${ARGS[@]}" "$@"
