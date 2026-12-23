#!/usr/bin/env node

/**
 * StateSet iCommerce Server CLI (Rex-style persistent agentic commerce server)
 *
 * Run one always-on commerce server on your machine or VPS, expose it privately
 * over Tailscale HTTPS, attach AI agents via MCP (`/mcp`), and connect your
 * iPhone with StateSet Console Mobile via one-scan QR pairing.
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { parseArgs } from 'node:util';
import { fileURLToPath } from 'node:url';
import chalk from 'chalk';

import { CLI_VERSION } from '../src/config.js';
import { runMain } from '../src/graceful-shutdown.js';
import {
  createIcommerceServer,
  DEFAULT_SERVER_HOST,
  DEFAULT_SERVER_PORT,
} from '../src/server/console-server.js';
import { initStrictKernelFiles, resolveStrictKernelConfig } from '../src/server/kernel-init.js';
import { ServerStateStore } from '../src/server/store.js';
import { ServerHostsRegistry } from '../src/server/hosts.js';
import {
  disableTailscaleServe,
  enableTailscaleServe,
  getTailscaleStatus,
} from '../src/server/tailscale.js';
import {
  LAUNCHD_LABEL,
  generateLaunchdPlist,
  generateSystemdServiceUnit,
  getRuntimePaths,
  isProcessAlive,
  readRuntimeMetadata,
  removeRuntimeMetadata,
  resolveDefaultStateDir,
  restoreHotBackup,
  writeRuntimeMetadata,
} from '../src/server/runtime.js';
import { generatePrincipalToken, normalizeRole } from '../src/server/auth.js';
import { buildPairingDeepLink, renderTerminalQr } from '../src/server/qr.js';
import { importCsvIntoCommerce } from '../src/server/csv-import.js';
import { applyRegionalProfileToStore } from '../src/server/regions.js';
import {
  ProgramResumeReporter,
  attachServerRexStatus,
  stripOsc7577FromEnv,
} from '../src/rex/index.js';

const __filename = fileURLToPath(import.meta.url);

const HELP = `
${chalk.bold(`StateSet iCommerce Server v${CLI_VERSION}`)}
Persistent self-hosted server for agentic commerce (iPhone Console + MCP + Live Events).

${chalk.dim('USAGE:')}
  stateset-server <command> [options]

${chalk.dim('SERVER LIFECYCLE:')}
  ${chalk.yellow('setup')}                      60-second store setup (branding, currency, strict kernel, CSV import, pairing)
  ${chalk.yellow('init')} [--strict]            Initialize strict kernel policy, principal & optional spend caps
  ${chalk.yellow('run')}                        Run the server in the foreground
  ${chalk.yellow('start')}                      Start a persistent background server
  ${chalk.yellow('stop')}                       Stop the running local server
  ${chalk.yellow('status')}                     Show server, store, Tailscale, and client status
  ${chalk.yellow('logs')} [-n 50] [-f]          Show or follow server logs
  ${chalk.yellow('install')}                    Install Linux systemd or macOS launchd user service
  ${chalk.yellow('uninstall')}                  Remove systemd or launchd user service
  ${chalk.yellow('doctor')}                     Run health, SQLite, kernel, MCP, and backup checks
  ${chalk.yellow('policy')} [show|set]          Inspect or configure maintenance mode & spend caps
  ${chalk.yellow('push')} [status|test]         Inspect mobile push relay status or send a test push
  ${chalk.yellow('metrics')} [--prometheus]     Show server & commerce metrics (JSON or Prometheus)
  ${chalk.yellow('backup')} [ls]                Create a hot SQLite snapshot or list backups
  ${chalk.yellow('restore')} <backup-id>        Restore a verified SQLite backup (while stopped)

${chalk.dim('PAIRING & CLIENTS:')}
  ${chalk.yellow('pair')}                       Create a one-time pairing code + QR link for iPhone
  ${chalk.yellow('mcp-config')}                 Mint an AI agent token & print drop-in MCP client JSON
  ${chalk.yellow('clients')} [ls|rotate <id>|revoke <id>] List, rotate token, or revoke paired devices
  ${chalk.yellow('events')} [--recent]          Stream live server events or list recent history
  ${chalk.yellow('audit')} [-n 50]              Show operator audit trail (commerce, clients, approvals, backups)

${chalk.dim('OPERATIONS (SHARED WITH IPHONE):')}
  ${chalk.yellow('chat')} <prompt>              Stream an agent chat turn on the running server
  ${chalk.yellow('approvals')} [ls|approve|deny] Inspect or resolve pending agent approvals
  ${chalk.yellow('store')} [summary|analytics|orders|shipments|carts|invoices|reviews|loyalty|returns|payments|promotions|gift-cards|store-credits|subscriptions|inventory|customers|products|export|ship|create-shipment|deliver-shipment|cancel|cancel-cart|expire-cart|create-invoice|send-invoice|pay-invoice|void-invoice|moderate-review|adjust-points|adjust|create-product|create-customer|create-order|record-payment|refund-payment|create-promo|issue-gift-card|issue-credit|pause-subscription|resume-subscription|cancel-subscription|approve-return|reject-return|complete-return|activate-product|archive-product]
                             Inspect or operate on live commerce store data
  ${chalk.yellow('webhooks')} [ls|add|remove]   Manage verified inbound commerce webhook sources
  ${chalk.yellow('outbound')} [ls|add|test|replay|remove] Manage signed outbound event webhooks (Slack/n8n/3PL)
  ${chalk.yellow('sync')} [status|events|verify|push|pull|conflicts|resolve|replay] Manage multi-store & offline POS VES sync
  ${chalk.yellow('swarm')} [list|run <playbook> [--apply]]              Run governed autonomous back-office swarm playbooks
  ${chalk.yellow('federation')} [verify <trade-id>]                     Verify cross-org B2B ICP/VES SHA-384 federation threads
  ${chalk.yellow('proof')} [cosign|verify-quorum <file.json>] [--sign] [--pubkeys <id=hex,...>] [--threshold <M>] [--out <file.json>] [--verify] Export, cosign, or verify CNSA 2.0 state proof
  ${chalk.yellow('fleet')} [--json]                                     Show unified CNSA 2.0, VES sync, B2B federation & swarm summary
  ${chalk.yellow('playbooks')} [ls|enable|disable|run] Manage scheduled autonomous store ops playbooks
  ${chalk.yellow('storefront')} [show|set]      Inspect or configure the public /shop storefront, currency, tax & shipping
  ${chalk.yellow('pos')} [shifts|current|open|cash-in|cash-out|close|z-report|refund|refunds|labels|pickups|pickup-complete]
                             Manage POS shifts, 80mm Z-reports, refunds, barcode labels & BOPIS pickups
  ${chalk.yellow('locations')} [ls|add|stock|transfer|transfers|receive|cancel]
                             Manage multi-location retail stores, per-location stock & inter-store transfers
  ${chalk.yellow('wholesale')} [tiers|add-tier|quotes|approve|reject|convert]
                             Manage B2B volume price tiers & Net-Terms wholesale quotes/POs (/wholesale)
  ${chalk.yellow('email')} [show|set|test|recover-carts] Configure transactional email & run abandoned cart recovery
  ${chalk.yellow('shipping')} [ls|add|preset|rm] Manage regional shipping zones, presets & exact-decimal rates
  ${chalk.yellow('tax')} [ls|add|preset|rm]     Manage regional country/state tax rules & presets (12 global regions)
  ${chalk.yellow('regions')} [ls|apply <id>]    List or apply 1-command regional launchpad packs (dach, india, japan, latam, sea, mena, africa, china, korea, eu, australia, us)
  ${chalk.yellow('pay-links')} [ls|create|rm]   Manage shareable /pay/:slug checkout & payment links
  ${chalk.yellow('stock-alerts')} [ls]          Inspect customer back-in-stock notification signups
  ${chalk.yellow('import')} <products|customers> <file.csv> Import Shopify or generic CSV (preview-first; pass --apply)

${chalk.dim('REMOTE ACCESS & HOSTS:')}
  ${chalk.yellow('tailscale')} [on|off|status]  Manage Tailscale Serve private HTTPS
  ${chalk.yellow('hosts')} [ls|add|remove|use|check]
                             Manage named remote iCommerce servers

${chalk.dim('COMMON OPTIONS:')}
  -S, --server <label|url>   Target a named host or server URL
  --token <token>            Bearer token for remote server commands
  --state-dir <dir>          Server state directory (default: ~/.local/share/stateset/server)
  --db <path>                Commerce SQLite store path (default: <state-dir>/store.db)
  --host <addr>              Bind address (default: ${DEFAULT_SERVER_HOST})
  --port <n>                 Bind port (default: ${DEFAULT_SERVER_PORT})
  --name <label>             Server display name shown in iPhone app
  --apply                    Enable write mutations on commerce tools
  --strict                   Enforce strict kernel policy (auto-loads files from \`init --strict\`)
  --seed                     Seed demo store data when creating a fresh store
  --demo-global              Launch 12-region interactive public sandbox (seeds catalog + live region switcher)
  --region <id>              Apply regional launchpad pack on boot/setup (us, dach, eu, latam, sea, china, japan, korea, india, mena, africa, australia)
  --profile <name>           MCP tool profile: core, operations, finance, agents, all
  --kernel-policy <path>     Trusted kernel policy JSON for governed MCP writes
  --kernel-principal <path>  Trusted kernel principal JSON
  --kernel-store-id <id>     Logical store ID scope for kernel policy
  --kernel-host-effects <path>  Operator-owned provider and file bindings (env STATESET_KERNEL_HOST_EFFECTS)
  --kernel-approver <path>   Trusted NSR approver JSON for approval-gated commands
  --tenant-id <id>           Tenant ID scope for \`init --strict\` (default: tenant:local)
  --agent-id <id>            Principal agent ID for \`init --strict\` (default: agent:icommerce-operator)
  --delegated-by <id>        Delegating operator ID for \`init --strict\` (default: user:operator)
  --auto-approve-refunds     Disable refund approval gate in generated strict kernel policy
  --force                    Overwrite existing files during \`init --strict\`
  --no-mcp                   Disable the /mcp Streamable HTTP endpoint
  --export-views             Keep live CSV/JSON views synced for Superlogical Rex non-terminal blocks
  --tailscale                Enable Tailscale Serve HTTPS on boot
  --tailscale-auth           Trust Tailscale-User-Login headers over loopback
  --public-url <url>         Explicit HTTPS URL advertised in pairing QR links
  --push-relay-url <url>     Optional stateless push relay URL for approval alerts
  --backup-interval-hours <n> Automatic hot SQLite backup cadence in hours (0 = off)
  --backup-retain <n>        Max hot SQLite snapshots to keep on disk (default: 14)
  --prometheus               Output Prometheus exposition text for \`metrics\`
  --allow-anonymous          Allow unauthenticated requests on loopback (dev only)
  --label <name>             Device label for \`pair\` (default: "iPhone Console")
  --role <role>              Principal role for \`pair\`: admin, operator, viewer, agent
  --ttl <seconds>            Pairing code TTL in seconds (default: 600)
  --session <id>             Filter \`events\` by chat or loop session ID
  --chat <id>                Reuse a specific chat thread ID for \`chat\`
  --reason <text>            Optional note for \`approvals\` or \`store adjust\`
  --tracking <num>           Optional tracking number for \`store ship\` or \`complete-return\`
  --sku <sku>                SKU for \`store create-product\` or \`pay-links create\`
  --price <amount>           Decimal price (e.g. "29.99") for \`store create-product\`
  --qty <n>                  Initial stock quantity for \`store create-product\` or \`pay-links create\`
  --category <name>          Optional storefront category for \`store create-product\`
  --title <text>             Title for \`pay-links create\`
  --slug <slug>              Optional custom URL slug for \`pay-links create\` (/pay/<slug>)
  --max-uses <n>             Optional max checkout uses for \`pay-links create\`
  --email <addr>             Customer email for \`store create-customer\`
  --first <name>             Customer first name for \`store create-customer\`
  --last <name>              Customer last name for \`store create-customer\`
  --phone <num>              Optional customer phone for \`store create-customer\`
  --customer <id>            Customer UUID for \`store create-order\`
  --amount <decimal>         Exact decimal amount for \`record-payment\` or \`refund-payment\`
  --code <coupon>            Optional coupon code for \`store create-promo\`
  --type <kind>              Promo type: percentage_off, fixed_amount_off, free_shipping
  --value <decimal>          Promo value (e.g. "20" for 20% or "15.00" for $15 off)
  --events <patterns>        Comma-separated event patterns for \`outbound add\` (e.g. commerce.*)
  --disposition <type>       Return disposition: restock, damaged, discard, refurbish
  --carrier <name>           Shipment carrier for \`store create-shipment\` (e.g. ups, fedex)
  --address <text>           Shipping address for \`store create-shipment\`
  --maintenance <on|off>     Toggle operator maintenance mode via \`policy set\`
  --max-refund <dec|none>    Max single refund cap via \`policy set\`
  --max-credit <dec|none>    Max store credit cap via \`policy set\`
  --max-gift-card <dec|none> Max gift card cap via \`policy set\`
  --period <window>          Analytics period: today, last7days, last30days, this_month, all_time
  --status <state>           Review moderation status: approved, rejected, flagged, pending
  --auto-task <prompt>       Autonomous agent task triggered by \`webhooks add\`
  --reconcile                Enable governed payment/refund reconciliation on \`webhooks add\`
  --interval <minutes>       Schedule cadence in minutes for \`playbooks enable\`
  --tagline <text>           Storefront tagline for \`storefront set\`
  --currency <code>          ISO-4217 3-letter currency (USD, EUR, GBP, JPY...) for \`storefront set\`
  --locale <tag>             BCP-47 locale (en-US, es-ES, fr-FR, ja-JP...) for \`storefront set\`
  --accent <#RRGGBB>         Brand accent hex color for \`storefront set\`
  --support-email <addr>     Customer support email for \`storefront set\`
  --tax-bps <0..5000>        Tax rate in integer basis points (e.g. 825 = 8.25%) for \`storefront set\`
  --prices-include-tax <on|off> Set tax-inclusive (VAT/GST) vs tax-exclusive pricing posture
  --region <id>              Global regional launchpad pack for \`setup\` (us, latam, sea, china, japan, korea, india, mena, eu, dach, africa, australia)
  --shipping <decimal>       Flat shipping rate (e.g. "5.00") for \`storefront set\`
  --free-shipping <dec|none> Free shipping threshold (e.g. "75.00" or "none") for \`storefront set\`
  --enabled <on|off>         Enable or disable public /shop storefront via \`storefront set\`
  --checkout <on|off>        Enable or disable public checkout via \`storefront set\`
  --payment-mode <mode>      Checkout payment mode: invoice or stripe_checkout
  --theme <preset>           Storefront visual theme: modern, editorial, minimal, bold
  --announcement <text|none> Custom storefront announcement banner text
  --logo <https-url|none>    Optional storefront logo image URL
  --format <auto|shopify|generic> CSV format for \`import\` (default: auto)
  --on-conflict <skip|update> Existing SKU behavior for \`import\` (default: skip)
  --import-products <file>   Shopify or generic products CSV to import during \`setup\`
  --import-customers <file>  Shopify or generic customers CSV to import during \`setup\`
  --no-strict                Skip strict kernel bootstrap during \`setup\`
  --register <id>            POS register ID for \`pos\` commands (default: register-1)
  --opening-float <decimal>  Starting cash drawer float for \`pos open\` (e.g. "200.00")
  --counted-cash <decimal>   Counted drawer cash for \`pos close\` (e.g. "415.50")
  --skus <a,b>               Comma-separated SKUs for \`pos labels\`
  --layout <thermal|a4>      Print layout for \`pos labels\` or \`pos z-report\`
  --recent                   Print recent \`events\` history and exit
  --types <a,b>              Filter \`events\` by comma-separated event types
  --json                     Output machine-readable JSON
  -V, --version              Print version
  -h, --help                 Show this help

${chalk.dim('EXAMPLES:')}
  stateset-server start --tailscale --apply --name "My Store"
  stateset-server pair --label "Dom's iPhone"
  stateset-server events --json
  stateset-server hosts add studio https://studio.tailnet.ts.net --token ss_srv_...
  stateset-server -S studio status
`;

function resolveConnection(values) {
  const registry = new ServerHostsRegistry();
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();

  if (values.server) {
    const resolved = registry.resolveTarget(values.server);
    return {
      url: resolved.url,
      token: values.token || process.env.STATESET_SERVER_TOKEN || resolved.token || null,
      label: resolved.label,
      stateDir,
    };
  }

  const runtime = readRuntimeMetadata(stateDir);
  if (runtime && runtime.url) {
    return {
      url: runtime.url,
      publicUrl: runtime.publicUrl || null,
      token: values.token || process.env.STATESET_SERVER_TOKEN || runtime.adminToken || null,
      label: runtime.serverName || 'local',
      runtime,
      stateDir,
    };
  }

  const state = registry.list();
  if (state.defaultHost) {
    const host = registry.get(state.defaultHost);
    if (host) {
      return {
        url: host.url,
        token: values.token || process.env.STATESET_SERVER_TOKEN || host.token || null,
        label: host.label,
        stateDir,
      };
    }
  }

  return {
    url: `http://${values.host || DEFAULT_SERVER_HOST}:${values.port || DEFAULT_SERVER_PORT}`,
    token: values.token || process.env.STATESET_SERVER_TOKEN || null,
    label: 'local',
    stateDir,
  };
}

async function apiRequest(conn, reqPath, { method = 'GET', body = null } = {}) {
  const headers = { Accept: 'application/json' };
  if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
  if (body !== null) headers['Content-Type'] = 'application/json';

  const res = await fetch(`${conn.url}${reqPath}`, {
    method,
    headers,
    ...(body !== null ? { body: JSON.stringify(body) } : {}),
    signal: AbortSignal.timeout(10_000),
  });
  const text = await res.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = { raw: text };
  }
  if (!res.ok) {
    const msg = data?.error || `HTTP ${res.status}`;
    const err = new Error(msg);
    err.status = res.status;
    throw err;
  }
  return data;
}

function buildStorefrontPatchFromValues(values) {
  const patch = {};
  if (values.name !== undefined) patch.storeName = values.name;
  if (values.tagline !== undefined) patch.tagline = values.tagline;
  if (values.currency !== undefined) patch.currency = values.currency;
  if (values.locale !== undefined) patch.locale = values.locale;
  if (values.accent !== undefined) patch.accentColor = values.accent;
  if (values['support-email'] !== undefined) {
    patch.supportEmail =
      String(values['support-email']).toLowerCase() === 'none' ? null : values['support-email'];
  }
  if (values['payment-mode'] !== undefined) {
    patch.paymentMode = values['payment-mode'];
  }
  if (values.theme !== undefined) {
    patch.theme = values.theme;
  }
  if (values.announcement !== undefined) {
    patch.announcementText =
      String(values.announcement).toLowerCase() === 'none' ? null : values.announcement;
  }
  if (values.logo !== undefined) {
    patch.logoUrl = String(values.logo).toLowerCase() === 'none' ? null : values.logo;
  }
  if (values['tax-bps'] !== undefined) {
    patch.taxRateBps = Number.parseInt(values['tax-bps'], 10);
  }
  if (values['prices-include-tax'] !== undefined) {
    const norm = String(values['prices-include-tax']).trim().toLowerCase();
    if (norm === 'on' || norm === 'true' || norm === '1') patch.pricesIncludeTax = true;
    else if (norm === 'off' || norm === 'false' || norm === '0') patch.pricesIncludeTax = false;
    else throw new Error('--prices-include-tax must be "on" or "off".');
  }
  if (values.shipping !== undefined) patch.shippingFlatRate = values.shipping;
  if (values['free-shipping'] !== undefined) {
    patch.freeShippingThreshold =
      String(values['free-shipping']).toLowerCase() === 'none' ? null : values['free-shipping'];
  }
  if (values.enabled !== undefined) {
    const norm = String(values.enabled).trim().toLowerCase();
    if (norm === 'on' || norm === 'true' || norm === '1') patch.enabled = true;
    else if (norm === 'off' || norm === 'false' || norm === '0') patch.enabled = false;
    else throw new Error('--enabled must be "on" or "off".');
  }
  if (values.checkout !== undefined) {
    const norm = String(values.checkout).trim().toLowerCase();
    if (norm === 'on' || norm === 'true' || norm === '1') patch.checkoutEnabled = true;
    else if (norm === 'off' || norm === 'false' || norm === '0') patch.checkoutEnabled = false;
    else throw new Error('--checkout must be "on" or "off".');
  }
  return patch;
}

async function cmdSetup(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const paths = getRuntimePaths(stateDir);
  fs.mkdirSync(paths.stateDir, { recursive: true, mode: 0o700 });

  const dbPath = values.db ? path.resolve(values.db) : paths.defaultStoreDbPath;
  const host = values.host || DEFAULT_SERVER_HOST;
  const port = values.port ? Number.parseInt(values.port, 10) : DEFAULT_SERVER_PORT;
  const useStrict = !values['no-strict'];
  const allowApply = Boolean(values.apply);

  let kernelResult = null;
  if (useStrict) {
    try {
      kernelResult = initStrictKernelFiles({
        stateDir,
        tenantId: values['tenant-id'] || 'tenant:local',
        storeId: values['kernel-store-id'] || 'store:production',
        agentId: values['agent-id'] || 'agent:icommerce-operator',
        delegatedBy: values['delegated-by'] || 'user:operator',
        requireRefundApproval: !values['auto-approve-refunds'],
        force: Boolean(values.force),
      });
    } catch (err) {
      if (err instanceof Error && /already exist/i.test(err.message)) {
        const existing = resolveStrictKernelConfig({ stateDir, strict: true });
        kernelResult = {
          reused: true,
          policyPath: existing?.policyPath || null,
          principalPath: existing?.principalPath || null,
          storeId: existing?.storeId || 'store:production',
        };
      } else {
        throw err;
      }
    }
  }

  const store = new ServerStateStore({ dbPath: paths.stateDbPath, serverName: values.name });
  let storefront;
  let regionApplied = null;
  let operatorPolicy = null;
  let pairing;
  let meta;
  const imports = {};
  const importProductsFile = values['import-products']
    ? path.resolve(values['import-products'])
    : null;
  const importCustomersFile = values['import-customers']
    ? path.resolve(values['import-customers'])
    : null;
  try {
    meta = store.getServerMeta();
    const sfPatch = buildStorefrontPatchFromValues(values);
    if (values.region) {
      regionApplied = applyRegionalProfileToStore(store, values.region, {
        actor: 'cli:setup',
        storefrontOverrides: sfPatch,
      });
      storefront = regionApplied.storefront;
    } else {
      storefront =
        Object.keys(sfPatch).length > 0
          ? store.updateStorefrontConfig(sfPatch, 'cli:setup')
          : store.getStorefrontConfig();
    }

    const hasCaps =
      values['max-refund'] !== undefined ||
      values['max-credit'] !== undefined ||
      values['max-gift-card'] !== undefined;
    if (hasCaps) {
      const capPatch = {};
      if (values['max-refund'] !== undefined) {
        capPatch.maxSingleRefundAmount =
          String(values['max-refund']).toLowerCase() === 'none' ? null : values['max-refund'];
      }
      if (values['max-credit'] !== undefined) {
        capPatch.maxStoreCreditAmount =
          String(values['max-credit']).toLowerCase() === 'none' ? null : values['max-credit'];
      }
      if (values['max-gift-card'] !== undefined) {
        capPatch.maxGiftCardAmount =
          String(values['max-gift-card']).toLowerCase() === 'none' ? null : values['max-gift-card'];
      }
      operatorPolicy = store.updateOperatorPolicy(capPatch, 'cli:setup');
    }

    const pairingRec = store.createPairingCode({
      label: values.label || 'iPhone Console',
      role: 'admin',
      ttlSeconds: values.ttl ? Number.parseInt(values.ttl, 10) : 1800,
    });
    const baseUrl = (values['public-url'] || `http://${host}:${port}`).replace(/\/$/, '');
    pairing = {
      code: pairingRec.code,
      expiresAt: pairingRec.expiresAt,
      deepLink: buildPairingDeepLink({
        serverUrl: baseUrl,
        code: pairingRec.code,
        serverName: storefront.storeName || meta.serverName,
        serverId: meta.serverId,
      }),
    };

    if (importProductsFile || importCustomersFile || values.seed) {
      const { Commerce } = await import('@stateset/embedded');
      fs.mkdirSync(path.dirname(dbPath), { recursive: true });
      const commerce = new Commerce(dbPath);
      if (values.seed && allowApply) {
        const { seedDemoData } = await import('../seeds/demo.js');
        await seedDemoData(commerce, { quiet: true });
        imports.seededDemo = true;
      } else if (values.seed) {
        imports.seededDemo = false;
        imports.seedNote = 'Pass --apply to seed demo data into store.db during setup.';
      }
      if (importProductsFile) {
        const csvText = fs.readFileSync(importProductsFile, 'utf8');
        imports.products = await importCsvIntoCommerce(commerce, {
          entity: 'products',
          csv: csvText,
          format: values.format || 'auto',
          apply: allowApply,
          onConflict: values['on-conflict'] || 'skip',
          onProductMedia: (sku, media) => store.setProductMedia(sku, media),
          onProductCategory: (sku, category) => store.setProductCategory(sku, category),
        });
      }
      if (importCustomersFile) {
        const csvText = fs.readFileSync(importCustomersFile, 'utf8');
        imports.customers = await importCsvIntoCommerce(commerce, {
          entity: 'customers',
          csv: csvText,
          format: values.format || 'auto',
          apply: allowApply,
          onConflict: values['on-conflict'] || 'skip',
        });
      }
    }
  } finally {
    store.close();
  }

  const baseUrl = (values['public-url'] || `http://${host}:${port}`).replace(/\/$/, '');
  const startCmdParts = ['stateset-server', 'start'];
  if (useStrict) startCmdParts.push('--strict');
  startCmdParts.push('--apply');
  if (values['state-dir']) startCmdParts.push('--state-dir', stateDir);
  if (values.db) startCmdParts.push('--db', dbPath);
  if (values.port) startCmdParts.push('--port', String(port));
  const startCommand = startCmdParts.join(' ');

  const out = {
    success: true,
    applied: allowApply,
    stateDir: paths.stateDir,
    dbPath,
    storefront: {
      ...storefront,
      storeName: storefront.storeName || meta.serverName,
    },
    ...(regionApplied
      ? {
          region: {
            id: regionApplied.region.id,
            name: regionApplied.region.name,
            taxPreset: regionApplied.taxPreset,
            taxRulesCount: regionApplied.taxRulesCount,
            shippingPreset: regionApplied.shippingPreset,
            shippingZonesCount: regionApplied.shippingZonesCount,
            recommendedPaymentRails: regionApplied.region.recommendedPaymentRails,
            complianceNotes: regionApplied.region.complianceNotes,
          },
        }
      : {}),
    kernel: kernelResult,
    operatorPolicy,
    imports,
    pairing,
    endpoints: {
      dashboard: `${baseUrl}/`,
      storefront: `${baseUrl}/shop`,
      pos: `${baseUrl}/pos`,
      storefrontApi: `${baseUrl}/api/storefront/products`,
      agentDiscovery: `${baseUrl}/.well-known/agent-commerce.json`,
      mcp: `${baseUrl}/mcp`,
    },
    startCommand,
  };

  if (values.json) {
    console.log(JSON.stringify(out, null, 2));
    return;
  }

  console.log('');
  console.log(chalk.green.bold('StateSet iCommerce Store Setup Complete'));
  console.log(
    `  ${chalk.dim('Store:')}        ${out.storefront.storeName} (${out.storefront.currency} / ${out.storefront.locale})`,
  );
  console.log(
    `  ${chalk.dim('Tax/Shipping:')} ${(out.storefront.taxRateBps / 100).toFixed(2)}% tax | flat ${out.storefront.shippingFlatRate} ${out.storefront.currency}${out.storefront.freeShippingThreshold ? ` (free over ${out.storefront.freeShippingThreshold})` : ''}`,
  );
  console.log(
    `  ${chalk.dim('Strict Gov:')}   ${kernelResult ? chalk.green(kernelResult.reused ? 'reused existing' : `initialized (${kernelResult.capabilityCount} capabilities)`) : chalk.dim('skipped (--no-strict)')}`,
  );
  if (imports.products) {
    const s = imports.products.summary;
    console.log(
      `  ${chalk.dim('Products CSV:')} ${imports.products.dryRun ? `PREVIEW (${s.wouldCreate} would create — re-run with --apply)` : `imported ${s.created} created, ${s.updated} updated, ${s.skipped} skipped`} [${imports.products.format}]`,
    );
  }
  if (imports.customers) {
    const s = imports.customers.summary;
    console.log(
      `  ${chalk.dim('Customers CSV:')} ${imports.customers.dryRun ? `PREVIEW (${s.wouldCreate} would create — re-run with --apply)` : `imported ${s.created} created, ${s.skipped} skipped`} [${imports.customers.format}]`,
    );
  }
  console.log(`  ${chalk.dim('iPhone Code:')}  ${chalk.yellow.bold(pairing.code)} (30m TTL)`);
  console.log('');
  console.log(chalk.dim('Launch your live global store:'));
  console.log(`  ${chalk.cyan(startCommand)}`);
  console.log('');
  console.log(chalk.dim('Store URLs once running:'));
  console.log(`  Storefront:   ${out.endpoints.storefront}`);
  console.log(`  AI Discovery: ${out.endpoints.agentDiscovery}`);
  console.log(`  Dashboard:    ${out.endpoints.dashboard}`);
  console.log(`  MCP Endpoint: ${out.endpoints.mcp}`);
  console.log('');
}

async function cmdImport(positionals, values) {
  const entity = (positionals[1] || '').toLowerCase();
  const filePath = positionals[2];
  if ((entity !== 'products' && entity !== 'customers') || !filePath) {
    throw new Error(
      'Usage: stateset-server import <products|customers> <file.csv> [--format auto|shopify|generic] [--on-conflict skip|update] [--apply] [--db <path> | --server <url>]',
    );
  }
  const resolvedFile = path.resolve(filePath);
  if (!fs.existsSync(resolvedFile)) {
    throw new Error(`CSV file not found: ${resolvedFile}`);
  }
  const csv = fs.readFileSync(resolvedFile, 'utf8');
  const format = values.format || 'auto';
  const onConflict = values['on-conflict'] || 'skip';
  const apply = Boolean(values.apply);

  let result;
  if (values.db && !values.server) {
    const { Commerce } = await import('@stateset/embedded');
    const dbPath = path.resolve(values.db);
    fs.mkdirSync(path.dirname(dbPath), { recursive: true });
    const commerce = new Commerce(dbPath);
    let mediaStore = null;
    if (entity === 'products' && apply) {
      let stateDbPath = null;
      if (values['state-dir']) {
        const statePaths = getRuntimePaths(path.resolve(values['state-dir']));
        fs.mkdirSync(statePaths.stateDir, { recursive: true, mode: 0o700 });
        stateDbPath = statePaths.stateDbPath;
      } else {
        const siblingStateDb = path.join(path.dirname(dbPath), 'server.db');
        const defaultStateDb = getRuntimePaths(resolveDefaultStateDir()).stateDbPath;
        if (fs.existsSync(siblingStateDb)) stateDbPath = siblingStateDb;
        else if (fs.existsSync(defaultStateDb)) stateDbPath = defaultStateDb;
      }
      if (stateDbPath) {
        mediaStore = new ServerStateStore({ dbPath: stateDbPath });
      }
    }
    try {
      result = await importCsvIntoCommerce(commerce, {
        entity,
        csv,
        format,
        apply,
        onConflict,
        ...(mediaStore
          ? { onProductMedia: (sku, media) => mediaStore.setProductMedia(sku, media) }
          : {}),
      });
    } finally {
      mediaStore?.close();
    }
  } else {
    const conn = resolveConnection(values);
    result = await apiRequest(conn, '/api/commerce/import/csv', {
      method: 'POST',
      body: { entity, csv, format, apply, onConflict },
    });
  }

  if (values.json) {
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  const s = result.summary || {};
  console.log('');
  console.log(
    chalk.bold(
      `  CSV Import (${result.entity}, detected=${result.format}) — ${result.dryRun ? chalk.yellow('PREVIEW') : chalk.green('APPLIED')}`,
    ),
  );
  if (result.dryRun) {
    console.log(
      `  Rows: ${s.totalRows}  Parsed: ${s.parsed}  Would create: ${chalk.green(s.wouldCreate ?? 0)}  Would update: ${s.wouldUpdate ?? 0}  Would skip: ${s.wouldSkip ?? 0}  Errors: ${s.errors ?? 0}`,
    );
    console.log(chalk.dim('  Preview only — re-run with --apply to write to the commerce store.'));
  } else {
    console.log(
      `  Rows: ${s.totalRows}  Parsed: ${s.parsed}  Created: ${chalk.green(s.created ?? 0)}  Updated: ${s.updated ?? 0}  Skipped: ${s.skipped ?? 0}  Errors: ${s.errors ?? 0}`,
    );
  }
  if (Array.isArray(result.errors) && result.errors.length > 0) {
    console.log(
      chalk.red(
        `  First error: row ${result.errors[0].row} (${result.errors[0].field}): ${result.errors[0].message}`,
      ),
    );
  }
  console.log('');
}

async function cmdInit(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const paths = getRuntimePaths(stateDir);
  fs.mkdirSync(paths.stateDir, { recursive: true, mode: 0o700 });

  const kernelResult = initStrictKernelFiles({
    stateDir,
    tenantId: values['tenant-id'] || 'tenant:local',
    storeId: values['kernel-store-id'] || 'store:production',
    agentId: values['agent-id'] || 'agent:icommerce-operator',
    delegatedBy: values['delegated-by'] || 'user:operator',
    requireRefundApproval: !values['auto-approve-refunds'],
    force: Boolean(values.force),
  });

  let operatorPolicy = null;
  const hasCaps =
    values['max-refund'] !== undefined ||
    values['max-credit'] !== undefined ||
    values['max-gift-card'] !== undefined;
  if (hasCaps) {
    const store = new ServerStateStore({ dbPath: paths.stateDbPath, serverName: values.name });
    try {
      const patch = {};
      if (values['max-refund'] !== undefined) {
        patch.maxSingleRefundAmount =
          String(values['max-refund']).toLowerCase() === 'none' ? null : values['max-refund'];
      }
      if (values['max-credit'] !== undefined) {
        patch.maxStoreCreditAmount =
          String(values['max-credit']).toLowerCase() === 'none' ? null : values['max-credit'];
      }
      if (values['max-gift-card'] !== undefined) {
        patch.maxGiftCardAmount =
          String(values['max-gift-card']).toLowerCase() === 'none' ? null : values['max-gift-card'];
      }
      operatorPolicy = store.updateOperatorPolicy(patch, 'cli:init');
    } finally {
      store.close();
    }
  }

  const out = {
    ...kernelResult,
    stateDir: paths.stateDir,
    operatorPolicy,
  };

  if (values.json) {
    console.log(JSON.stringify(out, null, 2));
    return;
  }

  console.log('');
  console.log(chalk.green('Initialized strict kernel governance for StateSet iCommerce Server'));
  console.log(`  ${chalk.dim('Kernel Policy:')}    ${kernelResult.policyPath}`);
  console.log(`  ${chalk.dim('Kernel Principal:')} ${kernelResult.principalPath}`);
  console.log(
    `  ${chalk.dim('Store Scope:')}      ${kernelResult.storeId} (${kernelResult.tenantId})`,
  );
  console.log(
    `  ${chalk.dim('Capabilities:')}     ${kernelResult.capabilityCount} governed commands`,
  );
  console.log(
    `  ${chalk.dim('Refund Approval:')}  ${kernelResult.requireRefundApproval ? 'required' : 'auto-approved'}`,
  );
  if (operatorPolicy) {
    console.log(
      `  ${chalk.dim('Spend Caps:')}       refund=${operatorPolicy.maxSingleRefundAmount ?? 'none'} credit=${operatorPolicy.maxStoreCreditAmount ?? 'none'} giftCard=${operatorPolicy.maxGiftCardAmount ?? 'none'}`,
    );
  }
  console.log('');
  console.log(chalk.dim('Next step:'));
  console.log('  stateset-server start --strict --apply --tailscale');
  console.log('');
}

async function cmdRun(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const paths = getRuntimePaths(stateDir);
  fs.mkdirSync(paths.stateDir, { recursive: true, mode: 0o700 });

  const host = values.host || DEFAULT_SERVER_HOST;
  const port = values.port ? Number.parseInt(values.port, 10) : DEFAULT_SERVER_PORT;
  if (!Number.isInteger(port) || port < 0 || port > 65535) {
    throw new Error(`Invalid port: ${values.port}`);
  }

  const dbPath = values.db || paths.defaultStoreDbPath;
  const isFreshStore = dbPath !== ':memory:' && !fs.existsSync(dbPath);

  // Persist/reuse a local CLI admin token in runtime.json so local CLI commands authenticate cleanly.
  const previousRuntime = readRuntimeMetadata(stateDir);
  const adminToken =
    values.token ||
    process.env.STATESET_SERVER_TOKEN ||
    previousRuntime?.adminToken ||
    generatePrincipalToken();

  let advertisedUrl = values['public-url'] || null;
  let tailscaleInfo = null;

  if (values.tailscale) {
    tailscaleInfo = enableTailscaleServe(port);
    if (!advertisedUrl && tailscaleInfo.httpsUrl) {
      advertisedUrl = tailscaleInfo.httpsUrl;
    }
  }

  const kernel = resolveStrictKernelConfig({
    stateDir,
    policyPath: values['kernel-policy'],
    principalPath: values['kernel-principal'],
    storeId: values['kernel-store-id'],
    approverPath: values['kernel-approver'],
    hostEffectsPath: values['kernel-host-effects'],
    strict: Boolean(values.strict),
  });

  const cnsa2Strict = Boolean(values['cnsa2-strict'] || process.env.STATESET_CNSA2_STRICT === '1');
  if (cnsa2Strict) {
    process.env.STATESET_CNSA2_STRICT = '1';
  }

  const server = await createIcommerceServer({
    host,
    port,
    socketPath: values.socket === 'none' ? null : values.socket || paths.socketPath,
    dbPath,
    stateDbPath: paths.stateDbPath,
    serverName: values.name || null,
    allowApply: Boolean(values.apply),
    cnsa2Strict,
    seedDemo: Boolean(values.seed || (isFreshStore && values.seed)),
    region: values.region || process.env.STATESET_REGION || null,
    demoGlobal: Boolean(values['demo-global']),
    enableMcp: !values['no-mcp'],
    toolProfile: values.profile || 'core',
    kernel,
    toolDomains: values.domains
      ? String(values.domains)
          .split(',')
          .map((d) => d.trim())
          .filter(Boolean)
      : [],
    trustTailscaleHeaders: Boolean(values['tailscale-auth'] || values.tailscale),
    allowAnonymousLoopback: Boolean(values['allow-anonymous']),
    exportRexViews: Boolean(values['export-views']),
    publicUrl: advertisedUrl,
    pushRelayUrl: values['push-relay-url'] || process.env.STATESET_PUSH_RELAY_URL || null,
    backupIntervalMs:
      values['backup-interval-hours'] && Number(values['backup-interval-hours']) > 0
        ? Math.round(Number(values['backup-interval-hours']) * 3600_000)
        : 0,
    backupRetainCount:
      values['backup-retain'] !== undefined ? Number.parseInt(values['backup-retain'], 10) : 14,
    model: values.model || undefined,
    bootstrapPrincipals: [
      {
        name: 'Local Server Admin',
        role: 'admin',
        clientType: 'cli',
        token: adminToken,
      },
    ],
  });

  const info = await server.start();

  const rexTtyEnabled = !values.json && Boolean(process.stderr?.isTTY || process.stdout?.isTTY);
  const rexStatus = attachServerRexStatus({
    server,
    app: 'stateset-server',
    enabled: rexTtyEnabled,
  });
  void rexStatus.syncKernelGovernance();

  const rexResume = new ProgramResumeReporter({ enabled: rexTtyEnabled });
  const resumeArgv = ['stateset-server', 'run'];
  if (dbPath !== ':memory:') resumeArgv.push('--db', path.resolve(dbPath));
  resumeArgv.push('--state-dir', stateDir, '--host', host, '--port', String(port));
  if (values.name) resumeArgv.push('--name', values.name);
  if (values.profile) resumeArgv.push('--profile', values.profile);
  if (values.apply) resumeArgv.push('--apply');
  if (values.strict) resumeArgv.push('--strict');
  if (values.tailscale) resumeArgv.push('--tailscale');
  if (values['tailscale-auth']) resumeArgv.push('--tailscale-auth');
  if (values['no-mcp']) resumeArgv.push('--no-mcp');
  if (values['export-views']) resumeArgv.push('--export-views');
  rexResume.report({ argv: resumeArgv, cwd: process.cwd() });

  writeRuntimeMetadata(stateDir, {
    pid: process.pid,
    url: info.url,
    publicUrl: info.publicUrl,
    socketPath: info.socketPath,
    stateDbPath: paths.stateDbPath,
    dbPath: info.dbPath,
    serverId: info.serverId,
    serverName: info.serverName,
    port: info.port,
    host: info.host,
    allowApply: info.allowApply,
    mcpEnabled: info.mcpEnabled,
    tailscaleEnabled: Boolean(tailscaleInfo?.enabled),
    adminToken,
    startedAt: new Date().toISOString(),
  });

  if (values.json) {
    console.log(JSON.stringify({ ...info, tailscale: tailscaleInfo }, null, 2));
  } else {
    console.log('');
    console.log(chalk.bold(`  StateSet iCommerce Server v${CLI_VERSION}`));
    console.log(`  ${chalk.dim('Server:')}     ${info.serverName} (${info.serverId})`);
    console.log(`  ${chalk.dim('Local URL:')}  ${chalk.cyan(info.url)}`);
    if (info.publicUrl) {
      console.log(`  ${chalk.dim('Tailscale:')}  ${chalk.green(info.publicUrl)}`);
    }
    if (info.mcpEnabled) {
      console.log(`  ${chalk.dim('MCP HTTP:')}   ${info.publicUrl || info.url}/mcp`);
    }
    console.log(`  ${chalk.dim('Events SSE:')} ${info.publicUrl || info.url}/api/events`);
    console.log(`  ${chalk.dim('Store DB:')}   ${info.dbPath}`);
    console.log(
      `  ${chalk.dim('Writes:')}     ${info.allowApply ? chalk.yellow('enabled (--apply)') : 'preview / read-only'}`,
    );
    console.log('');
    console.log(
      chalk.dim('  Connect your iPhone: run `stateset-server pair` in another terminal.'),
    );
    console.log('');
  }

  let closing = false;
  const shutdown = async (signal = null) => {
    if (closing) return;
    closing = true;
    rexStatus.detach();
    rexResume.handleShutdownSignal(signal);
    await server.close();
    const current = readRuntimeMetadata(stateDir);
    if (current?.pid === process.pid) {
      removeRuntimeMetadata(stateDir);
    }
    process.exit(0);
  };

  process.on('SIGINT', () => void shutdown('SIGINT'));
  process.on('SIGTERM', () => void shutdown('SIGTERM'));
  process.on('SIGHUP', () => void shutdown('SIGHUP'));

  // Stay running until signalled.
  await new Promise(() => {});
}

async function cmdStart(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const paths = getRuntimePaths(stateDir);
  fs.mkdirSync(paths.stateDir, { recursive: true, mode: 0o700 });

  const existing = readRuntimeMetadata(stateDir);
  if (existing?.pid && isProcessAlive(existing.pid)) {
    const out = {
      alreadyRunning: true,
      pid: existing.pid,
      url: existing.url,
      publicUrl: existing.publicUrl,
    };
    if (values.json) {
      console.log(JSON.stringify(out, null, 2));
    } else {
      console.log(
        chalk.yellow(`Server is already running (PID ${existing.pid}) at ${existing.url}`),
      );
    }
    return;
  }

  const runArgs = [__filename, 'run', '--state-dir', stateDir];
  if (values.db) runArgs.push('--db', values.db);
  if (values.host) runArgs.push('--host', values.host);
  if (values.port) runArgs.push('--port', values.port);
  if (values.name) runArgs.push('--name', values.name);
  if (values.profile) runArgs.push('--profile', values.profile);
  if (values.domains) runArgs.push('--domains', values.domains);
  if (values['kernel-policy']) runArgs.push('--kernel-policy', values['kernel-policy']);
  if (values['kernel-principal']) runArgs.push('--kernel-principal', values['kernel-principal']);
  if (values['kernel-store-id']) runArgs.push('--kernel-store-id', values['kernel-store-id']);
  if (values['kernel-host-effects'])
    runArgs.push('--kernel-host-effects', values['kernel-host-effects']);
  if (values['kernel-approver']) runArgs.push('--kernel-approver', values['kernel-approver']);
  if (values['public-url']) runArgs.push('--public-url', values['public-url']);
  if (values['push-relay-url']) runArgs.push('--push-relay-url', values['push-relay-url']);
  if (values['backup-interval-hours']) {
    runArgs.push('--backup-interval-hours', values['backup-interval-hours']);
  }
  if (values['backup-retain'] !== undefined) {
    runArgs.push('--backup-retain', values['backup-retain']);
  }
  if (values.apply) runArgs.push('--apply');
  if (values.strict) {
    // Fail fast before spawning a background daemon if strict kernel files are missing.
    resolveStrictKernelConfig({
      stateDir,
      policyPath: values['kernel-policy'],
      principalPath: values['kernel-principal'],
      storeId: values['kernel-store-id'],
      approverPath: values['kernel-approver'],
      hostEffectsPath: values['kernel-host-effects'],
      strict: true,
    });
    runArgs.push('--strict');
  }
  if (values.seed) runArgs.push('--seed');
  if (values['demo-global']) runArgs.push('--demo-global');
  if (values.region) runArgs.push('--region', values.region);
  if (values.tailscale) runArgs.push('--tailscale');
  if (values['tailscale-auth']) runArgs.push('--tailscale-auth');
  if (values['no-mcp']) runArgs.push('--no-mcp');
  if (values['export-views']) runArgs.push('--export-views');
  if (values['allow-anonymous']) runArgs.push('--allow-anonymous');

  const logStartOffset = fs.existsSync(paths.logFile) ? fs.statSync(paths.logFile).size : 0;
  const logFd = fs.openSync(paths.logFile, 'a');
  const child = spawn(process.execPath, runArgs, {
    detached: true,
    env: stripOsc7577FromEnv(process.env),
    stdio: ['ignore', logFd, logFd],
  });
  let childExited = false;
  let childExitCode = null;
  child.once('exit', (code) => {
    childExited = true;
    childExitCode = code;
  });
  child.unref();
  fs.closeSync(logFd);

  // Wait for runtime.json & /health to become ready, fast-failing if the daemon exits early.
  const startupTimeoutMs = 20_000;
  const deadline = Date.now() + startupTimeoutMs;
  let readyRuntime = null;
  while (Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 150));
    const meta = readRuntimeMetadata(stateDir);
    if (meta && meta.pid === child.pid && meta.url) {
      try {
        const res = await fetch(`${meta.url}/health`, { signal: AbortSignal.timeout(1000) });
        if (res.ok) {
          readyRuntime = meta;
          break;
        }
      } catch {
        // Still booting.
      }
    }
    if (childExited || !isProcessAlive(child.pid)) {
      break;
    }
  }

  if (!readyRuntime) {
    let recentLog = '';
    try {
      const content = fs.readFileSync(paths.logFile);
      const slice =
        content.length > logStartOffset
          ? content.subarray(logStartOffset)
          : content.subarray(-2048);
      recentLog = slice.toString('utf8').trim().slice(-2000);
    } catch {
      // Ignore log read errors.
    }
    const prefix = childExited
      ? `Server exited during startup (code ${childExitCode ?? 'unknown'}).`
      : `Server failed to start within ${Math.round(startupTimeoutMs / 1000)}s.`;
    const detail = recentLog ? `\n${recentLog}\n` : ' ';
    throw new Error(`${prefix}${detail}Check logs: ${paths.logFile}`);
  }

  if (values.json) {
    console.log(
      JSON.stringify(
        {
          started: true,
          pid: readyRuntime.pid,
          url: readyRuntime.url,
          publicUrl: readyRuntime.publicUrl,
          serverId: readyRuntime.serverId,
          serverName: readyRuntime.serverName,
          logFile: paths.logFile,
        },
        null,
        2,
      ),
    );
  } else {
    console.log(chalk.green(`StateSet iCommerce Server started (PID ${readyRuntime.pid})`));
    console.log(`  ${chalk.dim('Dashboard:')}  ${chalk.cyan(readyRuntime.url)}`);
    console.log(`  ${chalk.dim('Storefront:')} ${chalk.cyan(`${readyRuntime.url}/shop`)}`);
    if (readyRuntime.publicUrl) {
      console.log(`  ${chalk.dim('Tailscale:')}  ${chalk.green(readyRuntime.publicUrl)}`);
    }
    console.log(`  ${chalk.dim('Logs:')}       ${paths.logFile}`);
    console.log(`  ${chalk.dim('Pair:')}       stateset-server pair`);
  }
}

async function cmdStop(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const runtime = readRuntimeMetadata(stateDir);
  if (!runtime?.pid) {
    if (values.json) console.log(JSON.stringify({ stopped: false, reason: 'not_running' }));
    else console.log('No running local StateSet iCommerce server found.');
    return;
  }

  if (isProcessAlive(runtime.pid)) {
    process.kill(runtime.pid, 'SIGTERM');
    const deadline = Date.now() + 5000;
    while (Date.now() < deadline && isProcessAlive(runtime.pid)) {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  removeRuntimeMetadata(stateDir);

  if (values.json) {
    console.log(JSON.stringify({ stopped: true, pid: runtime.pid }));
  } else {
    console.log(chalk.green(`Stopped StateSet iCommerce Server (PID ${runtime.pid}).`));
  }
}

async function cmdStatus(values) {
  const conn = resolveConnection(values);
  const ts = getTailscaleStatus();
  let health = null;
  let info = null;
  let reachable = false;
  let error = null;

  try {
    health = await apiRequest(conn, '/health');
    info = await apiRequest(conn, '/api/server/info');
    reachable = true;
  } catch (err) {
    error = err instanceof Error ? err.message : String(err);
  }

  const payload = {
    reachable,
    target: conn.url,
    publicUrl: info?.publicUrl || conn.publicUrl || (ts.running ? ts.httpsUrl : null),
    pid: conn.runtime?.pid || null,
    health,
    info,
    tailscale: ts,
    ...(error ? { error } : {}),
  };

  if (values.json) {
    console.log(JSON.stringify(payload, null, 2));
    return;
  }

  if (!reachable) {
    console.log(chalk.red(`Server unreachable at ${conn.url} (${error})`));
    console.log(chalk.dim('Start one with: stateset-server start'));
    process.exitCode = 1;
    return;
  }

  console.log('');
  console.log(chalk.bold(`  ${info?.serverName || 'StateSet iCommerce Server'}`));
  console.log(
    `  ${chalk.dim('Status:')}     ${chalk.green('running')} (v${health?.version || CLI_VERSION})`,
  );
  console.log(`  ${chalk.dim('Server ID:')}  ${info?.serverId}`);
  console.log(`  ${chalk.dim('Local URL:')}  ${conn.url}`);
  if (payload.publicUrl) {
    console.log(`  ${chalk.dim('HTTPS URL:')}  ${chalk.green(payload.publicUrl)}`);
  }
  console.log(`  ${chalk.dim('Dashboard:')}  ${chalk.cyan(`${payload.publicUrl || conn.url}/`)}`);
  console.log(
    `  ${chalk.dim('MCP HTTP:')}   ${health?.capabilities?.mcp ? 'enabled (/mcp)' : 'disabled'}`,
  );
  console.log(
    `  ${chalk.dim('Writes:')}     ${health?.store?.allowApply ? 'enabled' : 'preview / read-only'}`,
  );
  if (info?.clients) {
    console.log(
      `  ${chalk.dim('Clients:')}    ${info.clients.pairedPrincipals} paired, ${info.clients.liveStreams} live stream(s)`,
    );
  }
  console.log(
    `  ${chalk.dim('Tailscale:')}  ${ts.running ? `${chalk.green('connected')} (${ts.httpsUrl || ts.ipv4})` : ts.backendState}`,
  );
  console.log('');
}

async function cmdPair(values) {
  const conn = resolveConnection(values);
  const ts = getTailscaleStatus();
  const preferredUrl =
    values.url ||
    values['public-url'] ||
    conn.publicUrl ||
    (ts.running && ts.httpsUrl ? ts.httpsUrl : null) ||
    conn.url;

  const pairing = await apiRequest(conn, '/api/server/pairings', {
    method: 'POST',
    body: {
      label: values.label || 'iPhone Console',
      role: normalizeRole(values.role, 'admin'),
      ttlSeconds: values.ttl ? Number.parseInt(values.ttl, 10) : 600,
      serverUrl: preferredUrl,
    },
  });

  if (values.json) {
    console.log(JSON.stringify(pairing, null, 2));
    return;
  }

  const qr = await renderTerminalQr(pairing.deepLink);
  console.log('');
  console.log(chalk.bold('  Pair StateSet Console Mobile'));
  console.log(`  ${chalk.dim('Server URL:')}   ${chalk.cyan(pairing.serverUrl)}`);
  console.log(`  ${chalk.dim('Device Label:')} ${pairing.label}`);
  console.log(`  ${chalk.dim('Role:')}         ${pairing.role}`);
  console.log(`  ${chalk.dim('Pairing Code:')} ${chalk.bold.yellow(pairing.code)}`);
  console.log(`  ${chalk.dim('Expires:')}      ${pairing.expiresAt}`);
  console.log(`  ${chalk.dim('Deep Link:')}    ${pairing.deepLink}`);
  if (qr) {
    console.log('');
    console.log(qr);
  }
  console.log(
    chalk.dim(
      '  Scan this QR code on your iPhone, or open StateSet Console → Connect Server and paste the link or pairing code.',
    ),
  );
  console.log('');
}

async function cmdClients(positionals, values) {
  const sub = positionals[1] || 'ls';
  const conn = resolveConnection(values);

  if (sub === 'rotate') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server clients rotate <principal-id>');
    const res = await apiRequest(conn, `/api/server/clients/${encodeURIComponent(id)}/rotate`, {
      method: 'POST',
      body: {},
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(`Rotated token for ${res.principal?.name || id} (old token revoked).`),
      );
      console.log(`  ${chalk.dim('New Token:')} ${chalk.yellow(res.token)}`);
    }
    return;
  }

  if (sub === 'revoke') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server clients revoke <principal-id>');
    const res = await apiRequest(conn, `/api/server/clients/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Revoked client principal ${id}.`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/clients');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }

  console.log('');
  console.log(chalk.bold('  Paired Principals'));
  for (const p of data.principals || []) {
    console.log(
      `    ${chalk.cyan(p.id)}  ${p.name.padEnd(22)}  role=${p.role.padEnd(8)}  type=${p.clientType}  lastSeen=${p.lastSeenAt || 'never'}`,
    );
  }
  console.log('');
  console.log(chalk.bold(`  Live Event Streams (${(data.liveStreams || []).length})`));
  for (const c of data.liveStreams || []) {
    console.log(
      `    ${chalk.green(c.clientId)}  principal=${c.principalId}  since=${c.connectedAt}`,
    );
  }
  console.log('');
}

async function cmdEvents(values) {
  const conn = resolveConnection(values);
  const params = new URLSearchParams();
  if (values.session) params.set('session', values.session);
  if (values.types) params.set('types', values.types);

  if (values.recent) {
    if (values.lines) params.set('limit', String(values.lines));
    const qs = params.toString();
    const data = await apiRequest(conn, `/api/server/events${qs ? `?${qs}` : ''}`);
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    const items = data.events || [];
    if (items.length === 0) {
      console.log('No server events recorded yet.');
      return;
    }
    for (const ev of items) {
      console.log(
        `${chalk.dim(ev.timestamp)} ${chalk.cyan(`#${ev.seq}`)} ${chalk.yellow(ev.type)} ${JSON.stringify(ev.payload)}`,
      );
    }
    return;
  }

  const qs = params.toString();
  const headers = { Accept: 'text/event-stream' };
  if (conn.token) headers.Authorization = `Bearer ${conn.token}`;

  const response = await fetch(`${conn.url}/api/events${qs ? `?${qs}` : ''}`, { headers });
  if (!response.ok || !response.body) {
    throw new Error(`Failed to subscribe to events: HTTP ${response.status}`);
  }

  const decoder = new TextDecoder();
  let buffer = '';
  for await (const chunk of response.body) {
    buffer += decoder.decode(chunk, { stream: true });
    let idx = buffer.indexOf('\n\n');
    while (idx !== -1) {
      const block = buffer.slice(0, idx);
      buffer = buffer.slice(idx + 2);
      idx = buffer.indexOf('\n\n');
      const dataLines = block
        .split('\n')
        .filter((l) => l.startsWith('data:'))
        .map((l) => l.slice(5).trimStart());
      if (dataLines.length === 0) continue;
      const raw = dataLines.join('\n');
      if (values.json) {
        process.stdout.write(`${raw}\n`);
      } else {
        try {
          const ev = JSON.parse(raw);
          console.log(
            `${chalk.dim(ev.timestamp)} ${chalk.cyan(`#${ev.seq}`)} ${chalk.yellow(ev.type)} ${JSON.stringify(ev.payload)}`,
          );
        } catch {
          console.log(raw);
        }
      }
    }
  }
}

async function cmdAudit(values) {
  const conn = resolveConnection(values);
  const limit = values.lines ? Number.parseInt(values.lines, 10) : 50;
  const qs = Number.isFinite(limit) && limit > 0 ? `?limit=${Math.min(limit, 200)}` : '';
  const data = await apiRequest(conn, `/api/server/audit${qs}`);
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  const entries = data.entries || [];
  if (entries.length === 0) {
    console.log('No audit entries recorded yet.');
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Operator Audit Trail (${entries.length})`));
  for (const entry of entries) {
    console.log(
      `    ${chalk.dim(entry.timestamp)} ${chalk.cyan(`#${entry.seq}`)} ${chalk.yellow(entry.type)} ${JSON.stringify(entry.payload)}`,
    );
  }
  console.log('');
}

async function cmdTailscale(positionals, values) {
  const sub = positionals[1] || 'status';
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const runtime = readRuntimeMetadata(stateDir);
  const port = values.port
    ? Number.parseInt(values.port, 10)
    : runtime?.port || DEFAULT_SERVER_PORT;

  if (sub === 'on' || sub === 'serve') {
    const result = enableTailscaleServe(port);
    if (runtime) {
      writeRuntimeMetadata(stateDir, {
        ...runtime,
        publicUrl: result.httpsUrl || runtime.publicUrl,
        tailscaleEnabled: true,
      });
    }
    if (values.json) console.log(JSON.stringify(result, null, 2));
    else {
      console.log(chalk.green('Tailscale Serve enabled.'));
      console.log(
        `  ${chalk.dim('HTTPS URL:')} ${chalk.cyan(result.httpsUrl || '(check tailscale status)')}`,
      );
      console.log(`  ${chalk.dim('Target:')}    ${result.target}`);
    }
    return;
  }

  if (sub === 'off') {
    const result = disableTailscaleServe();
    if (runtime) {
      writeRuntimeMetadata(stateDir, { ...runtime, tailscaleEnabled: false });
    }
    if (values.json) console.log(JSON.stringify(result, null, 2));
    else console.log(chalk.green('Tailscale Serve disabled.'));
    return;
  }

  const status = getTailscaleStatus();
  if (values.json) console.log(JSON.stringify(status, null, 2));
  else {
    console.log(
      `Tailscale: ${status.running ? chalk.green('connected') : chalk.yellow(status.backendState)}`,
    );
    if (status.httpsUrl) console.log(`  MagicDNS HTTPS: ${chalk.cyan(status.httpsUrl)}`);
    if (status.ipv4) console.log(`  Tailnet IPv4:   ${status.ipv4}`);
  }
}

async function cmdHosts(positionals, values) {
  const sub = positionals[1] || 'ls';
  const registry = new ServerHostsRegistry();

  if (sub === 'add') {
    const label = positionals[2];
    const url = positionals[3];
    if (!label || !url) {
      throw new Error('Usage: stateset-server hosts add <label> <url> [--token <token>]');
    }
    const entry = registry.add({ label, url, token: values.token || null });
    if (values.json) console.log(JSON.stringify(entry, null, 2));
    else console.log(chalk.green(`Saved host "${entry.label}" → ${entry.url}`));
    return;
  }

  if (sub === 'remove' || sub === 'rm') {
    const label = positionals[2];
    if (!label) throw new Error('Usage: stateset-server hosts remove <label>');
    const removed = registry.remove(label);
    if (!removed) throw new Error(`Host "${label}" not found.`);
    if (values.json) console.log(JSON.stringify({ removed: true, label }));
    else console.log(chalk.green(`Removed host "${label}".`));
    return;
  }

  if (sub === 'use') {
    const label = positionals[2];
    const target = registry.setDefault(label || null);
    if (values.json) console.log(JSON.stringify({ defaultHost: target?.label || null }));
    else
      console.log(
        target ? chalk.green(`Default host set to "${target.label}".`) : 'Cleared default host.',
      );
    return;
  }

  if (sub === 'check') {
    const { hosts } = registry.list();
    const results = await Promise.all(
      hosts.map(async (host) => {
        const start = Date.now();
        try {
          const res = await fetch(`${host.url}/health`, { signal: AbortSignal.timeout(4000) });
          return {
            label: host.label,
            url: host.url,
            reachable: res.ok,
            status: res.status,
            latencyMs: Date.now() - start,
          };
        } catch (err) {
          return {
            label: host.label,
            url: host.url,
            reachable: false,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      }),
    );
    if (values.json) console.log(JSON.stringify({ results }, null, 2));
    else {
      for (const r of results) {
        console.log(
          `  ${r.reachable ? chalk.green('●') : chalk.red('○')} ${r.label.padEnd(18)} ${r.url} ${r.reachable ? chalk.dim(`${r.latencyMs}ms`) : chalk.red(r.error || `HTTP ${r.status}`)}`,
        );
      }
    }
    return;
  }

  const state = registry.list();
  if (values.json) {
    console.log(
      JSON.stringify(
        {
          defaultHost: state.defaultHost,
          hosts: state.hosts.map(({ token, ...rest }) => ({ ...rest, hasToken: Boolean(token) })),
        },
        null,
        2,
      ),
    );
    return;
  }

  if (state.hosts.length === 0) {
    console.log(
      'No saved hosts. Add one with: stateset-server hosts add studio https://studio.tailnet.ts.net',
    );
    return;
  }
  for (const h of state.hosts) {
    const star = state.defaultHost === h.label ? chalk.green('*') : ' ';
    console.log(
      ` ${star} ${chalk.cyan(h.label.padEnd(18))} ${h.url} ${h.token ? chalk.dim('(token saved)') : ''}`,
    );
  }
}

async function cmdLogs(values) {
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const { logFile } = getRuntimePaths(stateDir);
  if (!fs.existsSync(logFile)) {
    console.log(`No log file found at ${logFile}`);
    return;
  }
  const linesCount = values.lines ? Number.parseInt(values.lines, 10) : 50;
  if (values.follow) {
    const child = spawn('tail', ['-n', String(linesCount), '-f', logFile], { stdio: 'inherit' });
    await new Promise((resolve) => child.on('exit', resolve));
    return;
  }
  const content = fs.readFileSync(logFile, 'utf8').split('\n');
  console.log(content.slice(-linesCount).join('\n'));
}

async function cmdChat(positionals, values) {
  const prompt = positionals.slice(1).join(' ').trim();
  if (!prompt) {
    throw new Error('Usage: stateset-server chat "<prompt>" [--chat <id>] [-S <host>]');
  }
  const conn = resolveConnection(values);
  const headers = {
    Accept: 'text/event-stream',
    'Content-Type': 'application/json',
  };
  if (conn.token) headers.Authorization = `Bearer ${conn.token}`;

  const response = await fetch(`${conn.url}/api/ai/agent-chat`, {
    method: 'POST',
    headers,
    body: JSON.stringify({
      message: prompt,
      ...(values.chat ? { chat_id: values.chat } : {}),
    }),
  });
  if (!response.ok || !response.body) {
    const errText = await response.text().catch(() => '');
    throw new Error(`Chat failed (HTTP ${response.status}): ${errText}`);
  }

  const decoder = new TextDecoder();
  let buffer = '';
  let chatId = values.chat || null;
  let fullText = '';
  const tools = [];

  for await (const chunk of response.body) {
    buffer += decoder.decode(chunk, { stream: true });
    let idx = buffer.indexOf('\n\n');
    while (idx !== -1) {
      const block = buffer.slice(0, idx);
      buffer = buffer.slice(idx + 2);
      idx = buffer.indexOf('\n\n');
      const dataLines = block
        .split('\n')
        .filter((l) => l.startsWith('data:'))
        .map((l) => l.slice(5).trimStart());
      if (dataLines.length === 0) continue;
      let ev;
      try {
        ev = JSON.parse(dataLines.join('\n'));
      } catch {
        continue;
      }
      if (ev.chat_id && !chatId) chatId = ev.chat_id;
      if (ev.type === 'text_delta' && typeof ev.content === 'string') {
        fullText += ev.content;
        if (!values.json) process.stdout.write(ev.content);
      } else if (ev.type === 'tool_call') {
        tools.push(ev.tool_name || ev.tool);
        if (!values.json) process.stderr.write(chalk.dim(`[tool] ${ev.tool_name || ev.tool}\n`));
      } else if (ev.type === 'confirm_required') {
        if (!values.json) {
          process.stderr.write(
            chalk.yellow(
              `\n[approval required] ${ev.hint || ev.tool_name} — approve in iPhone app or via \`stateset-server approvals\`.\n`,
            ),
          );
        }
      } else if (ev.type === 'error') {
        throw new Error(ev.message || 'Agent turn failed');
      }
    }
  }

  if (values.json) {
    console.log(JSON.stringify({ chatId, response: fullText, tools }, null, 2));
  } else {
    process.stdout.write('\n');
    if (chatId) console.error(chalk.dim(`chat_id: ${chatId}`));
  }
}

async function cmdApprovals(positionals, values) {
  const sub = positionals[1] || 'ls';
  const conn = resolveConnection(values);

  if (sub === 'approve' || sub === 'deny' || sub === 'abort' || sub === 'dismiss') {
    const id = positionals[2];
    if (!id)
      throw new Error(`Usage: stateset-server approvals ${sub} <escalation-id> [--reason "..."]`);
    const result = await apiRequest(conn, '/api/ai/loop-escalation', {
      method: 'POST',
      body: {
        escalation_id: id,
        action: sub,
        ...(values.reason ? { resolution: values.reason } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(result, null, 2));
    else
      console.log(
        chalk.green(`Escalation ${id} resolved (${sub}). Loop status: ${result.loop_status}`),
      );
    return;
  }

  const queue = await apiRequest(conn, '/api/ai/escalation-queue?limit=50');
  if (values.json) {
    console.log(JSON.stringify(queue, null, 2));
    return;
  }
  if (!queue.items || queue.items.length === 0) {
    console.log('No pending approvals.');
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Pending Approvals (${queue.total})`));
  for (const item of queue.items) {
    console.log(
      `    ${chalk.yellow(item.id)}  ${item.title}  ${chalk.dim(`loop=${item.loop_id}`)}`,
    );
  }
  console.log('');
}

async function cmdStore(positionals, values) {
  const sub = positionals[1] || 'summary';
  const conn = resolveConnection(values);

  if (sub === 'ship') {
    const orderId = positionals[2];
    if (!orderId) {
      throw new Error('Usage: stateset-server store ship <order-id> [--tracking <number>]');
    }
    const res = await apiRequest(conn, `/api/commerce/orders/${encodeURIComponent(orderId)}/ship`, {
      method: 'POST',
      body: values.tracking ? { trackingNumber: values.tracking } : {},
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Shipped order ${orderId} (status: ${res.order?.status || 'shipped'}).`),
      );
    return;
  }

  if (sub === 'cancel') {
    const orderId = positionals[2];
    if (!orderId) {
      throw new Error('Usage: stateset-server store cancel <order-id>');
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/orders/${encodeURIComponent(orderId)}/cancel`,
      {
        method: 'POST',
        body: {},
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Cancelled order ${orderId} (status: ${res.order?.status || 'cancelled'}).`),
      );
    return;
  }

  if (sub === 'adjust') {
    const sku = positionals[2];
    const delta = Number(positionals[3]);
    if (!sku || !Number.isFinite(delta) || delta === 0) {
      throw new Error(
        'Usage: stateset-server store adjust <sku> <non-zero-delta> [--reason "..."]',
      );
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/inventory/${encodeURIComponent(sku)}/adjust`,
      {
        method: 'POST',
        body: {
          delta,
          ...(values.reason ? { reason: values.reason } : {}),
        },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Adjusted inventory for ${sku} by ${delta > 0 ? `+${delta}` : delta}.`),
      );
    return;
  }

  if (sub === 'approve-return') {
    const returnId = positionals[2];
    if (!returnId) {
      throw new Error('Usage: stateset-server store approve-return <return-id>');
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/returns/${encodeURIComponent(returnId)}/approve`,
      {
        method: 'POST',
        body: {},
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Approved return ${returnId} (status: ${res.return?.status || 'approved'}).`),
      );
    return;
  }

  if (sub === 'reject-return') {
    const returnId = positionals[2];
    if (!returnId) {
      throw new Error('Usage: stateset-server store reject-return <return-id> [--reason "..."]');
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/returns/${encodeURIComponent(returnId)}/reject`,
      {
        method: 'POST',
        body: values.reason ? { reason: values.reason } : {},
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Rejected return ${returnId} (status: ${res.return?.status || 'rejected'}).`),
      );
    return;
  }

  if (sub === 'complete-return') {
    const returnId = positionals[2];
    if (!returnId) {
      throw new Error(
        'Usage: stateset-server store complete-return <return-id> [--tracking <num>] [--disposition restock|damaged|discard|refurbish]',
      );
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/returns/${encodeURIComponent(returnId)}/complete`,
      {
        method: 'POST',
        body: {
          ...(values.tracking ? { trackingNumber: values.tracking } : {}),
          ...(values.disposition ? { disposition: values.disposition } : {}),
        },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Completed return ${returnId} (status: ${res.return?.status || 'completed'}).`),
      );
    return;
  }

  if (sub === 'create-product') {
    if (!values.name || !values.sku || !values.price) {
      throw new Error(
        'Usage: stateset-server store create-product --name "<name>" --sku "<sku>" --price "29.99" [--qty 50]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/products', {
      method: 'POST',
      body: {
        name: values.name,
        sku: values.sku,
        price: values.price,
        initialQuantity: values.qty ? Number.parseInt(values.qty, 10) : 0,
        ...(values.category ? { category: values.category } : {}),
        activate: true,
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(
          `Created product "${res.product?.name}" (id: ${res.product?.id}, status: ${res.product?.status}).`,
        ),
      );
    return;
  }

  if (sub === 'create-customer') {
    if (!values.email || !values.first || !values.last) {
      throw new Error(
        'Usage: stateset-server store create-customer --email "ada@example.com" --first "Ada" --last "Lovelace" [--phone "..."]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/customers', {
      method: 'POST',
      body: {
        email: values.email,
        firstName: values.first,
        lastName: values.last,
        ...(values.phone ? { phone: values.phone } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Created customer ${res.customer?.email || values.email} (id: ${res.customer?.id}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'create-order') {
    if (!values.customer || !values.sku || !values.price) {
      throw new Error(
        'Usage: stateset-server store create-order --customer <id> --sku <sku> --price "29.99" [--qty 1]',
      );
    }
    const qty = values.qty ? Number.parseInt(values.qty, 10) : 1;
    const res = await apiRequest(conn, '/api/commerce/orders', {
      method: 'POST',
      body: {
        customerId: values.customer,
        currency: 'USD',
        items: [
          {
            sku: values.sku,
            name: values.name || values.sku,
            quantity: Number.isFinite(qty) && qty >= 1 ? qty : 1,
            unitPrice: values.price,
          },
        ],
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Created order ${res.order?.orderNumber || res.order?.id} (total: ${res.order?.currency || 'USD'} ${res.order?.totalAmountExact ?? res.order?.totalAmount}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'record-payment') {
    const orderId = positionals[2];
    if (!orderId || !values.amount) {
      throw new Error('Usage: stateset-server store record-payment <order-id> --amount "29.99"');
    }
    const res = await apiRequest(conn, '/api/commerce/payments', {
      method: 'POST',
      body: {
        orderId,
        amount: values.amount,
        capture: true,
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Recorded payment ${res.payment?.id} for order ${orderId} (status: ${res.payment?.status}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'refund-payment') {
    const paymentId = positionals[2];
    if (!paymentId || !values.amount) {
      throw new Error(
        'Usage: stateset-server store refund-payment <payment-id> --amount "10.00" [--reason "..."]',
      );
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/payments/${encodeURIComponent(paymentId)}/refund`,
      {
        method: 'POST',
        body: {
          amount: values.amount,
          ...(values.reason ? { reason: values.reason } : {}),
        },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Refunded ${values.amount} on payment ${paymentId} (refund: ${res.refund?.id}, status: ${res.refund?.status}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'create-promo') {
    if (!values.name) {
      throw new Error(
        'Usage: stateset-server store create-promo --name "Summer 20%" --type percentage_off --value "20" [--code "SUMMER20"]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/promotions', {
      method: 'POST',
      body: {
        name: values.name,
        type: values.type || 'percentage_off',
        ...(values.value ? { value: values.value } : {}),
        ...(values.code ? { couponCode: values.code } : {}),
        activate: true,
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Created promotion "${res.promotion?.name}" (id: ${res.promotion?.id}, status: ${res.promotion?.status}${res.coupon?.code ? `, code: ${res.coupon.code}` : ''}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'issue-gift-card') {
    if (!values.amount) {
      throw new Error(
        'Usage: stateset-server store issue-gift-card --amount "50.00" [--email "ada@example.com"] [--code "GIFT50"]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/gift-cards', {
      method: 'POST',
      body: {
        initialBalance: values.amount,
        currency: 'USD',
        ...(values.email ? { recipientEmail: values.email } : {}),
        ...(values.code ? { code: values.code } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Issued gift card ${res.giftCard?.code || res.giftCard?.id} (balance: ${res.giftCard?.currency || 'USD'} ${res.giftCard?.currentBalance ?? values.amount}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'issue-credit') {
    if (!values.customer || !values.amount) {
      throw new Error(
        'Usage: stateset-server store issue-credit --customer <id> --amount "25.00" [--reason manual|compensation|loyalty]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/store-credits', {
      method: 'POST',
      body: {
        customerId: values.customer,
        amount: values.amount,
        currency: 'USD',
        ...(values.reason ? { reason: values.reason } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Issued store credit ${res.credit?.id} (${res.credit?.currency || 'USD'} ${res.credit?.currentBalance ?? values.amount}) to ${values.customer}.`,
        ),
      );
    }
    return;
  }

  if (
    sub === 'pause-subscription' ||
    sub === 'resume-subscription' ||
    sub === 'cancel-subscription'
  ) {
    const subId = positionals[2];
    const action = sub.replace('-subscription', '');
    if (!subId) {
      throw new Error(`Usage: stateset-server store ${sub} <subscription-id> [--reason "..."]`);
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/subscriptions/${encodeURIComponent(subId)}/${action}`,
      {
        method: 'POST',
        body: {
          ...(values.reason ? { reason: values.reason } : {}),
          ...(action === 'cancel' ? { immediate: true } : {}),
        },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Updated subscription ${subId} (${action} -> ${res.subscription?.status || action}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'export') {
    const exportType = (positionals[2] || 'orders').toLowerCase();
    const headers = { Accept: 'text/csv' };
    if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
    const response = await fetch(
      `${conn.url}/api/commerce/export?type=${encodeURIComponent(exportType)}`,
      { headers },
    );
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`Export failed (HTTP ${response.status}): ${text}`);
    }
    process.stdout.write(text);
    return;
  }

  if (sub === 'accounting-export') {
    const format = (values.format || positionals[2] || 'datev').toLowerCase();
    const params = new URLSearchParams({ format });
    if (values.chart) params.set('chart', values.chart);
    if (values.from) params.set('from', values.from);
    if (values.to) params.set('to', values.to);
    if (values.currency) params.set('currency', values.currency);
    const headers = {};
    if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
    const response = await fetch(
      `${conn.url}/api/commerce/accounting/export?${params.toString()}`,
      { headers },
    );
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`Accounting export failed (HTTP ${response.status}): ${text}`);
    }
    if (values.out) {
      fs.writeFileSync(path.resolve(values.out), text, 'utf8');
      console.log(chalk.green(`Wrote ${format} accounting export to ${path.resolve(values.out)}`));
    } else {
      process.stdout.write(text);
    }
    return;
  }

  if (sub === 'e-invoice') {
    const orderId = positionals[2];
    if (!orderId) {
      throw new Error(
        'Usage: stateset-server store e-invoice <order-id> [--format ubl|xrechnung|fatturapa|cfdi|nfe|india-irn|zatca-phase2] [--out file]',
      );
    }
    const params = new URLSearchParams();
    if (values.format) params.set('format', values.format);
    const headers = {};
    if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
    const qs = params.toString() ? `?${params.toString()}` : '';
    const response = await fetch(
      `${conn.url}/api/commerce/orders/${encodeURIComponent(orderId)}/e-invoice${qs}`,
      { headers },
    );
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`E-Invoice export failed (HTTP ${response.status}): ${text}`);
    }
    if (values.out) {
      fs.writeFileSync(path.resolve(values.out), text, 'utf8');
      console.log(chalk.green(`Wrote e-invoice to ${path.resolve(values.out)}`));
    } else {
      process.stdout.write(text);
    }
    return;
  }

  if (sub === 'activate-product' || sub === 'archive-product') {
    const productId = positionals[2];
    const action = sub === 'activate-product' ? 'activate' : 'archive';
    if (!productId) {
      throw new Error(`Usage: stateset-server store ${sub} <product-id>`);
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/products/${encodeURIComponent(productId)}/${action}`,
      { method: 'POST', body: {} },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `${action === 'activate' ? 'Activated' : 'Archived'} product ${productId} (status: ${res.product?.status || action}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'create-shipment') {
    const orderId = positionals[2];
    if (!orderId) {
      throw new Error(
        'Usage: stateset-server store create-shipment <order-id> [--carrier ups] [--tracking 1Z...] [--name "..."] [--address "..."]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/shipments', {
      method: 'POST',
      body: {
        orderId,
        ...(values.carrier ? { carrier: values.carrier } : {}),
        ...(values.tracking ? { trackingNumber: values.tracking } : {}),
        ...(values.name ? { recipientName: values.name } : {}),
        ...(values.address ? { shippingAddress: values.address } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Created shipment ${res.shipment?.shipmentNumber || res.shipment?.id} for order ${orderId} (status: ${res.shipment?.status}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'deliver-shipment') {
    const shipmentId = positionals[2];
    if (!shipmentId) {
      throw new Error('Usage: stateset-server store deliver-shipment <shipment-id>');
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/shipments/${encodeURIComponent(shipmentId)}/deliver`,
      { method: 'POST', body: {} },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Delivered shipment ${res.shipment?.shipmentNumber || shipmentId} (status: ${res.shipment?.status || 'delivered'}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'analytics') {
    const period = values.period || 'last30days';
    const data = await apiRequest(
      conn,
      `/api/commerce/analytics?period=${encodeURIComponent(period)}`,
    );
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    const s = data.salesSummary || {};
    const inv = data.inventoryHealth || {};
    const ret = data.returnMetrics || {};
    console.log('');
    console.log(chalk.bold(`  Store Analytics (${data.period})`));
    console.log(`  ${chalk.dim('Total Revenue:')}   ${s.totalRevenue ?? '0'}`);
    console.log(`  ${chalk.dim('Orders:')}          ${s.orderCount ?? 0}`);
    console.log(`  ${chalk.dim('Avg Order Value:')} ${s.averageOrderValue ?? '0'}`);
    console.log(`  ${chalk.dim('Items Sold:')}      ${s.itemsSold ?? 0}`);
    console.log(
      `  ${chalk.dim('Return Rate:')}     ${ret.returnRatePercent ?? 0}% (${ret.totalReturns ?? 0} returns)`,
    );
    console.log(
      `  ${chalk.dim('Inventory SKUs:')}  ${inv.totalSkus ?? 0} (${inv.lowStockSkus ?? 0} low, ${inv.outOfStockSkus ?? 0} out)`,
    );
    if (Array.isArray(data.topProducts) && data.topProducts.length > 0) {
      console.log('');
      console.log(chalk.bold('  Top Products'));
      for (const p of data.topProducts) {
        console.log(`    ${chalk.cyan(p.sku || p.name)}  ${p.unitsSold} sold  rev=${p.revenue}`);
      }
    }
    console.log('');
    return;
  }

  if (sub === 'cancel-cart' || sub === 'expire-cart') {
    const cartId = positionals[2];
    const action = sub === 'cancel-cart' ? 'cancel' : 'expire';
    if (!cartId) {
      throw new Error(`Usage: stateset-server store ${sub} <cart-id>`);
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/carts/${encodeURIComponent(cartId)}/${action}`,
      { method: 'POST', body: {} },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `${action === 'cancel' ? 'Cancelled' : 'Expired'} cart ${res.cart?.cartNumber || cartId} (status: ${res.cart?.status || action}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'create-invoice') {
    if (!values.customer || !values.name || !values.price) {
      throw new Error(
        'Usage: stateset-server store create-invoice --customer <id> --name "<description>" --price "120.00" [--qty 1]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/invoices', {
      method: 'POST',
      body: {
        customerId: values.customer,
        currency: 'USD',
        items: [
          {
            description: values.name,
            quantity: values.qty ? String(values.qty) : '1',
            unitPrice: values.price,
          },
        ],
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Created invoice ${res.invoice?.invoiceNumber || res.invoice?.id} (total: ${res.invoice?.currency || 'USD'} ${res.invoice?.totalExact ?? res.invoice?.total}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'send-invoice' || sub === 'void-invoice') {
    const invoiceId = positionals[2];
    const action = sub === 'send-invoice' ? 'send' : 'void';
    if (!invoiceId) {
      throw new Error(`Usage: stateset-server store ${sub} <invoice-id>`);
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/invoices/${encodeURIComponent(invoiceId)}/${action}`,
      { method: 'POST', body: {} },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `${action === 'send' ? 'Sent' : 'Voided'} invoice ${res.invoice?.invoiceNumber || invoiceId} (status: ${res.invoice?.status}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'pay-invoice') {
    const invoiceId = positionals[2];
    if (!invoiceId || !values.amount) {
      throw new Error('Usage: stateset-server store pay-invoice <invoice-id> --amount "120.00"');
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/invoices/${encodeURIComponent(invoiceId)}/record-payment`,
      {
        method: 'POST',
        body: { amount: values.amount, paymentMethod: 'wire' },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Recorded payment on invoice ${res.invoice?.invoiceNumber || invoiceId} (status: ${res.invoice?.status}, balanceDue: ${res.invoice?.balanceDue}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'moderate-review') {
    const reviewId = positionals[2];
    const nextStatus = values.status || positionals[3];
    if (!reviewId || !nextStatus) {
      throw new Error(
        'Usage: stateset-server store moderate-review <review-id> --status approved|rejected|flagged',
      );
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/reviews/${encodeURIComponent(reviewId)}/moderate`,
      { method: 'POST', body: { status: nextStatus } },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Moderated review ${reviewId} -> ${res.review?.status || nextStatus}.`),
      );
    return;
  }

  if (sub === 'adjust-points') {
    const accountId = positionals[2];
    const delta = Math.trunc(Number(positionals[3]));
    if (!accountId || !Number.isFinite(delta) || delta === 0) {
      throw new Error(
        'Usage: stateset-server store adjust-points <loyalty-account-id> <non-zero-delta> [--reason "..."]',
      );
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/loyalty/accounts/${encodeURIComponent(accountId)}/adjust`,
      {
        method: 'POST',
        body: {
          points: delta,
          ...(values.reason ? { reason: values.reason } : {}),
        },
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Adjusted loyalty points for ${accountId} by ${delta > 0 ? `+${delta}` : delta}.`,
        ),
      );
    }
    return;
  }

  const validSubs = new Set([
    'summary',
    'orders',
    'shipments',
    'carts',
    'invoices',
    'reviews',
    'loyalty',
    'returns',
    'payments',
    'promotions',
    'gift-cards',
    'store-credits',
    'subscriptions',
    'inventory',
    'customers',
    'products',
  ]);
  if (!validSubs.has(sub)) {
    throw new Error(
      'Usage: stateset-server store [summary|analytics|orders|shipments|carts|invoices|reviews|loyalty|returns|payments|promotions|gift-cards|store-credits|subscriptions|inventory|customers|products|export|ship|create-shipment|deliver-shipment|cancel|cancel-cart|expire-cart|create-invoice|send-invoice|pay-invoice|void-invoice|moderate-review|adjust-points|adjust|create-product|create-customer|create-order|record-payment|refund-payment|create-promo|issue-gift-card|issue-credit|pause-subscription|resume-subscription|cancel-subscription|approve-return|reject-return|complete-return|activate-product|archive-product]',
    );
  }
  const data = await apiRequest(conn, `/api/commerce/${sub}`);
  if (values.json || sub !== 'summary') {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  ${data.serverName} — Store Summary`));
  console.log(`  ${chalk.dim('Orders:')}          ${data.counts.orders}`);
  console.log(`  ${chalk.dim('Shipments:')}       ${data.counts.shipments ?? 0}`);
  console.log(`  ${chalk.dim('Abandoned Carts:')} ${data.counts.abandonedCarts ?? 0}`);
  console.log(`  ${chalk.dim('Pending Returns:')} ${data.counts.pendingReturns ?? 0}`);
  console.log(`  ${chalk.dim('Payments:')}        ${data.counts.payments ?? 0}`);
  console.log(`  ${chalk.dim('Active Promos:')}   ${data.counts.activePromotions ?? 0}`);
  console.log(`  ${chalk.dim('Customers:')}       ${data.counts.customers}`);
  console.log(`  ${chalk.dim('Products:')}        ${data.counts.products}`);
  console.log(`  ${chalk.dim('Inventory SKUs:')}  ${data.counts.inventoryItems}`);
  console.log(`  ${chalk.dim('Reorder Needed:')}  ${data.counts.reorderNeeded}`);
  if (data.maintenanceMode) {
    console.log(`  ${chalk.red.bold('Maintenance:')}     ACTIVE (writes paused)`);
  }
  console.log(
    `  ${chalk.dim('Write Mode:')}      ${data.allowApply ? chalk.yellow('enabled') : 'preview / read-only'}`,
  );
  if (data.kernelEnabled) {
    console.log(`  ${chalk.dim('Kernel Policy:')}   ${chalk.green('strict governed mode')}`);
  }
  console.log('');
}

async function cmdBackup(positionals, values) {
  const sub = positionals[1] || 'create';
  const conn = resolveConnection(values);

  if (sub === 'ls' || sub === 'list') {
    const data = await apiRequest(conn, '/api/server/backups');
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    const backups = data.backups || [];
    if (backups.length === 0) {
      console.log('No backups created yet. Run `stateset-server backup` to create one.');
      return;
    }
    console.log('');
    console.log(chalk.bold(`  Hot SQLite Backups (${backups.length})`));
    for (const b of backups) {
      const kb = Math.max(1, Math.round((b.totalBytes || 0) / 1024));
      console.log(`    ${chalk.cyan(b.id)}  ${kb} KB  ${chalk.dim(b.createdAt || '')}`);
    }
    console.log('');
    return;
  }

  const res = await apiRequest(conn, '/api/server/backup', { method: 'POST', body: {} });
  if (values.json) {
    console.log(JSON.stringify(res, null, 2));
    return;
  }
  const kb = Math.max(1, Math.round((res.backup?.totalBytes || 0) / 1024));
  console.log(chalk.green(`Created hot SQLite backup ${res.backup?.id} (${kb} KB).`));
}

async function cmdMcpConfig(values) {
  const conn = resolveConnection(values);
  const ts = getTailscaleStatus();
  const preferredUrl =
    values.url ||
    values['public-url'] ||
    conn.publicUrl ||
    (ts.running && ts.httpsUrl ? ts.httpsUrl : null) ||
    conn.url;
  const role = values.role === 'operator' ? 'operator' : 'agent';
  const name = values.label || 'MCP Agent';

  const res = await apiRequest(conn, '/api/server/agent-tokens', {
    method: 'POST',
    body: { name, role, serverUrl: preferredUrl },
  });

  if (values.json) {
    console.log(JSON.stringify(res, null, 2));
    return;
  }

  console.log('');
  console.log(
    chalk.bold(`  Drop-in MCP Config (${res.principal.name}, role=${res.principal.role})`),
  );
  console.log(`  ${chalk.dim('Endpoint:')}     ${chalk.cyan(res.mcpUrl)}`);
  console.log(
    `  ${chalk.dim('Principal ID:')} ${res.principal.id} ${chalk.dim('(revoke anytime via `stateset-server clients revoke`)')}`,
  );
  console.log('');
  console.log(JSON.stringify(res.mcpConfig, null, 2));
  console.log('');
}

async function cmdDoctor(values) {
  const conn = resolveConnection(values);
  const report = await apiRequest(conn, '/api/server/doctor');
  const ts = getTailscaleStatus();
  const full = {
    ...report,
    tailscale: {
      installed: ts.installed,
      running: ts.running,
      httpsUrl: ts.httpsUrl,
      backendState: ts.backendState,
    },
  };
  if (values.json) {
    console.log(JSON.stringify(full, null, 2));
    if (!report.ok) process.exitCode = 1;
    return;
  }
  console.log('');
  console.log(chalk.bold(`  ${report.serverName || 'StateSet iCommerce Server'} — Doctor`));
  for (const check of report.checks || []) {
    const icon =
      check.status === 'pass'
        ? chalk.green('✓')
        : check.status === 'warn'
          ? chalk.yellow('!')
          : chalk.red('✗');
    console.log(`  ${icon} ${check.label.padEnd(28)} ${chalk.dim(check.detail)}`);
  }
  const tsIcon = ts.running ? chalk.green('✓') : chalk.yellow('!');
  console.log(
    `  ${tsIcon} ${'Tailscale HTTPS'.padEnd(28)} ${chalk.dim(ts.running ? ts.httpsUrl || ts.ipv4 : ts.backendState)}`,
  );
  console.log('');
  if (!report.ok) process.exitCode = 1;
}

async function cmdRestore(positionals, values) {
  const backupId = positionals[1];
  if (!backupId) {
    throw new Error('Usage: stateset-server restore <backup-id> [--state-dir <dir>] [--db <path>]');
  }
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const result = restoreHotBackup({
    stateDir,
    backupId,
    dbPath: values.db || null,
  });
  if (values.json) {
    console.log(JSON.stringify(result, null, 2));
    return;
  }
  console.log(chalk.green(`Restored backup ${result.backupId}:`));
  for (const f of result.files) {
    console.log(`  ${chalk.dim(f.name)} → ${f.path}`);
  }
}

async function cmdWebhooks(positionals, values) {
  const sub = positionals[1] || 'ls';
  const conn = resolveConnection(values);

  if (sub === 'add') {
    const source = positionals[2];
    if (!source) {
      throw new Error(
        'Usage: stateset-server webhooks add <source> [--secret <secret>] [--auto-task "<prompt>"] [--reconcile]',
      );
    }
    const created = await apiRequest(conn, '/api/server/webhooks', {
      method: 'POST',
      body: {
        source,
        secret: values.secret || null,
        description: values.label || null,
        autoTask: values['auto-task'] || null,
        reconcile: Boolean(values.reconcile),
      },
    });
    if (values.json) console.log(JSON.stringify(created, null, 2));
    else {
      console.log(chalk.green(`Registered webhook source "${created.webhook.source}"`));
      console.log(
        `  ${chalk.dim('Endpoint:')}  ${conn.publicUrl || conn.url}/api/webhooks/${created.webhook.source}`,
      );
      console.log(`  ${chalk.dim('Secret:')}    ${chalk.yellow(created.webhook.secret)}`);
      if (created.webhook.reconcile) {
        console.log(
          `  ${chalk.dim('Reconcile:')} ${chalk.green('enabled (--apply + spend caps)')}`,
        );
      }
      if (created.webhook.autoTask) {
        console.log(`  ${chalk.dim('Auto-Task:')} ${created.webhook.autoTask}`);
      }
    }
    return;
  }

  if (sub === 'remove' || sub === 'rm') {
    const source = positionals[2];
    if (!source) throw new Error('Usage: stateset-server webhooks remove <source>');
    const res = await apiRequest(conn, `/api/server/webhooks/${encodeURIComponent(source)}`, {
      method: 'DELETE',
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Removed webhook source "${source}".`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/webhooks');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Webhook Sources (${(data.sources || []).length})`));
  for (const s of data.sources || []) {
    const reconcileInfo = s.reconcile ? `  ${chalk.green('reconcile=true')}` : '';
    const autoInfo = s.autoTask ? `  ${chalk.dim(`auto-task="${s.autoTask}"`)}` : '';
    console.log(
      `    ${chalk.cyan(s.source.padEnd(16))} enabled=${s.enabled}${reconcileInfo}${autoInfo}`,
    );
  }
  console.log('');
  console.log(chalk.bold(`  Recent Events (${(data.recentEvents || []).length})`));
  for (const ev of (data.recentEvents || []).slice(0, 10)) {
    const recInfo = ev.reconciliation?.status
      ? `  ${chalk.dim(`[${ev.reconciliation.status}]`)}`
      : '';
    console.log(
      `    ${chalk.dim(ev.received_at)}  ${chalk.yellow(ev.source)}  ${ev.event_type}${recInfo}`,
    );
  }
  console.log('');
}

async function cmdStorefront(positionals, values) {
  const sub = (positionals[1] || 'show').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'set' || sub === 'update') {
    const patch = {};
    if (values.name !== undefined) patch.storeName = values.name;
    if (values.tagline !== undefined) patch.tagline = values.tagline;
    if (values.currency !== undefined) patch.currency = values.currency;
    if (values.locale !== undefined) patch.locale = values.locale;
    if (values.accent !== undefined) patch.accentColor = values.accent;
    if (values['support-email'] !== undefined) {
      patch.supportEmail =
        String(values['support-email']).toLowerCase() === 'none' ? null : values['support-email'];
    }
    if (values['payment-mode'] !== undefined) {
      patch.paymentMode = values['payment-mode'];
    }
    if (values.theme !== undefined) {
      patch.theme = values.theme;
    }
    if (values.announcement !== undefined) {
      patch.announcementText =
        String(values.announcement).toLowerCase() === 'none' ? null : values.announcement;
    }
    if (values.logo !== undefined) {
      patch.logoUrl = String(values.logo).toLowerCase() === 'none' ? null : values.logo;
    }
    if (values['tax-bps'] !== undefined) {
      patch.taxRateBps = Number.parseInt(values['tax-bps'], 10);
    }
    if (values.shipping !== undefined) patch.shippingFlatRate = values.shipping;
    if (values['free-shipping'] !== undefined) {
      patch.freeShippingThreshold =
        String(values['free-shipping']).toLowerCase() === 'none' ? null : values['free-shipping'];
    }
    if (values.enabled !== undefined) {
      const norm = String(values.enabled).trim().toLowerCase();
      if (norm === 'on' || norm === 'true' || norm === '1') patch.enabled = true;
      else if (norm === 'off' || norm === 'false' || norm === '0') patch.enabled = false;
      else throw new Error('--enabled must be on or off.');
    }
    if (values.checkout !== undefined) {
      const norm = String(values.checkout).trim().toLowerCase();
      if (norm === 'on' || norm === 'true' || norm === '1') patch.checkoutEnabled = true;
      else if (norm === 'off' || norm === 'false' || norm === '0') patch.checkoutEnabled = false;
      else throw new Error('--checkout must be on or off.');
    }
    if (Object.keys(patch).length === 0) {
      throw new Error(
        'Provide at least one storefront setting (--name, --currency, --locale, --tax-bps, --shipping, --free-shipping, --tagline, --accent, --support-email, --enabled, --checkout).',
      );
    }
    const res = await apiRequest(conn, '/api/server/storefront', {
      method: 'PUT',
      body: patch,
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      const sf = res.storefront;
      console.log(chalk.green(`Updated public storefront (${sf.storeName})`));
      console.log(`  ${chalk.dim('URL:')}        ${conn.publicUrl || conn.url}/shop`);
      console.log(`  ${chalk.dim('Currency:')}   ${sf.currency} (${sf.locale})`);
      console.log(`  ${chalk.dim('Tax:')}        ${(sf.taxRateBps / 100).toFixed(2)}%`);
      console.log(
        `  ${chalk.dim('Shipping:')}   ${sf.shippingFlatRate} (free over ${sf.freeShippingThreshold ?? 'none'})`,
      );
    }
    return;
  }

  const data = await apiRequest(conn, '/api/server/storefront');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  const sf = data.storefront;
  console.log('');
  console.log(chalk.bold(`  Public Storefront (${sf.storeName})`));
  console.log(`    URL:        ${chalk.cyan(`${conn.publicUrl || conn.url}/shop`)}`);
  console.log(
    `    Discovery:  ${chalk.cyan(`${conn.publicUrl || conn.url}/.well-known/agent-commerce.json`)}`,
  );
  console.log(
    `    Enabled:    ${sf.enabled ? chalk.green('yes') : chalk.red('no')}  (checkout: ${sf.checkoutEnabled && data.allowApply ? chalk.green('live') : chalk.yellow('preview/disabled')})`,
  );
  console.log(`    Currency:   ${sf.currency} (${sf.locale})`);
  console.log(`    Tax Rate:   ${(sf.taxRateBps / 100).toFixed(2)}% (${sf.taxRateBps} bps)`);
  console.log(
    `    Shipping:   ${sf.shippingFlatRate}  (free over: ${sf.freeShippingThreshold ?? 'none'})`,
  );
  console.log(`    Tagline:    ${sf.tagline}`);
  console.log('');
}

async function cmdEmail(positionals, values) {
  const sub = (positionals[1] || 'show').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'set') {
    const patch = {};
    if (values.provider !== undefined) patch.provider = values.provider;
    if (values.from !== undefined) patch.fromEmail = values.from;
    if (values.name !== undefined) patch.fromName = values.name;
    if (values['api-key'] !== undefined) patch.apiKey = values['api-key'];
    if (values.url !== undefined) patch.webhookUrl = values.url;
    if (Object.keys(patch).length === 0) {
      throw new Error(
        'Usage: stateset-server email set --provider <disabled|capture|resend|postmark|webhook> [--from <email>] [--api-key <key>] [--url <webhook-url>]',
      );
    }
    const res = await apiRequest(conn, '/api/server/email', { method: 'PUT', body: patch });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Email provider updated: ${res.email.provider} (${res.email.fromEmail})`),
      );
    return;
  }

  if (sub === 'test') {
    const to = positionals[2] || values.email;
    if (!to) throw new Error('Usage: stateset-server email test <recipient-email>');
    const res = await apiRequest(conn, '/api/server/email/test', { method: 'POST', body: { to } });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Test email sent to ${to} (${res.delivery?.id || 'ok'}).`));
    return;
  }

  if (sub === 'recover-carts') {
    const minAgeMinutes =
      values['min-age'] !== undefined ? Number.parseInt(values['min-age'], 10) : 30;
    const res = await apiRequest(conn, '/api/server/email/recover-carts', {
      method: 'POST',
      body: { apply: Boolean(values.apply), minAgeMinutes },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else if (res.dryRun) {
      console.log(
        chalk.yellow(
          `Cart recovery PREVIEW: ${res.eligibleCount} eligible cart(s). Re-run with --apply to send emails.`,
        ),
      );
    } else {
      console.log(
        chalk.green(
          `Cart recovery sent ${res.sentCount} email(s) (${res.failedCount} failed, ${res.skippedCount} skipped).`,
        ),
      );
    }
    return;
  }

  const data = await apiRequest(conn, '/api/server/email');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    const em = data.email;
    console.log('');
    console.log(chalk.bold(`  Transactional Email (${em.provider})`));
    console.log(`    Configured: ${em.configured ? chalk.green('yes') : chalk.dim('no')}`);
    console.log(`    From:       ${em.fromName} <${em.fromEmail}>`);
    console.log(`    Deliveries: ${(data.recentDeliveries || []).length} recent`);
    console.log('');
  }
}

async function cmdShipping(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'add') {
    const name = values.name || positionals[2];
    const countries = values.countries
      ? String(values.countries)
          .split(',')
          .map((c) => c.trim())
          .filter(Boolean)
      : [];
    if (!name || countries.length === 0) {
      throw new Error(
        'Usage: stateset-server shipping add --name "US Domestic" --countries US --shipping 5.00 [--per-item 1.00] [--free-shipping 75.00]',
      );
    }
    const res = await apiRequest(conn, '/api/server/shipping-zones', {
      method: 'POST',
      body: {
        name,
        countries,
        methods: [
          {
            id: values.method || 'standard',
            name: values.label || 'Standard Shipping',
            flatRate: values.shipping || '0.00',
            perItemRate: values['per-item'] || '0.00',
            freeShippingThreshold: values['free-shipping'] || null,
          },
        ],
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Saved shipping zone "${res.zone.name}" (${res.zone.id}).`));
    return;
  }

  if (sub === 'preset') {
    const preset = positionals[2] || 'global-standard';
    const res = await apiRequest(conn, '/api/server/shipping-zones/preset', {
      method: 'POST',
      body: { preset },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(
        chalk.green(`Applied shipping zone preset "${res.preset}" (${res.count} zones).`),
      );
    return;
  }

  if (sub === 'rm' || sub === 'remove' || sub === 'delete') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server shipping rm <zone-id>');
    const res = await apiRequest(conn, `/api/server/shipping-zones/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Deleted shipping zone ${id}.`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/shipping-zones');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    console.log('');
    console.log(chalk.bold(`  Shipping Zones (${data.total})`));
    for (const z of data.zones || []) {
      console.log(
        `    ${chalk.cyan(z.id)}  ${z.name}  [${z.countries.join(',')}]  (${z.methods.length} method(s))`,
      );
    }
    console.log('');
  }
}

async function cmdTax(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'add') {
    const countryCode = values.country || positionals[2];
    const rateBps = values['tax-bps'] !== undefined ? Number.parseInt(values['tax-bps'], 10) : NaN;
    if (!countryCode || !Number.isInteger(rateBps)) {
      throw new Error(
        'Usage: stateset-server tax add --country US [--region CA] --tax-bps 825 [--label "CA Sales Tax"]',
      );
    }
    const res = await apiRequest(conn, '/api/server/tax-rules', {
      method: 'POST',
      body: {
        countryCode,
        regionCode: values.region || null,
        rateBps,
        label: values.label || undefined,
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Saved tax rule ${res.rule.id}: ${(res.rule.rateBps / 100).toFixed(2)}% (${res.rule.label}).`,
        ),
      );
    }
    return;
  }

  if (sub === 'preset') {
    const preset = positionals[2] || 'us-top-states';
    const res = await apiRequest(conn, '/api/server/tax-rules/preset', {
      method: 'POST',
      body: { preset },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else
      console.log(chalk.green(`Applied tax preset "${res.preset}" (${res.count} regional rules).`));
    return;
  }

  if (sub === 'rm' || sub === 'remove' || sub === 'delete') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server tax rm <rule-id>');
    const res = await apiRequest(conn, `/api/server/tax-rules/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Deleted tax rule ${id}.`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/tax-rules');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    console.log('');
    console.log(chalk.bold(`  Regional Tax Rules (${data.total})`));
    for (const r of data.rules || []) {
      console.log(
        `    ${chalk.cyan(r.id.padEnd(10))}  ${(r.rateBps / 100).toFixed(2)}%  ${r.label}`,
      );
    }
    console.log('');
  }
}

async function cmdRegions(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'apply') {
    const regionId = positionals[2] || values.region;
    if (!regionId) {
      throw new Error(
        'Usage: stateset-server regions apply <us|latam|sea|china|japan|korea|india|mena|eu|dach|africa|australia>',
      );
    }
    const res = await apiRequest(conn, '/api/server/regions/apply', {
      method: 'POST',
      body: { region: regionId },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Applied region "${res.region.name}" (${res.storefront.currency}, ${res.storefront.locale}, ${res.storefront.pricesIncludeTax ? 'tax-inclusive' : 'tax-exclusive'}, ${res.taxRulesCount} tax rules, ${res.shippingZonesCount} shipping zones).`,
        ),
      );
    }
    return;
  }

  const data = await apiRequest(conn, '/api/server/regions');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    console.log('');
    console.log(chalk.bold(`  Global Regional Launchpad Packs (${data.total})`));
    for (const r of data.regions || []) {
      console.log(
        `    ${chalk.cyan(r.id.padEnd(11))}  ${r.currency}  ${r.locale.padEnd(6)}  ${r.pricesIncludeTax ? 'tax-incl' : 'tax-excl'}  ${r.name}`,
      );
    }
    console.log('');
  }
}

async function cmdPayLinks(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'create' || sub === 'add') {
    const title = values.title || values.name || positionals[2];
    const sku = values.sku;
    const quantity = values.qty ? Math.max(1, Number.parseInt(values.qty, 10) || 1) : 1;
    if (!title || !sku) {
      throw new Error(
        'Usage: stateset-server pay-links create --title "Matcha Kit" --sku UJI-30 [--qty 2] [--slug matcha-kit] [--code SAVE10] [--max-uses 50]',
      );
    }
    const items = String(sku)
      .split(',')
      .map((part) => part.trim())
      .filter(Boolean)
      .map((part) => {
        const [itemSku, itemQty] = part.split(':');
        return {
          sku: itemSku.trim(),
          quantity: itemQty ? Math.max(1, Number.parseInt(itemQty, 10) || 1) : quantity,
        };
      });
    const res = await apiRequest(conn, '/api/server/payment-links', {
      method: 'POST',
      body: {
        title,
        slug: values.slug || undefined,
        items,
        couponCode: values.code || undefined,
        maxUses: values['max-uses'] ? Number.parseInt(values['max-uses'], 10) : undefined,
      },
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(chalk.green(`Created payment link "${res.paymentLink.title}"`));
      console.log(`  URL: ${chalk.cyan(res.url)}`);
    }
    return;
  }

  if (sub === 'rm' || sub === 'remove' || sub === 'delete') {
    const idOrSlug = positionals[2];
    if (!idOrSlug) throw new Error('Usage: stateset-server pay-links rm <id-or-slug>');
    const res = await apiRequest(
      conn,
      `/api/server/payment-links/${encodeURIComponent(idOrSlug)}`,
      { method: 'DELETE' },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Deleted payment link ${idOrSlug}.`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/payment-links');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    console.log('');
    console.log(chalk.bold(`  Shareable Payment Links (${data.total})`));
    for (const l of data.paymentLinks || []) {
      console.log(
        `    ${chalk.cyan(`/pay/${l.slug}`.padEnd(24))}  ${l.title}  (${l.viewsCount} views · ${l.usesCount} orders)`,
      );
    }
    console.log('');
  }
}

async function cmdStockAlerts(positionals, values) {
  const conn = resolveConnection(values);
  const data = await apiRequest(conn, '/api/server/stock-alerts');
  if (values.json) console.log(JSON.stringify(data, null, 2));
  else {
    console.log('');
    console.log(
      chalk.bold(`  Back-in-Stock Alerts (${data.waitingCount} waiting / ${data.total} total)`),
    );
    for (const a of data.alerts || []) {
      console.log(`    ${chalk.cyan(a.sku.padEnd(16))}  ${a.status.padEnd(9)}  ${a.email}`);
    }
    console.log('');
  }
}

async function cmdPlaybooks(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'enable') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server playbooks enable <id> [--interval <min>]');
    const body = {};
    if (values.interval !== undefined) {
      body.intervalMinutes = Number.parseInt(values.interval, 10);
    }
    const res = await apiRequest(conn, `/api/server/playbooks/${encodeURIComponent(id)}/enable`, {
      method: 'POST',
      body,
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      console.log(
        chalk.green(
          `Enabled playbook "${res.playbook.name}" (every ${res.playbook.intervalMinutes} min).`,
        ),
      );
    }
    return;
  }

  if (sub === 'disable') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server playbooks disable <id>');
    const res = await apiRequest(conn, `/api/server/playbooks/${encodeURIComponent(id)}/disable`, {
      method: 'POST',
      body: {},
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.yellow(`Disabled playbook "${res.playbook.name}".`));
    return;
  }

  if (sub === 'run') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server playbooks run <id>');
    const res = await apiRequest(conn, `/api/server/playbooks/${encodeURIComponent(id)}/run`, {
      method: 'POST',
      body: {},
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Triggered playbook "${id}" (loop ${res.loopId}).`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/playbooks');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Autonomous Ops Playbooks (${(data.playbooks || []).length})`));
  for (const pb of data.playbooks || []) {
    const state = pb.enabled ? chalk.green('enabled ') : chalk.dim('disabled');
    console.log(
      `    ${chalk.cyan(pb.id.padEnd(26))} ${state}  every ${String(pb.intervalMinutes).padStart(4)}m  ${pb.name}`,
    );
  }
  console.log('');
}

async function cmdMetrics(values) {
  const conn = resolveConnection(values);
  if (values.prometheus) {
    const headers = { Accept: 'text/plain' };
    if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
    const response = await fetch(`${conn.url}/metrics`, { headers });
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`Metrics request failed (HTTP ${response.status}): ${text}`);
    }
    process.stdout.write(text);
    return;
  }

  const data = await apiRequest(conn, '/api/server/metrics');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  ${data.serverName} — Server Metrics`));
  console.log(`  ${chalk.dim('Uptime:')}          ${data.uptimeSec}s`);
  console.log(
    `  ${chalk.dim('Principals:')}      ${data.principals} paired, ${data.liveStreams} live stream(s)`,
  );
  console.log(`  ${chalk.dim('Approvals:')}       ${data.pendingEscalations} pending`);
  console.log(`  ${chalk.dim('Orders:')}          ${data.commerce.orders}`);
  console.log(`  ${chalk.dim('Pending Returns:')} ${data.commerce.pendingReturns}`);
  console.log(`  ${chalk.dim('Payments:')}        ${data.commerce.payments}`);
  console.log(`  ${chalk.dim('Active Promos:')}   ${data.commerce.activePromotions}`);
  console.log(`  ${chalk.dim('Reorder Needed:')}  ${data.commerce.reorderNeeded}`);
  console.log(
    `  ${chalk.dim('Hot Backups:')}     ${data.backups} (retain ${data.backupRetainCount})`,
  );
  console.log('');
}

async function cmdSync(positionals, values) {
  const sub = positionals[1] || 'status';
  const conn = resolveConnection(values);

  if (sub === 'status') {
    const data = await apiRequest(conn, '/api/ops/sync/status');
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    const s = data.sync;
    console.log(chalk.bold(`VES Sync Status (${s.nodeId} / ${s.storeId})`));
    console.log(`  ${chalk.dim('Profile:')}   ${s.securityProfile} (${s.hashAlgorithm})`);
    console.log(`  ${chalk.dim('Hub URL:')}   ${s.hubUrl || '(not configured)'}`);
    console.log(
      `  ${chalk.dim('Outbox:')}    ${s.outbox.total} total (${s.outbox.pending} pending, ${s.outbox.pushed} pushed, ${s.outbox.failed} failed)`,
    );
    console.log(
      `  ${chalk.dim('Inbox:')}     ${s.inbox.total} total (${s.inbox.applied} applied, ${s.inbox.conflicts} conflicts, ${s.inbox.resolved || 0} resolved)`,
    );
    return;
  }

  if (sub === 'events') {
    const limit = values.limit ? Number(values.limit) : 50;
    const statusQuery = values.status ? `&status=${encodeURIComponent(values.status)}` : '';
    const data = await apiRequest(conn, `/api/ops/sync/events?limit=${limit}${statusQuery}`);
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    for (const evt of data.events || []) {
      console.log(
        `#${evt.seq} [${evt.status}] ${evt.event_type} ${evt.aggregate_type}:${evt.aggregate_id} (${evt.hash_algorithm})`,
      );
    }
    return;
  }

  if (sub === 'verify') {
    const data = await apiRequest(conn, '/api/ops/sync/verify', { method: 'POST', body: {} });
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    const v = data.verification;
    console.log(
      v.valid
        ? chalk.green(`Outbox hash chain VALID (${v.entries} entries, ${v.hash_algorithm})`)
        : chalk.red(`Outbox hash chain INVALID (${v.failures.length} failure(s))`),
    );
    return;
  }

  if (sub === 'push') {
    const body = {
      dryRun: !values.apply,
      ...(positionals[2] ? { hubUrl: positionals[2] } : {}),
    };
    const data = await apiRequest(conn, '/api/ops/sync/push', { method: 'POST', body });
    console.log(JSON.stringify(data, null, 2));
    return;
  }

  if (sub === 'pull') {
    const body = {
      ...(positionals[2] ? { hubUrl: positionals[2] } : {}),
    };
    const data = await apiRequest(conn, '/api/ops/sync/pull', { method: 'POST', body });
    console.log(JSON.stringify(data, null, 2));
    return;
  }

  if (sub === 'conflicts') {
    const data = await apiRequest(conn, '/api/ops/sync/conflicts');
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    if (!data.conflicts?.length) {
      console.log(chalk.green('No unresolved VES sync conflicts.'));
      return;
    }
    for (const c of data.conflicts) {
      console.log(
        `${chalk.yellow(c.event_id)} [${c.event_type}] ${c.aggregate_type}:${c.aggregate_id} — ${c.conflict_reason}`,
      );
    }
    return;
  }

  if (sub === 'resolve') {
    const eventId = positionals[2];
    const resolution = positionals[3] || 'keep_local';
    if (!eventId) {
      throw new Error(
        'Usage: stateset-server sync resolve <event-id> [keep_local|accept_remote|dismiss]',
      );
    }
    const data = await apiRequest(conn, '/api/ops/sync/conflicts/resolve', {
      method: 'POST',
      body: { eventId, resolution },
    });
    if (values.json) console.log(JSON.stringify(data, null, 2));
    else console.log(chalk.green(`Resolved conflict ${eventId} -> ${data.newStatus}`));
    return;
  }

  if (sub === 'replay') {
    const data = await apiRequest(conn, '/api/ops/sync/replay', {
      method: 'POST',
      body: { dryRun: !values.apply, limit: values.limit ? Number(values.limit) : 100 },
    });
    console.log(JSON.stringify(data, null, 2));
    return;
  }

  throw new Error(
    `Unknown sync subcommand "${sub}". Expected: status, events, verify, push, pull, conflicts, resolve, replay`,
  );
}

async function cmdSwarm(positionals, values) {
  const sub = positionals[1] || 'list';
  const conn = resolveConnection(values);
  if (sub === 'list') {
    const data = await apiRequest(conn, '/api/ops/swarm/playbooks');
    if (values.json) console.log(JSON.stringify(data, null, 2));
    else console.log(`Available swarm playbooks: ${(data.playbooks || []).join(', ')}`);
    return;
  }
  if (sub === 'run') {
    const playbook = positionals[2];
    if (!playbook) {
      throw new Error('Usage: stateset-server swarm run <playbook> [--apply]');
    }
    const data = await apiRequest(conn, '/api/ops/swarm/run', {
      method: 'POST',
      body: { playbook, apply: Boolean(values.apply), dryRun: !values.apply },
    });
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  throw new Error(`Unknown swarm subcommand "${sub}". Expected: list, run`);
}

async function cmdFederation(positionals, values) {
  const sub = positionals[1] || 'verify';
  const conn = resolveConnection(values);
  if (sub === 'verify') {
    const tradeId = positionals[2];
    if (!tradeId) {
      throw new Error('Usage: stateset-server federation verify <trade-id>');
    }
    const data = await apiRequest(
      conn,
      `/api/ops/federation/verify?tradeId=${encodeURIComponent(tradeId)}`,
    );
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  throw new Error(`Unknown federation subcommand "${sub}". Expected: verify`);
}

async function cmdProof(positionals, values) {
  const conn = resolveConnection(values);
  const sub = (positionals[1] || '').toLowerCase();
  if (sub === 'cosign') {
    const filePath = positionals[2];
    if (!filePath) {
      throw new Error(
        'Usage: stateset-server proof cosign <proof-or-quorum.json> [--threshold <M>] [--out <file.json>]',
      );
    }
    const raw = JSON.parse(fs.readFileSync(path.resolve(filePath), 'utf8'));
    const threshold = values.threshold ? Number.parseInt(values.threshold, 10) : undefined;
    const body = raw.quorum_state_proof
      ? { quorum_state_proof: raw.quorum_state_proof, ...(threshold ? { threshold } : {}) }
      : raw.signatures
        ? { quorum_state_proof: raw, ...(threshold ? { threshold } : {}) }
        : {
            proof: raw.signed_state_proof?.proof || raw.proof || raw,
            ...(threshold ? { threshold } : {}),
          };
    const result = await apiRequest(conn, '/api/ops/state-proof/cosign', {
      method: 'POST',
      body,
    });
    if (values.out) {
      fs.writeFileSync(path.resolve(values.out), `${JSON.stringify(result, null, 2)}\n`, 'utf8');
    }
    if (values.json || !values.out) {
      console.log(JSON.stringify(result, null, 2));
    } else {
      console.log(
        chalk.green(
          `PASS: Cosigned state proof as ${result.signer_id} (${result.quorum_state_proof.signatures.length}/${result.quorum_state_proof.threshold} signatures) -> ${values.out}`,
        ),
      );
    }
    return;
  }
  if (sub === 'verify-quorum') {
    const filePath = positionals[2];
    if (!filePath || !values.pubkeys) {
      throw new Error(
        'Usage: stateset-server proof verify-quorum <quorum.json> --pubkeys <id=hex,id=hex> [--threshold <M>]',
      );
    }
    const raw = JSON.parse(fs.readFileSync(path.resolve(filePath), 'utf8'));
    const quorum = raw.quorum_state_proof || raw;
    const trustedKeys = {};
    for (const pair of String(values.pubkeys)
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)) {
      const eq = pair.indexOf('=');
      if (eq <= 0) throw new Error(`Invalid --pubkeys entry "${pair}" (expected id=hex)`);
      trustedKeys[pair.slice(0, eq).trim()] = pair.slice(eq + 1).trim();
    }
    const requiredThreshold = values.threshold
      ? Number.parseInt(values.threshold, 10)
      : Number(quorum.threshold || 2);
    const { verifyQuorumStateProofOffline } = await import('./stateset-verify.js');
    const result = verifyQuorumStateProofOffline(quorum, trustedKeys, requiredThreshold);
    if (values.json) {
      console.log(JSON.stringify(result, null, 2));
    } else if (result.valid) {
      console.log(
        chalk.green(
          `PASS: Verified M-of-N quorum state proof (${result.valid_signers.length}/${requiredThreshold} signers: ${result.valid_signers.join(', ')}, root=${result.actual_root})`,
        ),
      );
    } else {
      throw new Error(`Quorum state proof verification failed: ${result.errors.join('; ')}`);
    }
    if (!result.valid) process.exit(1);
    return;
  }
  const endpoint = values.sign ? '/api/ops/state-proof?sign=true' : '/api/ops/state-proof';
  const payload = await apiRequest(conn, endpoint);
  if (values.out) {
    fs.writeFileSync(path.resolve(values.out), `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
  }
  if (values.verify) {
    const { verifyStateProofOffline, verifySignedStateProofOffline } =
      await import('./stateset-verify.js');
    const check = values.sign
      ? verifySignedStateProofOffline(payload.signed_state_proof, payload.public_key_hex)
      : verifyStateProofOffline(payload);
    if (!check.valid) {
      throw new Error(`State proof verification failed: ${check.errors.join('; ')}`);
    }
    if (values.json) {
      console.log(JSON.stringify({ proof: payload, verification: check }, null, 2));
    } else if (values.sign) {
      console.log(
        chalk.green(
          `PASS: Verified Ed25519 signed state proof (signer=${check.signer_id}, root=${check.actual_root})`,
        ),
      );
    } else {
      console.log(
        chalk.green(
          `PASS: Verified state proof (${payload.leaves.length} leaves, root=${check.actual_root})`,
        ),
      );
    }
    return;
  }
  console.log(JSON.stringify(payload, null, 2));
}

async function cmdFleet(values) {
  const conn = resolveConnection(values);
  const summary = await apiRequest(conn, '/api/ops/fleet/summary');
  if (values.json) {
    console.log(JSON.stringify(summary, null, 2));
    return;
  }
  console.log(chalk.bold(`StateSet iCommerce Fleet Summary — ${summary.server?.name || 'local'}`));
  console.log(`  Version:         ${summary.server?.version || 'unknown'}`);
  console.log(`  Write Mode:      ${summary.write_mode}`);
  console.log(
    `  CNSA 2.0 Suite:  ${summary.cnsa2?.hash_algorithm || 'sha384-jcs-v1'} (${summary.cnsa2?.state_proof_endpoint || '/api/ops/state-proof'})`,
  );
  console.log(`  VES Sync:        ${summary.ves_sync?.configured ? 'configured' : 'local-only'}`);
  console.log(
    `  B2B Federation:  ${summary.b2b_federation?.configured ? `${summary.b2b_federation.org_id} (${summary.b2b_federation.security_profile})` : 'unconfigured'}`,
  );
  console.log(
    `  Swarm Playbooks: ${(summary.autonomous_swarm?.playbooks || []).join(', ') || 'none'}`,
  );
}

async function cmdOutbound(positionals, values) {
  const sub = positionals[1] || 'ls';
  const conn = resolveConnection(values);

  if (sub === 'add') {
    const name = positionals[2];
    const url = positionals[3];
    if (!name || !url) {
      throw new Error(
        'Usage: stateset-server outbound add <name> <https-url> [--events commerce.*,escalation.*] [--secret <sec>]',
      );
    }
    const events = values.events
      ? String(values.events)
          .split(',')
          .map((e) => e.trim())
          .filter(Boolean)
      : ['commerce.*', 'escalation.*'];
    const created = await apiRequest(conn, '/api/server/outbound-webhooks', {
      method: 'POST',
      body: {
        name,
        url,
        events,
        ...(values.secret ? { secret: values.secret } : {}),
      },
    });
    if (values.json) console.log(JSON.stringify(created, null, 2));
    else {
      console.log(
        chalk.green(
          `Registered outbound webhook "${created.webhook.name}" (${created.webhook.id})`,
        ),
      );
      console.log(`  ${chalk.dim('URL:')}    ${created.webhook.url}`);
      console.log(`  ${chalk.dim('Events:')} ${created.webhook.events.join(', ')}`);
      console.log(`  ${chalk.dim('Secret:')} ${chalk.yellow(created.webhook.secret)}`);
    }
    return;
  }

  if (sub === 'test') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server outbound test <webhook-id>');
    const res = await apiRequest(
      conn,
      `/api/server/outbound-webhooks/${encodeURIComponent(id)}/test`,
      {
        method: 'POST',
        body: {},
      },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      const d = res.delivery;
      console.log(
        d?.ok
          ? chalk.green(`Delivered test ping (${d.statusCode}) in ${d.durationMs}ms.`)
          : chalk.red(`Test ping failed (${d?.error || `HTTP ${d?.statusCode}`}).`),
      );
    }
    return;
  }

  if (sub === 'replay') {
    const deliveryId = positionals[2];
    if (!deliveryId) throw new Error('Usage: stateset-server outbound replay <delivery-id>');
    const res = await apiRequest(
      conn,
      `/api/server/outbound-webhooks/deliveries/${encodeURIComponent(deliveryId)}/replay`,
      { method: 'POST', body: {} },
    );
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else {
      const d = res.delivery;
      console.log(
        d?.ok
          ? chalk.green(
              `Replayed delivery ${deliveryId} -> HTTP ${d.statusCode} in ${d.durationMs}ms.`,
            )
          : chalk.red(`Replay failed (${d?.error || `HTTP ${d?.statusCode}`}).`),
      );
    }
    return;
  }

  if (sub === 'remove' || sub === 'rm') {
    const id = positionals[2];
    if (!id) throw new Error('Usage: stateset-server outbound remove <webhook-id>');
    const res = await apiRequest(conn, `/api/server/outbound-webhooks/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });
    if (values.json) console.log(JSON.stringify(res, null, 2));
    else console.log(chalk.green(`Removed outbound webhook ${id}.`));
    return;
  }

  const data = await apiRequest(conn, '/api/server/outbound-webhooks');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Outbound Webhooks (${(data.webhooks || []).length})`));
  for (const w of data.webhooks || []) {
    console.log(
      `    ${chalk.cyan(w.id)}  ${w.name.padEnd(18)} ${w.url}  ${chalk.dim(w.events.join(','))}`,
    );
  }
  console.log('');
}

async function cmdInstall(values, uninstall = false) {
  const platform = os.platform();
  const stateDir = values['state-dir']
    ? path.resolve(values['state-dir'])
    : resolveDefaultStateDir();
  const paths = getRuntimePaths(stateDir);
  const serviceOptions = {
    serverBinPath: __filename,
    stateDir,
    dbPath: values.db || paths.defaultStoreDbPath,
    port: values.port ? Number.parseInt(values.port, 10) : DEFAULT_SERVER_PORT,
    host: values.host || DEFAULT_SERVER_HOST,
    serverName: values.name || null,
    allowApply: Boolean(values.apply),
    strict: Boolean(values.strict),
    tailscale: Boolean(values.tailscale),
    tailscaleAuth: Boolean(values['tailscale-auth'] || values.tailscale),
    kernelPolicy: values['kernel-policy'] ? path.resolve(values['kernel-policy']) : null,
    kernelPrincipal: values['kernel-principal'] ? path.resolve(values['kernel-principal']) : null,
    kernelStoreId: values['kernel-store-id'] || null,
    kernelHostEffects: values['kernel-host-effects']
      ? path.resolve(values['kernel-host-effects'])
      : null,
    kernelApprover: values['kernel-approver'] ? path.resolve(values['kernel-approver']) : null,
    backupIntervalHours: values['backup-interval-hours']
      ? Number(values['backup-interval-hours'])
      : null,
    backupRetain:
      values['backup-retain'] !== undefined ? Number.parseInt(values['backup-retain'], 10) : null,
    logFile: paths.logFile,
  };

  if (!uninstall && values.strict) {
    resolveStrictKernelConfig({
      stateDir,
      policyPath: values['kernel-policy'],
      principalPath: values['kernel-principal'],
      storeId: values['kernel-store-id'],
      approverPath: values['kernel-approver'],
      hostEffectsPath: values['kernel-host-effects'],
      strict: true,
    });
  }

  if (platform === 'darwin') {
    const agentsDir = path.join(os.homedir(), 'Library', 'LaunchAgents');
    const plistPath = path.join(agentsDir, `${LAUNCHD_LABEL}.plist`);
    if (uninstall) {
      try {
        execFileSync('launchctl', ['unload', '-w', plistPath], { stdio: 'inherit' });
      } catch {
        // Ignore if not loaded.
      }
      if (fs.existsSync(plistPath)) fs.unlinkSync(plistPath);
      console.log(chalk.green(`Uninstalled ${plistPath}`));
      return;
    }
    fs.mkdirSync(agentsDir, { recursive: true });
    fs.mkdirSync(stateDir, { recursive: true, mode: 0o700 });
    fs.writeFileSync(plistPath, generateLaunchdPlist(serviceOptions), 'utf8');
    execFileSync('launchctl', ['load', '-w', plistPath], { stdio: 'inherit' });
    console.log(chalk.green(`Installed and started ${plistPath}`));
    return;
  }

  if (platform !== 'linux') {
    throw new Error('`stateset-server install` supports Linux (systemd) and macOS (launchd).');
  }
  const serviceDir = path.join(os.homedir(), '.config', 'systemd', 'user');
  const servicePath = path.join(serviceDir, 'stateset-server.service');

  if (uninstall) {
    try {
      execFileSync('systemctl', ['--user', 'disable', '--now', 'stateset-server.service'], {
        stdio: 'inherit',
      });
    } catch {
      // Ignore if not running.
    }
    if (fs.existsSync(servicePath)) fs.unlinkSync(servicePath);
    try {
      execFileSync('systemctl', ['--user', 'daemon-reload'], { stdio: 'inherit' });
    } catch {
      // Ignore.
    }
    console.log(chalk.green('Uninstalled stateset-server.service'));
    return;
  }

  fs.mkdirSync(serviceDir, { recursive: true });
  fs.writeFileSync(servicePath, generateSystemdServiceUnit(serviceOptions), 'utf8');
  execFileSync('systemctl', ['--user', 'daemon-reload'], { stdio: 'inherit' });
  execFileSync('systemctl', ['--user', 'enable', '--now', 'stateset-server.service'], {
    stdio: 'inherit',
  });
  console.log(chalk.green(`Installed and started ${servicePath}`));
}

async function cmdPolicy(positionals, values) {
  const sub = positionals[1] || 'show';
  const conn = resolveConnection(values);

  if (sub === 'set') {
    const body = {};
    if (values.maintenance !== undefined) {
      const m = String(values.maintenance).trim().toLowerCase();
      if (m === 'on' || m === 'true' || m === '1') {
        body.maintenanceMode = true;
      } else if (m === 'off' || m === 'false' || m === '0') {
        body.maintenanceMode = false;
      } else {
        throw new Error('--maintenance must be "on" or "off".');
      }
    }
    if (values['max-refund'] !== undefined) {
      body.maxSingleRefundAmount =
        values['max-refund'].toLowerCase() === 'none' ? null : values['max-refund'];
    }
    if (values['max-credit'] !== undefined) {
      body.maxStoreCreditAmount =
        values['max-credit'].toLowerCase() === 'none' ? null : values['max-credit'];
    }
    if (values['max-gift-card'] !== undefined) {
      body.maxGiftCardAmount =
        values['max-gift-card'].toLowerCase() === 'none' ? null : values['max-gift-card'];
    }
    if (Object.keys(body).length === 0) {
      throw new Error(
        'Usage: stateset-server policy set [--maintenance on|off] [--max-refund <dec|none>] [--max-credit <dec|none>] [--max-gift-card <dec|none>]',
      );
    }
    const res = await apiRequest(conn, '/api/server/policy', {
      method: 'PUT',
      body,
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    const p = res.policy || {};
    console.log(chalk.green('Operator policy updated.'));
    console.log(`  Maintenance mode:  ${p.maintenanceMode ? chalk.red('ON') : chalk.green('OFF')}`);
    console.log(`  Max refund cap:    ${p.maxSingleRefundAmount || 'unlimited'}`);
    console.log(`  Max credit cap:    ${p.maxStoreCreditAmount || 'unlimited'}`);
    console.log(`  Max gift card cap: ${p.maxGiftCardAmount || 'unlimited'}`);
    return;
  }

  const data = await apiRequest(conn, '/api/server/policy');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  const p = data.policy || {};
  console.log('');
  console.log(chalk.bold('  Operator Policy & Guardrails'));
  console.log(
    `  ${chalk.dim('Maintenance mode:')}  ${p.maintenanceMode ? chalk.red('ON (writes paused)') : chalk.green('OFF')}`,
  );
  console.log(`  ${chalk.dim('Max refund cap:')}    ${p.maxSingleRefundAmount || 'unlimited'}`);
  console.log(`  ${chalk.dim('Max credit cap:')}    ${p.maxStoreCreditAmount || 'unlimited'}`);
  console.log(`  ${chalk.dim('Max gift card cap:')} ${p.maxGiftCardAmount || 'unlimited'}`);
  if (p.updatedAt) {
    console.log(
      `  ${chalk.dim('Updated:')}           ${p.updatedAt}${p.updatedBy ? ` by ${p.updatedBy}` : ''}`,
    );
  }
  console.log('');
}

async function cmdPush(positionals, values) {
  const sub = positionals[1] || 'status';
  const conn = resolveConnection(values);

  if (sub === 'test') {
    const res = await apiRequest(conn, '/api/server/push/test', {
      method: 'POST',
      body: {},
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Sent test push notification (${res.delivered} delivered, ${res.failed} failed).`,
      ),
    );
    return;
  }

  const data = await apiRequest(conn, '/api/server/push');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold('  Mobile Push Relay'));
  console.log(
    `  ${chalk.dim('Configured:')}        ${data.configured ? chalk.green('yes') : chalk.dim('no')}`,
  );
  if (data.relayUrlMasked) {
    console.log(`  ${chalk.dim('Relay URL:')}         ${data.relayUrlMasked}`);
  }
  console.log(`  ${chalk.dim('Registered tokens:')} ${data.registeredTokens ?? 0}`);
  console.log(
    `  ${chalk.dim('Deliveries:')}        ${data.stats?.sent ?? 0} sent, ${data.stats?.failed ?? 0} failed`,
  );
  if (data.stats?.lastError) {
    console.log(`  ${chalk.red('Last error:')}        ${data.stats.lastError}`);
  }
  console.log('');
}

async function cmdPos(positionals, values) {
  const sub = (positionals[1] || 'current').toLowerCase();
  const conn = resolveConnection(values);
  const registerId = values.register || 'register-1';

  if (sub === 'shifts' || sub === 'ls' || sub === 'list') {
    const qs = new URLSearchParams();
    if (values.register) qs.set('registerId', values.register);
    if (values.status) qs.set('status', values.status);
    const data = await apiRequest(conn, `/api/pos/shifts${qs.toString() ? `?${qs}` : ''}`);
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  POS Shifts (${data.shifts?.length || 0})`));
    for (const s of data.shifts || []) {
      const badge = s.status === 'open' ? chalk.green('OPEN') : chalk.dim('CLOSED');
      console.log(
        `  ${s.id}  ${badge}  ${s.registerId}  float=${s.openingFloat} ${s.currency}  expected=${s.expectedCash ?? s.openingFloat}${s.cashVariance ? `  var=${s.cashVariance}` : ''}`,
      );
    }
    console.log('');
    return;
  }

  if (sub === 'open') {
    const res = await apiRequest(conn, '/api/pos/shifts/open', {
      method: 'POST',
      body: {
        registerId,
        openingFloat: values['opening-float'] ?? values.amount ?? '0.00',
        notes: values.reason ?? null,
      },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Opened POS shift ${res.shift.id} on ${res.shift.registerId} (float ${res.shift.openingFloat} ${res.shift.currency}).`,
      ),
    );
    return;
  }

  if (sub === 'cash-in' || sub === 'cash-out') {
    const cur = await apiRequest(
      conn,
      `/api/pos/shifts/current?registerId=${encodeURIComponent(registerId)}`,
    );
    if (!cur.shift) {
      throw new Error(
        `No open POS shift found on ${registerId}. Run \`stateset-server pos open\` first.`,
      );
    }
    const amount = values.amount || positionals[2];
    if (!amount) {
      throw new Error(`Usage: stateset-server pos ${sub} --amount <decimal> [--reason <note>]`);
    }
    const res = await apiRequest(
      conn,
      `/api/pos/shifts/${encodeURIComponent(cur.shift.id)}/cash-event`,
      {
        method: 'POST',
        body: {
          type: sub === 'cash-in' ? 'cash_in' : 'cash_out',
          amount: String(amount),
          note: values.reason ?? null,
        },
      },
    );
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Recorded ${sub} of ${res.event.amount} ${cur.shift.currency} on ${cur.shift.id} (expected cash: ${res.zReport.expectedCash}).`,
      ),
    );
    return;
  }

  if (sub === 'close') {
    let shiftId = positionals[2];
    if (!shiftId) {
      const cur = await apiRequest(
        conn,
        `/api/pos/shifts/current?registerId=${encodeURIComponent(registerId)}`,
      );
      if (!cur.shift) {
        throw new Error(`No open POS shift found on ${registerId}.`);
      }
      shiftId = cur.shift.id;
    }
    const countedCash = values['counted-cash'] ?? values.amount;
    if (countedCash === undefined || countedCash === null || String(countedCash).trim() === '') {
      throw new Error(
        'Usage: stateset-server pos close [shift-id] --counted-cash <decimal> [--reason <note>]',
      );
    }
    const res = await apiRequest(conn, `/api/pos/shifts/${encodeURIComponent(shiftId)}/close`, {
      method: 'POST',
      body: { countedCash: String(countedCash), notes: values.reason ?? null },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Closed shift ${res.shift.id} (${res.zReport.cashVarianceStatus.toUpperCase()} · expected ${res.zReport.expectedCash}, counted ${res.zReport.countedCash}, variance ${res.zReport.cashVariance} ${res.zReport.currency}).`,
      ),
    );
    console.log(`  Z-Report Digest: ${res.zReport.zReportDigest}`);
    return;
  }

  if (sub === 'z-report' || sub === 'zreport') {
    let shiftId = positionals[2];
    if (!shiftId) {
      const cur = await apiRequest(
        conn,
        `/api/pos/shifts/current?registerId=${encodeURIComponent(registerId)}`,
      );
      if (cur.shift) {
        shiftId = cur.shift.id;
      } else {
        const list = await apiRequest(
          conn,
          `/api/pos/shifts?registerId=${encodeURIComponent(registerId)}&limit=1`,
        );
        shiftId = list.shifts?.[0]?.id;
      }
    }
    if (!shiftId) {
      throw new Error(`No POS shifts found for ${registerId}.`);
    }
    const fmt = (values.format || (values.json ? 'json' : 'json')).toLowerCase();
    if (fmt === 'thermal' || fmt === 'a4') {
      const url = `${conn.url}/api/pos/shifts/${encodeURIComponent(shiftId)}/z-report?layout=${fmt}`;
      const headers = {};
      if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
      const res = await fetch(url, { headers });
      const html = await res.text();
      if (!res.ok) throw new Error(`HTTP ${res.status}: ${html}`);
      if (values.out) {
        fs.writeFileSync(path.resolve(values.out), html, 'utf8');
        console.log(chalk.green(`Wrote ${fmt} Z-Report to ${path.resolve(values.out)}`));
        return;
      }
      console.log(html);
      return;
    }
    const data = await apiRequest(
      conn,
      `/api/pos/shifts/${encodeURIComponent(shiftId)}/z-report?format=json`,
    );
    if (values.out) {
      fs.writeFileSync(path.resolve(values.out), JSON.stringify(data, null, 2), 'utf8');
      console.log(chalk.green(`Wrote Z-Report JSON to ${path.resolve(values.out)}`));
      return;
    }
    console.log(JSON.stringify(data, null, 2));
    return;
  }

  if (sub === 'refund') {
    const orderRef = positionals[2];
    if (!orderRef) {
      throw new Error(
        'Usage: stateset-server pos refund <order-ref> [--amount <decimal>] [--method cash|card|store_credit] [--reason <note>]',
      );
    }
    const res = await apiRequest(conn, `/api/pos/orders/${encodeURIComponent(orderRef)}/refund`, {
      method: 'POST',
      body: {
        registerId,
        refundMethod: values.method || 'cash',
        amount: values.amount ?? undefined,
        reason: values.reason ?? undefined,
        restock: true,
      },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Issued POS refund ${res.refund.id} for ${res.refund.orderNumber}: -${res.refund.currency} ${res.refund.amount} (${res.refund.refundMethod}).`,
      ),
    );
    console.log(`  Refund Digest: ${res.refund.refundDigest}`);
    return;
  }

  if (sub === 'refunds') {
    const data = await apiRequest(conn, '/api/pos/refunds');
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  POS Refunds (${data.refunds?.length || 0})`));
    for (const r of data.refunds || []) {
      console.log(
        `  ${r.id}  ${r.orderNumber}  -${r.currency} ${r.amount}  (${r.refundMethod})  restocked=${r.restocked ? 'yes' : 'no'}`,
      );
    }
    console.log('');
    return;
  }

  if (sub === 'labels') {
    const qs = new URLSearchParams();
    if (values.skus) qs.set('skus', values.skus);
    if (values.qty) qs.set('qty', values.qty);
    if (values.layout || values.format) qs.set('layout', values.layout || values.format);
    const url = `${conn.url}/api/pos/labels${qs.toString() ? `?${qs}` : ''}`;
    const headers = {};
    if (conn.token) headers.Authorization = `Bearer ${conn.token}`;
    const res = await fetch(url, { headers });
    const html = await res.text();
    if (!res.ok) throw new Error(`HTTP ${res.status}: ${html}`);
    if (values.out) {
      fs.writeFileSync(path.resolve(values.out), html, 'utf8');
      console.log(chalk.green(`Wrote barcode labels HTML to ${path.resolve(values.out)}`));
      return;
    }
    console.log(html);
    return;
  }

  if (sub === 'pickups') {
    const qs = new URLSearchParams();
    if (values.status) qs.set('status', values.status);
    const data = await apiRequest(conn, `/api/pos/pickups${qs.toString() ? `?${qs}` : ''}`);
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  Click-and-Collect Pickups (${data.pickups?.length || 0})`));
    for (const p of data.pickups || []) {
      const badge = p.status === 'ready' ? chalk.yellow('READY') : chalk.green('PICKED UP');
      console.log(
        `  ${p.orderNumber}  ${badge}  code=${p.pickupCode}  customer=${p.customerName || p.customerEmail}`,
      );
    }
    console.log('');
    return;
  }

  if (sub === 'pickup-complete') {
    const orderRef = positionals[2];
    const code = values.code || positionals[3];
    if (!orderRef || !code) {
      throw new Error('Usage: stateset-server pos pickup-complete <order-ref> --code <PK-XXXXXX>');
    }
    const res = await apiRequest(
      conn,
      `/api/pos/pickups/${encodeURIComponent(orderRef)}/complete`,
      {
        method: 'POST',
        body: { pickupCode: code },
      },
    );
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Verified and completed pickup for ${res.pickup.orderNumber} (${res.pickup.id}).`,
      ),
    );
    return;
  }

  // Default: current shift summary
  const data = await apiRequest(
    conn,
    `/api/pos/shifts/current?registerId=${encodeURIComponent(registerId)}`,
  );
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  if (!data.shift) {
    console.log(chalk.yellow(`No open POS shift on ${registerId}.`));
    return;
  }
  const z = data.zReport;
  console.log('');
  console.log(chalk.bold(`  Active POS Shift (${z.shiftId}) — ${z.registerId}`));
  console.log(`  ${chalk.dim('Cashier:')}        ${z.cashier}`);
  console.log(`  ${chalk.dim('Opening float:')}  ${z.openingFloat} ${z.currency}`);
  console.log(
    `  ${chalk.dim('Gross sales:')}    ${z.grossSalesTotal} ${z.currency} (${z.orderCount} orders)`,
  );
  console.log(`  ${chalk.dim('Expected cash:')}  ${z.expectedCash} ${z.currency}`);
  console.log('');
}

async function cmdLocations(positionals, values) {
  const sub = (positionals[1] || 'ls').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'add' || sub === 'create') {
    const code = values.code || positionals[2];
    const name = values.name || positionals[3];
    if (!code || !name) {
      throw new Error(
        'Usage: stateset-server locations add --code <slug> --name "<Store Name>" [--type retail|warehouse|popup] [--address "..."]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/locations', {
      method: 'POST',
      body: {
        code,
        name,
        type: values.type || 'retail',
        address: values.address ?? null,
        countryCode: values.country ?? null,
        currency: values.currency ?? undefined,
      },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Created store location ${res.location.code} (${res.location.name}) [${res.location.id}].`,
      ),
    );
    return;
  }

  if (sub === 'stock' || sub === 'inventory') {
    const locRef = positionals[2];
    if (!locRef) {
      throw new Error(
        'Usage: stateset-server locations stock <code|id> [--sku <SKU> --qty <n> [--reorder-point <n>]]',
      );
    }
    if (values.sku && values.qty !== undefined) {
      const res = await apiRequest(
        conn,
        `/api/commerce/locations/${encodeURIComponent(locRef)}/inventory`,
        {
          method: 'POST',
          body: {
            sku: values.sku,
            quantity: Number.parseInt(values.qty, 10),
            reorderPoint: values['reorder-point']
              ? Number.parseInt(values['reorder-point'], 10)
              : undefined,
          },
        },
      );
      if (values.json) {
        console.log(JSON.stringify(res, null, 2));
        return;
      }
      console.log(
        chalk.green(
          `Updated ${res.entry.locationCode} stock for ${res.entry.sku}: qty=${res.entry.quantity}.`,
        ),
      );
      return;
    }
    const data = await apiRequest(
      conn,
      `/api/commerce/locations/${encodeURIComponent(locRef)}/inventory`,
    );
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  Inventory — ${data.location.name} (${data.location.code})`));
    for (const it of data.items || []) {
      const warn = it.lowStock ? chalk.yellow(' [LOW]') : '';
      console.log(`  ${it.sku}  qty=${it.quantity}  reorder=${it.reorderPoint}${warn}`);
    }
    console.log('');
    return;
  }

  if (sub === 'transfer') {
    const fromLoc = values.from;
    const toLoc = values.to;
    const sku = values.sku;
    const qty = Number.parseInt(String(values.qty || '0'), 10);
    if (!fromLoc || !toLoc || !sku || qty <= 0) {
      throw new Error(
        'Usage: stateset-server locations transfer --from <loc> --to <loc> --sku <SKU> --qty <n> [--reason <note>]',
      );
    }
    const res = await apiRequest(conn, '/api/commerce/transfers', {
      method: 'POST',
      body: {
        fromLocation: fromLoc,
        toLocation: toLoc,
        items: [{ sku, quantity: qty }],
        note: values.reason ?? null,
      },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(
      chalk.green(
        `Dispatched stock transfer ${res.transfer.id} (${fromLoc} -> ${toLoc}: ${qty}x ${sku}).`,
      ),
    );
    return;
  }

  if (sub === 'receive' || sub === 'cancel') {
    const xfrId = positionals[2];
    if (!xfrId) {
      throw new Error(`Usage: stateset-server locations ${sub} <transfer-id>`);
    }
    const res = await apiRequest(
      conn,
      `/api/commerce/transfers/${encodeURIComponent(xfrId)}/${sub}`,
      { method: 'POST', body: {} },
    );
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(chalk.green(`Transfer ${res.transfer.id} marked ${res.transfer.status}.`));
    return;
  }

  if (sub === 'transfers') {
    const qs = values.status ? `?status=${encodeURIComponent(values.status)}` : '';
    const data = await apiRequest(conn, `/api/commerce/transfers${qs}`);
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  Stock Transfers (${data.transfers?.length || 0})`));
    for (const t of data.transfers || []) {
      console.log(
        `  ${t.id}  [${t.status.toUpperCase()}]  ${t.fromLocationId} -> ${t.toLocationId}  (${t.items.length} SKU)`,
      );
    }
    console.log('');
    return;
  }

  const data = await apiRequest(conn, '/api/commerce/locations');
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  Store Locations (${data.locations?.length || 0})`));
  for (const l of data.locations || []) {
    console.log(
      `  ${l.code}  ${l.name}  (${l.type}, ${l.currency}${l.pickupEnabled ? ', BOPIS' : ''})`,
    );
  }
  console.log('');
}

async function cmdWholesale(positionals, values) {
  const sub = (positionals[1] || 'quotes').toLowerCase();
  const conn = resolveConnection(values);

  if (sub === 'tiers') {
    const data = await apiRequest(conn, '/api/wholesale/tiers');
    if (values.json) {
      console.log(JSON.stringify(data, null, 2));
      return;
    }
    console.log('');
    console.log(chalk.bold(`  B2B Volume Price Tiers (${data.tiers?.length || 0})`));
    for (const t of data.tiers || []) {
      console.log(
        `  ${t.id}  scope=${t.sku || 'ALL'}  minQty=${t.minQty}  discount=${(t.discountBps / 100).toFixed(2)}%`,
      );
    }
    console.log('');
    return;
  }

  if (sub === 'add-tier') {
    const minQty = Number.parseInt(String(values['min-qty'] || '0'), 10);
    const discountBps = Number.parseInt(String(values['discount-bps'] || '0'), 10);
    if (minQty < 1 || discountBps < 1) {
      throw new Error(
        'Usage: stateset-server wholesale add-tier --min-qty <n> --discount-bps <bps> [--sku <SKU>] [--label "..."]',
      );
    }
    const res = await apiRequest(conn, '/api/wholesale/tiers', {
      method: 'POST',
      body: {
        sku: values.sku ?? null,
        minQty,
        discountBps,
        label: values.label ?? null,
      },
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    console.log(chalk.green(`Created B2B volume tier ${res.tier.id}: ${res.tier.label}.`));
    return;
  }

  if (sub === 'approve' || sub === 'reject' || sub === 'convert') {
    const ref = positionals[2];
    if (!ref) {
      throw new Error(`Usage: stateset-server wholesale ${sub} <quote-id|QT-...>`);
    }
    const res = await apiRequest(conn, `/api/wholesale/quotes/${encodeURIComponent(ref)}/${sub}`, {
      method: 'POST',
      body: {},
    });
    if (values.json) {
      console.log(JSON.stringify(res, null, 2));
      return;
    }
    if (sub === 'convert') {
      console.log(
        chalk.green(
          `Converted B2B quote ${res.quote.quoteNumber} -> Order ${res.order.orderNumber} (${res.order.currency} ${res.order.totalAmount}).`,
        ),
      );
      return;
    }
    console.log(chalk.green(`Quote ${res.quote.quoteNumber} marked ${res.quote.status}.`));
    return;
  }

  const qs = values.status ? `?status=${encodeURIComponent(values.status)}` : '';
  const data = await apiRequest(conn, `/api/wholesale/quotes${qs}`);
  if (values.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  console.log('');
  console.log(chalk.bold(`  B2B Wholesale Quotes (${data.quotes?.length || 0})`));
  for (const q of data.quotes || []) {
    console.log(
      `  ${q.quoteNumber}  [${q.status.toUpperCase()}]  ${q.companyName}  ${q.currency} ${q.total}  (${q.paymentTerms})`,
    );
  }
  console.log('');
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    strict: false,
    options: {
      server: { type: 'string', short: 'S' },
      token: { type: 'string' },
      'state-dir': { type: 'string' },
      db: { type: 'string' },
      host: { type: 'string' },
      port: { type: 'string' },
      socket: { type: 'string' },
      name: { type: 'string' },
      apply: { type: 'boolean', default: false },
      strict: { type: 'boolean', default: false },
      'cnsa2-strict': { type: 'boolean', default: false },
      force: { type: 'boolean', default: false },
      'tenant-id': { type: 'string' },
      'agent-id': { type: 'string' },
      'delegated-by': { type: 'string' },
      'auto-approve-refunds': { type: 'boolean', default: false },
      seed: { type: 'boolean', default: false },
      profile: { type: 'string' },
      domains: { type: 'string' },
      'kernel-policy': { type: 'string' },
      'kernel-principal': { type: 'string' },
      'kernel-store-id': { type: 'string' },
      'kernel-host-effects': { type: 'string' },
      'kernel-approver': { type: 'string' },
      secret: { type: 'string' },
      'auto-task': { type: 'string' },
      reconcile: { type: 'boolean', default: false },
      interval: { type: 'string' },
      tagline: { type: 'string' },
      currency: { type: 'string' },
      locale: { type: 'string' },
      accent: { type: 'string' },
      'support-email': { type: 'string' },
      'tax-bps': { type: 'string' },
      'prices-include-tax': { type: 'string' },
      shipping: { type: 'string' },
      'free-shipping': { type: 'string' },
      enabled: { type: 'string' },
      checkout: { type: 'string' },
      'payment-mode': { type: 'string' },
      theme: { type: 'string' },
      announcement: { type: 'string' },
      logo: { type: 'string' },
      provider: { type: 'string' },
      from: { type: 'string' },
      to: { type: 'string' },
      chart: { type: 'string' },
      out: { type: 'string' },
      sign: { type: 'boolean', default: false },
      verify: { type: 'boolean', default: false },
      threshold: { type: 'string' },
      pubkeys: { type: 'string' },
      'api-key': { type: 'string' },
      'min-age': { type: 'string' },
      countries: { type: 'string' },
      country: { type: 'string' },
      region: { type: 'string' },
      method: { type: 'string' },
      'per-item': { type: 'string' },
      format: { type: 'string' },
      'on-conflict': { type: 'string' },
      'import-products': { type: 'string' },
      'import-customers': { type: 'string' },
      'no-strict': { type: 'boolean', default: false },
      tracking: { type: 'string' },
      sku: { type: 'string' },
      price: { type: 'string' },
      qty: { type: 'string' },
      category: { type: 'string' },
      title: { type: 'string' },
      slug: { type: 'string' },
      'max-uses': { type: 'string' },
      email: { type: 'string' },
      first: { type: 'string' },
      last: { type: 'string' },
      phone: { type: 'string' },
      customer: { type: 'string' },
      amount: { type: 'string' },
      code: { type: 'string' },
      type: { type: 'string' },
      value: { type: 'string' },
      events: { type: 'string' },
      disposition: { type: 'string' },
      carrier: { type: 'string' },
      address: { type: 'string' },
      maintenance: { type: 'string' },
      'max-refund': { type: 'string' },
      'max-credit': { type: 'string' },
      'max-gift-card': { type: 'string' },
      period: { type: 'string' },
      status: { type: 'string' },
      register: { type: 'string' },
      'opening-float': { type: 'string' },
      'counted-cash': { type: 'string' },
      skus: { type: 'string' },
      layout: { type: 'string' },
      'min-qty': { type: 'string' },
      'discount-bps': { type: 'string' },
      'reorder-point': { type: 'string' },
      recent: { type: 'boolean', default: false },
      'no-mcp': { type: 'boolean', default: false },
      'export-views': { type: 'boolean', default: false },
      tailscale: { type: 'boolean', default: false },
      'tailscale-auth': { type: 'boolean', default: false },
      'public-url': { type: 'string' },
      url: { type: 'string' },
      'push-relay-url': { type: 'string' },
      'backup-interval-hours': { type: 'string' },
      'backup-retain': { type: 'string' },
      prometheus: { type: 'boolean', default: false },
      'allow-anonymous': { type: 'boolean', default: false },
      'demo-global': { type: 'boolean', default: false },
      model: { type: 'string' },
      label: { type: 'string' },
      role: { type: 'string' },
      ttl: { type: 'string' },
      session: { type: 'string' },
      chat: { type: 'string' },
      reason: { type: 'string' },
      types: { type: 'string' },
      lines: { type: 'string', short: 'n' },
      follow: { type: 'boolean', short: 'f', default: false },
      json: { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'V', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });

  if (values.version) {
    console.log(CLI_VERSION);
    process.exit(0);
  }

  const command = positionals[0];
  if (values.help || !command || command === 'help') {
    console.log(HELP);
    process.exit(0);
  }

  switch (command) {
    case 'setup':
      await cmdSetup(values);
      return;
    case 'import':
      await cmdImport(positionals, values);
      return;
    case 'init':
      await cmdInit(values);
      return;
    case 'run':
      await cmdRun(values);
      return;
    case 'start':
      await cmdStart(values);
      return;
    case 'stop':
      await cmdStop(values);
      return;
    case 'status':
      await cmdStatus(values);
      return;
    case 'pair':
      await cmdPair(values);
      return;
    case 'mcp-config':
      await cmdMcpConfig(values);
      return;
    case 'clients':
    case 'client':
      await cmdClients(positionals, values);
      return;
    case 'events':
      await cmdEvents(values);
      return;
    case 'audit':
      await cmdAudit(values);
      return;
    case 'tailscale':
      await cmdTailscale(positionals, values);
      return;
    case 'hosts':
    case 'host':
      await cmdHosts(positionals, values);
      return;
    case 'logs':
      await cmdLogs(values);
      return;
    case 'chat':
      await cmdChat(positionals, values);
      return;
    case 'approvals':
    case 'approval':
      await cmdApprovals(positionals, values);
      return;
    case 'store':
      await cmdStore(positionals, values);
      return;
    case 'webhooks':
    case 'webhook':
      await cmdWebhooks(positionals, values);
      return;
    case 'outbound':
      await cmdOutbound(positionals, values);
      return;
    case 'sync':
      await cmdSync(positionals, values);
      return;
    case 'swarm':
      await cmdSwarm(positionals, values);
      return;
    case 'federation':
      await cmdFederation(positionals, values);
      return;
    case 'proof':
      await cmdProof(positionals, values);
      return;
    case 'fleet':
      await cmdFleet(values);
      return;
    case 'playbooks':
    case 'playbook':
      await cmdPlaybooks(positionals, values);
      return;
    case 'storefront':
    case 'shop':
      await cmdStorefront(positionals, values);
      return;
    case 'pos':
      await cmdPos(positionals, values);
      return;
    case 'locations':
    case 'location':
      await cmdLocations(positionals, values);
      return;
    case 'wholesale':
    case 'b2b':
      await cmdWholesale(positionals, values);
      return;
    case 'email':
      await cmdEmail(positionals, values);
      return;
    case 'shipping':
      await cmdShipping(positionals, values);
      return;
    case 'tax':
      await cmdTax(positionals, values);
      return;
    case 'regions':
    case 'region':
      await cmdRegions(positionals, values);
      return;
    case 'pay-links':
    case 'pay-link':
    case 'payment-links':
      await cmdPayLinks(positionals, values);
      return;
    case 'stock-alerts':
    case 'stock-alert':
      await cmdStockAlerts(positionals, values);
      return;
    case 'backup':
    case 'backups':
      await cmdBackup(positionals, values);
      return;
    case 'doctor':
      await cmdDoctor(values);
      return;
    case 'policy':
      await cmdPolicy(positionals, values);
      return;
    case 'push':
      await cmdPush(positionals, values);
      return;
    case 'metrics':
      await cmdMetrics(values);
      return;
    case 'restore':
      await cmdRestore(positionals, values);
      return;
    case 'install':
      await cmdInstall(values, false);
      return;
    case 'uninstall':
      await cmdInstall(values, true);
      return;
    case 'service': {
      const sub = (positionals[1] || '').toLowerCase();
      if (sub === 'install') {
        await cmdInstall(values, false);
        return;
      }
      if (sub === 'uninstall' || sub === 'remove') {
        await cmdInstall(values, true);
        return;
      }
      throw new Error('Usage: stateset-server service <install|uninstall>');
    }
    default:
      console.error(`Unknown command: ${command}\nRun \`stateset-server --help\` for usage.`);
      process.exit(1);
  }
}

runMain('stateset-server', main);
