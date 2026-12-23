/**
 * Modular Routes: Server Control Plane & Ops (SSE `/api/events`, audit, storefront admin,
 * Autonomous Ops Playbooks, Prometheus `/metrics`, `/api/server/doctor`, policy, push,
 * hot SQLite backups, pairings, agent tokens, and client lifecycle).
 */

import crypto from 'node:crypto';
import { CLI_VERSION } from '../../config.js';
import { normalizeRole } from '../auth.js';
import { buildPairingDeepLink } from '../qr.js';
import {
  disablePlaybook,
  enablePlaybook,
  getPlaybookById,
  listPlaybooksWithState,
} from '../playbooks.js';
import { recoverAbandonedCarts } from '../email-mailer.js';
import { handleFederationRoutes } from '../b2b-federation.js';
import { createAutonomousSwarm, SWARM_PLAYBOOKS } from '../autonomous-swarm.js';
import {
  signStateProofEd25519,
  verifyQuorumStateProofOffline,
  verifyStateProofOffline,
} from '../../../bin/stateset-verify.js';
import { buildLiveStateProof } from '../../tools/state-proof-builder.js';
import {
  REX_DATA_DATASETS,
  REX_DATA_GROUPS,
  REX_PLAYBOOK_CATEGORIES,
  WORKSPACE_PRESETS,
  buildRexSupportDossier,
  checkRexCli,
  detectRexEnvironment,
  exportRexDataViews,
  formatRexContextPrompt,
  getRexAttention,
  getRexOutboxHealth,
  getRexPlaybook,
  inspectRexNeighborBlocks,
  listRexPlaybooks,
  openInRexBlock,
  resolveRexViewsDir,
  runRexPlaybook,
} from '../../rex/index.js';

function safeDecodeParam(raw) {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

export async function handleOpsRoutes(req, res, pathname, method, url, ctx) {
  const {
    store,
    commerce,
    dbPath,
    rexViewsDir,
    rexApiCall,
    eventBus,
    vesSync,
    federation,
    swarmPolicy,
    loopRunner,
    pushDispatcher,
    emailService,
    meta,
    host,
    port,
    publicUrl,
    allowApply,
    kernel,
    mcpNodeHandler,
    toolProfile,
    backupIntervalMs,
    backupRetainCount,
    requireAuth,
    checkCommerceWriteGuards,
    readJsonBody,
    sendJson,
    parseIntParam,
    safeCommerceList,
    collectServerMetrics,
    formatPrometheusMetrics,
    listHotBackups,
    createHotBackup,
    getOrigin,
    SECURITY_HEADERS,
  } = ctx;

  if (method === 'GET' && pathname === '/api/events') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const lastEventHeader = req.headers['last-event-id'];
    const afterSeq = parseIntParam(
      Array.isArray(lastEventHeader)
        ? lastEventHeader[0]
        : lastEventHeader || url.searchParams.get('after'),
      0,
      { min: 0, max: Number.MAX_SAFE_INTEGER },
    );
    const sessionId = url.searchParams.get('session') || null;
    const typesParam = url.searchParams.get('types');
    const types = typesParam ? typesParam.split(',').filter(Boolean) : null;
    const clientId = `cli_${crypto.randomBytes(6).toString('hex')}`;

    eventBus.publish('client.connected', {
      client_id: clientId,
      principal_id: auth.principal.id,
      principal_name: auth.principal.name,
    });
    req.on('close', () => {
      eventBus.publish('client.disconnected', {
        client_id: clientId,
        principal_id: auth.principal.id,
      });
    });

    eventBus.attachSseClient(req, res, {
      clientId,
      principalId: auth.principal.id,
      sessionId,
      types,
      afterSeq,
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/events') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
    const sessionId = url.searchParams.get('session') || null;
    const typesParam = url.searchParams.get('types');
    const types = typesParam ? typesParam.split(',').filter(Boolean) : null;
    sendJson(res, 200, {
      events: store.listRecentEvents({ limit, sessionId, types }),
      lastSeq: store.getLastEventSeq(),
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/audit') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
    const entries = store.listRecentEvents({
      limit,
      types: [
        'commerce',
        'client',
        'escalation',
        'server.backup',
        'server.policy',
        'server.playbook',
        'server.storefront',
        'server.email',
      ],
    });
    sendJson(res, 200, {
      entries,
      lastSeq: store.getLastEventSeq(),
    });
    return true;
  }

  const storefrontMediaMatch = pathname.match(/^\/api\/server\/storefront\/media\/([^/]+)$/);
  if (method === 'PUT' && storefrontMediaMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const decodedSku = safeDecodeParam(storefrontMediaMatch[1]);
    if (decodedSku === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in SKU parameter.' });
      return true;
    }
    const sku = decodedSku.trim();
    const body = await readJsonBody(req);
    try {
      const media = store.setProductMedia(sku, {
        imageUrl: body.imageUrl ?? body.image_url ?? null,
        altText: body.altText ?? body.alt_text ?? null,
      });
      eventBus.publish('server.storefront.media_updated', {
        sku,
        has_image: Boolean(media),
        actor: auth.principal.name,
      });
      sendJson(res, 200, { success: true, media });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'DELETE' && storefrontMediaMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const decodedSku = safeDecodeParam(storefrontMediaMatch[1]);
    if (decodedSku === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in SKU parameter.' });
      return true;
    }
    const sku = decodedSku.trim();
    store.setProductMedia(sku, { imageUrl: null });
    sendJson(res, 200, { success: true, sku, deleted: true });
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/storefront') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const sf = store.getStorefrontConfig();
    sendJson(res, 200, {
      storefront: {
        ...sf,
        storeName: sf.storeName || meta.serverName,
      },
      allowApply,
    });
    return true;
  }

  if (method === 'PUT' && pathname === '/api/server/storefront') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    try {
      const updated = store.updateStorefrontConfig(body, auth.principal.name);
      eventBus.publish('server.storefront.updated', {
        actor: auth.principal.name,
        currency: updated.currency,
        locale: updated.locale,
        enabled: updated.enabled,
        checkout_enabled: updated.checkoutEnabled,
        tax_rate_bps: updated.taxRateBps,
      });
      sendJson(res, 200, {
        success: true,
        storefront: {
          ...updated,
          storeName: updated.storeName || meta.serverName,
        },
      });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/playbooks') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    sendJson(res, 200, {
      playbooks: listPlaybooksWithState(store),
    });
    return true;
  }

  const playbookActionMatch = pathname.match(
    /^\/api\/server\/playbooks\/([^/]+)\/(enable|disable|run)$/,
  );
  if (method === 'POST' && playbookActionMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const decodedPlaybook = safeDecodeParam(playbookActionMatch[1]);
    if (decodedPlaybook === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in playbook ID.' });
      return true;
    }
    const playbookId = decodedPlaybook.toLowerCase();
    const action = playbookActionMatch[2];
    const pb = getPlaybookById(playbookId);
    if (!pb) {
      sendJson(res, 404, { error: `Unknown playbook: ${playbookId}` });
      return true;
    }
    const body = await readJsonBody(req);
    try {
      if (action === 'enable') {
        const updated = enablePlaybook(store, playbookId, {
          intervalMinutes: body.intervalMinutes ?? body.interval_minutes ?? null,
        });
        eventBus.publish('server.playbook.enabled', {
          playbook_id: updated.id,
          schedule_id: updated.scheduleId,
          interval_minutes: updated.intervalMinutes,
          actor: auth.principal.name,
        });
        sendJson(res, 200, { success: true, playbook: updated });
        return true;
      }
      if (action === 'disable') {
        const updated = disablePlaybook(store, playbookId);
        eventBus.publish('server.playbook.disabled', {
          playbook_id: updated.id,
          schedule_id: updated.scheduleId,
          actor: auth.principal.name,
        });
        sendJson(res, 200, { success: true, playbook: updated });
        return true;
      }
      // action === 'run': if abandoned-cart-digest AND email autoCartRecovery is configured, execute recovery too!
      let cartRecovery = null;
      if (
        pb.id === 'abandoned-cart-digest' &&
        commerce?.carts &&
        emailService &&
        emailService.getResolvedConfig().autoCartRecovery &&
        emailService.getPublicConfig().configured
      ) {
        const sf = store.getStorefrontConfig();
        cartRecovery = await recoverAbandonedCarts({
          commerce,
          store,
          mailer: emailService,
          storefrontConfig: { ...sf, storeName: sf.storeName || meta.serverName },
          baseUrl: getOrigin(req),
          minAgeMinutes: body.minAgeMinutes !== undefined ? Number(body.minAgeMinutes) : 30,
          apply: allowApply && body.apply !== false,
          eventBus,
        }).catch(() => null);
      }

      const createdLoop = store.createLoop({ task: pb.task });
      const loopId = createdLoop.loop?.loop_id || null;
      if (loopId) {
        eventBus.publish(
          'loop.started',
          {
            loop_id: loopId,
            task: pb.task,
            source: `playbook:${pb.id}`,
            actor: auth.principal.name,
          },
          { sessionId: loopId },
        );
        eventBus.publish('server.playbook.triggered', {
          playbook_id: pb.id,
          loop_id: loopId,
          actor: auth.principal.name,
        });
        loopRunner.dispatchLoop(loopId);
      }
      sendJson(res, 200, {
        success: true,
        playbookId: pb.id,
        loopId,
        ...(cartRecovery ? { cartRecovery } : {}),
      });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/metrics') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    sendJson(res, 200, await collectServerMetrics());
    return true;
  }

  if (method === 'GET' && pathname === '/metrics') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const text = formatPrometheusMetrics(await collectServerMetrics());
    res.writeHead(200, {
      'Content-Type': 'text/plain; version=0.0.4; charset=utf-8',
      'Cache-Control': 'no-store',
      ...SECURITY_HEADERS,
    });
    res.end(text);
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/doctor') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const checks = [];

    const stateCheck = store.checkIntegrity();
    checks.push({
      id: 'state_db',
      label: 'Server State SQLite',
      status: stateCheck.ok ? 'pass' : 'fail',
      detail: stateCheck.detail,
    });

    if (commerce) {
      const [orders, skus, pendingRets] = await Promise.all([
        safeCommerceList(() => commerce.orders.list()),
        safeCommerceList(() => commerce.inventory.list()),
        safeCommerceList(() => commerce.returns.listPending()),
      ]);
      checks.push({
        id: 'commerce_store',
        label: 'Embedded Commerce Store',
        status: 'pass',
        detail: `${orders.length} orders, ${skus.length} SKUs, ${pendingRets.length} pending returns`,
      });
    } else {
      checks.push({
        id: 'commerce_store',
        label: 'Embedded Commerce Store',
        status: 'fail',
        detail: 'Commerce engine unavailable',
      });
    }

    checks.push({
      id: 'write_governance',
      label: 'Write & Kernel Governance',
      status: !allowApply || kernel ? 'pass' : 'warn',
      detail: !allowApply
        ? 'Preview / read-only mode (--apply disabled)'
        : kernel
          ? `Strict kernel policy v${kernel.policy?.version || '1'} (${kernel.principal?.id || 'principal'})`
          : 'Write mode enabled without strict kernel policy',
    });

    checks.push({
      id: 'mcp_endpoint',
      label: 'MCP Streamable HTTP (/mcp)',
      status: mcpNodeHandler ? 'pass' : 'warn',
      detail: mcpNodeHandler ? `Ready (profile: ${toolProfile})` : 'Disabled (--no-mcp)',
    });

    if (vesSync) {
      const syncStatus = vesSync.getStatus();
      const chainCheck = vesSync.verifyOutboxChain();
      checks.push({
        id: 'ves_sync',
        label: 'Multi-Store & POS VES Sync',
        status: !chainCheck.valid ? 'fail' : syncStatus.inbox.conflicts > 0 ? 'warn' : 'pass',
        detail: !chainCheck.valid
          ? `Outbox hash chain INVALID (${chainCheck.failures.length} failure(s))`
          : `${syncStatus.outbox.pending} pending, ${syncStatus.outbox.pushed} pushed, ${syncStatus.inbox.conflicts} conflict(s) (${syncStatus.hashAlgorithm})`,
      });
      const strictCnsa2 =
        process.env.STATESET_CNSA2_STRICT === '1' || syncStatus.securityProfile === 'cnsa-2.0';
      checks.push({
        id: 'cnsa2_posture',
        label: 'CNSA 2.0 Cryptographic Posture',
        status: 'pass',
        detail: strictCnsa2
          ? `CNSA 2.0 strict mode active (${syncStatus.securityProfile} / ${syncStatus.hashAlgorithm})`
          : `Hybrid PQC default (${syncStatus.securityProfile} / ${syncStatus.hashAlgorithm}); pass --cnsa2-strict or STATESET_CNSA2_STRICT=1 for pure CNSA 2.0`,
      });
    }

    if (federation) {
      checks.push({
        id: 'b2b_federation',
        label: 'Cross-Org B2B Federation (SHA-384)',
        status: 'pass',
        detail: `Ready (${federation.orgId}, ${federation.securityProfile} / sha384-jcs-v1)`,
      });
    }

    checks.push({
      id: 'autonomous_swarm',
      label: 'Governed Back-Office Swarm',
      status: 'pass',
      detail: `${SWARM_PLAYBOOKS.length} playbooks available (preview-first default)`,
    });

    const activePrincipals = store.listPrincipals();
    const liveStreams = eventBus.listConnectedClients();
    checks.push({
      id: 'paired_clients',
      label: 'Paired Devices & Streams',
      status: activePrincipals.length > 0 ? 'pass' : 'warn',
      detail: `${activePrincipals.length} paired principal(s), ${liveStreams.length} live stream(s)`,
    });

    const webhookSources = store.listWebhookSources();
    checks.push({
      id: 'webhooks',
      label: 'Inbound Webhooks',
      status: 'pass',
      detail: `${webhookSources.length} HMAC-verified source(s) configured`,
    });

    const emailPub = emailService ? emailService.getPublicConfig() : null;
    checks.push({
      id: 'transactional_email',
      label: 'Transactional Email & Cart Recovery',
      status: 'pass',
      detail: emailPub?.configured
        ? `Active (${emailPub.provider}, from ${emailPub.fromEmail})`
        : 'Not configured (set provider via /api/server/email or STATESET_EMAIL_PROVIDER)',
    });

    const backups = listHotBackups();
    const autoLabel =
      backupIntervalMs > 0
        ? `, auto every ${Math.round((backupIntervalMs / 3600_000) * 10) / 10}h`
        : '';
    const retainLabel = backupRetainCount > 0 ? `, retain ${backupRetainCount}` : '';
    checks.push({
      id: 'backups',
      label: 'Hot SQLite Backups',
      status: backups.length > 0 ? 'pass' : 'warn',
      detail:
        backups.length > 0
          ? `${backups.length} backup(s), latest ${backups[0].id}${autoLabel}${retainLabel}`
          : `No hot backup taken yet — run \`stateset-server backup\`${autoLabel}${retainLabel}`,
    });

    const policy = store.getOperatorPolicy();
    const capLabels = [
      policy.maxSingleRefundAmount ? `refund<=${policy.maxSingleRefundAmount}` : null,
      policy.maxStoreCreditAmount ? `credit<=${policy.maxStoreCreditAmount}` : null,
      policy.maxGiftCardAmount ? `giftCard<=${policy.maxGiftCardAmount}` : null,
    ].filter(Boolean);
    checks.push({
      id: 'operator_policy',
      label: 'Operator Policy & Guardrails',
      status: policy.maintenanceMode ? 'warn' : 'pass',
      detail: policy.maintenanceMode
        ? `Maintenance mode ACTIVE (commerce writes paused)${capLabels.length > 0 ? ` · caps: ${capLabels.join(', ')}` : ''}`
        : capLabels.length > 0
          ? `Normal operation (caps: ${capLabels.join(', ')})`
          : 'Normal operation (no spend caps configured)',
    });

    const pushStatus = pushDispatcher.getStatus();
    checks.push({
      id: 'push_relay',
      label: 'Mobile Push Relay',
      status: pushStatus.configError
        ? 'warn'
        : pushStatus.configured
          ? pushStatus.stats.lastError
            ? 'warn'
            : 'pass'
          : 'pass',
      detail: pushStatus.configError
        ? `Relay URL rejected: ${pushStatus.configError}`
        : pushStatus.configured
          ? `${pushStatus.registeredTokens} token(s), ${pushStatus.stats.sent} sent, ${pushStatus.stats.failed} failed`
          : `Not configured (${pushStatus.registeredTokens} token(s) registered)`,
    });

    const ok = checks.every((c) => c.status !== 'fail');
    sendJson(res, 200, {
      ok,
      serverId: meta.serverId,
      serverName: meta.serverName,
      version: CLI_VERSION,
      observedAt: new Date().toISOString(),
      checks,
    });
    return true;
  }

  if (pathname === '/api/server/policy') {
    if (method === 'GET') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return true;
      sendJson(res, 200, {
        policy: store.getOperatorPolicy(),
        allowApply,
      });
      return true;
    }
    if (method === 'PUT') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const body = await readJsonBody(req);
      const patch = {};
      if (body.maintenanceMode !== undefined) {
        if (typeof body.maintenanceMode !== 'boolean') {
          sendJson(res, 400, { error: 'maintenanceMode must be a boolean.' });
          return true;
        }
        patch.maintenanceMode = body.maintenanceMode;
      }
      if (body.maxSingleRefundAmount !== undefined) {
        patch.maxSingleRefundAmount = body.maxSingleRefundAmount;
      }
      if (body.maxStoreCreditAmount !== undefined) {
        patch.maxStoreCreditAmount = body.maxStoreCreditAmount;
      }
      if (body.maxGiftCardAmount !== undefined) {
        patch.maxGiftCardAmount = body.maxGiftCardAmount;
      }
      try {
        const policy = store.updateOperatorPolicy(patch, auth.principal.name || auth.principal.id);
        eventBus.publish('server.policy.updated', {
          maintenance_mode: policy.maintenanceMode,
          max_single_refund_amount: policy.maxSingleRefundAmount,
          max_store_credit_amount: policy.maxStoreCreditAmount,
          max_gift_card_amount: policy.maxGiftCardAmount,
          actor: auth.principal.name || auth.principal.id,
        });
        sendJson(res, 200, { success: true, policy });
      } catch (err) {
        sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
      return true;
    }
  }

  if (method === 'GET' && pathname === '/api/server/push') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    sendJson(res, 200, pushDispatcher.getStatus());
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/push/test') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const result = await pushDispatcher.sendTestPush({
      actor: auth.principal.name || auth.principal.id,
      title: typeof body.title === 'string' && body.title.trim() ? body.title.trim() : null,
      body: typeof body.body === 'string' && body.body.trim() ? body.body.trim() : null,
    });
    sendJson(res, result.ok ? 200 : 400, {
      success: result.ok,
      ...result,
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/backups') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    sendJson(res, 200, { backups: listHotBackups() });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/backup') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const backup = createHotBackup(auth.principal.name || auth.principal.id);
    eventBus.publish('server.backup.created', {
      backup_id: backup.id,
      total_bytes: backup.totalBytes,
      actor: auth.principal.name || auth.principal.id,
    });
    sendJson(res, 201, {
      success: true,
      backup: {
        id: backup.id,
        createdAt: backup.createdAt,
        createdBy: backup.createdBy,
        totalBytes: backup.totalBytes,
        files: backup.files,
      },
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/clients') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    sendJson(res, 200, {
      principals: store.listPrincipals({ includeRevoked: url.searchParams.get('all') === '1' }),
      liveStreams: eventBus.listConnectedClients(),
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/pairings') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const pairing = store.createPairingCode({
      label: body.label || 'iPhone Console',
      role: normalizeRole(body.role, 'admin'),
      scopes: Array.isArray(body.scopes) ? body.scopes : [],
      ttlSeconds: body.ttlSeconds || body.ttl_seconds || 600,
    });
    const advertisedUrl = body.serverUrl || publicUrl || `http://${host}:${port}`;
    const deepLink = buildPairingDeepLink({
      serverUrl: advertisedUrl,
      code: pairing.code,
      serverName: meta.serverName,
      serverId: meta.serverId,
    });
    sendJson(res, 201, {
      ...pairing,
      serverUrl: advertisedUrl,
      deepLink,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/agent-tokens') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const rawRole = normalizeRole(body.role, 'agent');
    const safeRole = rawRole === 'operator' ? 'operator' : 'agent';
    const agentName =
      typeof body.name === 'string' && body.name.trim()
        ? body.name.trim().slice(0, 80)
        : 'MCP Agent';
    const created = store.createPrincipal({
      name: agentName,
      role: safeRole,
      clientType: 'mcp',
      deviceLabel: agentName,
      scopes: Array.isArray(body.scopes) ? body.scopes : ['mcp'],
    });
    const baseServerUrl = String(body.serverUrl || publicUrl || `http://${host}:${port}`).replace(
      /\/+$/,
      '',
    );
    const mcpUrl = `${baseServerUrl}/mcp`;
    const serverKey = `stateset-${meta.serverSlug || 'icommerce'}`;
    const mcpConfig = {
      mcpServers: {
        [serverKey]: {
          url: mcpUrl,
          headers: {
            Authorization: `Bearer ${created.token}`,
          },
        },
      },
    };
    eventBus.publish('client.created', {
      principal_id: created.principal.id,
      principal_name: created.principal.name,
      role: safeRole,
      client_type: 'mcp',
      created_by: auth.principal.id,
    });
    sendJson(res, 201, {
      success: true,
      principal: created.principal,
      token: created.token,
      mcpUrl,
      mcpConfig,
    });
    return true;
  }

  const rotateClientMatch = pathname.match(/^\/api\/server\/clients\/([^/]+)\/rotate$/);
  if (method === 'POST' && rotateClientMatch) {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const targetId = safeDecodeParam(rotateClientMatch[1]);
    if (targetId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in client ID.' });
      return true;
    }
    const rotated = store.rotatePrincipalToken(targetId);
    if (!rotated) {
      sendJson(res, 404, { error: 'Client principal not found or already revoked.' });
      return true;
    }
    eventBus.publish('client.rotated', {
      principal_id: targetId,
      principal_name: rotated.principal?.name || null,
      rotated_by: auth.principal.name || auth.principal.id,
    });
    sendJson(res, 200, {
      success: true,
      principal: rotated.principal,
      token: rotated.token,
    });
    return true;
  }

  const revokeMatch = pathname.match(/^\/api\/server\/clients\/([^/]+)$/);
  if (method === 'DELETE' && revokeMatch) {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const targetId = safeDecodeParam(revokeMatch[1]);
    if (targetId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in client ID.' });
      return true;
    }
    const revoked = store.revokePrincipal(targetId);
    if (!revoked) {
      sendJson(res, 404, { error: 'Client principal not found or already revoked.' });
      return true;
    }
    eventBus.publish('client.revoked', {
      principal_id: targetId,
      revoked_by: auth.principal.id,
    });
    sendJson(res, 200, { success: true, id: targetId });
    return true;
  }

  if (method === 'GET' && pathname === '/api/ops/sync/status') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    sendJson(res, 200, { success: true, sync: vesSync.getStatus() });
    return true;
  }

  if (method === 'GET' && pathname === '/api/ops/sync/events') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const afterSeq = parseIntParam(url.searchParams.get('after'), 0, {
      min: 0,
      max: Number.MAX_SAFE_INTEGER,
    });
    const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 1000 });
    const status = url.searchParams.get('status') || null;
    const excludeNodeId = url.searchParams.get('excludeNode') || null;
    const events = vesSync.listOutbox({ status, afterSeq, limit, excludeNodeId });
    sendJson(res, 200, {
      success: true,
      nodeId: vesSync.nodeId,
      storeId: vesSync.storeId,
      securityProfile: vesSync.securityProfile,
      events,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/verify') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const verification = vesSync.verifyOutboxChain();
    sendJson(res, verification.valid ? 200 : 409, { success: verification.valid, verification });
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/push') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    const dryRun = body.dryRun === true || !allowApply;
    try {
      const result = await vesSync.pushPending({
        targetHubUrl: body.hubUrl || undefined,
        targetHubToken: body.hubToken || undefined,
        limit: body.limit,
        dryRun,
      });
      sendJson(res, 200, { success: true, ...result });
    } catch (err) {
      sendJson(res, 502, { success: false, error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/pull') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    try {
      const result = await vesSync.pullFromHub({
        targetHubUrl: body.hubUrl || undefined,
        targetHubToken: body.hubToken || undefined,
        afterSeq: body.afterSeq,
        limit: body.limit,
      });
      sendJson(res, 200, { success: true, ...result });
    } catch (err) {
      sendJson(res, 502, { success: false, error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/ingest') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    if (!Array.isArray(body.events)) {
      sendJson(res, 400, { success: false, error: 'events array is required.' });
      return true;
    }
    const result = vesSync.ingestRemoteEvents({
      events: body.events,
      sourceNodeId: body.sourceNodeId || auth.principal.id,
    });
    sendJson(res, 200, { success: true, ...result });
    return true;
  }

  if (method === 'GET' && pathname === '/api/ops/sync/conflicts') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 1000 });
    const conflicts = vesSync.listConflicts({ limit });
    sendJson(res, 200, { success: true, count: conflicts.length, conflicts });
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/conflicts/resolve') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync) {
      sendJson(res, 503, { error: 'VES sync bridge is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    try {
      const result = vesSync.resolveConflict({
        eventId: body.eventId || body.event_id,
        resolution: body.resolution,
        actor: auth.principal.id || auth.principal.name,
        note: body.note || null,
      });
      if (!result.resolved) {
        sendJson(res, 404, { success: false, ...result });
        return true;
      }
      eventBus.publish('sync.conflict.resolved', {
        eventId: result.eventId,
        resolution: result.resolution,
        newStatus: result.newStatus,
        actor: auth.principal.name,
      });
      sendJson(res, 200, { success: true, ...result });
    } catch (err) {
      sendJson(res, 400, { success: false, error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/sync/replay') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!vesSync || !commerce) {
      sendJson(res, 503, { error: 'VES sync bridge or commerce engine is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    const effectiveApply = allowApply && body.dryRun !== true && body.apply !== false;
    try {
      const result = await vesSync.replayInboxToCommerce({
        commerce,
        allowApply: effectiveApply,
        limit: body.limit,
      });
      sendJson(res, 200, { success: true, ...result });
    } catch (err) {
      sendJson(res, 500, { success: false, error: err?.message || String(err) });
    }
    return true;
  }

  if (pathname.startsWith('/api/ops/federation/')) {
    if (!federation) {
      sendJson(res, 503, { error: 'B2B federation node is not configured on this server.' });
      return true;
    }
    if (pathname !== '/api/ops/federation/receive') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
    }
    return handleFederationRoutes(req, res, pathname, method, {
      federation,
      readJsonBody,
      sendJson,
      checkCommerceWriteGuards,
    });
  }

  if (method === 'GET' && pathname === '/api/ops/swarm/playbooks') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    sendJson(res, 200, { playbooks: SWARM_PLAYBOOKS });
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/swarm/run') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce engine is not initialized.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    const effectiveApply = allowApply && body.apply === true && body.dryRun !== true;
    try {
      const swarm = createAutonomousSwarm({
        storeId: meta?.serverName || 'store:default',
        policy: swarmPolicy || {},
        commerce,
      });
      const result = await swarm.runPlaybook(body.playbook, { apply: effectiveApply });
      sendJson(res, result.status === 'denied' ? 403 : 200, result);
    } catch (err) {
      sendJson(res, 400, { error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/ops/state-proof') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce engine is not initialized.' });
      return true;
    }
    try {
      const proof = await buildLiveStateProof({
        commerce,
        storeId: meta?.serverName || 'store:default',
        vesSync,
        safeList: safeCommerceList,
      });
      const wantSign =
        url.searchParams.get('sign') === 'true' || url.searchParams.get('sign') === '1';
      if (wantSign) {
        const seedHex =
          ctx.stateProofSigningKeyHex || process.env.STATESET_STATE_PROOF_SIGNING_KEY_HEX || '';
        if (!/^[0-9a-f]{64}$/i.test(seedHex)) {
          sendJson(res, 400, {
            error:
              'Ed25519 state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_SIGNING_KEY_HEX.',
          });
          return true;
        }
        const signerId =
          ctx.stateProofSignerId ||
          process.env.STATESET_STATE_PROOF_SIGNER_ID ||
          `node:${meta?.serverName || 'default'}`;
        sendJson(res, 200, signStateProofEd25519(proof, signerId, seedHex));
        return true;
      }
      sendJson(res, 200, proof);
    } catch (err) {
      sendJson(res, 500, { error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/state-proof/cosign') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    try {
      const body = (await readJsonBody(req)) || {};
      const proof = body.proof || body.quorum_state_proof?.proof;
      if (!proof || typeof proof !== 'object') {
        sendJson(res, 400, {
          error: 'Request body must include proof or quorum_state_proof.proof.',
        });
        return true;
      }
      const proofCheck = verifyStateProofOffline(proof);
      if (!proofCheck.valid) {
        sendJson(res, 400, {
          error: `Refusing to cosign invalid state proof: ${proofCheck.errors.join('; ')}`,
          verification: proofCheck,
        });
        return true;
      }
      const seedHex =
        ctx.stateProofSigningKeyHex || process.env.STATESET_STATE_PROOF_SIGNING_KEY_HEX || '';
      if (!/^[0-9a-f]{64}$/i.test(seedHex)) {
        sendJson(res, 400, {
          error:
            'Ed25519 state proof cosigning requires a 64-char hex seed in STATESET_STATE_PROOF_SIGNING_KEY_HEX.',
        });
        return true;
      }
      const signerId =
        ctx.stateProofSignerId ||
        process.env.STATESET_STATE_PROOF_SIGNER_ID ||
        `node:${meta?.serverName || 'default'}`;
      const existing = Array.isArray(body.existing_signatures)
        ? body.existing_signatures
        : Array.isArray(body.quorum_state_proof?.signatures)
          ? body.quorum_state_proof.signatures
          : [];
      if (existing.some((s) => s?.signer_id === signerId)) {
        sendJson(res, 409, {
          error: `Signer "${signerId}" has already cosigned this state proof.`,
        });
        return true;
      }
      const threshold = Number.isInteger(body.threshold)
        ? body.threshold
        : Number.isInteger(body.quorum_state_proof?.threshold)
          ? body.quorum_state_proof.threshold
          : 2;
      if (threshold < 1) {
        sendJson(res, 400, { error: 'Quorum threshold must be a positive integer.' });
        return true;
      }
      const { public_key_hex, signed_state_proof } = signStateProofEd25519(
        proof,
        signerId,
        seedHex,
      );
      const signatures = [
        ...existing,
        {
          signer_id: signed_state_proof.signer_id,
          signature_algorithm: signed_state_proof.signature_algorithm,
          signature_hex: signed_state_proof.signature_hex,
          signed_at: signed_state_proof.signed_at,
        },
      ];
      sendJson(res, 200, {
        public_key_hex,
        signer_id: signerId,
        quorum_state_proof: {
          proof,
          threshold,
          signatures,
        },
      });
    } catch (err) {
      sendJson(res, 400, { error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/ops/state-proof/verify-quorum') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    try {
      const body = (await readJsonBody(req)) || {};
      const quorum = body.quorum_state_proof || body.quorum;
      const trustedKeys = body.trusted_keys || body.public_keys || {};
      const requiredThreshold = Number.isInteger(body.required_threshold)
        ? body.required_threshold
        : Number.isInteger(quorum?.threshold)
          ? quorum.threshold
          : 2;
      const result = verifyQuorumStateProofOffline(quorum, trustedKeys, requiredThreshold);
      sendJson(res, result.valid ? 200 : 422, result);
    } catch (err) {
      sendJson(res, 400, { error: err?.message || String(err) });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/ops/fleet/summary') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const syncStatus = vesSync ? vesSync.getStatus() : null;
    const chainCheck = vesSync ? vesSync.verifyOutboxChain() : null;
    const strictCnsa2 =
      process.env.STATESET_CNSA2_STRICT === '1' || syncStatus?.securityProfile === 'cnsa-2.0';
    sendJson(res, 200, {
      store_id: meta?.serverName || 'store:default',
      version: meta?.version || CLI_VERSION,
      write_mode: allowApply ? 'apply' : 'preview',
      security_posture: {
        cnsa2_strict: strictCnsa2,
        security_profile: syncStatus?.securityProfile || 'cnsa-2.0',
        hash_algorithm: syncStatus?.hashAlgorithm || 'sha384-jcs-v1',
      },
      ves_sync: syncStatus
        ? {
            node_id: syncStatus.nodeId,
            outbox_pending: syncStatus.outbox.pending,
            outbox_pushed: syncStatus.outbox.pushed,
            inbox_conflicts: syncStatus.inbox.conflicts,
            chain_valid: Boolean(chainCheck?.valid),
          }
        : null,
      b2b_federation: federation
        ? {
            org_id: federation.orgId,
            org_name: federation.orgName,
            security_profile: federation.securityProfile,
          }
        : null,
      autonomous_swarm: {
        playbooks: SWARM_PLAYBOOKS,
        default_mode: 'preview',
      },
    });
    return true;
  }

  // ------------------------------------------------------------------------
  // Superlogical Rex Blocks Control Plane (`/api/rex/*`)
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/rex/status') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const [attention, outbox] = commerce
      ? await Promise.all([getRexAttention(commerce), getRexOutboxHealth(commerce)])
      : [null, null];
    sendJson(res, 200, {
      environment: detectRexEnvironment(),
      cli: checkRexCli(),
      attention,
      outbox: outbox?.health ?? null,
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/rex/context') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const sessionId = url.searchParams.get('session') || null;
    const blockId = url.searchParams.get('block') || null;
    const snapshot = await inspectRexNeighborBlocks({
      sessionId,
      currentBlockId: blockId,
      commerce,
      ...(typeof rexApiCall === 'function' ? { apiCall: rexApiCall } : {}),
      timeoutMs: 2000,
    });
    sendJson(res, 200, {
      ...snapshot,
      prompt: formatRexContextPrompt(snapshot),
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/rex/export-views') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce store is not attached.' });
      return true;
    }
    const body = (await readJsonBody(req)) || {};
    const limit = parseIntParam(body.limit, 200, { min: 1, max: 1000 });
    const exported = await exportRexDataViews(commerce, {
      dbPath: dbPath || ':memory:',
      outDir: rexViewsDir || null,
      only: typeof body.only === 'string' ? body.only : null,
      limit,
    });
    eventBus.publish('server.rex.views_exported', {
      views_dir: exported.viewsDir,
      counts: exported.counts,
      actor: auth.principal.name || auth.principal.id,
    });
    sendJson(res, 200, exported);
    return true;
  }

  if (method === 'GET' && pathname === '/api/rex/datasets') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    sendJson(res, 200, {
      datasets: REX_DATA_DATASETS,
      groups: REX_DATA_GROUPS,
      presets: WORKSPACE_PRESETS,
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/rex/explain') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce store is not attached.' });
      return true;
    }
    const target =
      url.searchParams.get('target') ||
      url.searchParams.get('order') ||
      url.searchParams.get('customer') ||
      null;
    if (!target) {
      sendJson(res, 400, { error: 'Missing required query parameter: target' });
      return true;
    }
    const writeView = url.searchParams.get('write_view') === 'true';
    const dossier = await buildRexSupportDossier(commerce, {
      target,
      viewsDir: resolveRexViewsDir(dbPath || ':memory:', rexViewsDir || null),
      writeView,
    });
    sendJson(res, dossier.found ? 200 : 404, dossier);
    return true;
  }

  if (method === 'GET' && pathname === '/api/rex/playbooks') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const category = url.searchParams.get('category') || null;
    const search = url.searchParams.get('search') || null;
    const dataset = url.searchParams.get('dataset') || null;
    const playbooks = listRexPlaybooks({ category, search, dataset });
    sendJson(res, 200, {
      total: playbooks.length,
      categories: REX_PLAYBOOK_CATEGORIES,
      playbooks,
    });
    return true;
  }

  const playbookRunMatch = pathname.match(/^\/api\/rex\/playbooks\/([^/]+)\/run$/);
  if (method === 'POST' && playbookRunMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce store is not attached.' });
      return true;
    }
    const id = decodeURIComponent(playbookRunMatch[1]);
    const body = (await readJsonBody(req)) || {};
    const requestedApply = Boolean(body.apply);
    if (requestedApply && !allowApply) {
      sendJson(res, 403, {
        error:
          'Server is running in preview/read-only mode. Start with --apply to launch Rex playbook blocks.',
      });
      return true;
    }
    try {
      const outcome = await runRexPlaybook(commerce, id, {
        dbPath: dbPath || ':memory:',
        outDir: rexViewsDir || null,
        format: body.format === 'json' ? 'json' : 'csv',
        sessionId: typeof body.session_id === 'string' ? body.session_id : null,
        openerBlockId: typeof body.opener === 'string' ? body.opener : null,
        direction: body.direction === 'vertical' ? 'vertical' : 'horizontal',
        apply: requestedApply,
        ...(typeof rexApiCall === 'function' ? { apiCall: rexApiCall } : {}),
      });
      sendJson(res, 200, outcome);
    } catch (err) {
      sendJson(res, 400, { error: err?.message || String(err) });
    }
    return true;
  }

  const playbookGetMatch = pathname.match(/^\/api\/rex\/playbooks\/([^/]+)$/);
  if (method === 'GET' && playbookGetMatch) {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const id = decodeURIComponent(playbookGetMatch[1]);
    const playbook = getRexPlaybook(id);
    if (!playbook) {
      sendJson(res, 404, { error: `Unknown Rex playbook: ${id}` });
      return true;
    }
    sendJson(res, 200, playbook);
    return true;
  }

  if (method === 'POST' && pathname === '/api/rex/open') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const body = (await readJsonBody(req)) || {};
    const requestedApply = Boolean(body.apply);
    if (requestedApply && !allowApply) {
      sendJson(res, 403, {
        error:
          'Server is running in preview/read-only mode. Start with --apply to open Rex blocks.',
      });
      return true;
    }
    try {
      const opened = await openInRexBlock({
        commerce,
        dbPath: dbPath || ':memory:',
        outDir: rexViewsDir || null,
        target: typeof body.target === 'string' ? body.target : 'dir',
        format: body.format === 'json' ? 'json' : 'csv',
        sessionId: typeof body.session_id === 'string' ? body.session_id : null,
        openerBlockId: typeof body.opener === 'string' ? body.opener : null,
        withFlavor: typeof body.with === 'string' ? body.with : null,
        direction: body.direction === 'vertical' ? 'vertical' : 'horizontal',
        apply: requestedApply,
        ...(typeof rexApiCall === 'function' ? { apiCall: rexApiCall } : {}),
      });
      sendJson(res, 200, opened);
    } catch (err) {
      sendJson(res, 400, { error: err?.message || String(err) });
    }
    return true;
  }

  return false;
}
