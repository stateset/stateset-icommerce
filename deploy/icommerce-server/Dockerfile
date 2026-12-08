FROM node:22-bookworm-slim

ARG STATESET_CLI_VERSION=2.0.0

ENV NODE_ENV=production \
    STATESET_SERVER_STATE_DIR=/data/state \
    STATESET_DB_PATH=/data/store.db \
    STATESET_HOST=0.0.0.0 \
    STATESET_PORT=3847 \
    STATESET_REGION="" \
    STATESET_DEMO_GLOBAL=false \
    STATESET_APPLY=false \
    STATESET_STRICT=true \
    STATESET_SEED=false \
    STATESET_BACKUP_INTERVAL_HOURS=6 \
    STATESET_BACKUP_RETAIN=14

RUN npm install -g "@stateset/cli@${STATESET_CLI_VERSION}" \
    && npm cache clean --force \
    && mkdir -p /data/state \
    && chown -R node:node /data \
    && chmod 700 /data /data/state

COPY --chmod=755 entrypoint.sh /usr/local/bin/stateset-server-entrypoint.sh

USER node
WORKDIR /data
VOLUME ["/data"]
EXPOSE 3847

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:' + (process.env.STATESET_PORT || 3847) + '/health').then(r => process.exit(r.ok ? 0 : 1)).catch(() => process.exit(1))"

ENTRYPOINT ["/usr/local/bin/stateset-server-entrypoint.sh"]
