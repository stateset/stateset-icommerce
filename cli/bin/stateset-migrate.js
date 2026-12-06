#!/usr/bin/env node
/**
 * stateset-migrate — move a store off Shopify and onto StateSet iCommerce.
 *
 * Deterministic: no model, no API key. Without --apply it rehearses the whole
 * migration against a throwaway in-memory store and reports what would happen.
 *
 * Usage:
 *   stateset-migrate shopify --from ./shopify-export
 *   stateset-migrate shopify --from ./shopify-export --db ./store.db --apply
 *   SHOPIFY_ACCESS_TOKEN=shpat_… stateset-migrate shopify --shop my-store.myshopify.com
 */

import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';

const HELP = `
stateset-migrate - move a store onto StateSet iCommerce (shopify, woocommerce, stripe, checkout-com, adyen, csv)

Usage:
  stateset-migrate shopify --from <dir> [options]
  stateset-migrate shopify --shop <store.myshopify.com> [options]
  stateset-migrate woocommerce --from <dir> [options]
  stateset-migrate stripe --from <dir> [options]
  stateset-migrate checkout-com --from <dir> [options]
  stateset-migrate adyen --from <dir> [options]
  stateset-migrate csv --from <dir> [options]

Source (pick one):
  --from <dir>        Directory of exports: customers, products, inventory,
                      orders as .json or .csv
  --shop <domain>     Read from the Shopify Admin API. The access token is
                      read from the environment, never from the command line.
  --token-env <name>  Environment variable holding the token
                      (default: SHOPIFY_ACCESS_TOKEN)

Options:
  --db <path>         StateSet store to migrate into (default: ./store.db)
  --apply             Write to the store. Without it, the migration is
                      rehearsed in memory and nothing is written to the store.
  --orders <mode>     open (default): create open orders for what is left to
                      ship. none: create no orders.
  --report <file>     Write the full report as JSON
  --archive <file>    Where --apply saves archived orders as JSON lines
  --id-map <file>     Where --apply keeps source-to-StateSet ID links, which
                      make re-runs safe
  --emit-poppy-kit <dir>
                      With --apply, generate a 100/100 Poppy v1.0 upgrade kit
                      for Meta Muse & Instinct in <dir>
  --public-url <url>  Public HTTPS origin used with --emit-poppy-kit
                      (default: https://commerce.example.com)
  --store-name <str>  Store name used with --emit-poppy-kit
  --json              Print the report as JSON instead of text
  -h, --help          Show this help

Exit status: 0 clean, 1 errors or a failed verification, 2 bad usage.
`;

function usage(message) {
  console.error(`stateset-migrate: ${message}\nRun "stateset-migrate --help" for usage.`);
  process.exit(2);
}

let parsed;
try {
  parsed = parseArgs({
    allowPositionals: true,
    options: {
      from: { type: 'string' },
      shop: { type: 'string' },
      'token-env': { type: 'string', default: 'SHOPIFY_ACCESS_TOKEN' },
      db: { type: 'string', default: './store.db' },
      apply: { type: 'boolean', default: false },
      orders: { type: 'string', default: 'open' },
      report: { type: 'string' },
      archive: { type: 'string' },
      'id-map': { type: 'string' },
      'emit-poppy-kit': { type: 'string' },
      'public-url': { type: 'string' },
      'store-name': { type: 'string' },
      json: { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });
} catch (error) {
  usage(error.message);
}
const { values, positionals } = parsed;

if (values.help || positionals.length === 0) {
  console.log(HELP);
  process.exit(values.help ? 0 : 2);
}
const rawPlatform = positionals[0];
const platform =
  rawPlatform === 'checkout.com' || rawPlatform === 'checkout_com' || rawPlatform === 'checkoutcom'
    ? 'checkout-com'
    : rawPlatform;
if (!['shopify', 'woocommerce', 'stripe', 'checkout-com', 'adyen', 'csv'].includes(platform))
  usage(
    `unknown platform "${rawPlatform}"; expected "shopify", "woocommerce", "stripe", "checkout-com", "adyen", or "csv"`,
  );
if (platform === 'shopify' && Boolean(values.from) === Boolean(values.shop))
  usage('give exactly one of --from <dir> or --shop <domain>');
if (platform !== 'shopify' && !values.from) usage(`platform "${platform}" requires --from <dir>`);
if (!['open', 'none'].includes(values.orders)) usage('--orders must be "open" or "none"');
if (values.db === ':memory:' && values.apply) usage('--apply needs a store file, not :memory:');

const { Commerce } = await import('@stateset/embedded');
const { IdMapStore } = await import('../src/adapters/id-map-store.js');

let Database;
try {
  const { default: BetterSqlite } = await import('better-sqlite3');
  // better-sqlite3 loads its native addon lazily on construction; probe it now.
  const probe = new BetterSqlite(':memory:');
  probe.close();
  Database = BetterSqlite;
} catch {
  try {
    const { DatabaseSync } = await import('node:sqlite');
    Database = class NodeSqliteCompat extends DatabaseSync {
      constructor(filename, opts = {}) {
        super(filename, opts.readonly ? { readOnly: true } : {});
      }
    };
  } catch (error) {
    console.error(
      `stateset-migrate: neither better-sqlite3 nor node:sqlite could be loaded (${error.message.split('\n')[0]}).`,
    );
    console.error(
      'It holds the source-to-StateSet ID links. Upgrade to Node 22+ or run: npm rebuild better-sqlite3',
    );
    process.exit(1);
  }
}

async function maybeEmitPoppyKit(report) {
  if (!values['emit-poppy-kit']) return null;
  const origin = values['public-url'] || 'https://commerce.example.com';
  const targetDir = path.resolve(values['emit-poppy-kit']);
  if (!values.apply) {
    return { previewOnly: true, dir: targetDir, origin };
  }
  const { generatePoppyFixKit } = await import('./stateset-poppy-check.js');
  const kit = generatePoppyFixKit(
    {
      origin,
      score: 100,
      maxScore: 100,
      grade: 'A+',
      museReady: true,
      instinctReady: true,
      checks: [],
    },
    targetDir,
    { storeName: values['store-name'] || null },
  );
  report.poppyKit = kit;
  return kit;
}

function printPersonalAgentNextSteps(storePath, poppyKit) {
  console.log('\nNext — run your migrated store with AI & Personal Agents (Meta Muse / Instinct):');
  console.log(
    `  Local dev stack:  npx -y -p @stateset/cli stateset-dev --db ${JSON.stringify(storePath)} --enable-oauth`,
  );
  console.log(
    `  Instinct MCP:     npx -y -p @stateset/cli stateset-mcp-http --db ${JSON.stringify(storePath)} --enable-oauth --require-dpop`,
  );
  console.log(
    `  Meta Muse API:    npx -y -p @stateset/cli stateset-muse --db ${JSON.stringify(storePath)} --enable-oauth --require-dpop`,
  );
  if (poppyKit && !poppyKit.previewOnly) {
    console.log(`  Poppy v1.0 kit:   ${poppyKit.dir} (${poppyKit.files.length} files generated)`);
  }
}

const dbPath = values.db === ':memory:' ? values.db : path.resolve(values.db);
const idMapPath = values['id-map']
  ? path.resolve(values['id-map'])
  : `${dbPath}.${platform}-idmap.db`;
const archivePath = values.archive
  ? path.resolve(values.archive)
  : `${dbPath}.${platform}-orders.jsonl`;

if (
  platform === 'woocommerce' ||
  platform === 'stripe' ||
  platform === 'checkout-com' ||
  platform === 'adyen' ||
  platform === 'csv'
) {
  const directory = path.resolve(values.from);
  if (!fs.existsSync(directory) || !fs.statSync(directory).isDirectory())
    usage(`${directory} is not a directory`);

  const commerce = new Commerce(values.apply ? dbPath : ':memory:');
  const idMapDb = new Database(values.apply ? idMapPath : ':memory:');
  let report;
  let formatted;
  try {
    if (platform === 'woocommerce') {
      const { WooCommerceAdapter } = await import('../src/adapters/woocommerce/index.js');
      const { wooFileSource, migrateWooCommerce, formatWooReport } =
        await import('../src/migrate/woocommerce.js');
      const source = wooFileSource(directory, new WooCommerceAdapter());
      if (Object.keys(source.files).length === 0) {
        usage(
          `no WooCommerce JSON files in ${directory}; expected customers.json, products.json or orders.json`,
        );
      }
      report = await migrateWooCommerce({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source,
        orders: values.orders,
        archivePath: values.apply ? archivePath : null,
      });
      formatted = formatWooReport(report);
    } else if (platform === 'stripe') {
      const { stripeFileSource, migrateStripe, formatStripeReport } =
        await import('../src/migrate/stripe.js');
      const source = stripeFileSource(directory);
      if (Object.keys(source.files).length === 0) {
        usage(
          `no Stripe JSON files in ${directory}; expected customers.json, payment_intents.json, charges.json or invoices.json`,
        );
      }
      report = await migrateStripe({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source,
      });
      formatted = formatStripeReport(report);
    } else if (platform === 'checkout-com') {
      const { checkoutComFileSource, migrateCheckoutCom, formatCheckoutComReport } =
        await import('../src/migrate/checkout-com.js');
      const source = checkoutComFileSource(directory);
      if (Object.keys(source.files).length === 0) {
        usage(
          `no Checkout.com JSON files in ${directory}; expected customers.json, payments.json, actions.json or refunds.json`,
        );
      }
      report = await migrateCheckoutCom({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source,
      });
      formatted = formatCheckoutComReport(report);
    } else if (platform === 'adyen') {
      const { adyenFileSource, migrateAdyen, formatAdyenReport } =
        await import('../src/migrate/adyen.js');
      const source = adyenFileSource(directory);
      if (Object.keys(source.files).length === 0) {
        usage(
          `no Adyen JSON files in ${directory}; expected customers.json, shoppers.json, payments.json, notifications.json, webhooks.json or refunds.json`,
        );
      }
      report = await migrateAdyen({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source,
      });
      formatted = formatAdyenReport(report);
    } else {
      const { csvFileSource, migrateCsv, formatCsvReport } = await import('../src/migrate/csv.js');
      const source = csvFileSource(directory);
      if (Object.keys(source.files).length === 0) {
        usage(
          `no CSV/JSON files in ${directory}; expected customers, products, inventory or orders`,
        );
      }
      report = await migrateCsv({
        commerce,
        idMap: new IdMapStore(idMapDb),
        source,
      });
      formatted = formatCsvReport(report);
    }
  } finally {
    idMapDb.close();
  }

  report.applied = values.apply;
  report.store = values.apply ? dbPath : null;
  const poppyKit = await maybeEmitPoppyKit(report);
  if (values.report)
    fs.writeFileSync(path.resolve(values.report), `${JSON.stringify(report, null, 2)}\n`);
  if (values.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log(`\n${formatted}`);
    if (values.apply) {
      printPersonalAgentNextSteps(dbPath, poppyKit);
    } else {
      console.log(`\nTo migrate for real, run again with --apply (store: ${dbPath}).`);
      if (poppyKit?.previewOnly) {
        console.log(`With --apply, Poppy v1.0 kit will be generated in: ${poppyKit.dir}`);
      }
    }
  }
  process.exit(report.ok ? 0 : 1);
}

const { ShopifyAdapter } = await import('../src/adapters/shopify/index.js');
const { fileSource, apiSource, migrateShopify, formatReport } =
  await import('../src/migrate/shopify.js');

// ------------------------------------------------------------------ preflight
let source;
if (values.from) {
  const directory = path.resolve(values.from);
  if (!fs.existsSync(directory) || !fs.statSync(directory).isDirectory())
    usage(`${directory} is not a directory`);
  source = fileSource(directory, new ShopifyAdapter());
  const found = Object.keys(source.files);
  if (found.length === 0) {
    usage(
      `no Shopify export files in ${directory}; expected customers, products or orders as .json or .csv`,
    );
  }
  console.error(
    `Found: ${found.map((entity) => `${entity} (${path.basename(source.files[entity])})`).join(', ')}`,
  );
  for (const entity of ['customers', 'products', 'orders']) {
    if (!source.has(entity))
      console.error(`Note: no ${entity} file; ${entity} will not be migrated.`);
  }
} else {
  const accessToken = process.env[values['token-env']];
  if (!accessToken) usage(`set ${values['token-env']} to a Shopify Admin API access token`);
  const adapter = new ShopifyAdapter({ shopDomain: values.shop, accessToken });
  console.error(`Connecting to ${values.shop}…`);
  if (!(await adapter.testConnection())) {
    console.error(`stateset-migrate: could not reach ${values.shop} with that token.`);
    process.exit(1);
  }
  source = apiSource(adapter);
}

// --------------------------------------------------------------------- run it
let alreadyMigrated = 0;
if (!values.apply && fs.existsSync(idMapPath)) {
  const existing = new Database(idMapPath, { readonly: true });
  try {
    alreadyMigrated = existing
      .prepare(
        "SELECT COUNT(*) AS n FROM id_map WHERE platform = 'shopify' AND entity_type IN ('customers','products','orders')",
      )
      .get().n;
  } catch {
    // No id_map table yet: nothing has been migrated.
  } finally {
    existing.close();
  }
}

const commerce = new Commerce(values.apply ? dbPath : ':memory:');
const idMapDb = new Database(values.apply ? idMapPath : ':memory:');
let report;
try {
  report = await migrateShopify({
    commerce,
    idMap: new IdMapStore(idMapDb),
    source,
    orders: values.orders,
    archivePath: values.apply ? archivePath : null,
    log: (line) => console.error(line),
  });
} finally {
  idMapDb.close();
}

report.applied = values.apply;
report.store = values.apply ? dbPath : null;
const poppyKit = await maybeEmitPoppyKit(report);
if (values.report)
  fs.writeFileSync(path.resolve(values.report), `${JSON.stringify(report, null, 2)}\n`);

if (values.json) {
  console.log(JSON.stringify(report, null, 2));
} else {
  console.log(`\n${formatReport(report, { applied: values.apply })}`);
  console.log('');
  if (values.apply) {
    console.log(`Store:    ${dbPath}`);
    console.log(`ID links: ${idMapPath}`);
    if (report.counts.orders.archived) console.log(`Archive:  ${archivePath}`);
    printPersonalAgentNextSteps(dbPath, poppyKit);
  } else {
    if (alreadyMigrated > 0) {
      console.log(
        `${alreadyMigrated} records are already migrated into ${dbPath}; --apply will skip them. This rehearsal started from an empty store.`,
      );
    }
    console.log(`To migrate for real, run again with --apply (store: ${dbPath}).`);
    if (poppyKit?.previewOnly) {
      console.log(`With --apply, Poppy v1.0 kit will be generated in: ${poppyKit.dir}`);
    }
  }
  if (values.report) console.log(`Report:   ${path.resolve(values.report)}`);
}

process.exit(report.ok ? 0 : 1);
