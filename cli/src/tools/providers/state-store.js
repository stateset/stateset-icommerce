/**
 * Opt-in synchronous SQLite state persistence & bounded-cache management
 * for provider adapters (payments, tax, shipping).
 *
 * Default posture: pure in-memory Maps with zero disk I/O unless
 * `STATESET_PROVIDER_STATE_DB` is set or `configure({ dbPath })` is called.
 */

import { openSqliteDatabase } from '../../server/sqlite.js';
import { clone } from './runtime.js';

export const DEFAULT_MAX_COLLECTION_ENTRIES = 10_000;

const SCHEMA_SQL = `
CREATE TABLE IF NOT EXISTS provider_state_entries (
  namespace TEXT NOT NULL,
  collection TEXT NOT NULL,
  entry_key TEXT NOT NULL,
  value_json TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (namespace, collection, entry_key)
);
CREATE INDEX IF NOT EXISTS idx_provider_state_ns_col
  ON provider_state_entries (namespace, collection);
`;

function resolveEnvDbPath() {
  const raw = process.env.STATESET_PROVIDER_STATE_DB;
  if (typeof raw !== 'string') return null;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.toLowerCase() === 'none' || trimmed.toLowerCase() === 'off') {
    return null;
  }
  return trimmed;
}

class TrackedMap extends Map {
  constructor(
    manager,
    collectionName,
    { maxSize = DEFAULT_MAX_COLLECTION_ENTRIES, onEvict = null } = {},
  ) {
    super();
    this._manager = manager;
    this._collectionName = collectionName;
    this._maxSize = maxSize;
    this._onEvict = onEvict;
  }

  _rawSet(key, value) {
    return super.set(key, value);
  }

  _rawDelete(key) {
    return super.delete(key);
  }

  _rawClear() {
    super.clear();
  }

  set(key, value) {
    const keyStr = String(key);
    const existed = super.has(keyStr);
    if (!existed && this._maxSize !== null && this._maxSize > 0 && super.size >= this._maxSize) {
      const oldestKey = super.keys().next().value;
      if (oldestKey !== undefined) {
        const oldestVal = super.get(oldestKey);
        this._manager._recordUndo(this, oldestKey, true, oldestVal);
        super.delete(oldestKey);
        this._manager._markDeleted(this._collectionName, oldestKey);
        if (typeof this._onEvict === 'function') {
          this._onEvict(oldestKey, oldestVal);
        }
      }
    }
    this._manager._recordUndo(this, keyStr, existed, existed ? super.get(keyStr) : undefined);
    super.set(keyStr, value);
    this._manager._markDirty(this._collectionName, keyStr);
    return this;
  }

  delete(key) {
    const keyStr = String(key);
    if (!super.has(keyStr)) {
      return false;
    }
    this._manager._recordUndo(this, keyStr, true, super.get(keyStr));
    const removed = super.delete(keyStr);
    this._manager._markDeleted(this._collectionName, keyStr);
    return removed;
  }

  clear() {
    if (super.size === 0) return;
    for (const [k, v] of super.entries()) {
      this._manager._recordUndo(this, k, true, v);
      this._manager._markDeleted(this._collectionName, k);
    }
    super.clear();
  }
}

/**
 * Create a state manager for one provider namespace (e.g. 'payments', 'tax', 'shipping').
 *
 * @param {string} namespace
 * @param {Record<string, { maxSize?: number | null, onEvict?: (key: string, value: any) => void }>} schema
 */
export function createProviderState(namespace, schema) {
  let explicitDbPath = undefined; // undefined = follow env, null = force memory, string = explicit path
  let activeDbPath = null;
  let db = null;
  let loaded = false;
  let txDepth = 0;
  let undoLog = [];
  const dirtyUpserts = new Map(); // collection -> Set<key>
  const dirtyDeletes = new Map(); // collection -> Set<key>
  let suppressTracking = false;

  const collections = new Map();

  const manager = {
    namespace,
    maps: {},

    _recordUndo(map, key, existed, prevValue) {
      if (suppressTracking || txDepth === 0) return;
      undoLog.push({
        map,
        key,
        existed,
        prevValue: existed ? clone(prevValue) : undefined,
      });
    },

    _markDirty(collectionName, key) {
      if (suppressTracking) return;
      const deletes = dirtyDeletes.get(collectionName);
      if (deletes) deletes.delete(key);
      let upserts = dirtyUpserts.get(collectionName);
      if (!upserts) {
        upserts = new Set();
        dirtyUpserts.set(collectionName, upserts);
      }
      upserts.add(key);
    },

    _markDeleted(collectionName, key) {
      if (suppressTracking) return;
      const upserts = dirtyUpserts.get(collectionName);
      if (upserts) upserts.delete(key);
      let deletes = dirtyDeletes.get(collectionName);
      if (!deletes) {
        deletes = new Set();
        dirtyDeletes.set(collectionName, deletes);
      }
      deletes.add(key);
    },

    /**
     * Snapshot an existing entry before mutating the object in place so
     * rollback restores the exact prior state and commit flushes the update.
     */
    touch(collectionName, key) {
      const map = collections.get(collectionName);
      if (!map) return;
      const keyStr = String(key);
      if (!map.has(keyStr)) return;
      this._recordUndo(map, keyStr, true, map.get(keyStr));
      this._markDirty(collectionName, keyStr);
    },

    _desiredDbPath() {
      if (explicitDbPath !== undefined) {
        return explicitDbPath;
      }
      return resolveEnvDbPath();
    },

    _openDbIfNeeded() {
      const desired = this._desiredDbPath();
      if (desired === activeDbPath && (desired === null || db !== null)) {
        return;
      }
      if (db) {
        try {
          db.close();
        } catch {
          // ignore close errors during reconfiguration
        }
        db = null;
      }
      activeDbPath = desired;
      loaded = false;
      if (desired) {
        db = openSqliteDatabase(desired);
        db.exec(SCHEMA_SQL);
      }
    },

    ensureLoaded() {
      this._openDbIfNeeded();
      if (!db || loaded) return;
      this.reload();
    },

    reload() {
      this._openDbIfNeeded();
      if (!db) {
        loaded = true;
        return;
      }
      suppressTracking = true;
      try {
        for (const map of collections.values()) {
          map._rawClear();
        }
        const rows = db
          .prepare(
            'SELECT collection, entry_key, value_json FROM provider_state_entries WHERE namespace = ? ORDER BY rowid ASC',
          )
          .all(namespace);
        for (const row of rows) {
          const map = collections.get(row.collection);
          if (!map) continue;
          try {
            map._rawSet(row.entry_key, JSON.parse(row.value_json));
          } catch {
            // Skip corrupted JSON entries rather than crashing startup.
          }
        }
        dirtyUpserts.clear();
        dirtyDeletes.clear();
        loaded = true;
      } finally {
        suppressTracking = false;
      }
    },

    flush() {
      this._openDbIfNeeded();
      if (!db) {
        dirtyUpserts.clear();
        dirtyDeletes.clear();
        return;
      }
      if (dirtyUpserts.size === 0 && dirtyDeletes.size === 0) {
        return;
      }
      const now = new Date().toISOString();
      const upsertStmt = db.prepare(
        `INSERT INTO provider_state_entries (namespace, collection, entry_key, value_json, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (namespace, collection, entry_key)
         DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at`,
      );
      const deleteStmt = db.prepare(
        'DELETE FROM provider_state_entries WHERE namespace = ? AND collection = ? AND entry_key = ?',
      );

      db.transaction(() => {
        for (const [col, keys] of dirtyDeletes.entries()) {
          for (const key of keys) {
            deleteStmt.run(namespace, col, key);
          }
        }
        for (const [col, keys] of dirtyUpserts.entries()) {
          const map = collections.get(col);
          if (!map) continue;
          for (const key of keys) {
            if (!map.has(key)) continue;
            upsertStmt.run(namespace, col, key, JSON.stringify(map.get(key)), now);
          }
        }
      });

      dirtyUpserts.clear();
      dirtyDeletes.clear();
    },

    /**
     * Execute a synchronous provider mutation atomically:
     * - Nested calls participate in the outermost transaction.
     * - Thrown errors restore all in-memory Map entries via the undo log.
     * - Outermost success flushes all dirty rows to SQLite in one BEGIN IMMEDIATE tx.
     */
    transaction(fn) {
      if (txDepth === 0) {
        this.ensureLoaded();
        undoLog = [];
      }
      txDepth += 1;
      try {
        const result = fn();
        txDepth -= 1;
        if (txDepth === 0) {
          this.flush();
          undoLog = [];
        }
        return result;
      } catch (err) {
        txDepth -= 1;
        if (txDepth === 0) {
          suppressTracking = true;
          try {
            for (let i = undoLog.length - 1; i >= 0; i -= 1) {
              const step = undoLog[i];
              if (step.existed) {
                step.map._rawSet(step.key, step.prevValue);
              } else {
                step.map._rawDelete(step.key);
              }
            }
          } finally {
            suppressTracking = false;
          }
          undoLog = [];
          dirtyUpserts.clear();
          dirtyDeletes.clear();
        }
        throw err;
      }
    },

    configure({ dbPath = undefined } = {}) {
      if (dbPath === undefined) {
        explicitDbPath = undefined;
      } else if (dbPath === null || dbPath === '' || dbPath === false) {
        explicitDbPath = null;
      } else {
        explicitDbPath = String(dbPath).trim();
      }
      this._openDbIfNeeded();
      if (db) {
        this.reload();
      } else {
        loaded = true;
      }
      return {
        namespace,
        dbPath: activeDbPath,
        persistent: Boolean(db),
      };
    },

    close() {
      if (db) {
        try {
          this.flush();
        } catch {
          // best effort flush on close
        }
        try {
          db.close();
        } catch {
          // ignore close errors
        }
        db = null;
      }
      activeDbPath = null;
      loaded = false;
    },

    reset() {
      this._openDbIfNeeded();
      suppressTracking = true;
      try {
        for (const map of collections.values()) {
          map._rawClear();
        }
        dirtyUpserts.clear();
        dirtyDeletes.clear();
        undoLog = [];
        if (db) {
          db.transaction(() => {
            db.prepare('DELETE FROM provider_state_entries WHERE namespace = ?').run(namespace);
          });
        }
        loaded = true;
      } finally {
        suppressTracking = false;
      }
    },
  };

  for (const [name, opts] of Object.entries(schema)) {
    const map = new TrackedMap(manager, name, opts || {});
    collections.set(name, map);
    manager.maps[name] = map;
  }

  return manager;
}
