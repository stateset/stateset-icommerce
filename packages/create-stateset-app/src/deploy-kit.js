/**
 * Production deployment kit generator for create-stateset-app v2.
 *
 * Emits hardened Docker Compose, Fly.io, Railway, and encrypted SQLite S3/R2
 * backup tooling into newly scaffolded stores.
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BACKUP_LIB_PATH = path.resolve(__dirname, 'backup-sqlite.js');

function generateDockerCompose({ packageName, storeName }) {
  return `# ${storeName} — Production Docker Compose Stack
# Bundles the Next.js storefront, StateSet MCP HTTP sidecar, and persistent SQLite storage.
services:
  storefront:
    build:
      context: .
      dockerfile: Dockerfile
    container_name: ${packageName}-storefront
    restart: unless-stopped
    ports:
      - "3000:3000"
    env_file:
      - .env.local
    environment:
      NODE_ENV: production
      STATESET_DB_PATH: /data/store.db
    volumes:
      - stateset_data:/data
    healthcheck:
      test: ["CMD", "node", "-e", "fetch('http://127.0.0.1:3000/api/health').then((r)=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"]
      interval: 30s
      timeout: 5s
      retries: 3

  mcp-http:
    image: node:22-alpine
    container_name: ${packageName}-mcp-http
    restart: unless-stopped
    profiles: ["mcp"]
    command:
      - npx
      - -y
      - -p
      - "@stateset/cli"
      - stateset-mcp-http
      - --db
      - /data/store.db
      - --host
      - 0.0.0.0
      - --port
      - "8090"
      - --allowed-host
      - "\${STATESET_MCP_ALLOWED_HOST:-localhost}"
    ports:
      - "127.0.0.1:8090:8090"
    environment:
      STATESET_MCP_API_KEY: "\${STATESET_MCP_API_KEY:?Set STATESET_MCP_API_KEY before enabling MCP}"
    volumes:
      - stateset_data:/data
    depends_on:
      storefront:
        condition: service_healthy

volumes:
  stateset_data:
`;
}

function generateFlyToml({ packageName }) {
  return `# Fly.io deployment configuration for ${packageName}
app = "${packageName}"
primary_region = "iad"

[build]
  dockerfile = "Dockerfile"

[env]
  NODE_ENV = "production"
  PORT = "3000"
  STATESET_DB_PATH = "/data/store.db"

[mounts]
  source = "stateset_data"
  destination = "/data"

[http_service]
  internal_port = 3000
  force_https = true
  auto_stop_machines = "off"
  auto_start_machines = true
  min_machines_running = 1

  [[http_service.checks]]
    grace_period = "15s"
    interval = "30s"
    method = "GET"
    timeout = "5s"
    path = "/api/health"
`;
}

function generateRailwayJson() {
  return (
    JSON.stringify(
      {
        $schema: 'https://railway.app/railway.schema.json',
        build: {
          builder: 'DOCKERFILE',
          dockerfilePath: 'Dockerfile',
        },
        deploy: {
          healthcheckPath: '/api/health',
          healthcheckTimeout: 30,
          restartPolicyType: 'ON_FAILURE',
          restartPolicyMaxRetries: 5,
        },
      },
      null,
      2,
    ) + '\n'
  );
}

function generateBackupCliScript({ storeName }) {
  const coreLib = fs.readFileSync(BACKUP_LIB_PATH, 'utf8');
  return `#!/usr/bin/env node
/**
 * Encrypted SQLite backup/verify/restore CLI for ${storeName}.
 *
 * Usage:
 *   STATESET_BACKUP_ENCRYPTION_KEY=... node scripts/backup-sqlite.mjs backup --db ./store.db --dest ./backups
 *   STATESET_BACKUP_ENCRYPTION_KEY=... node scripts/backup-sqlite.mjs backup --db ./store.db --dest s3://my-bucket/backups
 *   STATESET_BACKUP_ENCRYPTION_KEY=... node scripts/backup-sqlite.mjs verify --backup ./backups/store-*.ssbk
 *   STATESET_BACKUP_ENCRYPTION_KEY=... node scripts/backup-sqlite.mjs restore --backup ./backups/store-*.ssbk --db ./store.restored.db
 */
${coreLib}

import { parseArgs } from 'node:util';
import { fileURLToPath } from 'node:url';

async function runCli() {
  const [command = 'backup', ...rest] = process.argv.slice(2);
  const { values } = parseArgs({
    args: rest,
    options: {
      db: { type: 'string', default: process.env.STATESET_DB_PATH || './store.db' },
      dest: { type: 'string', default: process.env.STATESET_BACKUP_DEST || './backups' },
      backup: { type: 'string' },
      manifest: { type: 'string' },
      key: { type: 'string', default: process.env.STATESET_BACKUP_ENCRYPTION_KEY || '' },
      store: { type: 'string', default: ${JSON.stringify(storeName)} },
    },
  });

  if (command === 'backup') {
    const result = await backupSqlite({
      dbPath: values.db,
      dest: values.dest,
      encryptionKey: values.key,
      storeName: values.store,
    });
    console.log(JSON.stringify({ ok: true, command, ...result }, null, 2));
    return;
  }

  if (command === 'verify') {
    if (!values.backup) throw new Error('--backup <path> is required for verify.');
    const manifestPath = values.manifest || values.backup.replace(/\\.ssbk$/, '.manifest.json');
    const result = verifyBackup({
      backupPath: values.backup,
      manifestPath,
      encryptionKey: values.key,
    });
    console.log(JSON.stringify({ ok: true, command, ...result }, null, 2));
    return;
  }

  if (command === 'restore') {
    if (!values.backup) throw new Error('--backup <path> is required for restore.');
    const manifestPath = values.manifest || values.backup.replace(/\\.ssbk$/, '.manifest.json');
    const result = restoreSqlite({
      backupPath: values.backup,
      manifestPath,
      targetDbPath: values.db,
      encryptionKey: values.key,
    });
    console.log(JSON.stringify({ ok: true, command, ...result }, null, 2));
    return;
  }

  throw new Error(\`Unknown backup command "\${command}". Use backup, verify, or restore.\`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCli().catch((err) => {
    console.error(err.message);
    process.exit(1);
  });
}
`;
}

export function writeDeployKit(targetDir, { packageName, storeName }) {
  fs.writeFileSync(
    path.join(targetDir, 'docker-compose.yml'),
    generateDockerCompose({ packageName, storeName }),
    'utf8',
  );
  fs.writeFileSync(path.join(targetDir, 'fly.toml'), generateFlyToml({ packageName }), 'utf8');
  fs.writeFileSync(path.join(targetDir, 'railway.json'), generateRailwayJson(), 'utf8');
  const scriptsDir = path.join(targetDir, 'scripts');
  fs.mkdirSync(scriptsDir, { recursive: true });
  const backupScriptPath = path.join(scriptsDir, 'backup-sqlite.mjs');
  fs.writeFileSync(backupScriptPath, generateBackupCliScript({ storeName }), {
    encoding: 'utf8',
    mode: 0o755,
  });
}
