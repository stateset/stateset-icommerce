/**
 * A2A Store — portable synchronous SQLite loader.
 *
 * Prefers `better-sqlite3` when its native addon is compiled for the running
 * Node ABI, and seamlessly falls back to Node 22+'s built-in `node:sqlite`
 * (`DatabaseSync`) with a `better-sqlite3`-compatible wrapper (`pragma`,
 * `transaction` with `.immediate`/`.exclusive`/savepoints, named parameters)
 * so A2AStore and MCP servers never break across Node upgrades.
 */

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
let cachedDatabaseCtor;
let cachedDatabaseLoadError = null;

function normalizeRow(row) {
  if (row === null || row === undefined) return null;
  if (typeof row === 'object' && Object.getPrototypeOf(row) === null) {
    return { ...row };
  }
  return row;
}

function sanitizeParam(value) {
  if (value === undefined) return null;
  if (
    value !== null &&
    typeof value === 'object' &&
    !Array.isArray(value) &&
    !Buffer.isBuffer(value) &&
    !(value instanceof Uint8Array)
  ) {
    const out = {};
    for (const [k, v] of Object.entries(value)) {
      out[k] = v === undefined ? null : v;
    }
    return out;
  }
  return value;
}

function createNodeSqliteCompatClass(DatabaseSync) {
  return class NodeSqliteCompatDatabase {
    constructor(dbPath) {
      if (dbPath && dbPath !== ':memory:') {
        fs.mkdirSync(path.dirname(path.resolve(dbPath)), { recursive: true });
      }
      this._raw = new DatabaseSync(dbPath || ':memory:');
      this._txDepth = 0;
      this.open = true;
    }

    exec(sql) {
      this._raw.exec(sql);
      return this;
    }

    pragma(clause, options = {}) {
      const sql = `PRAGMA ${clause}`;
      if (clause.includes('=')) {
        this._raw.exec(sql);
        return [];
      }
      const rows = this._raw.prepare(sql).all().map(normalizeRow);
      if (options && options.simple) {
        if (rows.length === 0) return undefined;
        const vals = Object.values(rows[0]);
        return vals.length > 0 ? vals[0] : undefined;
      }
      return rows;
    }

    prepare(sql) {
      const stmt = this._raw.prepare(sql);
      stmt.setAllowBareNamedParameters?.(true);
      stmt.setAllowUnknownNamedParameters?.(true);
      let pluckMode = false;
      const wrapper = {
        pluck(toggle = true) {
          pluckMode = Boolean(toggle);
          return wrapper;
        },
        get(...params) {
          const row = normalizeRow(stmt.get(...params.map(sanitizeParam)));
          if (!row) return undefined;
          if (pluckMode) {
            const vals = Object.values(row);
            return vals.length > 0 ? vals[0] : undefined;
          }
          return row;
        },
        all(...params) {
          const rows = stmt.all(...params.map(sanitizeParam)).map(normalizeRow);
          if (pluckMode) return rows.map((r) => Object.values(r)[0]);
          return rows;
        },
        run(...params) {
          const res = stmt.run(...params.map(sanitizeParam));
          return {
            changes: Number(res?.changes ?? 0),
            lastInsertRowid: res?.lastInsertRowid ?? 0,
          };
        },
      };
      return wrapper;
    }

    transaction(fn) {
      const self = this;
      const runWithMode = (mode) =>
        function runTx(...args) {
          const depth = self._txDepth;
          const sp = `sp_${depth}`;
          if (depth === 0) {
            self._raw.exec(mode ? `BEGIN ${mode}` : 'BEGIN');
          } else {
            self._raw.exec(`SAVEPOINT ${sp}`);
          }
          self._txDepth = depth + 1;
          try {
            const result = fn.apply(this, args);
            if (depth === 0) {
              self._raw.exec('COMMIT');
            } else {
              self._raw.exec(`RELEASE SAVEPOINT ${sp}`);
            }
            return result;
          } catch (err) {
            try {
              if (depth === 0) {
                self._raw.exec('ROLLBACK');
              } else {
                self._raw.exec(`ROLLBACK TO SAVEPOINT ${sp}`);
                self._raw.exec(`RELEASE SAVEPOINT ${sp}`);
              }
            } catch {
              // Preserve original error
            }
            throw err;
          } finally {
            self._txDepth = depth;
          }
        };

      const defaultTx = runWithMode('');
      defaultTx.default = defaultTx;
      defaultTx.deferred = runWithMode('DEFERRED');
      defaultTx.immediate = runWithMode('IMMEDIATE');
      defaultTx.exclusive = runWithMode('EXCLUSIVE');
      return defaultTx;
    }

    close() {
      if (this.open) {
        this._raw.close();
        this.open = false;
      }
      return this;
    }
  };
}

/**
 * Lazily load a synchronous SQLite Database constructor (`better-sqlite3`, or
 * Node 22+ built-in `node:sqlite` fallback), caching both the constructor and
 * any load error.
 * @returns {any} The Database constructor, or `null` when no SQLite driver is available.
 */
export function loadDatabaseCtor() {
  if (cachedDatabaseCtor !== undefined) {
    return cachedDatabaseCtor;
  }

  try {
    const mod = require('better-sqlite3');
    const BetterSqlite3 = mod.default || mod;
    const probe = new BetterSqlite3(':memory:');
    probe.close();
    cachedDatabaseCtor = BetterSqlite3;
    cachedDatabaseLoadError = null;
    return cachedDatabaseCtor;
  } catch (error) {
    const msg = String(error?.message || '');
    const isNativeMissing =
      error?.code === 'ERR_DLOPEN_FAILED' ||
      error?.code === 'MODULE_NOT_FOUND' ||
      msg.includes('NODE_MODULE_VERSION') ||
      msg.includes('Could not locate the bindings file');
    if (!isNativeMissing) {
      throw error;
    }
    cachedDatabaseLoadError = error;
  }

  try {
    const mod = require('node:sqlite');
    if (mod && typeof mod.DatabaseSync === 'function') {
      cachedDatabaseCtor = createNodeSqliteCompatClass(mod.DatabaseSync);
      cachedDatabaseLoadError = null;
      return cachedDatabaseCtor;
    }
  } catch {
    // Fall through to unavailable error below.
  }

  cachedDatabaseCtor = null;
  return cachedDatabaseCtor;
}

/**
 * Build the A2A_STORE_SQLITE_UNAVAILABLE error surfaced when no SQLite driver can load.
 * @param {unknown} [error] Underlying load error (defaults to the cached one).
 * @returns {Error & { code: string, cause?: unknown }}
 */
export function createSqliteUnavailableError(error = cachedDatabaseLoadError) {
  const wrapped = new Error(
    'better-sqlite3 (or Node >= 22.5 built-in node:sqlite) is required to use A2AStore. Rebuild it with `npm --prefix cli rebuild better-sqlite3`.',
  );
  wrapped.code = 'A2A_STORE_SQLITE_UNAVAILABLE';
  if (error) {
    wrapped.cause = error;
  }
  return wrapped;
}
