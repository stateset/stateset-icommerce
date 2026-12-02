import { normalizeRequestMoney, normalizeQuoteMoney } from '../document-money.js';

const specs = [
  {
    table: 'a2a_payment_requests',
    fields: ['amount', 'amount_decimal', 'minimum_amount', 'amount_paid'],
    normalize: normalizeRequestMoney,
    json: ['accepted_networks', 'payment_ids'],
  },
  {
    table: 'a2a_market_quotes',
    fields: ['subtotal', 'fees', 'tax', 'total', 'total_decimal'],
    normalize: normalizeQuoteMoney,
    json: ['items', 'accepted_networks', 'negotiation_history'],
  },
];
const identifier = (name) => `"${name.replaceAll('"', '""')}"`;

export function migrateDocumentMoney(db) {
  const needed = ({ table, fields }) => {
    const columns = db.prepare(`PRAGMA table_info(${table})`).all();
    return (
      fields.some((field) => columns.find((c) => c.name === field)?.type !== 'TEXT') ||
      ['asset_decimals', 'money_status'].some((field) => !columns.some((c) => c.name === field))
    );
  };
  if (!specs.some(needed)) return;
  if (db.inTransaction) throw new Error('Document migration requires its own transaction');
  const foreignKeys = db.pragma('foreign_keys', { simple: true });
  db.pragma('foreign_keys = OFF');
  try {
    db.transaction(() => {
      db.exec(`CREATE TABLE IF NOT EXISTS a2a_money_migration_evidence (
        migration TEXT NOT NULL, source_table TEXT NOT NULL, record_id TEXT NOT NULL,
        original_row TEXT NOT NULL, issues TEXT NOT NULL, migrated_at TEXT NOT NULL,
        PRIMARY KEY(migration,source_table,record_id));`);
      for (const spec of specs.filter(needed)) {
        const { table, fields, normalize, json } = spec;
        const temporary = `${table}_exact_migration`;
        const definition = db
          .prepare("SELECT sql FROM sqlite_master WHERE type='table' AND name=?")
          .get(table).sql;
        const objects = db
          .prepare(
            "SELECT sql FROM sqlite_master WHERE tbl_name=? AND type IN ('index','trigger') AND sql IS NOT NULL",
          )
          .all(table);
        const sql = definition
          .replace(
            /^CREATE TABLE\s+(?:IF NOT EXISTS\s+)?["`[]?\w+["`\]]?/i,
            `CREATE TABLE ${temporary}`,
          )
          .replace(
            new RegExp(`(\\b(?:${fields.join('|')})\\s+)(?:REAL|INTEGER)\\b`, 'gi'),
            '$1TEXT',
          );
        db.exec(sql);
        const columns = new Set(
          db
            .prepare(`PRAGMA table_info(${temporary})`)
            .all()
            .map((c) => c.name),
        );
        for (const [name, type] of [
          ['asset_decimals', 'INTEGER'],
          ['money_status', 'TEXT'],
        ]) {
          if (!columns.has(name)) db.exec(`ALTER TABLE ${temporary} ADD COLUMN ${name} ${type}`);
        }
        const archive = db.prepare(
          "INSERT INTO a2a_money_migration_evidence VALUES ('document-exact-v1',?,?,?,?,?)",
        );
        for (const original of db.prepare(`SELECT * FROM ${table}`).safeIntegers(true).all()) {
          const evidence = JSON.stringify(original, (_key, value) =>
            typeof value === 'bigint' ? { integer: value.toString() } : value,
          );
          let row = Object.fromEntries(
            Object.entries(original).map(([key, value]) => [
              key,
              value === null
                ? null
                : fields.includes(key)
                  ? String(value)
                  : typeof value === 'bigint'
                    ? Number(value)
                    : value,
            ]),
          );
          const issues = [];
          for (const field of fields.filter((f) => !f.endsWith('_decimal'))) {
            const value = original[field];
            if (
              value !== null &&
              value !== undefined &&
              (typeof value !== 'bigint' || value > BigInt(Number.MAX_SAFE_INTEGER) || value < 0n)
            )
              issues.push(`Legacy ${field} precision requires reconciliation`);
          }
          try {
            row = normalize(row);
            // Legacy counters were written independently of settlement. Keep them
            // as evidence; never replace a historical paid balance with zero.
            if (
              (table === 'a2a_payment_requests' &&
                (row.amount_paid !== '0' || row.payment_ids.length || row.status === 'paid')) ||
              (table === 'a2a_market_quotes' &&
                (row.payment_id || ['accepted', 'fulfilled'].includes(row.status)))
            )
              issues.push('Legacy document settlement requires reconciliation');
            for (const field of json) row[field] = JSON.stringify(row[field]);
            if (table === 'a2a_payment_requests') row.allow_partial = row.allow_partial ? 1 : 0;
          } catch (error) {
            issues.push(error.message);
          }
          const references = db
            .prepare('SELECT id FROM a2a_payments WHERE reference_type=? AND reference_id=?')
            .all(table === 'a2a_market_quotes' ? 'quote' : 'payment_request', row.id);
          if (references.length)
            issues.push(
              `Legacy payment links require reconciliation: ${references.map((p) => p.id).join(', ')}`,
            );
          row.money_status = issues.length ? 'reconciliation_required' : 'exact';
          archive.run(table, row.id, evidence, JSON.stringify(issues), new Date().toISOString());
          const keys = Object.keys(row);
          db.prepare(
            `INSERT INTO ${temporary} (${keys.map(identifier).join(',')}) VALUES (${keys.map(() => '?').join(',')})`,
          ).run(...Object.values(row));
        }
        db.exec(`DROP TABLE ${table}; ALTER TABLE ${temporary} RENAME TO ${table}`);
        for (const { sql } of objects) db.exec(sql);
        if (needed(spec))
          throw new Error('Document money migration did not widen monetary columns');
        if (
          db
            .prepare('PRAGMA foreign_key_check')
            .all()
            .some((fk) => fk.table === table || fk.parent === table)
        )
          throw new Error('Document money migration failed foreign-key verification');
      }
      db.exec(`CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_update BEFORE UPDATE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;
        CREATE TRIGGER IF NOT EXISTS a2a_money_evidence_no_delete BEFORE DELETE ON a2a_money_migration_evidence BEGIN SELECT RAISE(ABORT, 'Money migration evidence is immutable'); END;`);
    }).immediate();
  } finally {
    db.pragma(`foreign_keys = ${foreignKeys ? 'ON' : 'OFF'}`);
  }
}
