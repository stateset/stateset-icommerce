#!/usr/bin/env node
/**
 * stateset-db — Database inspection, portability export, and SQLite/PostgreSQL parity CLI.
 *
 * Usage:
 *   stateset-db inspect --db ./store.db
 *   stateset-db export --db ./store.db --out ./export.json
 *   stateset-db parity [--json]
 */

import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';
import {
  BACKEND_PARITY_MATRIX,
  inspectSqliteStore,
  exportPortabilityEnvelope,
  importPortabilityEnvelope,
} from '../src/db/portability.js';

const HELP = `
stateset-db - Inspect stores, export/import portable JSON envelopes, and check SQLite/Postgres parity

Usage:
  stateset-db <command> [options]
  stateset db <command> [options]

Commands:
  inspect              Inspect schema version, table counts, integrity, and Postgres readiness
  export               Export business records into canonical format_version=1 JSON
  import               Import a format_version=1 JSON envelope (preview-only without --apply)
  parity               Print the SQLite vs. PostgreSQL backend capability matrix

Options:
  --db <path>          SQLite store path (default: ./store.db)
  --in <file>          Input portability JSON file for import
  --out <file>         Output file path for export (default: stdout)
  --domains <list>     Comma-separated domain subset for export
  --apply              Commit imported records to --db (default: preview in :memory:)
  --strict-postgres    Exit 1 on inspect if SQLite-only tables contain data
  --json               JSON output
  -v, --version        Show version
  -h, --help           Show this help
`;

const { values, positionals } = parseArgs({
  options: {
    db: { type: 'string', default: './store.db' },
    in: { type: 'string' },
    out: { type: 'string' },
    domains: { type: 'string' },
    apply: { type: 'boolean', default: false },
    'strict-postgres': { type: 'boolean', default: false },
    json: { type: 'boolean', default: false },
    version: { type: 'boolean', short: 'v', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  allowPositionals: true,
});

if (values.version) {
  console.log(`stateset-db v${CLI_VERSION}`);
  process.exit(0);
}
if (values.help || positionals.length === 0) {
  console.log(HELP);
  process.exit(values.help ? 0 : 2);
}

const command = positionals[0];

if (command === 'parity') {
  if (values.json) {
    console.log(JSON.stringify({ domains: BACKEND_PARITY_MATRIX }, null, 2));
  } else {
    console.log('StateSet iCommerce — SQLite vs. PostgreSQL Backend Parity Matrix\n');
    for (const row of BACKEND_PARITY_MATRIX) {
      const note = row.notes ? `  (${row.notes})` : '';
      console.log(
        `  ${row.domain.padEnd(22)} sqlite=${row.sqlite.padEnd(14)} postgres=${row.postgres}${note}`,
      );
    }
  }
  process.exit(0);
}

if (command === 'inspect') {
  const { default: Database } = await import('better-sqlite3');
  const dbPath = path.resolve(values.db);
  const report = inspectSqliteStore(dbPath, Database);
  if (values.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log(`Store:          ${report.dbPath}`);
    console.log(`Size:           ${report.sizeBytes} bytes`);
    console.log(`Schema Version: ${report.schemaVersion || 'unknown'}`);
    console.log(`Integrity:      ${report.integrityOk ? 'OK' : 'FAILED'}`);
    console.log(`Tables:         ${report.tableCount} (${report.nonEmptyTables.length} non-empty)`);
    console.log(`Postgres Ready: ${report.postgresReadiness.ready ? 'YES' : 'WARNINGS'}`);
    for (const w of report.postgresReadiness.warnings) {
      console.log(`  - ${w}`);
    }
  }
  const ok = report.integrityOk && (!values['strict-postgres'] || report.postgresReadiness.ready);
  process.exit(ok ? 0 : 1);
}

if (command === 'export') {
  const { Commerce } = await import('@stateset/embedded');
  const dbPath = values.db === ':memory:' ? ':memory:' : path.resolve(values.db);
  const commerce = new Commerce(dbPath);
  const domains = values.domains
    ? values.domains
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
    : undefined;
  const envelope = await exportPortabilityEnvelope(commerce, { domains });
  const json = JSON.stringify(envelope, null, 2);
  if (values.out) {
    const outPath = path.resolve(values.out);
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, `${json}\n`, 'utf8');
    console.error(`Exported ${envelope.total} records to ${outPath}`);
  } else {
    console.log(json);
  }
  process.exit(0);
}

if (command === 'import') {
  if (!values.in) {
    console.error('stateset-db import: --in <file> is required');
    process.exit(2);
  }
  const inPath = path.resolve(values.in);
  const envelope = JSON.parse(fs.readFileSync(inPath, 'utf8'));
  const { Commerce } = await import('@stateset/embedded');
  const dbPath = values.apply
    ? values.db === ':memory:'
      ? ':memory:'
      : path.resolve(values.db)
    : ':memory:';
  const commerce = new Commerce(dbPath);
  const report = await importPortabilityEnvelope(commerce, envelope);
  report.applied = values.apply;
  report.target = values.apply ? dbPath : ':memory: (preview)';
  if (values.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log(`Import ${values.apply ? 'APPLIED' : 'PREVIEW'} (${inPath} -> ${report.target}):`);
    console.log(
      `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped`,
    );
    console.log(
      `  Products:  ${report.products.created} created, ${report.products.skipped} skipped`,
    );
    console.log(`  Orders:    ${report.orders.created} created, ${report.orders.skipped} skipped`);
    if (!values.apply) console.log('  Re-run with --apply to write to the target store.');
  }
  process.exit(report.ok ? 0 : 1);
}

console.error(
  `stateset-db: unknown command "${command}" (expected: inspect, export, import, parity)`,
);
process.exit(2);
