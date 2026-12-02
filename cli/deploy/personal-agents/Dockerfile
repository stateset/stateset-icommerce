# Single-Port Personal Agent Commerce Sandbox (Meta Muse + Instinct + Poppy v1.0)
#
# Runs `stateset-muse` + `stateset-mcp-http` behind one `$PORT` (default 8080)
# with preview-only writes by default and automatic 100/100 A+ Poppy readiness.
#
# Build & run locally:
#   docker build -t stateset-personal-agent-sandbox .
#   docker run --rm -p 8080:8080 -e SANDBOX_API_KEY="$(openssl rand -hex 24)" stateset-personal-agent-sandbox

FROM node:20.20-slim

WORKDIR /app

ENV NODE_ENV=production \
    HOST=0.0.0.0 \
    PORT=8080 \
    DB_PATH=/data/store.db \
    MCP_PROFILE=core \
    STORE_NAME="StateSet iCommerce Personal Agent Sandbox"

RUN npm install -g @stateset/cli@1.41.0 && mkdir -p /data

COPY sandbox-gateway.mjs /app/sandbox-gateway.mjs

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:' + (process.env.PORT || 8080) + '/health').then(r => process.exit(r.ok ? 0 : 1)).catch(() => process.exit(1))"

CMD ["node", "/app/sandbox-gateway.mjs"]
