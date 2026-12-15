/**
 * Portable synchronous SQLite adapter for StateSet iCommerce Server.
 *
 * Uses `better-sqlite3` when ABI-compatible with the current Node runtime,
 * and seamlessly falls back to Node's built-in `node:sqlite` (`DatabaseSync`)
 * on Node 22+ so the server always runs with real ACID SQLite without
 * requiring native rebuilds across Node versions.
 */

import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';

const require = createRequire(import.meta.url);

let cachedDriver = null;

function resolveDriver() {
  if (cachedDriver) return cachedDriver;

  // 1. Prefer better-sqlite3 if it opens cleanly in this Node ABI.
  try {
    const mod = require('better-sqlite3');
    const Database = mod.default || mod;
    const probe = new Database(':memory:');
    probe.close();
    cachedDriver = { kind: 'better-sqlite3', Database };
    return cachedDriver;
  } catch (err) {
    if (
      err?.code !== 'ERR_DLOPEN_FAILED' &&
      err?.code !== 'MODULE_NOT_FOUND' &&
      !String(err?.message || '').includes('NODE_MODULE_VERSION') &&
      !String(err?.message || '').includes('Could not locate the bindings file')
    ) {
      throw err;
    }
  }

  // 2. Fallback to built-in node:sqlite (Node >= 22.5).
  try {
    const mod = require('node:sqlite');
    if (mod && typeof mod.DatabaseSync === 'function') {
      cachedDriver = { kind: 'node:sqlite', Database: mod.DatabaseSync };
      return cachedDriver;
    }
  } catch {
    // Fall through to error below.
  }

  throw new Error(
    'No SQLite driver available. Rebuild better-sqlite3 for this Node version or run on Node >= 22.5.',
  );
}

function normalizeRow(row) {
  if (row === null || row === undefined) return null;
  if (typeof row === 'object' && Object.getPrototypeOf(row) === null) {
    return { ...row };
  }
  return row;
}

/**
 * Open a synchronous SQLite database with a unified API across drivers.
 *
 * @param {string} dbPath - File path or ':memory:'
 */
export function openSqliteDatabase(dbPath, { skipWalInit = false } = {}) {
  const driver = resolveDriver();
  if (dbPath && dbPath !== ':memory:') {
    fs.mkdirSync(path.dirname(path.resolve(dbPath)), { recursive: true });
  }

  const raw = new driver.Database(dbPath || ':memory:');
  raw.exec('PRAGMA busy_timeout = 5000;');
  if (dbPath && dbPath !== ':memory:' && !skipWalInit) {
    raw.exec('PRAGMA journal_mode = WAL;');
    raw.exec('PRAGMA synchronous = NORMAL;');
  }
  raw.exec('PRAGMA foreign_keys = ON;');

  return {
    driver: driver.kind,
    dbPath: dbPath || ':memory:',
    exec(sql) {
      raw.exec(sql);
    },
    prepare(sql) {
      const stmt = raw.prepare(sql);
      return {
        get(...params) {
          return normalizeRow(stmt.get(...params));
        },
        all(...params) {
          return stmt.all(...params).map(normalizeRow);
        },
        run(...params) {
          const result = stmt.run(...params);
          return {
            changes: Number(result?.changes ?? 0),
            lastInsertRowid:
              result?.lastInsertRowid !== undefined ? Number(result.lastInsertRowid) : 0,
          };
        },
      };
    },
    transaction(fn) {
      raw.exec('BEGIN IMMEDIATE;');
      try {
        const result = fn();
        raw.exec('COMMIT;');
        return result;
      } catch (err) {
        try {
          raw.exec('ROLLBACK;');
        } catch {
          // Ignore rollback error if transaction already closed.
        }
        throw err;
      }
    },
    close() {
      raw.close();
    },
  };
}
