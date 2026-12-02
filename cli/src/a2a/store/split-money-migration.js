import { fromSmallestUnitExact, getKnownAssetDecimals, toSmallestUnitExact } from '../assets.js';
import { compareDecimals } from '../../utils/exact-decimal.js';
import { validateSplitAmounts } from '../split-money.js';

const TABLES = {
  a2a_split_payments: [
    'total_amount',
    'total_amount_decimal',
    'platform_fee_percent',
    'platform_fee_amount',
  ],
  a2a_split_recipients: ['share_percent', 'share_amount', 'share_amount_decimal'],
};
const quote = (name) => `"${name.replaceAll('"', '""')}"`;
const snapshot = (row) =>
  JSON.stringify(row, (_key, value) =>
    typeof value === 'bigint' ? { integer: value.toString() } : value,
  );

/** Transactional widening of the experimental split store. Original rows remain
 * in an immutable evidence table; uncertain historical amounts are never paid.
 * Schema, rows, evidence, indexes and triggers either all migrate or all roll back.
 */
export function migrateSplitMoney(db) {
  const needsMigration = () =>
    Object.entries(TABLES).some(([table, fields]) => {
      const columns = db.prepare(`PRAGMA table_info(${quote(table)})`).all();
      return (
        fields.some((field) => columns.find((column) => column.name === field)?.type !== 'TEXT') ||
        (table === 'a2a_split_payments' &&
          ['asset_decimals', 'money_status'].some(
            (field) => !columns.some((column) => column.name === field),
          ))
      );
    });
  if (!needsMigration()) return;
  if (db.inTransaction) throw new Error('Split money migration requires its own transaction');
  for (const { name } of db.prepare("SELECT name FROM sqlite_master WHERE type='table'").all()) {
    if (Object.hasOwn(TABLES, name)) continue;
    if (
      db
        .prepare(`PRAGMA foreign_key_list(${quote(name)})`)
        .all()
        .some((fk) => Object.hasOwn(TABLES, fk.table))
    ) {
      throw new Error(`Split money migration requires review of external foreign keys in ${name}`);
    }
  }
  // SQLite's table-rebuild procedure disables enforcement on this connection
  // outside the transaction, then checks the replacement before committing.
  // This is synchronous: no application callback runs with enforcement disabled.
  const foreignKeys = db.pragma('foreign_keys', { simple: true });
  db.pragma('foreign_keys = OFF');
  try {
    db.transaction(() => {
      // Another connection may have completed the migration while this one
      // waited for the immediate transaction's write lock.
      if (!needsMigration()) return;
      db.exec(`CREATE TABLE IF NOT EXISTS a2a_money_migration_evidence (
      migration TEXT NOT NULL, source_table TEXT NOT NULL, record_id TEXT NOT NULL,
      original_row TEXT NOT NULL, issues TEXT NOT NULL, migrated_at TEXT NOT NULL,
      PRIMARY KEY(migration, source_table, record_id)
    )`);
      const evidence = db.prepare(`INSERT INTO a2a_money_migration_evidence
      (migration, source_table, record_id, original_row, issues, migrated_at) VALUES ('split-exact-v1', ?, ?, ?, ?, ?)`);
      const originals = {};
      const rowsByTable = {};
      const objects = [];
      for (const [table, fields] of Object.entries(TABLES)) {
        const originalSql = db
          .prepare('SELECT sql FROM sqlite_master WHERE type=? AND name=?')
          .get('table', table).sql;
        objects.push(
          ...db
            .prepare(
              "SELECT sql FROM sqlite_master WHERE tbl_name=? AND type IN ('index','trigger') AND sql IS NOT NULL",
            )
            .all(table),
        );
        let sql = originalSql.replace(
          /^CREATE TABLE\s+(?:IF NOT EXISTS\s+)?["`[]?\w+["`\]]?/i,
          `CREATE TABLE ${quote(`${table}_exact_migration`)}`,
        );
        for (const field of fields)
          sql = sql.replace(new RegExp(`(\\b${field}\\s+)(?:REAL|INTEGER)\\b`, 'gi'), '$1TEXT');
        db.exec(sql);
        const rows = db
          .prepare(`SELECT * FROM ${quote(table)}`)
          .safeIntegers(true)
          .all();
        originals[table] = new Map(rows.map((row) => [row.id, snapshot(row)]));
        rowsByTable[table] = rows.map((row) =>
          Object.fromEntries(
            Object.entries(row).map(([key, value]) => [
              key,
              fields.includes(key) && value !== null && value !== undefined
                ? String(value)
                : typeof value === 'bigint'
                  ? Number(value)
                  : value,
            ]),
          ),
        );
      }
      const children = rowsByTable.a2a_split_recipients;
      const byParent = new Map();
      for (const row of children) {
        if (!byParent.has(row.split_payment_id)) byParent.set(row.split_payment_id, []);
        byParent.get(row.split_payment_id).push(row);
      }
      const issuesById = new Map();
      for (const parent of rowsByTable.a2a_split_payments) {
        const issues = [];
        const recipients = byParent.get(parent.id) || [];
        const checkPair = (row, unitField, decimalField, decimals) => {
          const original = JSON.parse(
            originals[row === parent ? 'a2a_split_payments' : 'a2a_split_recipients'].get(row.id),
          );
          const units = toSmallestUnitExact(row[unitField], 0);
          if (
            !original[unitField]?.integer ||
            units > BigInt(Number.MAX_SAFE_INTEGER) ||
            units < 0n
          ) {
            issues.push(`${row.id}.${unitField}: legacy integer precision requires reconciliation`);
          }
          const decimal = fromSmallestUnitExact(units, decimals);
          if (compareDecimals(row[decimalField], decimal) !== 0) {
            issues.push(`${row.id}.${decimalField}: disagrees with stored base units`);
          }
          row[unitField] = units.toString();
          // Base units are the persisted transfer instruction. Preserve their exact
          // decimal projection, with discrepancies quarantined above and archived.
          row[decimalField] = decimal;
        };
        try {
          const decimals = getKnownAssetDecimals(parent.asset);
          checkPair(parent, 'total_amount', 'total_amount_decimal', decimals);
          for (const row of recipients)
            checkPair(row, 'share_amount', 'share_amount_decimal', decimals);
          validateSplitAmounts(parent, recipients);
        } catch (error) {
          issues.push(error.message);
        }
        issuesById.set(parent.id, issues);
      }
      for (const [table, rows] of Object.entries(rowsByTable)) {
        for (const row of rows) {
          const parentId = table === 'a2a_split_payments' ? row.id : row.split_payment_id;
          const issues = issuesById.get(parentId) || ['Missing parent split'];
          evidence.run(
            table,
            row.id,
            originals[table].get(row.id),
            JSON.stringify(issues),
            new Date().toISOString(),
          );
          const keys = Object.keys(row);
          db.prepare(
            `INSERT INTO ${quote(`${table}_exact_migration`)} (${keys.map(quote).join(',')}) VALUES (${keys.map(() => '?').join(',')})`,
          ).run(...Object.values(row));
        }
      }
      // Child first on removal, parent first on restoration. New child references
      // the canonical parent name, which is restored before any child is installed.
      db.exec(
        'DROP TABLE a2a_split_recipients; DROP TABLE a2a_split_payments; ALTER TABLE a2a_split_payments_exact_migration RENAME TO a2a_split_payments; ALTER TABLE a2a_split_recipients_exact_migration RENAME TO a2a_split_recipients;',
      );
      for (const { sql } of objects) db.exec(sql);
      const columns = new Set(
        db
          .prepare('PRAGMA table_info(a2a_split_payments)')
          .all()
          .map((c) => c.name),
      );
      if (!columns.has('asset_decimals'))
        db.exec('ALTER TABLE a2a_split_payments ADD COLUMN asset_decimals INTEGER');
      if (!columns.has('money_status'))
        db.exec(
          "ALTER TABLE a2a_split_payments ADD COLUMN money_status TEXT NOT NULL DEFAULT 'exact'",
        );
      for (const parent of rowsByTable.a2a_split_payments) {
        let decimals = null;
        try {
          decimals = getKnownAssetDecimals(parent.asset);
        } catch {
          /* Archived and quarantined. */
        }
        db.prepare('UPDATE a2a_split_payments SET asset_decimals=?, money_status=? WHERE id=?').run(
          decimals,
          issuesById.get(parent.id).length ? 'reconciliation_required' : 'exact',
          parent.id,
        );
      }
      const violations = db.prepare('PRAGMA foreign_key_check(a2a_split_recipients)').all();
      if (violations.length)
        throw new Error('Split money migration failed foreign-key verification');
      for (const [table, fields] of Object.entries(TABLES)) {
        const columns = db.prepare(`PRAGMA table_info(${quote(table)})`).all();
        if (
          fields.some((field) => columns.find((column) => column.name === field)?.type !== 'TEXT')
        ) {
          throw new Error(`Split money migration could not widen monetary columns in ${table}`);
        }
      }
      db.exec(`CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_update BEFORE UPDATE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;
      CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_delete BEFORE DELETE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;`);
    }).immediate();
  } finally {
    db.pragma(`foreign_keys = ${foreignKeys ? 'ON' : 'OFF'}`);
  }
}
