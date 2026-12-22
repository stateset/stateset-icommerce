import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { execFileSync } from 'node:child_process';
import { promptProjectName, promptStoreName, promptInstall } from './prompts.js';
import { copyTemplate } from './copy.js';
import { writeDeployKit } from './deploy-kit.js';
import { print, success, info, error, bold, cyan, dim } from './output.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const TEMPLATES_ROOT = path.resolve(__dirname, '..', 'templates');
const TEMPLATE_DIR = path.join(TEMPLATES_ROOT, 'storefront');
const PKG = JSON.parse(fs.readFileSync(path.resolve(__dirname, '..', 'package.json'), 'utf8'));
const SUPPORTED_PACKAGE_MANAGERS = new Set(['npm', 'pnpm', 'yarn']);
export const SUPPORTED_TEMPLATES = new Set(['storefront', 'b2b-wholesale', 'subscriptions']);

const HELP = `
  ${bold('create-stateset-app')} — Create a StateSet-powered commerce storefront

  ${dim('Usage:')}
    npx create-stateset-app [project-name] [options]
    npm create stateset-app [project-name] [options]

  ${dim('Options:')}
    --template <name> Template: storefront (default), b2b-wholesale, subscriptions
    --no-deploy       Skip Docker Compose, Fly.io, Railway, and encrypted backup scripts
    --skip-install    Skip npm install
    --use-pnpm        Use pnpm instead of npm
    --use-yarn        Use yarn instead of npm
    -y, --yes         Accept defaults and skip interactive prompts
    -h, --help        Show this help
    -v, --version     Show version

  ${dim('Examples:')}
    npx create-stateset-app my-store
    npx create-stateset-app acme-b2b --template b2b-wholesale --yes
    npx create-stateset-app club-app --template subscriptions --yes
    npx create-stateset-app urban-thread --use-pnpm
    npx create-stateset-app --skip-install
`;

function toTitleCase(slug) {
  return slug
    .split(/[-_]/)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(' ');
}

function toPackageName(name) {
  return name
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
}

function generateEnvExample(targetDir, storeName) {
  const content = `# ${storeName} — Environment Configuration
#
# Copy this file to .env.local and fill in your values:
#   cp .env.example .env.local

# Database path (SQLite via @stateset/embedded)
STATESET_DB_PATH=./store.db

# Choose base for USDC, stripe for hosted cards and eligible wallets,
# or routed for a buyer card form backed by Stripe or Square.
STATESET_CHECKOUT_PROVIDER=base
# STRIPE_SECRET_KEY=
# STRIPE_WEBHOOK_SECRET=
# NEXT_PUBLIC_STRIPE_PUBLISHABLE_KEY=
# STATESET_CARD_ACCOUNTS_JSON=[{"account":"square","provider":"square","secretEnv":"SQUARE_ACCESS_TOKEN","publicKey":"sandbox-sq0idp-EXAMPLE","location":"LOCATION","sandbox":true,"currencies":["USD"]}]
# SQUARE_ACCESS_TOKEN=
# For the optional verify:providers sandbox drill:
# STRIPE_TEST_KEY=
# SQUARE_SANDBOX_ACCESS_TOKEN=
# SQUARE_SANDBOX_LOCATION=
# Register /api/checkout/stripe-webhook for checkout.session.completed,
# checkout.session.expired, refund.created, refund.updated and refund.failed.
# For renewal recovery and membership access, enable invoice.payment_failed,
# invoice.paid and customer.subscription.updated, .deleted, .paused and .resumed.
# STATESET_RENEWAL_RECOVERY=true
# STATESET_RECOVERY_SECRET=
# STATESET_RECOVERY_RETRY_DAYS=[1,3,7]
# STATESET_CAMPAIGN_SECRET=
# STATESET_LICENSE_SECRET=
# STATESET_DOWNLOAD_ROOT=
# STATESET_DIGITAL_PRODUCTS_JSON={}
# STATESET_AFFILIATE_DEFAULT_BPS=1000
# STATESET_AFFILIATE_PAYOUT_COUNTRIES=US,CA
# STATESET_SELLER_SIGNUP_COUNTRIES=US,CA
# STATESET_SYNC_BANK_PAYOUTS=true

# Base JSON-RPC URL used only by the server to verify USDC settlement.
STATESET_BASE_RPC_URL=https://mainnet.base.org
STATESET_USDC_CONFIRMATIONS=2

# Operator-owned state tax rates as exact decimal strings. When omitted, the
# demo starter table is used. Set reviewed rates before launch.
# STATESET_TAX_RATES_JSON={"CA":"0.0725","OR":"0"}

# Operator-owned shipping methods with exact amounts. The starter method is
# free standard shipping when this setting is omitted.
# Launch checks require an explicit operator-owned method, including free shipping.
# STATESET_SHIPPING_METHODS_JSON=[{"id":"ground","label":"Ground","amount":"7.50","carrier":"UPS","estimatedDays":"3-5 business days","countries":["US"]}]

# Store wallet address for receiving USDC payments (Base chain)
# Get one at https://www.coinbase.com/wallet
NEXT_PUBLIC_STORE_WALLET_ADDRESS=0x0000000000000000000000000000000000000000

# Anthropic API key (required for AI chat assistant)
# Get one at https://console.anthropic.com
ANTHROPIC_API_KEY=
ANTHROPIC_MODEL=claude-sonnet-4-5

# Base URL for server-side API calls
NEXT_PUBLIC_BASE_URL=http://localhost:3000

# Encrypted SQLite backups (local directory or S3 / Cloudflare R2)
# STATESET_BACKUP_ENCRYPTION_KEY=replace-with-64-hex-or-strong-passphrase
# STATESET_BACKUP_DEST=./backups
# S3_ENDPOINT=https://<account-id>.r2.cloudflarestorage.com
# S3_REGION=auto
# S3_ACCESS_KEY_ID=
# S3_SECRET_ACCESS_KEY=
`;
  fs.writeFileSync(path.join(targetDir, '.env.example'), content, 'utf8');
}

function printNextSteps(projectName, pm) {
  const run = pm === 'yarn' ? 'yarn' : `${pm} run`;
  print('');
  success(`  Created ${bold(projectName)} successfully!`);
  print('');
  print('  Get started:');
  print('');
  print(`    ${cyan(`cd ${projectName}`)}`);
  print(`    ${cyan('cp .env.example .env.local')}`);
  print(`    ${cyan(`${run} seed`)}`);
  print(`    ${cyan(`${run} doctor`)}`);
  print(`    ${cyan(`${run} onboard`)}`);
  print(`    ${cyan(`${run} dev`)}`);
  print('');
  print(`  Then open ${cyan('http://localhost:3000')}`);
  print('');
  print(`  ${dim('Configure your store by editing .env.local')}`);
  print(`  ${dim(`Before launch: ${run} doctor:launch`)}`);
  print(`  ${dim('Learn more: https://docs.stateset.com')}`);
  print('');
}

export async function scaffold({
  projectName,
  storeName,
  targetDir,
  skipInstall,
  pm,
  template = 'storefront',
  includeDeployKit = true,
}) {
  const packageName = toPackageName(projectName);
  if (!SUPPORTED_TEMPLATES.has(template)) {
    throw new Error(
      `Unsupported template "${template}". Choose one of: ${[...SUPPORTED_TEMPLATES].join(', ')}.`,
    );
  }
  if (!skipInstall && !SUPPORTED_PACKAGE_MANAGERS.has(pm)) {
    throw new Error(`Unsupported package manager "${pm}".`);
  }

  // Validate target doesn't exist or is empty
  if (fs.existsSync(targetDir)) {
    const entries = fs.readdirSync(targetDir);
    if (entries.length > 0) {
      throw new Error(`Directory "${projectName}" already exists and is not empty.`);
    }
  }

  const replacements = {
    '{{STORE_NAME}}': storeName,
    '{{PACKAGE_NAME}}': packageName,
  };

  // Copy base storefront template with placeholder replacement
  fs.mkdirSync(targetDir, { recursive: true });
  copyTemplate(TEMPLATE_DIR, targetDir, replacements);

  // Overlay specialized template files when requested
  if (template !== 'storefront') {
    const overlayDir = path.join(TEMPLATES_ROOT, template);
    copyTemplate(overlayDir, targetDir, replacements);
  }

  // Emit production deployment kit (Docker Compose, Fly.io, Railway, encrypted backup CLI)
  if (includeDeployKit) {
    writeDeployKit(targetDir, { packageName, storeName, template });
  }

  // Generate .env.example
  generateEnvExample(targetDir, storeName);

  // Customize package.json name and add backup/template scripts
  const pkgPath = path.join(targetDir, 'package.json');
  const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
  pkg.name = packageName;
  pkg.scripts = pkg.scripts || {};
  if (includeDeployKit) {
    pkg.scripts['backup:create'] = 'node scripts/backup-sqlite.mjs backup';
    pkg.scripts['backup:verify'] = 'node scripts/backup-sqlite.mjs verify';
    pkg.scripts['backup:restore'] = 'node scripts/backup-sqlite.mjs restore';
  }
  if (template === 'b2b-wholesale') {
    pkg.scripts['seed:b2b'] = 'node scripts/seed-b2b.js';
  } else if (template === 'subscriptions') {
    pkg.scripts['seed:subscriptions'] = 'node scripts/seed-subscriptions.js';
  }
  fs.writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + '\n', 'utf8');

  // Install dependencies
  if (!skipInstall) {
    info(`  Installing dependencies with ${pm}...`);
    print('');
    try {
      execFileSync(pm, ['install'], { cwd: targetDir, stdio: 'inherit' });
    } catch (cause) {
      print('');
      error(`  ${pm} install failed. You can run it manually later.`);
      throw new Error(`${pm} install failed`, { cause });
    }
  }
}

export async function main(argv) {
  const { values, positionals } = parseArgs({
    args: argv,
    options: {
      template: { type: 'string', default: 'storefront' },
      'no-deploy': { type: 'boolean', default: false },
      'skip-install': { type: 'boolean', default: false },
      'use-pnpm': { type: 'boolean', default: false },
      'use-yarn': { type: 'boolean', default: false },
      yes: { type: 'boolean', short: 'y', default: false },
      help: { type: 'boolean', short: 'h', default: false },
      version: { type: 'boolean', short: 'v', default: false },
    },
    allowPositionals: true,
  });

  if (values.help) {
    print(HELP);
    return;
  }
  if (values.version) {
    print(PKG.version);
    return;
  }

  print('');
  print(`  ${bold('create-stateset-app')} v${PKG.version}`);
  print('');

  // Get project name
  const rawName = positionals[0] || (values.yes ? 'stateset-store' : await promptProjectName());
  const targetDir = path.resolve(process.cwd(), rawName);
  const projectName = path.basename(targetDir);

  // Get store name
  const defaultStoreName = toTitleCase(projectName);
  const storeName = values.yes ? defaultStoreName : await promptStoreName(defaultStoreName);

  const pm = values['use-pnpm'] ? 'pnpm' : values['use-yarn'] ? 'yarn' : 'npm';
  const skipInstall = values['skip-install'];

  // Check if we should prompt for install
  let shouldInstall = !skipInstall;
  if (shouldInstall && !values.yes) {
    shouldInstall = await promptInstall(pm);
  }

  print('');
  info(`  Creating ${bold(storeName)} in ${dim(targetDir)}`);

  await scaffold({
    projectName,
    storeName,
    targetDir,
    skipInstall: !shouldInstall,
    pm,
    template: values.template,
    includeDeployKit: !values['no-deploy'],
  });

  printNextSteps(projectName, pm);
}
