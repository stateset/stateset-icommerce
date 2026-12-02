#!/usr/bin/env node
/**
 * stateset-export — Generate accountant-ready exports directly from a StateSet store.
 *
 * Usage:
 *   stateset-export --db ./store.db --format xero --out ./sales.csv
 *   stateset-export --db ./store.db --format quickbooks --out ./journal.iif
 *   stateset-export --db ./store.db --format packet --out ./audit-packet.json
 *   stateset-export --db ./store.db --format invoice --order <id> --out ./invoice.html
 */

import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';
import {
  exportXeroSalesCsv,
  exportQuickBooksIif,
  buildAccountingAuditPacket,
  renderInvoiceHtml,
} from '../src/compliance/accounting-export.js';

const HELP = `
stateset-export - Generate accountant-ready exports from a StateSet iCommerce store

Usage:
  stateset-export [options]
  stateset export [options]

Options:
  --db <path>          SQLite store path (default: ./store.db)
  --format <fmt>       xero | quickbooks | packet | invoice (default: packet)
  --order <id>         Order ID or order number (for --format invoice)
  --seller <name>      Seller display name (for --format invoice / packet)
  --out <file>         Output file path (default: stdout)
  -v, --version        Show version
  -h, --help           Show this help
`;

const { values } = parseArgs({
  options: {
    db: { type: 'string', default: './store.db' },
    format: { type: 'string', default: 'packet' },
    order: { type: 'string' },
    seller: { type: 'string', default: 'StateSet iCommerce Store' },
    out: { type: 'string' },
    version: { type: 'boolean', short: 'v', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  allowPositionals: true,
});

if (values.version) {
  console.log(`stateset-export v${CLI_VERSION}`);
  process.exit(0);
}
if (values.help) {
  console.log(HELP);
  process.exit(0);
}

const fmt = String(values.format || 'packet').toLowerCase();
if (!['xero', 'quickbooks', 'iif', 'packet', 'invoice'].includes(fmt)) {
  console.error(
    `stateset-export: unsupported --format "${fmt}" (expected xero, quickbooks, packet, invoice)`,
  );
  process.exit(2);
}

const { Commerce } = await import('@stateset/embedded');
const dbPath = values.db === ':memory:' ? ':memory:' : path.resolve(values.db);
const commerce = new Commerce(dbPath);

const orders = (await commerce.orders?.list?.().catch(() => [])) || [];
const payments = (await commerce.payments?.list?.().catch(() => [])) || [];

let output;
if (fmt === 'xero') {
  output = exportXeroSalesCsv(orders);
} else if (fmt === 'quickbooks' || fmt === 'iif') {
  output = exportQuickBooksIif(orders);
} else if (fmt === 'invoice') {
  const target = values.order
    ? orders.find((o) => o.id === values.order || o.orderNumber === values.order)
    : orders[0];
  if (!target) {
    console.error('stateset-export: no matching order found for invoice export');
    process.exit(1);
  }
  output = renderInvoiceHtml(target, { sellerName: values.seller });
} else {
  const packet = buildAccountingAuditPacket({ storeName: values.seller, orders, payments });
  output = `${JSON.stringify(packet, null, 2)}\n`;
}

if (values.out) {
  const outPath = path.resolve(values.out);
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, output, 'utf8');
  console.error(`Wrote ${fmt} export to ${outPath}`);
} else {
  process.stdout.write(output);
}
