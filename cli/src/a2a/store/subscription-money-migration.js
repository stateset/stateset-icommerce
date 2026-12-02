import { normalizeSubscriptionMoney } from '../subscription-money.js';

const table = 'a2a_subscriptions';
const quote = (name) => `"${name.replaceAll('"', '""')}"`;

/**
 * Losslessly widen `a2a_subscriptions` monetary columns (`amount`, `amount_decimal`,
 * `total_billed`, `total_billed_decimal`) from INTEGER/REAL to TEXT, pin
 * `asset_decimals` and `money_status`, and archive every original row immutably
 * in `a2a_money_migration_evidence`. Unsafe legacy rows are quarantined as
 * `reconciliation_required`.
 */
export function migrateSubscriptionMoney(db) {
  const needsMigration = () => {
    const columns = db.prepare(`PRAGMA table_info(${table})`).all();
    if (!columns.length) return false;
    return (
      ['amount', 'amount_decimal', 'total_billed', 'total_billed_decimal'].some(
        (field) => columns.find((c) => c.name === field)?.type !== 'TEXT',
      ) ||
      ['asset_decimals', 'money_status'].some((field) => !columns.some((c) => c.name === field))
    );
  };
  if (!needsMigration()) return;
  if (db.inTransaction) {
    throw new Error('Subscription money migration requires its own transaction');
  }
  const foreignKeys = db.pragma('foreign_keys', { simple: true });
  db.pragma('foreign_keys = OFF');
  try {
    db.transaction(() => {
      if (!needsMigration()) return;
      db.exec(`CREATE TABLE IF NOT EXISTS a2a_money_migration_evidence (
        migration TEXT NOT NULL, source_table TEXT NOT NULL, record_id TEXT NOT NULL,
        original_row TEXT NOT NULL, issues TEXT NOT NULL, migrated_at TEXT NOT NULL,
        PRIMARY KEY(migration, source_table, record_id)
      )`);
      const originalSql = db
        .prepare('SELECT sql FROM sqlite_master WHERE type=? AND name=?')
        .get('table', table).sql;
      const objects = db
        .prepare(
          "SELECT sql FROM sqlite_master WHERE tbl_name=? AND type IN ('index','trigger') AND sql IS NOT NULL",
        )
        .all(table);
      const sql = originalSql
        .replace(
          /^CREATE TABLE\s+(?:IF NOT EXISTS\s+)?["`[]?\w+["`\]]?/i,
          'CREATE TABLE a2a_subscriptions_exact_migration',
        )
        .replace(/(\b(?:amount|total_billed)(?:_decimal)?\s+)(?:REAL|INTEGER)\b/gi, '$1TEXT');
      db.exec(sql);
      const columns = new Set(
        db
          .prepare('PRAGMA table_info(a2a_subscriptions_exact_migration)')
          .all()
          .map((c) => c.name),
      );
      for (const [name, type] of [
        ['asset_decimals', 'INTEGER'],
        ['money_status', "TEXT NOT NULL DEFAULT 'exact'"],
      ]) {
        if (!columns.has(name)) {
          db.exec(`ALTER TABLE a2a_subscriptions_exact_migration ADD COLUMN ${name} ${type}`);
        }
      }
      const archive = db.prepare(`INSERT OR IGNORE INTO a2a_money_migration_evidence
        (migration,source_table,record_id,original_row,issues,migrated_at) VALUES ('subscription-exact-v1',?,?,?,?,?)`);
      for (const original of db.prepare(`SELECT * FROM ${table}`).safeIntegers(true).all()) {
        const evidence = JSON.stringify(original, (_key, value) =>
          typeof value === 'bigint' ? { integer: value.toString() } : value,
        );
        let row = Object.fromEntries(
          Object.entries(original).map(([key, value]) => [
            key,
            value === null
              ? null
              : ['amount', 'amount_decimal', 'total_billed', 'total_billed_decimal'].includes(key)
                ? String(value)
                : typeof value === 'bigint'
                  ? Number(value)
                  : value,
          ]),
        );
        const issues = [];
        for (const intField of ['amount', 'total_billed']) {
          if (
            typeof original[intField] === 'bigint' &&
            original[intField] > BigInt(Number.MAX_SAFE_INTEGER)
          ) {
            issues.push(`Legacy ${intField} integer precision requires reconciliation`);
          }
        }
        try {
          row = normalizeSubscriptionMoney(row);
        } catch (error) {
          issues.push(error.message);
        }
        row.money_status = issues.length ? 'reconciliation_required' : 'exact';
        archive.run(table, row.id, evidence, JSON.stringify(issues), new Date().toISOString());
        const keys = Object.keys(row);
        db.prepare(
          `INSERT INTO a2a_subscriptions_exact_migration (${keys.map(quote).join(',')}) VALUES (${keys.map(() => '?').join(',')})`,
        ).run(...Object.values(row));
      }
      db.exec(
        `DROP TABLE ${table}; ALTER TABLE a2a_subscriptions_exact_migration RENAME TO ${table};`,
      );
      for (const { sql: objSql } of objects) db.exec(objSql);
      if (needsMigration()) {
        throw new Error('Subscription money migration could not widen monetary columns');
      }
      if (
        db
          .prepare('PRAGMA foreign_key_check')
          .all()
          .some((fk) => fk.table === table || fk.parent === table)
      ) {
        throw new Error('Subscription money migration failed foreign-key verification');
      }
      db.exec(`CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_update BEFORE UPDATE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;
        CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_delete BEFORE DELETE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;`);
    }).immediate();
  } finally {
    db.pragma(`foreign_keys = ${foreignKeys ? 'ON' : 'OFF'}`);
  }
}
