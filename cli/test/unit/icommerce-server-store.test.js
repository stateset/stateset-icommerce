import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  ServerStateStore,
  compareDecimalStrings,
  normalizePolicyCapAmount,
} from '../../src/server/store.js';
import { ServerEventBus } from '../../src/server/event-bus.js';
import { ServerHostsRegistry } from '../../src/server/hosts.js';
import { buildMcpServerCatalog } from '../../src/server/mcp-catalog.js';
import { buildPairingDeepLink } from '../../src/server/qr.js';
import {
  generateLaunchdPlist,
  generateSystemdServiceUnit,
  restoreHotBackup,
} from '../../src/server/runtime.js';
import {
  extractPresentedToken,
  extractTailscaleIdentity,
  hasRole,
  normalizePairingCode,
} from '../../src/server/auth.js';
import {
  matchesWebhookEventPattern,
  validateOutboundWebhookUrl,
} from '../../src/server/outbound-webhooks.js';
import { PushNotificationDispatcher } from '../../src/server/push-relay.js';
import { formatTailscaleServeError } from '../../src/server/tailscale.js';
import { initStrictKernelFiles, resolveStrictKernelConfig } from '../../src/server/kernel-init.js';
import {
  extractInboundWebhookEventId,
  minorUnitsToDecimal,
  parseReconcilablePaymentEvent,
  verifyInboundWebhookSignature,
} from '../../src/server/inbound-webhooks.js';
import {
  OPS_PLAYBOOKS,
  disablePlaybook,
  enablePlaybook,
  listPlaybooksWithState,
} from '../../src/server/playbooks.js';
import {
  calculateStorefrontQuote,
  convertCurrencyAmountExact,
  normalizeStorefrontConfigPatch,
  parseDecimalToScaled,
} from '../../src/server/storefront.js';
import {
  confirmTossPayment,
  createMercadoPagoPreference,
  createPaystackTransaction,
  createRazorpayPaymentLink,
  createTapCharge,
  initiateMpesaStkPush,
  listRegionalPaymentAdapters,
} from '../../src/server/payment-adapters.js';
import {
  TransactionalEmailService,
  escapeEmailHtml,
  normalizeEmailConfigPatch,
  renderBackInStockEmail,
  renderOrderConfirmationEmail,
} from '../../src/server/email-mailer.js';
import {
  ProductMediaStorage,
  decodeBase64Image,
  detectSafeImageFormat,
} from '../../src/server/media-storage.js';
import {
  normalizeShippingZone,
  normalizeTaxRule,
  resolveRegionalTaxRule,
  resolveZoneShippingOptions,
} from '../../src/server/shipping-tax.js';
import {
  normalizePriceString,
  parseCustomersCsv,
  parseProductsCsv,
  stripHtmlToText,
} from '../../src/server/csv-import.js';
import {
  buildStripeCheckoutFormBody,
  computeOrderReceiptDigest,
  decimalToMinorUnits,
} from '../../src/server/payment-checkout.js';
import {
  SUPPORTED_STOREFRONT_LANGS,
  resolveStorefrontLanguage,
} from '../../src/server/storefront-i18n.js';
import {
  GLOBAL_REGIONAL_PROFILES,
  applyRegionalProfileToStore,
  listRegionalProfiles,
  resolveRegionalProfile,
} from '../../src/server/regions.js';
import {
  buildPayNowQrPayload,
  buildPixBrCodePayload,
  buildPromptPayQrPayload,
  buildSepaEpcQrPayload,
  buildUpiPaymentUri,
  buildZatcaPhase1TlvBase64,
  computeIndiaGstBreakdown,
  crc16CcittFalse,
  isEuReverseChargeEligible,
  renderUbl21EInvoiceXml,
} from '../../src/server/regional-compliance.js';
import {
  buildProductPageJsonLd,
  buildRobotsTxt,
  buildSitemapXml,
  buildStorefrontCatalogJsonLd,
  serializeSafeJsonLd,
} from '../../src/server/storefront-seo.js';
import { calculateCashChange } from '../../src/server/pos-html.js';

test('ServerStateStore persists server identity and one-time pairing codes atomically', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-srv-store-'));
  const dbPath = path.join(dir, 'server.db');

  try {
    const store1 = new ServerStateStore({ dbPath, serverName: 'Warehouse Alpha' });
    const meta1 = store1.getServerMeta();
    assert.match(meta1.serverId, /^icommerce-[0-9a-f]{12}$/);
    assert.equal(meta1.serverName, 'Warehouse Alpha');
    assert.equal(meta1.serverSlug, 'warehouse-alpha');

    const pairing = store1.createPairingCode({
      label: "Dom's iPhone",
      role: 'admin',
      ttlSeconds: 300,
    });
    assert.match(pairing.code, /^[A-Z2-9]{4}-[A-Z2-9]{4}-[A-Z2-9]{4}$/);

    // Case-insensitive and hyphen-tolerant redemption succeeds once.
    const messyCode = pairing.code.toLowerCase().replace(/-/g, ' ');
    assert.equal(normalizePairingCode(messyCode), pairing.code.replace(/-/g, ''));

    const first = store1.redeemPairingCode(messyCode, {
      deviceName: 'iPhone 16 Pro',
      clientType: 'ios',
    });
    assert.equal(first.ok, true);
    assert.ok(first.token.startsWith('ss_srv_'));
    assert.equal(first.principal.role, 'admin');
    assert.equal(first.principal.name, 'iPhone 16 Pro');

    // Second redemption of the same code must fail.
    const replay = store1.redeemPairingCode(pairing.code);
    assert.equal(replay.ok, false);
    assert.match(replay.error, /already been used/i);

    // Token lookup works and survives reopening SQLite file.
    store1.close();
    const store2 = new ServerStateStore({ dbPath });
    assert.equal(store2.getServerMeta().serverId, meta1.serverId);
    const found = store2.findPrincipalByToken(first.token);
    assert.ok(found);
    assert.equal(found.id, first.principal.id);

    // Revoking immediately invalidates token lookup.
    assert.equal(store2.revokePrincipal(found.id), true);
    assert.equal(store2.findPrincipalByToken(first.token), null);
    store2.close();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('ServerStateStore enforces loop idempotency and conflict semantics', () => {
  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    const created = store.createLoop({
      chatId: 'chat-1',
      task: 'Audit delayed orders',
      idempotencyKey: 'idem-1',
    });
    assert.equal(created.created, true);

    // Same key + same task while running returns existing loop.
    const dup = store.createLoop({
      chatId: 'chat-1',
      task: 'Audit delayed orders',
      idempotencyKey: 'idem-1',
    });
    assert.equal(dup.existing, true);
    assert.equal(dup.loop.loop_id, created.loop.loop_id);

    // Same key + different task returns key_reused conflict.
    const reused = store.createLoop({
      chatId: 'chat-1',
      task: 'Different workflow',
      idempotencyKey: 'idem-1',
    });
    assert.equal(reused.conflict, 'key_reused');

    // Once ended, same key returns ended conflict.
    store.updateLoop(created.loop.loop_id, { status: 'cancelled' });
    const ended = store.createLoop({
      chatId: 'chat-1',
      task: 'Audit delayed orders',
      idempotencyKey: 'idem-1',
    });
    assert.equal(ended.conflict, 'ended');
  } finally {
    store.close();
  }
});

test('auth helpers enforce role hierarchy, token extraction, and loopback-only Tailscale headers', () => {
  assert.equal(hasRole('admin', 'operator'), true);
  assert.equal(hasRole('operator', 'admin'), false);
  assert.equal(hasRole('viewer', 'viewer'), true);
  assert.equal(hasRole('agent', 'operator'), false);

  assert.deepEqual(extractPresentedToken({ headers: { authorization: 'Bearer tok_abc' } }), {
    token: 'tok_abc',
    source: 'bearer',
  });
  assert.deepEqual(extractPresentedToken({ headers: { authorization: 'ApiKey tok_key' } }), {
    token: 'tok_key',
    source: 'apikey',
  });
  assert.deepEqual(
    extractPresentedToken({ headers: { cookie: 'other=1; stateset_session=tok_cookie' } }),
    { token: 'tok_cookie', source: 'cookie:session' },
  );

  // Tailscale headers trusted on loopback when enabled.
  const tsOk = extractTailscaleIdentity(
    {
      socket: { remoteAddress: '127.0.0.1' },
      headers: {
        'tailscale-user-login': 'dom@stateset.com',
        'tailscale-user-name': 'Dom',
      },
    },
    { trustTailscaleHeaders: true, allowedTailscaleUsers: ['dom@stateset.com'] },
  );
  assert.deepEqual(tsOk, { login: 'dom@stateset.com', displayName: 'Dom', profilePic: null });

  // Spoofed Tailscale header from non-loopback peer must be rejected.
  const tsSpoof = extractTailscaleIdentity(
    {
      socket: { remoteAddress: '192.168.1.55' },
      headers: { 'tailscale-user-login': 'dom@stateset.com' },
    },
    { trustTailscaleHeaders: true },
  );
  assert.equal(tsSpoof, null);

  // Disallowed tailnet user rejected.
  const tsWrongUser = extractTailscaleIdentity(
    {
      socket: { remoteAddress: '127.0.0.1' },
      headers: { 'tailscale-user-login': 'intruder@example.com' },
    },
    { trustTailscaleHeaders: true, allowedTailscaleUsers: ['dom@stateset.com'] },
  );
  assert.equal(tsWrongUser, null);
});

test('ServerEventBus persists monotonic events and replays from Last-Event-ID', () => {
  const store = new ServerStateStore({ dbPath: ':memory:' });
  const bus = new ServerEventBus({ store });
  try {
    const e1 = bus.publish('chat.created', { chat_id: 'c1' }, { sessionId: 'c1' });
    const e2 = bus.publish('escalation.created', { loop_id: 'l1' }, { sessionId: 'l1' });
    const e3 = bus.publish('turn.completed', { chat_id: 'c1' }, { sessionId: 'c1' });

    assert.equal(e1.seq, 1);
    assert.equal(e2.seq, 2);
    assert.equal(e3.seq, 3);

    const replayAll = bus.getEventsSince(1);
    assert.deepEqual(
      replayAll.map((e) => e.seq),
      [2, 3],
    );

    const replaySession = bus.getEventsSince(0, { sessionId: 'c1' });
    assert.deepEqual(
      replaySession.map((e) => e.type),
      ['chat.created', 'turn.completed'],
    );
  } finally {
    store.close();
  }
});

test('ServerHostsRegistry manages named remote hosts and URL resolution', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-hosts-'));
  const filePath = path.join(dir, 'hosts.json');
  try {
    const reg = new ServerHostsRegistry({ filePath });
    reg.add({
      label: 'studio',
      url: 'https://studio.tailnet.ts.net/',
      token: 'ss_srv_123',
      setDefault: true,
    });
    assert.equal(reg.list().defaultHost, 'studio');

    const byLabel = reg.resolveTarget('studio');
    assert.equal(byLabel.url, 'https://studio.tailnet.ts.net');
    assert.equal(byLabel.token, 'ss_srv_123');

    const byUrl = reg.resolveTarget('https://box.tailnet.ts.net:8443/extra');
    assert.equal(byUrl.url, 'https://box.tailnet.ts.net:8443');
    assert.equal(byUrl.isExplicitUrl, true);

    assert.equal(reg.remove('studio'), true);
    assert.equal(reg.list().hosts.length, 0);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('buildPairingDeepLink and buildMcpServerCatalog produce valid contracts', () => {
  const link = buildPairingDeepLink({
    serverUrl: 'https://studio.tailnet.ts.net/',
    code: 'ABCD-EFGH-JKLM',
    serverName: 'Studio Store',
    serverId: 'icommerce-abc123',
  });
  assert.ok(link.startsWith('stateset-console://connect?'));
  const parsed = new URL(link);
  assert.equal(parsed.searchParams.get('server'), 'https://studio.tailnet.ts.net');
  assert.equal(parsed.searchParams.get('code'), 'ABCD-EFGH-JKLM');
  assert.equal(parsed.searchParams.get('name'), 'Studio Store');

  const catalog = buildMcpServerCatalog({ allowApply: false });
  assert.ok(catalog.length >= 4);
  const core = catalog.find((s) => s.id === 'stateset-commerce');
  assert.ok(core);
  assert.ok(core.toolCount > 50);
  assert.equal(core.toolsRestricted, true);
});

test('ServerStateStore.backupToFile creates consistent hot SQLite snapshots and service generators emit Linux/macOS units', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-srv-bkp-'));
  const dbPath = path.join(dir, 'server.db');
  const backupPath = path.join(dir, 'snap', 'server-backup.db');
  try {
    const store = new ServerStateStore({ dbPath, serverName: 'Backup Box' });
    assert.equal(store.checkIntegrity().ok, true);
    const meta = store.getServerMeta();
    store.createPrincipal({ name: 'iPhone 16', role: 'admin', token: 'ss_srv_backup_token_1' });
    const res = store.backupToFile(backupPath);
    assert.ok(res.bytes > 0);
    assert.equal(fs.existsSync(backupPath), true);
    store.close();

    // Round-trip restoreHotBackup into a separate state dir after mutating live DB
    const stateDir = path.join(dir, 'state');
    fs.mkdirSync(stateDir, { recursive: true });
    const liveDb = path.join(stateDir, 'server.db');
    const liveStore = new ServerStateStore({ dbPath: liveDb, serverName: 'Before Mutation' });
    liveStore.createPrincipal({ name: 'Original Phone', role: 'admin', token: 'ss_srv_orig_tok' });
    const bkpDir = path.join(stateDir, 'backups', 'bkp_roundtrip_1');
    fs.mkdirSync(bkpDir, { recursive: true });
    liveStore.backupToFile(path.join(bkpDir, 'server.db'));
    liveStore.createPrincipal({
      name: 'Post-Backup Phone',
      role: 'viewer',
      token: 'ss_srv_post_tok',
    });
    liveStore.close();

    assert.throws(() => restoreHotBackup({ stateDir, backupId: '../escape' }), /Invalid backup ID/);
    const restoredInfo = restoreHotBackup({ stateDir, backupId: 'bkp_roundtrip_1' });
    assert.equal(restoredInfo.restored, true);
    const afterRestore = new ServerStateStore({ dbPath: liveDb });
    assert.equal(afterRestore.findPrincipalByToken('ss_srv_orig_tok')?.name, 'Original Phone');
    assert.equal(afterRestore.findPrincipalByToken('ss_srv_post_tok'), null);
    afterRestore.close();

    // Reopen snapshot and verify state integrity
    const restored = new ServerStateStore({ dbPath: backupPath });
    assert.equal(restored.getServerMeta().serverId, meta.serverId);
    assert.equal(restored.findPrincipalByToken('ss_srv_backup_token_1')?.name, 'iPhone 16');
    restored.close();

    const systemd = generateSystemdServiceUnit({
      execNodePath: '/usr/bin/node',
      serverBinPath: '/opt/stateset/stateset-server.js',
      stateDir: '/var/lib/stateset',
      dbPath: '/var/lib/stateset/store.db',
      serverName: 'Studio Store',
      allowApply: true,
      tailscale: true,
      kernelPolicy: '/etc/stateset/policy.json',
      kernelPrincipal: '/etc/stateset/principal.json',
      kernelStoreId: 'store:prod',
      backupIntervalHours: 6,
      backupRetain: 10,
    });
    assert.match(systemd, /--kernel-policy \/etc\/stateset\/policy\.json/);
    assert.match(systemd, /--kernel-store-id store:prod/);
    assert.match(systemd, /--backup-interval-hours 6/);
    assert.match(systemd, /--backup-retain 10/);
    assert.match(systemd, /--tailscale/);

    const plist = generateLaunchdPlist({
      execNodePath: '/opt/homebrew/bin/node',
      serverBinPath: '/opt/stateset/stateset-server.js',
      stateDir: '/Users/dom/.local/share/stateset/server',
      dbPath: '/Users/dom/.local/share/stateset/server/store.db',
      serverName: 'Dom & Co <Studio>',
      allowApply: true,
      tailscale: true,
      backupIntervalHours: 12,
      backupRetain: 7,
    });
    assert.match(plist, /<key>Label<\/key>/);
    assert.match(plist, /com\.stateset\.icommerce-server/);
    assert.match(plist, /Dom &amp; Co &lt;Studio&gt;/);
    assert.match(plist, /<string>--backup-interval-hours<\/string>/);
    assert.match(plist, /<string>12<\/string>/);
    assert.match(plist, /<string>--backup-retain<\/string>/);
    assert.match(plist, /<string>7<\/string>/);
    assert.match(plist, /<key>KeepAlive<\/key>/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('Outbound webhook SSRF validator and wildcard pattern matcher enforce security rules', () => {
  assert.equal(validateOutboundWebhookUrl('https://hooks.slack.com/services/T/B/X').ok, true);
  assert.equal(validateOutboundWebhookUrl('http://127.0.0.1:9999/hook').ok, true);
  assert.equal(validateOutboundWebhookUrl('http://example.com/hook').ok, false);
  assert.equal(validateOutboundWebhookUrl('http://169.254.169.254/latest/meta-data').ok, false);
  assert.equal(
    validateOutboundWebhookUrl('https://metadata.google.internal/computeMetadata').ok,
    false,
  );
  assert.equal(validateOutboundWebhookUrl('ftp://example.com/hook').ok, false);

  assert.equal(matchesWebhookEventPattern('commerce.order.shipped', ['*']), true);
  assert.equal(matchesWebhookEventPattern('commerce.order.shipped', ['commerce.order.*']), true);
  assert.equal(matchesWebhookEventPattern('commerce.order.shipped', ['commerce.*']), true);
  assert.equal(matchesWebhookEventPattern('commerce.order.shipped', ['escalation.*']), false);
  assert.equal(matchesWebhookEventPattern('escalation.created', ['escalation.created']), true);
});

test('compareDecimalStrings and ServerStateStore operator policy guardrails use exact decimal math and persist cleanly', () => {
  assert.equal(compareDecimalStrings('99.995', '100.00'), -1);
  assert.equal(compareDecimalStrings('100.0', '100'), 0);
  assert.equal(compareDecimalStrings('25.00', '20.00'), 1);
  assert.equal(compareDecimalStrings('999999999999999999.01', '999999999999999999.00'), 1);
  assert.equal(compareDecimalStrings('-0.00', '0'), 0);
  assert.throws(() => compareDecimalStrings('12.34', 'not-a-number'), TypeError);

  assert.equal(normalizePolicyCapAmount('50.00'), '50.00');
  assert.equal(normalizePolicyCapAmount('none'), null);
  assert.equal(normalizePolicyCapAmount(null), null);
  assert.throws(() => normalizePolicyCapAmount('0.00'), /positive decimal/);
  assert.throws(() => normalizePolicyCapAmount('-5.00'), /positive decimal/);

  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-srv-pol-'));
  const dbPath = path.join(dir, 'server.db');
  try {
    const store1 = new ServerStateStore({ dbPath, serverName: 'Policy Store' });
    const initial = store1.getOperatorPolicy();
    assert.equal(initial.maintenanceMode, false);
    assert.equal(initial.maxSingleRefundAmount, null);

    const updated = store1.updateOperatorPolicy(
      {
        maintenanceMode: true,
        maxSingleRefundAmount: '25.50',
        maxStoreCreditAmount: '100.00',
        maxGiftCardAmount: '250.00',
      },
      'Dom',
    );
    assert.equal(updated.maintenanceMode, true);
    assert.equal(updated.maxSingleRefundAmount, '25.50');
    assert.equal(updated.updatedBy, 'Dom');
    store1.close();

    const store2 = new ServerStateStore({ dbPath });
    const reloaded = store2.getOperatorPolicy();
    assert.equal(reloaded.maintenanceMode, true);
    assert.equal(reloaded.maxSingleRefundAmount, '25.50');
    assert.equal(reloaded.maxStoreCreditAmount, '100.00');
    assert.equal(reloaded.maxGiftCardAmount, '250.00');

    const cleared = store2.updateOperatorPolicy({
      maintenanceMode: false,
      maxSingleRefundAmount: null,
    });
    assert.equal(cleared.maintenanceMode, false);
    assert.equal(cleared.maxSingleRefundAmount, null);
    assert.equal(cleared.maxStoreCreditAmount, '100.00');
    store2.close();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('ServerStateStore.rotatePrincipalToken atomically invalidates old token and activates replacement', () => {
  const store = new ServerStateStore({ dbPath: ':memory:', serverName: 'Rotate Store' });
  try {
    const created = store.createPrincipal({ name: 'Warehouse iPad', role: 'operator' });
    assert.equal(store.findPrincipalByToken(created.token)?.id, created.principal.id);

    const rotated = store.rotatePrincipalToken(created.principal.id);
    assert.ok(rotated);
    assert.notEqual(rotated.token, created.token);
    assert.equal(store.findPrincipalByToken(created.token), null);
    assert.equal(store.findPrincipalByToken(rotated.token)?.id, created.principal.id);

    store.revokePrincipal(created.principal.id);
    assert.equal(store.rotatePrincipalToken(created.principal.id), null);
  } finally {
    store.close();
  }
});

test('PushNotificationDispatcher enforces SSRF URL validation and retries transient 5xx failures', async () => {
  const store = new ServerStateStore({ dbPath: ':memory:', serverName: 'Push Box' });
  const eventBus = new ServerEventBus({ store });
  let attempts = 0;
  const mockRelay = http.createServer((_req, res) => {
    attempts += 1;
    if (attempts === 1) {
      res.writeHead(502);
      res.end('temporary gateway error');
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end('{"ok":true}');
  });
  await new Promise((r) => mockRelay.listen(0, '127.0.0.1', r));
  const relayUrl = `http://127.0.0.1:${mockRelay.address().port}/push`;

  try {
    // Reject cloud metadata relay URLs
    const bad = new PushNotificationDispatcher({
      store,
      eventBus,
      relayUrl: 'http://169.254.169.254/latest/meta-data',
    });
    assert.equal(bad.getStatus().configured, false);
    assert.ok(bad.getStatus().configError);
    bad.close();

    // Valid loopback relay retries once on 502 and succeeds on 2nd attempt
    store.registerPushToken({ token: 'ExponentPushToken[test123]', platform: 'ios' });
    const dispatcher = new PushNotificationDispatcher({
      store,
      eventBus,
      relayUrl,
      retryDelayMs: 10,
    });
    const res = await dispatcher.sendTestPush({ actor: 'Dom' });
    assert.equal(res.ok, true);
    assert.equal(res.delivered, 1);
    assert.equal(attempts, 2);
    assert.equal(dispatcher.getStatus().stats.sent, 1);
    assert.equal(dispatcher.getStatus().stats.failed, 0);
    dispatcher.close();
  } finally {
    await new Promise((r) => mockRelay.close(r));
    store.close();
  }
});

test('formatTailscaleServeError provides actionable operator grant instructions on access denied', () => {
  const denied = formatTailscaleServeError(
    {
      message: 'Command failed: tailscale serve --bg http://127.0.0.1:3847',
      stderr: 'sending serve config: Access denied: serve config denied\n',
    },
    3847,
  );
  assert.match(denied, /operator privileges/i);
  assert.match(denied, /sudo tailscale set --operator=\$USER/);
  assert.match(denied, /http:\/\/127\.0\.0\.1:3847/);

  const generic = formatTailscaleServeError(new Error('network timeout'), 4000);
  assert.match(generic, /Failed to enable Tailscale Serve for http:\/\/127\.0\.0\.1:4000/);
  assert.match(generic, /network timeout/);
});

test('initStrictKernelFiles generates mode-0600 strict kernel files and fails closed when uninitialized', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-strict-init-'));
  const emptyDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ss-strict-empty-'));

  try {
    // 1. Fail closed before init
    assert.throws(
      () => resolveStrictKernelConfig({ stateDir: emptyDir, strict: true, env: {} }),
      /Run `stateset-server init --strict` first/,
    );

    // 2. Initialize strict kernel files
    const res = initStrictKernelFiles({
      stateDir: dir,
      tenantId: 'tenant:acme',
      storeId: 'store:acme-prod',
      agentId: 'agent:acme-ops',
      delegatedBy: 'user:alice',
    });
    assert.equal(res.initialized, true);
    assert.equal(res.overwritten, false);
    assert.equal(res.strict, true);
    assert.equal(res.capabilityCount, 17);
    assert.equal(res.requireRefundApproval, true);
    assert.ok(fs.existsSync(res.policyPath));
    assert.ok(fs.existsSync(res.principalPath));
    assert.ok(fs.existsSync(res.configPath));

    if (process.platform !== 'win32') {
      assert.equal(fs.statSync(res.policyPath).mode & 0o777, 0o600);
      assert.equal(fs.statSync(res.principalPath).mode & 0o777, 0o600);
    }

    // 3. Resolves cleanly with strict: true and refund approval gate on by default
    const loaded = resolveStrictKernelConfig({ stateDir: dir, strict: true, env: {} });
    assert.equal(loaded.strict, true);
    assert.equal(loaded.storeId, 'store:acme-prod');
    assert.equal(loaded.principal.id, 'agent:acme-ops');
    assert.equal(loaded.principal.tenant_id, 'tenant:acme');
    assert.equal(loaded.policy.commands['payments.create_refund'].requires_approval, true);
    assert.equal(loaded.policy.commands['checkout.commit'].requires_approval, false);

    // 4. Refuses overwrite without --force
    assert.throws(
      () => initStrictKernelFiles({ stateDir: dir, storeId: 'store:other' }),
      /already exists.*--force/i,
    );

    // 5. Overwrites cleanly with force: true and requireRefundApproval: false
    const forced = initStrictKernelFiles({
      stateDir: dir,
      storeId: 'store:acme-v2',
      requireRefundApproval: false,
      force: true,
    });
    assert.equal(forced.overwritten, true);
    const reloaded = resolveStrictKernelConfig({ stateDir: dir, strict: true, env: {} });
    assert.equal(reloaded.storeId, 'store:acme-v2');
    assert.equal(reloaded.policy.commands['payments.create_refund'].requires_approval, false);

    // 6. Service unit generators propagate --strict cleanly
    const systemd = generateSystemdServiceUnit({
      serverBinPath: '/usr/local/bin/stateset-server',
      stateDir: dir,
      dbPath: path.join(dir, 'store.db'),
      allowApply: true,
      strict: true,
    });
    assert.match(systemd, /--apply --strict/);
    const launchd = generateLaunchdPlist({
      serverBinPath: '/usr/local/bin/stateset-server',
      stateDir: dir,
      dbPath: path.join(dir, 'store.db'),
      allowApply: true,
      strict: true,
    });
    assert.match(launchd, /<string>--strict<\/string>/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
    fs.rmSync(emptyDir, { recursive: true, force: true });
  }
});

test('inbound webhook verifier enforces Stripe timestamp skew, exact BigInt decimals, and atomic deduplication', () => {
  // 1. Exact BigInt minor-unit decimal conversion
  assert.equal(minorUnitsToDecimal(4999, 'usd'), '49.99');
  assert.equal(minorUnitsToDecimal(5, 'USD'), '0.05');
  assert.equal(minorUnitsToDecimal(1500, 'JPY'), '1500');
  assert.equal(minorUnitsToDecimal(12345, 'KWD'), '12.345');
  assert.equal(minorUnitsToDecimal(0, 'USD'), null);
  assert.equal(minorUnitsToDecimal(-100, 'USD'), null);
  assert.equal(minorUnitsToDecimal(12.34, 'USD'), null);

  // 2. Stripe signature freshness + multi-v1 key rotation
  const secret = 'whsec_unit_test_secret';
  const body = Buffer.from(JSON.stringify({ id: 'evt_1', type: 'payment_intent.succeeded' }));
  const nowMs = 1_700_000_000_000;
  const freshTs = Math.floor(nowMs / 1000) - 30;
  const staleTs = Math.floor(nowMs / 1000) - 600;
  const freshSig = crypto
    .createHmac('sha256', secret)
    .update(`${freshTs}.${body.toString('utf8')}`)
    .digest('hex');
  const staleSig = crypto
    .createHmac('sha256', secret)
    .update(`${staleTs}.${body.toString('utf8')}`)
    .digest('hex');

  assert.deepEqual(
    verifyInboundWebhookSignature(
      body,
      { 'stripe-signature': `t=${freshTs},v1=0000dead,v1=${freshSig}` },
      secret,
      { nowMs },
    ),
    { ok: true, scheme: 'stripe' },
  );
  assert.deepEqual(
    verifyInboundWebhookSignature(
      body,
      { 'stripe-signature': `t=${staleTs},v1=${staleSig}` },
      secret,
      {
        nowMs,
      },
    ),
    { ok: false, reason: 'timestamp_expired' },
  );

  // 3. Checkout.com Cko-Signature verification
  const ckoSig = crypto.createHmac('sha256', secret).update(body).digest('hex');
  assert.deepEqual(verifyInboundWebhookSignature(body, { 'cko-signature': ckoSig }, secret), {
    ok: true,
    scheme: 'checkout-com',
  });

  // 4. Event ID extraction & Stripe normalization
  assert.equal(
    extractInboundWebhookEventId({ 'x-shopify-webhook-id': 'sh_wh_42' }, { id: 'fallback' }),
    'sh_wh_42',
  );
  assert.equal(extractInboundWebhookEventId({}, { id: 'evt_stripe_99' }), 'evt_stripe_99');

  const parsed = parseReconcilablePaymentEvent({
    eventType: 'payment_intent.succeeded',
    payload: {
      id: 'evt_stripe_99',
      type: 'payment_intent.succeeded',
      data: {
        object: {
          id: 'pi_123',
          amount_received: 7525,
          currency: 'usd',
          metadata: { order_id: 'ord_abc' },
        },
      },
    },
  });
  assert.equal(parsed.kind, 'payment_completed');
  assert.equal(parsed.orderId, 'ord_abc');
  assert.equal(parsed.amount, '75.25');
  assert.equal(parsed.currency, 'USD');

  // 5. Atomic deduplication in ServerStateStore
  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    const first = store.recordWebhookEvent({
      source: 'stripe',
      eventType: 'payment_intent.succeeded',
      externalEventId: 'evt_dedup_1',
      payload: { id: 'evt_dedup_1' },
    });
    assert.equal(first.duplicate, false);

    const second = store.recordWebhookEvent({
      source: 'stripe',
      eventType: 'payment_intent.succeeded',
      externalEventId: 'evt_dedup_1',
      payload: { id: 'evt_dedup_1' },
    });
    assert.equal(second.duplicate, true);
    assert.equal(second.id, first.id);
    assert.equal(store.listWebhookEvents({ source: 'stripe' }).length, 1);
  } finally {
    store.close();
  }
});

test('Autonomous Ops Playbooks map idempotently onto persistent schedules with interval validation', () => {
  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    const initial = listPlaybooksWithState(store);
    assert.equal(initial.length, OPS_PLAYBOOKS.length);
    assert.ok(initial.every((pb) => pb.enabled === false));

    const enabled = enablePlaybook(store, 'low-stock-watchdog', { intervalMinutes: 120 });
    assert.equal(enabled.enabled, true);
    assert.equal(enabled.intervalMinutes, 120);
    assert.equal(enabled.scheduleId, 'sched_pb_low-stock-watchdog');
    assert.ok(enabled.nextRunAt);

    // Re-enabling updates the existing schedule without duplicating rows
    const updated = enablePlaybook(store, 'low-stock-watchdog', { intervalMinutes: 180 });
    assert.equal(updated.intervalMinutes, 180);
    assert.equal(store.listSchedules().length, 1);

    // Rejects invalid interval or unknown playbook ID
    assert.throws(
      () => enablePlaybook(store, 'low-stock-watchdog', { intervalMinutes: 0 }),
      /between 1 and 43200/,
    );
    assert.throws(() => enablePlaybook(store, 'nonexistent'), /Unknown playbook/);

    const disabled = disablePlaybook(store, 'low-stock-watchdog');
    assert.equal(disabled.enabled, false);
    assert.equal(disabled.nextRunAt, null);
  } finally {
    store.close();
  }
});

test('Storefront exact BigInt quote engine and global currency config enforce zero-float math and validation', () => {
  // 1. USD: 2 x $29.99 = $59.98; 20% off = $12.00 (11.996 half-up); taxable = $47.98; 8.25% tax = $3.96; ship = $5.00; total = $56.94
  const usd = calculateStorefrontQuote({
    lineItems: [{ sku: 'SKU-1', name: 'Mug', quantity: 2, unitPrice: '29.99' }],
    currency: 'USD',
    taxRateBps: 825,
    shippingFlatRate: '5.00',
    freeShippingThreshold: '75.00',
    promotion: {
      id: 'p1',
      name: 'VIP20',
      status: 'active',
      promotionType: 'percentageoff',
      percentageOff: 0.2,
    },
    couponCode: 'VIP20',
  });
  assert.equal(usd.subtotal, '59.98');
  assert.equal(usd.discountAmount, '12.00');
  assert.equal(usd.shippingAmount, '5.00');
  assert.equal(usd.freeShippingApplied, false);
  assert.equal(usd.taxAmount, '3.96');
  assert.equal(usd.total, '56.94');

  // 2. JPY (0 decimals) with 10% consumption tax and free shipping threshold met
  const jpy = calculateStorefrontQuote({
    lineItems: [{ sku: 'JP-1', name: 'Matcha', quantity: 3, unitPrice: '1500' }],
    currency: 'JPY',
    taxRateBps: 1000,
    shippingFlatRate: '500',
    freeShippingThreshold: '4000',
  });
  assert.equal(jpy.subtotal, '4500');
  assert.equal(jpy.shippingAmount, '0');
  assert.equal(jpy.freeShippingApplied, true);
  assert.equal(jpy.taxAmount, '450');
  assert.equal(jpy.total, '4950');

  // 3. KWD (3 decimals) & fixed discount capped at subtotal (never negative)
  const kwd = calculateStorefrontQuote({
    lineItems: [{ sku: 'KW-1', name: 'Dates', quantity: 2, unitPrice: '12.500' }],
    currency: 'KWD',
    shippingFlatRate: '2.000',
    promotion: {
      id: 'p2',
      name: 'HUGE',
      status: 'active',
      promotionType: 'fixedamountoff',
      fixedAmountOff: '99.000',
    },
  });
  assert.equal(kwd.subtotal, '25.000');
  assert.equal(kwd.discountAmount, '25.000');
  assert.equal(kwd.total, '2.000');

  // 4. Config validation & SQLite persistence
  assert.throws(() => normalizeStorefrontConfigPatch({ currency: 'US' }), /ISO-4217/);
  assert.throws(() => normalizeStorefrontConfigPatch({ accentColor: 'red;x:1' }), /hex color/);
  assert.throws(() => normalizeStorefrontConfigPatch({ taxRateBps: 9000 }), /between 0 and 5000/);

  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    const saved = store.updateStorefrontConfig(
      {
        storeName: 'Tokyo Roasters',
        currency: 'jpy',
        locale: 'ja-JP',
        taxRateBps: 1000,
        shippingFlatRate: '600',
        freeShippingThreshold: '5000',
      },
      'admin',
    );
    assert.equal(saved.currency, 'JPY');
    assert.equal(saved.shippingFlatRate, '600');
    assert.equal(store.getStorefrontConfig().storeName, 'Tokyo Roasters');
  } finally {
    store.close();
  }
});

test('CSV importer parses Shopify multi-variant exports, generic catalogs, and customers safely', () => {
  assert.equal(normalizePriceString('$1,249.99'), '1249.99');
  assert.equal(normalizePriceString('¥1800'), '1800');
  assert.equal(normalizePriceString('€29.50 EUR'), '29.50');
  assert.equal(normalizePriceString('-5.00'), null);
  assert.equal(normalizePriceString('free'), null);
  assert.equal(
    stripHtmlToText('<p>Fresh <b>matcha</b>,<br/>stone-ground &amp; pure.</p>'),
    'Fresh matcha, stone-ground & pure.',
  );

  // 1. Shopify multi-variant export with UTF-8 BOM, multiline quoted HTML, image-only row, and blank SKU fallback
  const shopifyCsv = [
    '\uFEFFHandle,Title,Body (HTML),Status,Option1 Value,Variant SKU,Variant Price,Variant Inventory Qty',
    'kyoto-matcha,Kyoto Ceremonial Matcha,"<p>First-harvest Uji tea,<br>rich umami.</p>",active,30g Tin,MAT-30,28.50,12',
    'kyoto-matcha,,,active,100g Tin,,74.00,5',
    'kyoto-matcha,,,,,,"",',
    'bad-row,Broken Item,,active,Default,BAD-1,not-a-price,3',
  ].join('\r\n');

  const parsedProd = parseProductsCsv(shopifyCsv);
  assert.equal(parsedProd.format, 'shopify');
  assert.equal(parsedProd.products.length, 1);
  assert.equal(parsedProd.errors.length, 1);
  assert.equal(parsedProd.errors[0].field, 'Variant Price');
  assert.equal(parsedProd.products[0].name, 'Kyoto Ceremonial Matcha');
  assert.equal(parsedProd.products[0].description, 'First-harvest Uji tea, rich umami.');
  assert.equal(parsedProd.products[0].variants.length, 2);
  assert.equal(parsedProd.products[0].variants[0].sku, 'MAT-30');
  assert.equal(parsedProd.products[0].variants[0].price, '28.50');
  assert.equal(parsedProd.products[0].variants[0].stock, 12);
  assert.equal(parsedProd.products[0].variants[1].sku, 'KYOTO-MATCHA-2');
  assert.equal(parsedProd.products[0].variants[1].price, '74.00');

  // 2. Generic flat CSV
  const genericCsv = [
    'sku,name,price,stock,description,status',
    'MUG-01,Ceramic Mug,19.95,20,"Handcrafted, glazed",active',
    'MUG-02,Draft Mug,15.00,0,Coming soon,draft',
  ].join('\n');
  const gen = parseProductsCsv(genericCsv);
  assert.equal(gen.format, 'generic');
  assert.equal(gen.products.length, 2);
  assert.equal(gen.products[0].description, 'Handcrafted, glazed');
  assert.equal(gen.products[1].status, 'draft');

  // 3. Shopify customers CSV with deduplication and invalid email capture
  const custCsv = [
    'First Name,Last Name,Email,Phone,Accepts Marketing',
    'Hana,Sato,HANA@example.jp,+81-3-5555-0100,yes',
    'Hana,Sato,hana@example.jp,+81-3-5555-0100,yes',
    'Bad,Email,not-an-email,,no',
  ].join('\n');
  const cust = parseCustomersCsv(custCsv);
  assert.equal(cust.format, 'shopify');
  assert.equal(cust.customers.length, 1);
  assert.equal(cust.customers[0].email, 'hana@example.jp');
  assert.equal(cust.errors.length, 1);
});

test('Payment checkout rail converts exact minor units, deducts gift cards, and computes tamper-evident receipts', () => {
  // 1. Exact BigInt minor-unit conversion (0/2/3-decimal world currencies)
  assert.equal(decimalToMinorUnits('82.66', 'EUR'), 8266);
  assert.equal(decimalToMinorUnits('0.05', 'USD'), 5);
  assert.equal(decimalToMinorUnits('4950', 'JPY'), 4950);
  assert.equal(decimalToMinorUnits('12.345', 'KWD'), 12345);
  assert.throws(() => decimalToMinorUnits('-1.00', 'USD'));

  // 2. Partial & full Gift Card exact-decimal quote deduction + currency guard
  const partial = calculateStorefrontQuote({
    lineItems: [{ sku: 'GC-1', name: 'Kettle', quantity: 1, unitPrice: '60.00' }],
    currency: 'USD',
    taxRateBps: 1000,
    giftCard: {
      id: 'gc_1',
      code: 'GIFT-25',
      currentBalance: '25.00',
      currency: 'USD',
      status: 'active',
    },
  });
  assert.equal(partial.total, '66.00');
  assert.equal(partial.giftCardApplied, '25.00');
  assert.equal(partial.amountDue, '41.00');
  assert.equal(partial.appliedGiftCard.remainingBalance, '0.00');

  const full = calculateStorefrontQuote({
    lineItems: [{ sku: 'GC-1', name: 'Kettle', quantity: 1, unitPrice: '20.00' }],
    currency: 'USD',
    giftCard: {
      id: 'gc_2',
      code: 'GIFT-50',
      currentBalance: '50.00',
      currency: 'USD',
      status: 'active',
    },
  });
  assert.equal(full.giftCardApplied, '20.00');
  assert.equal(full.amountDue, '0.00');
  assert.equal(full.appliedGiftCard.remainingBalance, '30.00');

  const wrongCur = calculateStorefrontQuote({
    lineItems: [{ sku: 'GC-1', name: 'Kettle', quantity: 1, unitPrice: '20.00' }],
    currency: 'EUR',
    giftCard: {
      id: 'gc_3',
      code: 'GIFT-USD',
      currentBalance: '50.00',
      currency: 'USD',
      status: 'active',
    },
  });
  assert.equal(wrongCur.giftCardApplied, '0.00');
  assert.equal(wrongCur.appliedGiftCard, null);

  // 3. Stripe Checkout form body binds order metadata & exact amountDue minor units
  const stripeForm = buildStripeCheckoutFormBody({
    order: { id: 'ord_123', orderNumber: 'ORD-1001' },
    quote: partial,
    customerEmail: 'buyer@example.com',
    successUrl: 'https://shop.example/shop?paid=1',
    cancelUrl: 'https://shop.example/shop?cancelled=1',
    storeName: 'Kettle Works',
  });
  assert.equal(stripeForm.amountMinor, 4100);
  assert.equal(stripeForm.body.get('line_items[0][price_data][unit_amount]'), '4100');
  assert.equal(stripeForm.body.get('metadata[order_id]'), 'ord_123');
  assert.equal(stripeForm.body.get('payment_intent_data[metadata][order_id]'), 'ord_123');

  // 4. Canonical SHA-256 receipt digest detects tampering
  const r1 = {
    orderId: 'ord_123',
    orderNumber: 'ORD-1001',
    currency: 'USD',
    totalAmount: '66.00',
    amountDue: '41.00',
    giftCardApplied: '25.00',
    items: [{ sku: 'GC-1', name: 'Kettle', quantity: 1, unitPrice: '60.00' }],
    createdAt: '2026-12-08T00:00:00Z',
  };
  const d1 = computeOrderReceiptDigest(r1);
  const d1Again = computeOrderReceiptDigest(r1);
  const dTampered = computeOrderReceiptDigest({ ...r1, totalAmount: '65.00' });
  assert.match(d1, /^sha256:[0-9a-f]{64}$/);
  assert.equal(d1, d1Again);
  assert.notEqual(d1, dTampered);
});

test('Storefront i18n (18 global languages + Arabic RTL + Traditional Chinese) and SEO JSON-LD/sitemap/robots sanitize outputs safely', () => {
  assert.equal(SUPPORTED_STOREFRONT_LANGS.length, 18);
  assert.equal(resolveStorefrontLanguage({ locale: 'ja-JP' }).lang, 'ja');
  assert.equal(resolveStorefrontLanguage({ locale: 'ko-KR' }).lang, 'ko');
  assert.equal(resolveStorefrontLanguage({ locale: 'hi-IN' }).lang, 'hi');
  assert.equal(resolveStorefrontLanguage({ locale: 'id-ID' }).lang, 'id');
  assert.equal(resolveStorefrontLanguage({ locale: 'th-TH' }).lang, 'th');
  assert.equal(resolveStorefrontLanguage({ locale: 'vi-VN' }).lang, 'vi');
  assert.equal(resolveStorefrontLanguage({ locale: 'ms-MY' }).lang, 'ms');
  assert.equal(resolveStorefrontLanguage({ locale: 'zh-TW' }).lang, 'zh-tw');
  assert.equal(resolveStorefrontLanguage({ locale: 'zh-HK' }).lang, 'zh-tw');
  assert.equal(resolveStorefrontLanguage({ locale: 'it-IT' }).lang, 'it');
  assert.equal(resolveStorefrontLanguage({ locale: 'nl-NL' }).lang, 'nl');
  assert.equal(resolveStorefrontLanguage({ locale: 'sw-KE' }).lang, 'sw');
  assert.equal(resolveStorefrontLanguage({ locale: 'de-DE' }).dir, 'ltr');
  const ar = resolveStorefrontLanguage({ locale: 'ar-SA' });
  assert.equal(ar.lang, 'ar');
  assert.equal(ar.dir, 'rtl');
  assert.equal(resolveStorefrontLanguage({ lang: 'es', locale: 'en-US' }).lang, 'es');
  assert.equal(resolveStorefrontLanguage({ lang: 'xx', locale: 'zz-ZZ' }).lang, 'en');

  // Script-breakout neutralization in JSON-LD
  const safe = serializeSafeJsonLd({ name: 'Mug </script><script>alert(1)</script>' });
  assert.ok(!safe.includes('</script>'));
  assert.match(safe, /\\u003c\/script\\u003e/);

  const catalogLd = buildStorefrontCatalogJsonLd({
    storeName: 'Global Shop',
    origin: 'https://shop.example',
    currency: 'EUR',
    products: [{ sku: 'EU-1', name: 'Espresso', price: '18.50', inStock: true }],
  });
  assert.equal(catalogLd['@graph'][0]['@type'], 'Store');
  assert.equal(catalogLd['@graph'][1].itemListElement[0].item.offers.priceCurrency, 'EUR');

  const prodLd = buildProductPageJsonLd({
    storeName: 'Global Shop',
    origin: 'https://shop.example',
    currency: 'EUR',
    product: { sku: 'EU-1', name: 'Espresso', price: '18.50', inStock: false },
  });
  assert.equal(prodLd.offers.availability, 'https://schema.org/OutOfStock');

  const xml = buildSitemapXml({
    origin: 'https://shop.example',
    storefrontEnabled: true,
    products: [{ sku: 'EU-1' }],
  });
  assert.match(xml, /https:\/\/shop\.example\/shop\/p\/EU-1/);
  assert.match(xml, /\/\.well-known\/agent-commerce\.json/);

  const robots = buildRobotsTxt({ origin: 'https://shop.example', storefrontEnabled: true });
  assert.match(robots, /Allow: \/shop/);
  assert.match(robots, /Disallow: \/api\/server\//);
  assert.match(robots, /Sitemap: https:\/\/shop\.example\/sitemap\.xml/);
});

test('POS cash tender calculator computes exact BigInt change due across USD, JPY, and KWD', () => {
  const usd = calculateCashChange('17.35', '20.00', 'USD');
  assert.equal(usd.sufficient, true);
  assert.equal(usd.changeDue, '2.65');
  assert.equal(usd.shortfall, '0.00');

  const short = calculateCashChange('17.35', '15.00', 'USD');
  assert.equal(short.sufficient, false);
  assert.equal(short.shortfall, '2.35');

  const jpy = calculateCashChange('1850', '2000', 'JPY');
  assert.equal(jpy.sufficient, true);
  assert.equal(jpy.changeDue, '150');

  const kwd = calculateCashChange('4.125', '5.000', 'KWD');
  assert.equal(kwd.sufficient, true);
  assert.equal(kwd.changeDue, '0.875');
});

test('TransactionalEmailService blocks SSRF webhook URLs, escapes XSS, masks keys, and captures emails cleanly', async () => {
  assert.throws(
    () =>
      normalizeEmailConfigPatch({
        provider: 'webhook',
        webhookUrl: 'http://169.254.169.254/latest',
      }),
    /Blocked outbound webhook host/,
  );
  assert.equal(
    escapeEmailHtml('<script>alert(1)</script>'),
    '&lt;script&gt;alert(1)&lt;/script&gt;',
  );

  const rendered = renderOrderConfirmationEmail({
    storeName: 'Safe <Shop>',
    orderNumber: 'ORD-100',
    customerName: '<img src=x>',
    currency: 'USD',
    items: [{ sku: 'SKU-1', name: 'Beans', quantity: 2, lineTotal: '40.00' }],
    subtotal: '40.00',
    shippingAmount: '5.00',
    taxAmount: '3.20',
    total: '48.20',
  });
  assert.doesNotMatch(rendered.html, /<script>|<img src=x>/);
  assert.match(rendered.html, /&lt;img src=x&gt;/);

  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    store.updateEmailConfig(
      { provider: 'capture', fromEmail: 'shop@example.com', apiKey: 're_secret_1234567890' },
      'admin',
    );
    const svc = new TransactionalEmailService({ store });
    const pub = svc.getPublicConfig();
    assert.equal(pub.configured, true);
    assert.equal(pub.hasApiKey, true);
    assert.doesNotMatch(pub.apiKeyMasked, /123456/);

    const sent = await svc.send({
      to: 'buyer@example.com',
      subject: rendered.subject,
      html: rendered.html,
      text: rendered.text,
      template: 'order_confirmation',
    });
    assert.equal(sent.sent, true);
    assert.equal(sent.delivery.status, 'captured');
    assert.equal(store.listEmailDeliveries().length, 1);
  } finally {
    store.close();
  }
});

test('ProductMediaStorage validates raster magic bytes, blocks SVG/XSS & path traversal, and stores content-addressed images', () => {
  const png1x1 = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
    'base64',
  );
  assert.deepEqual(detectSafeImageFormat(png1x1), { ext: 'png', contentType: 'image/png' });
  assert.equal(detectSafeImageFormat(Buffer.from('<svg onload=alert(1)></svg>')), null);
  assert.equal(detectSafeImageFormat(Buffer.from('<html>not an image</html>')), null);

  const storage = new ProductMediaStorage({ mediaDir: null });
  const saved = storage.saveImage(
    decodeBase64Image(`data:image/png;base64,${png1x1.toString('base64')}`),
  );
  assert.match(saved.url, /^\/media\/[a-f0-9]{24}\.png$/);
  assert.equal(saved.contentType, 'image/png');
  const fetched = storage.getImage(saved.filename);
  assert.ok(fetched);
  assert.equal(fetched.bytes, png1x1.length);

  // Path traversal & SVG rejection
  assert.equal(storage.getImage('../etc/passwd'), null);
  assert.equal(storage.getImage('a'.repeat(24) + '.svg'), null);
  assert.throws(
    () => storage.saveImage(Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"></svg>')),
    /SVG is disallowed/i,
  );
});

test('Regional tax tables & zone-based shipping calculate exact BigInt rates by country/state precedence', () => {
  const rules = [
    normalizeTaxRule({ countryCode: 'US', regionCode: 'CA', rateBps: 825, label: 'CA Sales Tax' }),
    normalizeTaxRule({ countryCode: 'US', rateBps: 500, label: 'US Default Tax' }),
    normalizeTaxRule({ countryCode: 'DE', rateBps: 1900, label: 'DE VAT', taxShipping: true }),
    normalizeTaxRule({ countryCode: '*', rateBps: 0, label: 'Tax Exempt' }),
  ];

  const ca = resolveRegionalTaxRule({
    taxRules: rules,
    countryCode: 'US',
    regionCode: 'CA',
    defaultTaxRateBps: 100,
  });
  assert.equal(ca.rateBps, 825);
  assert.equal(ca.matched, 'country_region');

  const tx = resolveRegionalTaxRule({
    taxRules: rules,
    countryCode: 'US',
    regionCode: 'TX',
    defaultTaxRateBps: 100,
  });
  assert.equal(tx.rateBps, 500);
  assert.equal(tx.matched, 'country');

  const de = resolveRegionalTaxRule({ taxRules: rules, countryCode: 'DE', defaultTaxRateBps: 100 });
  assert.equal(de.rateBps, 1900);
  assert.equal(de.taxShipping, true);

  const zones = [
    normalizeShippingZone({
      id: 'na',
      name: 'North America',
      countries: ['US', 'CA'],
      methods: [
        {
          id: 'standard',
          name: 'Standard',
          flatRate: '5.00',
          perItemRate: '1.50',
          freeShippingThreshold: '100.00',
        },
        { id: 'express', name: 'Express 2-Day', flatRate: '18.00', perItemRate: '0.00' },
      ],
    }),
    normalizeShippingZone({
      id: 'intl',
      name: 'International',
      countries: ['*'],
      methods: [{ id: 'dhl', name: 'DHL Global', flatRate: '25.00', perItemRate: '2.00' }],
    }),
  ];

  // 2 items @ $30 = $60 subtotal -> US standard = $5 + 2 * $1.50 = $8.00
  const usStd = resolveZoneShippingOptions({
    shippingZones: zones,
    countryCode: 'US',
    shippingMethodId: 'standard',
    discountedSubtotalScaled: parseDecimalToScaled('60.00'),
    totalItemQty: 2,
    currency: 'USD',
  });
  assert.equal(usStd.zoneId, 'na');
  assert.equal(usStd.selectedMethod.amount, '8.00');
  assert.equal(usStd.availableMethods.length, 2);

  // Express selected -> $18.00
  const usExp = resolveZoneShippingOptions({
    shippingZones: zones,
    countryCode: 'US',
    shippingMethodId: 'express',
    discountedSubtotalScaled: parseDecimalToScaled('60.00'),
    totalItemQty: 2,
    currency: 'USD',
  });
  assert.equal(usExp.selectedMethod.amount, '18.00');

  // Germany matches wildcard International zone -> $25 + 2*$2 = $29.00, and DE VAT taxes shipping too!
  const deShip = resolveZoneShippingOptions({
    shippingZones: zones,
    countryCode: 'DE',
    discountedSubtotalScaled: parseDecimalToScaled('60.00'),
    totalItemQty: 2,
    currency: 'USD',
  });
  assert.equal(deShip.zoneId, 'intl');
  assert.equal(deShip.selectedMethod.amount, '29.00');

  // Compound tax on shipping ($60 + $29 = $89 * 19% = $16.91 -> total $105.91)
  const deQuote = calculateStorefrontQuote({
    lineItems: [{ sku: 'A', name: 'Item A', quantity: 2, unitPrice: '30.00' }],
    currency: 'USD',
    taxRateBps: 1900,
    taxLabel: 'DE VAT',
    taxShipping: true,
    shippingFlatRate: '25.00',
    shippingPerItemRate: '2.00',
  });
  assert.equal(deQuote.shippingAmount, '29.00');
  assert.equal(deQuote.taxAmount, '16.91');
  assert.equal(deQuote.total, '105.91');
});

test('ServerStateStore customer OTP enforces 6-digit one-time verification, 5-attempt lockout, and session revocation', () => {
  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    const otp = store.createCustomerOtpCode('Ada@Example.com');
    assert.match(otp.code, /^\d{6}$/);
    assert.equal(otp.email, 'ada@example.com');

    // Wrong code increments attempts and rejects
    const bad = store.verifyCustomerOtpCode('ada@example.com', '000000');
    assert.equal(bad.ok, false);
    assert.equal(bad.reason, 'invalid_code');

    // Correct code verifies once and is consumed immediately
    const ok = store.verifyCustomerOtpCode('ada@example.com', otp.code);
    assert.equal(ok.ok, true);
    const replay = store.verifyCustomerOtpCode('ada@example.com', otp.code);
    assert.equal(replay.ok, false);

    // 5 bad guesses lock out the OTP
    const otp2 = store.createCustomerOtpCode('lock@example.com');
    const wrong = otp2.code === '111111' ? '222222' : '111111';
    for (let i = 0; i < 5; i += 1) {
      assert.equal(store.verifyCustomerOtpCode('lock@example.com', wrong).reason, 'invalid_code');
    }
    assert.equal(
      store.verifyCustomerOtpCode('lock@example.com', otp2.code).reason,
      'too_many_attempts',
    );

    // Session lifecycle
    const sess = store.createCustomerSession('ada@example.com');
    assert.match(sess.token, /^ss_cust_[0-9a-f]{48}$/);
    assert.equal(store.findCustomerSession(sess.token)?.email, 'ada@example.com');
    assert.equal(store.deleteCustomerSession(sess.token), true);
    assert.equal(store.findCustomerSession(sess.token), null);
  } finally {
    store.close();
  }
});

test('deploy/icommerce-server bundle contracts, preview-first defaults, and bash syntax are valid', () => {
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
  const deployDir = path.join(repoRoot, 'deploy', 'icommerce-server');
  const entrypoint = path.join(deployDir, 'entrypoint.sh');
  const installSh = path.join(deployDir, 'install.sh');

  // 1. Both shell scripts pass bash -n
  for (const scriptPath of [entrypoint, installSh]) {
    const res = spawnSync('bash', ['-n', scriptPath], { encoding: 'utf8' });
    assert.equal(res.status, 0, `${path.basename(scriptPath)} failed bash -n: ${res.stderr}`);
  }

  // 2. Entrypoint supports both true and 1 boolean env vars and canonical state/host/port vars
  const entryText = fs.readFileSync(entrypoint, 'utf8');
  assert.match(entryText, /is_truthy\(\)/);
  assert.match(entryText, /1 \| true \| yes \| on/);

  // 3. fly.toml references the local Dockerfile and canonical preview-first env vars
  const flyText = fs.readFileSync(path.join(deployDir, 'fly.toml'), 'utf8');
  assert.match(flyText, /dockerfile\s*=\s*"Dockerfile"/);
  assert.ok(fs.existsSync(path.join(deployDir, 'Dockerfile')));
  assert.match(flyText, /STATESET_SERVER_STATE_DIR\s*=\s*"\/data\/state"/);
  assert.match(flyText, /STATESET_APPLY\s*=\s*"false"/);
  assert.match(flyText, /STATESET_STRICT\s*=\s*"true"/);

  // 4. install.sh copies bundle assets into INSTALL_DIR and defaults STATESET_APPLY=false
  const installText = fs.readFileSync(installSh, 'utf8');
  assert.match(installText, /STATESET_APPLY="\$\{STATESET_APPLY:-false\}"/);
  assert.match(installText, /STATESET_STRICT=true/);
  assert.match(installText, /docker compose --profile public-https up -d --build/);

  // 5. Caddyfile enforces strict public allowlist and 403s admin/POS/MCP routes
  const caddyText = fs.readFileSync(path.join(deployDir, 'Caddyfile'), 'utf8');
  for (const allowed of [
    '/shop',
    '/shop/*',
    '/pay/*',
    '/media/*',
    '/api/storefront/*',
    '/.well-known/agent-commerce.json',
    '/health',
  ]) {
    assert.ok(caddyText.includes(allowed), `Caddyfile must allow ${allowed}`);
  }
  assert.match(caddyText, /respond .* 403/);
});

test('ServerStateStore manages back-in-stock alerts with atomic claim, shareable payment links, and product categories', () => {
  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    // 1. Back-in-stock alerts: idempotent subscribe + atomic claim prevents duplicate restock emails
    const a1 = store.subscribeStockAlert({
      sku: 'MUG-01',
      email: 'Shopper@Example.com',
      productName: 'Ceramic <Mug>',
    });
    assert.equal(a1.email, 'shopper@example.com');
    assert.equal(a1.status, 'waiting');
    const a1Dup = store.subscribeStockAlert({
      sku: 'MUG-01',
      email: 'shopper@example.com',
      productName: 'Ceramic <Mug>',
    });
    assert.equal(a1Dup.id, a1.id);
    assert.equal(store.listStockAlerts({ sku: 'MUG-01', status: 'waiting' }).length, 1);

    const claimedFirst = store.claimWaitingStockAlertsForSku('MUG-01');
    assert.equal(claimedFirst.length, 1);
    assert.equal(claimedFirst[0].status, 'notified');
    assert.ok(claimedFirst[0].notifiedAt);
    assert.equal(store.claimWaitingStockAlertsForSku('MUG-01').length, 0);

    const emailDoc = renderBackInStockEmail({
      storeName: 'Pottery <Lab>',
      sku: 'MUG-01',
      productName: 'Ceramic <Mug>',
      productUrl: 'https://shop.example/shop/p/MUG-01',
    });
    assert.match(emailDoc.subject, /Back in Stock/i);
    assert.doesNotMatch(emailDoc.html, /<Mug>|<Lab>/);
    assert.match(emailDoc.html, /Ceramic &lt;Mug&gt;/);

    // 2. Shareable payment links: validation, counters, delete
    assert.throws(
      () =>
        store.createPaymentLink({ title: 'Bad', slug: 'ab', items: [{ sku: 'X', quantity: 1 }] }),
      /slug/i,
    );
    const link = store.createPaymentLink({
      slug: 'Matcha Kit 2026!',
      title: 'Matcha Starter Kit',
      description: 'Whisk + ceremonial tin',
      items: [{ sku: 'UJI-30', quantity: 2 }],
      couponCode: 'save10',
      maxUses: 5,
    });
    assert.equal(link.slug, 'matcha-kit-2026');
    assert.equal(link.couponCode, 'SAVE10');
    assert.equal(link.maxUses, 5);
    assert.equal(link.viewsCount, 0);
    assert.equal(link.usesCount, 0);

    store.recordPaymentLinkView('matcha-kit-2026');
    store.recordPaymentLinkUse('matcha-kit-2026');
    const fetched = store.getPaymentLinkBySlug('matcha-kit-2026');
    assert.equal(fetched.viewsCount, 1);
    assert.equal(fetched.usesCount, 1);
    assert.equal(store.deletePaymentLink('matcha-kit-2026'), true);
    assert.equal(store.getPaymentLinkBySlug('matcha-kit-2026'), null);

    // 3. Product categories metadata
    store.setProductCategory('UJI-30', 'Matcha');
    store.setProductCategory('MUG-01', 'Ceramics');
    const catMap = store.getProductCategoryMap();
    assert.equal(catMap.get('UJI-30'), 'Matcha');
    assert.equal(catMap.get('MUG-01'), 'Ceramics');
    store.setProductCategory('MUG-01', '');
    assert.equal(store.getProductCategoryMap().has('MUG-01'), false);
  } finally {
    store.close();
  }
});

test('Tax-inclusive BigInt quote math & all 12 Global Regional Launchpad profiles work accurately', () => {
  // 1. DACH Germany 19% MwSt tax-inclusive: €119.00 item -> €19.00 extracted MwSt, total stays €119.00
  const deQuote = calculateStorefrontQuote({
    lineItems: [{ sku: 'DE-1', name: 'Kaffeemaschine', quantity: 1, unitPrice: '119.00' }],
    currency: 'EUR',
    pricesIncludeTax: true,
    taxRateBps: 1900,
    taxLabel: 'Germany MwSt',
    taxShipping: true,
    shippingFlatRate: '0.00',
  });
  assert.equal(deQuote.pricesIncludeTax, true);
  assert.equal(deQuote.taxAmount, '19.00');
  assert.equal(deQuote.total, '119.00');

  // 2. Japan 10% Consumption Tax inclusive (0-decimal JPY): ¥1,100 -> ¥100 tax, total ¥1,100
  const jpQuote = calculateStorefrontQuote({
    lineItems: [{ sku: 'JP-1', name: 'Matcha', quantity: 1, unitPrice: '1100' }],
    currency: 'JPY',
    pricesIncludeTax: true,
    taxRateBps: 1000,
    taxShipping: true,
    shippingFlatRate: '0',
  });
  assert.equal(jpQuote.taxAmount, '100');
  assert.equal(jpQuote.total, '1100');

  // 3. Australia 10% GST inclusive + shipping taxed: A$55 item + A$11 ship = A$66 -> A$6.00 GST, total A$66.00
  const auQuote = calculateStorefrontQuote({
    lineItems: [{ sku: 'AU-1', name: 'Flat White Beans', quantity: 1, unitPrice: '55.00' }],
    currency: 'AUD',
    pricesIncludeTax: true,
    taxRateBps: 1000,
    taxShipping: true,
    shippingFlatRate: '11.00',
  });
  assert.equal(auQuote.taxAmount, '6.00');
  assert.equal(auQuote.total, '66.00');

  // 4. All 12 world regions resolve cleanly (including aliases) and apply cleanly to SQLite store
  const profiles = listRegionalProfiles();
  assert.equal(profiles.length, 12);
  for (const alias of [
    'us',
    'brazil',
    'southeast-asia',
    'cn',
    'jp',
    'south-korea',
    'in',
    'middle-east',
    'europe',
    'germany',
    'kenya',
    'anz',
  ]) {
    assert.ok(resolveRegionalProfile(alias), `Alias "${alias}" must resolve to a regional profile`);
  }

  const store = new ServerStateStore({ dbPath: ':memory:' });
  try {
    for (const id of Object.keys(GLOBAL_REGIONAL_PROFILES)) {
      const applied = applyRegionalProfileToStore(store, id, { actor: 'test' });
      assert.equal(applied.region.id, id);
      assert.equal(applied.storefront.currency, GLOBAL_REGIONAL_PROFILES[id].currency);
      assert.equal(
        applied.storefront.pricesIncludeTax,
        GLOBAL_REGIONAL_PROFILES[id].pricesIncludeTax,
      );
      assert.ok(applied.taxRulesCount >= 1, `Region ${id} must seed >= 1 tax rule`);
      assert.ok(applied.shippingZonesCount >= 1, `Region ${id} must seed >= 1 shipping zone`);
    }
  } finally {
    store.close();
  }
});

test('Zero-SaaS local QR payment rails (Pix, UPI, SEPA, PromptPay, PayNow) & statutory compliance (ZATCA, India GST, EU Reverse Charge, UBL 2.1) are standards-compliant', () => {
  // 1. Official ITU-T / EMVCo CRC-16/CCITT-FALSE vector
  assert.equal(crc16CcittFalse('123456789'), '29B1');

  // 2. Brazil Pix EMVCo BR Code
  const pix = buildPixBrCodePayload({
    pixKey: 'loja@stateset.com.br',
    merchantName: 'Café São Paulo',
    merchantCity: 'São Paulo',
    amount: '49.90',
    txid: 'ORD12345',
  });
  assert.ok(pix.startsWith('000201'));
  assert.match(pix, /br\.gov\.bcb\.pix/);
  assert.match(pix, /5303986/);
  assert.match(pix, /540549\.90/);
  const pixBody = pix.slice(0, -4);
  assert.equal(pix.slice(-4), crc16CcittFalse(pixBody));

  // 3. India UPI URI
  const upi = buildUpiPaymentUri({
    vpa: 'chai@okaxis',
    payeeName: 'Darjeeling Tea Co',
    amount: '499.00',
    transactionRef: 'ORD-IN-1',
  });
  assert.ok(upi.startsWith('upi://pay?'));
  assert.match(upi, /pa=chai%40okaxis/);
  assert.match(upi, /am=499\.00/);
  assert.match(upi, /cu=INR/);

  // 4. Europe / DACH SEPA EPC069-12 GiroCode QR
  const sepa = buildSepaEpcQrPayload({
    beneficiaryName: 'Berliner Rösterei GmbH',
    iban: 'DE89 3704 0044 0532 0130 00',
    bic: 'COBADEFFXXX',
    amount: '119.00',
    reference: 'ORD-DE-101',
  });
  assert.ok(sepa.startsWith('BCD\n002\n1\nSCT\nCOBADEFFXXX\n'));
  assert.match(sepa, /DE89370400440532013000/);
  assert.match(sepa, /EUR119\.00/);

  // 5. Thailand PromptPay & Singapore PayNow EMVCo QRs with valid CRC-16
  const pp = buildPromptPayQrPayload({ target: '0812345678', amount: '250.00' });
  assert.match(pp, /A000000677010111/);
  assert.match(pp, /5303764/);
  assert.equal(pp.slice(-4), crc16CcittFalse(pp.slice(0, -4)));

  const pn = buildPayNowQrPayload({
    uen: '202012345K',
    merchantName: 'Lion City Store',
    amount: '88.50',
    reference: 'ORD-SG-9',
  });
  assert.match(pn, /SG\.PAYNOW/);
  assert.match(pn, /5303702/);
  assert.equal(pn.slice(-4), crc16CcittFalse(pn.slice(0, -4)));

  // 6. Saudi ZATCA Phase 1 TLV Base64 QR (verifying multi-byte Arabic UTF-8 length byte!)
  const sellerAr = 'متجر الرياض';
  const zatca = buildZatcaPhase1TlvBase64({
    sellerName: sellerAr,
    vatNumber: '310122393500003',
    timestampIso: '2026-12-08T10:00:00Z',
    totalWithVat: '115.00',
    vatTotal: '15.00',
  });
  const buf = Buffer.from(zatca, 'base64');
  assert.equal(buf[0], 1);
  assert.equal(buf[1], Buffer.byteLength(sellerAr, 'utf8'));
  assert.equal(buf.subarray(2, 2 + buf[1]).toString('utf8'), sellerAr);

  // 7. India GST CGST+SGST exact BigInt split (even on odd paise!) vs IGST
  const intra = computeIndiaGstBreakdown({
    taxAmount: '10.01',
    rateBps: 1800,
    sellerState: 'KA',
    buyerState: 'KA',
  });
  assert.equal(intra.mode, 'intra_state');
  assert.equal(intra.cgstAmount, '5.00');
  assert.equal(intra.sgstAmount, '5.01');
  assert.equal(intra.igstAmount, '0.00');

  const inter = computeIndiaGstBreakdown({
    taxAmount: '18.00',
    rateBps: 1800,
    sellerState: 'KA',
    buyerState: 'MH',
  });
  assert.equal(inter.mode, 'inter_state');
  assert.equal(inter.igstAmount, '18.00');

  // 8. EU Cross-Border B2B Reverse Charge eligibility
  assert.equal(
    isEuReverseChargeEligible({
      sellerCountry: 'DE',
      buyerCountry: 'FR',
      buyerTaxId: 'FR40303265045',
    }),
    true,
  );
  assert.equal(
    isEuReverseChargeEligible({
      sellerCountry: 'DE',
      buyerCountry: 'DE',
      buyerTaxId: 'DE123456789',
    }),
    false,
  );
  assert.equal(
    isEuReverseChargeEligible({
      sellerCountry: 'DE',
      buyerCountry: 'US',
      buyerTaxId: 'FR40303265045',
    }),
    false,
  );

  // 9. EN 16931 / UBL 2.1 / XRechnung XML E-Invoice escapes XML & formats exact decimals
  const xml = renderUbl21EInvoiceXml({
    storeName: 'Rösterei <Berlin> & Co',
    sellerTaxId: 'DE123456789',
    sellerCountry: 'DE',
    order: {
      id: 'ord_1',
      orderNumber: 'ORD-DE-1',
      currency: 'EUR',
      totalAmountExact: '119.00',
      createdAt: '2026-12-08T00:00:00Z',
      items: [{ sku: 'KAF-1', name: 'Espresso <Dark>', quantity: 1, unitPriceExact: '119.00' }],
    },
    customer: { firstName: 'Max', lastName: 'Mustermann' },
    buyerTaxId: 'FR40303265045',
    taxRateBps: 1900,
    pricesIncludeTax: true,
    receiptDigest: 'sha256:abc',
  });
  assert.match(xml, /xrechnung_3\.0/);
  assert.match(xml, /Rösterei &lt;Berlin&gt; &amp; Co/);
  assert.match(xml, /<cbc:TaxAmount currencyID="EUR">19\.00<\/cbc:TaxAmount>/);
  assert.match(xml, /<cbc:TaxExclusiveAmount currencyID="EUR">100\.00<\/cbc:TaxExclusiveAmount>/);
  assert.match(xml, /<cbc:PayableAmount currencyID="EUR">119\.00<\/cbc:PayableAmount>/);
});

test('Regional PSP adapters, cryptographic webhooks (Razorpay/Paystack/MercadoPago/Tap/Toss), BigInt FX, and Global CSV importers work cleanly', async () => {
  assert.equal(listRegionalPaymentAdapters().length, 10);

  // 1. Mock fetch verifying exact minor units & payloads across all 6 regional PSP adapters
  const captured = [];
  const mockFetch = async (url, init) => {
    const bodyObj = JSON.parse(init.body);
    captured.push({ url, headers: init.headers, body: bodyObj });
    if (url.includes('/checkout/preferences')) {
      return new Response(
        JSON.stringify({ id: 'mp_pref_1', init_point: 'https://mp.example/pay/1' }),
        { status: 200 },
      );
    }
    if (url.includes('/v1/payment_links')) {
      return new Response(JSON.stringify({ id: 'plink_1', short_url: 'https://rzp.io/i/abc' }), {
        status: 200,
      });
    }
    if (url.includes('/transaction/initialize')) {
      return new Response(
        JSON.stringify({
          status: true,
          data: { reference: 'ps_ref_1', authorization_url: 'https://checkout.paystack.com/1' },
        }),
        { status: 200 },
      );
    }
    if (url.includes('/mpesa/stkpush')) {
      return new Response(JSON.stringify({ CheckoutRequestID: 'ws_CO_123' }), { status: 200 });
    }
    if (url.includes('/v1/payments/confirm')) {
      return new Response(
        JSON.stringify({ paymentKey: 'pk_kr', orderId: 'ORD-KR-1', status: 'DONE' }),
        {
          status: 200,
        },
      );
    }
    if (url.includes('/v2/charges')) {
      return new Response(
        JSON.stringify({ id: 'chg_tap_1', transaction: { url: 'https://tap.company/pay/1' } }),
        { status: 200 },
      );
    }
    return new Response('{}', { status: 404 });
  };

  const mp = await createMercadoPagoPreference({
    accessToken: 'mp_tok',
    order: { id: 'o1', orderNumber: 'ORD-BR-1' },
    quote: { currency: 'BRL', amountDue: '149.90' },
    customerEmail: 'ana@br.example',
    successUrl: 'https://shop.example/ok',
    cancelUrl: 'https://shop.example/cancel',
    fetchImpl: mockFetch,
  });
  assert.equal(mp.provider, 'mercadopago');
  assert.equal(mp.amountMinor, 14990);

  const rzp = await createRazorpayPaymentLink({
    keyId: 'rzp_test',
    keySecret: 'rzp_sec',
    order: { id: 'o2', orderNumber: 'ORD-IN-1' },
    quote: { currency: 'INR', amountDue: '499.50' },
    customerEmail: 'dev@in.example',
    fetchImpl: mockFetch,
  });
  assert.equal(rzp.provider, 'razorpay');
  assert.equal(rzp.amountMinor, 49950);

  const ps = await createPaystackTransaction({
    secretKey: 'sk_test_ps',
    order: { id: 'o3', orderNumber: 'ORD-NG-1' },
    quote: { currency: 'NGN', amountDue: '25000.00' },
    customerEmail: 'ada@ng.example',
    fetchImpl: mockFetch,
  });
  assert.equal(ps.provider, 'paystack');
  assert.equal(ps.amountMinor, 2500000);

  const mpesa = await initiateMpesaStkPush({
    accessToken: 'mpesa_tok',
    shortCode: '174379',
    passkey: 'pk_test',
    phone: '+254 712 345 678',
    order: { id: 'o4', orderNumber: 'ORD-KE-1' },
    quote: { currency: 'KES', amountDue: '1200.00' },
    callbackUrl: 'https://shop.example/api/webhooks/mpesa',
    fetchImpl: mockFetch,
  });
  assert.equal(mpesa.provider, 'mpesa');
  assert.equal(mpesa.sessionId, 'ws_CO_123');

  const toss = await confirmTossPayment({
    secretKey: 'test_sk_toss',
    paymentKey: 'pk_kr',
    orderId: 'ORD-KR-1',
    amount: '35000',
    currency: 'KRW',
    fetchImpl: mockFetch,
  });
  assert.equal(toss.totalAmount, 35000);

  const tap = await createTapCharge({
    secretKey: 'sk_test_tap',
    order: { id: 'o6', orderNumber: 'ORD-SA-1' },
    quote: { currency: 'KWD', amountDue: '12.345' },
    customerEmail: 'salma@kw.example',
    redirectUrl: 'https://shop.example/ok',
    fetchImpl: mockFetch,
  });
  assert.equal(tap.provider, 'tap_payments');
  assert.equal(tap.amountMinor, 12345);
  assert.equal(captured.length, 6);

  // 2. Cryptographic inbound webhook signatures & parsing (Razorpay, Paystack HMAC-SHA512, MercadoPago, Tap, Toss)
  const rzpPayload = JSON.stringify({
    event: 'payment.captured',
    payload: {
      payment: {
        entity: {
          id: 'pay_rzp_1',
          amount: 49950,
          currency: 'INR',
          method: 'upi',
          notes: { order_id: 'ord_in_1' },
        },
      },
    },
  });
  const rzpSig = crypto.createHmac('sha256', 'rzp_wh').update(rzpPayload).digest('hex');
  assert.deepEqual(
    verifyInboundWebhookSignature(
      Buffer.from(rzpPayload),
      { 'x-razorpay-signature': rzpSig },
      'rzp_wh',
    ),
    { ok: true, scheme: 'razorpay' },
  );
  const parsedRzp = parseReconcilablePaymentEvent({ payload: JSON.parse(rzpPayload) });
  assert.equal(parsedRzp.kind, 'payment_completed');
  assert.equal(parsedRzp.amount, '499.50');
  assert.equal(parsedRzp.orderId, 'ord_in_1');

  const psPayload = JSON.stringify({
    event: 'charge.success',
    data: {
      id: 99,
      amount: 2500000,
      currency: 'NGN',
      channel: 'bank',
      metadata: { order_id: 'ord_ng_1' },
    },
  });
  const psSig = crypto.createHmac('sha512', 'ps_wh').update(psPayload).digest('hex');
  assert.deepEqual(
    verifyInboundWebhookSignature(
      Buffer.from(psPayload),
      { 'x-paystack-signature': psSig },
      'ps_wh',
    ),
    { ok: true, scheme: 'paystack' },
  );
  const parsedPs = parseReconcilablePaymentEvent({ payload: JSON.parse(psPayload) });
  assert.equal(parsedPs.amount, '25000.00');
  assert.equal(parsedPs.orderId, 'ord_ng_1');

  const mpBody = Buffer.from(
    JSON.stringify({
      type: 'payment.approved',
      data: { id: 'mp1', amount: '149.90', currency: 'BRL', metadata: { order_id: 'ord_br_1' } },
    }),
  );
  const mpV1 = crypto
    .createHmac('sha256', 'mp_wh')
    .update(`1700000000.${mpBody.toString('utf8')}`)
    .digest('hex');
  assert.deepEqual(
    verifyInboundWebhookSignature(mpBody, { 'x-signature': `ts=1700000000,v1=${mpV1}` }, 'mp_wh'),
    { ok: true, scheme: 'mercadopago' },
  );

  // 3. Exact BigInt Multi-Currency FX Conversion (0, 2, and 3 decimal targets)
  assert.equal(convertCurrencyAmountExact('100.00', '150.5', 'JPY'), '15050');
  assert.equal(convertCurrencyAmountExact('100.00', '0.9234', 'EUR'), '92.34');
  assert.equal(convertCurrencyAmountExact('100.00', '0.307', 'KWD'), '30.700');

  // 4. Global platform CSV auto-detection: WooCommerce, Shopee, Cafe24, Nuvemshop (with comma decimals!)
  const woo = parseProductsCsv(
    [
      'SKU,Name,Regular price,Sale price,Stock,Categories,Images,Published',
      'WOO-1,Berlin Espresso,"24,90","19,99",12,"Coffee > Espresso",https://cdn.example/1.jpg,1',
    ].join('\n'),
  );
  assert.equal(woo.format, 'woocommerce');
  assert.equal(woo.products[0].variants[0].price, '19.99');
  assert.equal(woo.products[0].category, 'Coffee');

  const shopee = parseProductsCsv(
    [
      'Parent SKU,Product Name,Variation Name,Price,Stock,Category',
      'SHP-1,Matcha Whisk,80-Prong,S$28.50,30,Tea',
    ].join('\n'),
  );
  assert.equal(shopee.format, 'shopee');
  assert.equal(shopee.products[0].variants[0].price, '28.50');

  const cafe24 = parseProductsCsv(
    ['자체 상품코드,상품명,판매가,재고수량,상품분류', 'KR-01,제주 말차 라떼,₩18000,50,차'].join(
      '\n',
    ),
  );
  assert.equal(cafe24.format, 'cafe24');
  assert.equal(cafe24.products[0].variants[0].price, '18000');

  const nuvem = parseProductsCsv(
    [
      'Identificador de URL,Nome,Código (SKU),Preço,Estoque,Categorias',
      'cafe-mg,Café Mineiro,BR-01,"R$ 1.299,90",8,Café',
    ].join('\n'),
  );
  assert.equal(nuvem.format, 'nuvemshop');
  assert.equal(nuvem.products[0].variants[0].price, '1299.90');
});
