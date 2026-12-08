#!/usr/bin/env bash
# 1-Command Zero-Trust VPS Bootstrapper for StateSet iCommerce Server
# Launches the public HTTPS storefront (Caddy + Let's Encrypt) while keeping
# Dashboard (/), POS (/pos), MCP (/mcp), and admin APIs private.
set -euo pipefail

STORE_NAME="${STORE_NAME:-My StateSet Store}"
STOREFRONT_DOMAIN="${STOREFRONT_DOMAIN:-}"
CURRENCY="${CURRENCY:-USD}"
LOCALE="${LOCALE:-en-US}"
INSTALL_DIR="${INSTALL_DIR:-/opt/stateset-icommerce}"

if ! command -v docker >/dev/null 2>&1; then
  echo "Error: Docker is required. Install Docker Engine + Compose v2 first." >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
cd "$INSTALL_DIR"

if [ ! -f .env ]; then
  ADMIN_TOKEN="$(openssl rand -hex 24 2>/dev/null || head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  cat > .env <<EOF
STATESET_SERVER_NAME=${STORE_NAME}
STATESET_SERVER_TOKEN=${ADMIN_TOKEN}
STATESET_APPLY=1
STATESET_STRICT=1
STOREFRONT_DOMAIN=${STOREFRONT_DOMAIN:-localhost}
STATESET_STOREFRONT_CURRENCY=${CURRENCY}
STATESET_STOREFRONT_LOCALE=${LOCALE}
EOF
  chmod 600 .env
  echo "Generated ${INSTALL_DIR}/.env with a fresh admin bearer token."
fi

if [ -n "$STOREFRONT_DOMAIN" ]; then
  docker compose --profile public-https up -d
  echo "Live public HTTPS storefront: https://${STOREFRONT_DOMAIN}/shop"
else
  docker compose up -d
  echo "Local iCommerce server ready at http://127.0.0.1:3847/shop"
fi
