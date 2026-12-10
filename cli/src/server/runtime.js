/**
 * Local Runtime Metadata & Control Helpers for StateSet iCommerce Server.
 *
 * Persists running server metadata (`runtime.json`, mode 0600) so CLI commands
 * (`stateset-server status`, `pair`, `clients`, `events`, `stop`, `logs`)
 * automatically find and authenticate against the local running daemon.
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openSqliteDatabase } from './sqlite.js';

export function resolveDefaultStateDir() {
  if (process.env.STATESET_SERVER_STATE_DIR) {
    return path.resolve(process.env.STATESET_SERVER_STATE_DIR);
  }
  const xdgData = process.env.XDG_DATA_HOME || path.join(os.homedir(), '.local', 'share');
  return path.join(xdgData, 'stateset', 'server');
}

export function getRuntimePaths(stateDir = resolveDefaultStateDir()) {
  const dir = path.resolve(stateDir);
  return {
    stateDir: dir,
    runtimeFile: path.join(dir, 'runtime.json'),
    stateDbPath: path.join(dir, 'server.db'),
    defaultStoreDbPath: path.join(dir, 'store.db'),
    socketPath: path.join(dir, 'server.sock'),
    logFile: path.join(dir, 'server.log'),
  };
}

export function writeRuntimeMetadata(stateDir, data) {
  const paths = getRuntimePaths(stateDir);
  fs.mkdirSync(paths.stateDir, { recursive: true, mode: 0o700 });
  fs.writeFileSync(paths.runtimeFile, JSON.stringify(data, null, 2) + '\n', { mode: 0o600 });
  try {
    fs.chmodSync(paths.runtimeFile, 0o600);
  } catch {
    // Best effort on platforms that ignore chmod.
  }
  return paths.runtimeFile;
}

export function readRuntimeMetadata(stateDir = resolveDefaultStateDir()) {
  const paths = getRuntimePaths(stateDir);
  if (!fs.existsSync(paths.runtimeFile)) return null;
  try {
    return JSON.parse(fs.readFileSync(paths.runtimeFile, 'utf8'));
  } catch {
    return null;
  }
}

export function removeRuntimeMetadata(stateDir = resolveDefaultStateDir()) {
  const paths = getRuntimePaths(stateDir);
  if (fs.existsSync(paths.runtimeFile)) {
    try {
      fs.unlinkSync(paths.runtimeFile);
    } catch {
      // Ignore cleanup errors.
    }
  }
}

export function isProcessAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

export const LAUNCHD_LABEL = 'com.stateset.icommerce-server';

function buildServiceArgs({
  serverBinPath,
  stateDir,
  dbPath,
  port = 3847,
  host = '127.0.0.1',
  serverName = null,
  allowApply = false,
  strict = false,
  tailscale = false,
  tailscaleAuth = false,
  kernelPolicy = null,
  kernelPrincipal = null,
  kernelStoreId = null,
  kernelHostEffects = null,
  backupIntervalHours = null,
  backupRetain = null,
}) {
  const args = [
    serverBinPath,
    'run',
    '--state-dir',
    stateDir,
    '--db',
    dbPath,
    '--host',
    host,
    '--port',
    String(port),
  ];
  if (serverName) args.push('--name', serverName);
  if (allowApply) args.push('--apply');
  if (strict) args.push('--strict');
  if (tailscale) args.push('--tailscale');
  if (tailscaleAuth) args.push('--tailscale-auth');
  if (kernelPolicy) args.push('--kernel-policy', kernelPolicy);
  if (kernelPrincipal) args.push('--kernel-principal', kernelPrincipal);
  if (kernelStoreId) args.push('--kernel-store-id', kernelStoreId);
  if (kernelHostEffects) args.push('--kernel-host-effects', kernelHostEffects);
  if (backupIntervalHours && Number(backupIntervalHours) > 0) {
    args.push('--backup-interval-hours', String(backupIntervalHours));
  }
  if (backupRetain !== null && backupRetain !== undefined && Number(backupRetain) >= 0) {
    args.push('--backup-retain', String(backupRetain));
  }
  return args;
}

function escapeXml(value) {
  return String(value)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

export function generateSystemdServiceUnit(options) {
  const execNodePath = options.execNodePath || process.execPath;
  const args = buildServiceArgs(options);
  const quotedArgs = args.map((arg) => (/\s/.test(arg) ? `"${arg.replace(/"/g, '\\"')}"` : arg));

  return [
    '[Unit]',
    'Description=StateSet iCommerce Agentic Commerce Server',
    'After=network-online.target',
    'Wants=network-online.target',
    '',
    '[Service]',
    'Type=simple',
    `ExecStart=${execNodePath} ${quotedArgs.join(' ')}`,
    'Restart=on-failure',
    'RestartSec=3',
    'Environment=NODE_ENV=production',
    '',
    '[Install]',
    'WantedBy=default.target',
    '',
  ].join('\n');
}

export function generateLaunchdPlist(options) {
  const execNodePath = options.execNodePath || process.execPath;
  const label = options.label || LAUNCHD_LABEL;
  const logFile = options.logFile || getRuntimePaths(options.stateDir).logFile;
  const programArgs = [execNodePath, ...buildServiceArgs(options)];

  const argsXml = programArgs.map((arg) => `      <string>${escapeXml(arg)}</string>`).join('\n');

  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    '  <dict>',
    '    <key>Label</key>',
    `    <string>${escapeXml(label)}</string>`,
    '    <key>ProgramArguments</key>',
    '    <array>',
    argsXml,
    '    </array>',
    '    <key>RunAtLoad</key>',
    '    <true/>',
    '    <key>KeepAlive</key>',
    '    <true/>',
    '    <key>StandardOutPath</key>',
    `    <string>${escapeXml(logFile)}</string>`,
    '    <key>StandardErrorPath</key>',
    `    <string>${escapeXml(logFile)}</string>`,
    '    <key>EnvironmentVariables</key>',
    '    <dict>',
    '      <key>NODE_ENV</key>',
    '      <string>production</string>',
    '    </dict>',
    '  </dict>',
    '</plist>',
    '',
  ].join('\n');
}

function verifySqliteSnapshot(filePath) {
  const db = openSqliteDatabase(filePath);
  try {
    const row = db.prepare('PRAGMA quick_check').get();
    const val = row ? Object.values(row)[0] : null;
    if (String(val || '').toLowerCase() !== 'ok') {
      throw new Error(`SQLite integrity check failed for ${path.basename(filePath)}: ${val}`);
    }
  } finally {
    db.close();
  }
}

function replaceSqliteFile(srcPath, destPath) {
  fs.mkdirSync(path.dirname(destPath), { recursive: true, mode: 0o700 });
  for (const suffix of ['-wal', '-shm']) {
    const sidecar = `${destPath}${suffix}`;
    if (fs.existsSync(sidecar)) {
      fs.unlinkSync(sidecar);
    }
  }
  const tmpPath = `${destPath}.restore-tmp-${process.pid}`;
  fs.copyFileSync(srcPath, tmpPath);
  try {
    fs.chmodSync(tmpPath, 0o600);
  } catch {
    // Best effort.
  }
  fs.renameSync(tmpPath, destPath);
}

/**
 * Restore a hot SQLite backup (`server.db` + `store.db`) created by `stateset-server backup`.
 * Validates snapshot integrity before touching live files and refuses while the server PID is live.
 */
export function restoreHotBackup({
  stateDir = resolveDefaultStateDir(),
  backupId,
  dbPath = null,
  backupDir = null,
} = {}) {
  const cleanId = String(backupId || '').trim();
  if (!cleanId || !/^[A-Za-z0-9._-]+$/.test(cleanId) || cleanId.includes('..')) {
    throw new Error('Invalid backup ID.');
  }

  const paths = getRuntimePaths(stateDir);
  const runtime = readRuntimeMetadata(stateDir);
  if (runtime?.pid && isProcessAlive(runtime.pid)) {
    throw new Error(
      `Cannot restore while server is running (pid ${runtime.pid}). Stop it first with \`stateset-server stop\`.`,
    );
  }

  const root = backupDir ? path.resolve(backupDir) : path.join(paths.stateDir, 'backups');
  const snapDir = path.join(root, cleanId);
  if (!fs.existsSync(snapDir) || !fs.statSync(snapDir).isDirectory()) {
    throw new Error(`Backup not found: ${cleanId}`);
  }

  const snapStateDb = path.join(snapDir, 'server.db');
  const snapStoreDb = path.join(snapDir, 'store.db');
  if (!fs.existsSync(snapStateDb)) {
    throw new Error(`Backup ${cleanId} is missing server.db.`);
  }

  // Verify snapshot files before touching any target database.
  verifySqliteSnapshot(snapStateDb);
  const hasStoreSnap = fs.existsSync(snapStoreDb);
  if (hasStoreSnap) {
    verifySqliteSnapshot(snapStoreDb);
  }

  const targetStoreDb = dbPath ? path.resolve(dbPath) : paths.defaultStoreDbPath;
  const restoredFiles = [];

  replaceSqliteFile(snapStateDb, paths.stateDbPath);
  restoredFiles.push({ name: 'server.db', path: paths.stateDbPath });

  if (hasStoreSnap) {
    replaceSqliteFile(snapStoreDb, targetStoreDb);
    restoredFiles.push({ name: 'store.db', path: targetStoreDb });
  }

  return {
    restored: true,
    backupId: cleanId,
    files: restoredFiles,
  };
}
