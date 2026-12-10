import path from 'node:path';
import { realpath, lstat, open, unlink } from 'node:fs/promises';
import { SyncConfig, loadSyncConfig } from '../sync/config.js';
import { withKernelSync } from '../tools/sync.js';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { requireScopedA2AStore } from '../tools/scoped-store.js';

export async function checkSignerStorage(configDir, agentId) {
  if (typeof agentId !== 'string' || !agentId || agentId.includes('..') || /[\\/]/.test(agentId))
    throw new Error('Invalid scoped signing identity');
  const keyFolder = path.join(configDir, 'keys', agentId);
  for (const component of [
    path.dirname(keyFolder),
    keyFolder,
    ...['signing', 'encryption'].map((type) => path.join(keyFolder, type + '-keys.json')),
  ]) {
    try {
      const st = await lstat(component);
      if (
        st.isSymbolicLink() ||
        (await realpath(component)) !== component ||
        (st.isFile() && (st.nlink !== 1 || st.mode & 0o077)) ||
        (st.isDirectory() && st.mode & 0o022)
      )
        throw new Error('Unsafe operator key storage');
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }
}
export async function prepareSync(name, args, ctx, settings, scope) {
  if (!settings?.projectRoot || !path.isAbsolute(settings.projectRoot))
    throw new Error('A scoped sync project root is required');
  const configDir = path.join(settings.projectRoot, '.stateset');
  if ((await realpath(configDir)) !== configDir || (await lstat(configDir)).mode & 0o077)
    throw new Error('A private operator-owned sync directory is required');
  const configPath = path.join(configDir, 'sync.json');
  const fs = await lstat(configPath);
  if (!fs.isFile() || fs.nlink !== 1 || fs.mode & 0o022)
    throw new Error('Unsafe sync configuration');
  const config = loadSyncConfig(settings.projectRoot);
  const sync = new SyncConfig(config);
  const matches = (value, prefix, id) =>
    value === id || ('string' === typeof value && prefix + value === id);
  if (
    !matches(sync.tenantId, 'tenant:', scope.tenant) ||
    !matches(sync.storeId, 'store:', scope.store) ||
    !matches(sync.agentId, 'agent:', scope.principal)
  )
    throw new Error('Sync identity does not match kernel scope');
  if (
    (args.agentId && args.agentId !== sync.agentId) ||
    (args.securityProfile && args.securityProfile !== sync.securityProfile)
  )
    throw new Error('Sync key identity and security profile come from the operator');
  await checkSignerStorage(configDir, sync.agentId);
  const surface = { configDir, config };
  const binding = {
    config_digest: hostEffectDigest(JSON.parse(JSON.stringify(config))),
    directory: configDir,
    agent: sync.agentId,
    store: sync.storeId,
    tenant: sync.tenantId,
    security_profile: sync.securityProfile,
  };
  return {
    binding,
    async execute(params, execution, def) {
      const keyOp = name.startsWith('agent_key_');
      const lock = path.join(configDir, '.kernel-sync.lock');
      const handle = await open(lock, 'wx', 0o600);
      try {
        if (
          hostEffectDigest(JSON.parse(JSON.stringify(loadSyncConfig(settings.projectRoot)))) !==
          binding.config_digest
        )
          throw new Error('Sync configuration changed after authorization');
        let commerce = ctx.commerce;
        if (!keyOp) {
          const db = requireScopedA2AStore(ctx).db;
          const stateTable = db
            .prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='_ves_sync_state'")
            .get();
          if (stateTable) {
            const get = db.prepare('SELECT value FROM _ves_sync_state WHERE key=?');
            for (const [field, value] of [
              ['agent_id', sync.agentId],
              ['tenant_id', sync.tenantId],
              ['store_id', sync.storeId],
            ])
              if (get.get(field)?.value && get.get(field).value !== value)
                throw new Error('Outbox has a different bound identity');
          }
          // Sync tools require a SQLite handle. No other Commerce service is used by the selected six operations.
          commerce = { db };
        }
        const result = await withKernelSync(surface, () =>
          def.handler({ ...ctx, commerce, params, allowApply: true, extra: execution }),
        );
        let summary = null;
        if (
          keyOp &&
          result.success === true &&
          result.agentId === sync.agentId &&
          (result.publicKeyHex || result.newPublicKeyHex)
        )
          summary = {
            agentId: sync.agentId,
            keyType: result.keyType,
            keyId: result.newKeyId ?? result.keyId,
            publicKey: result.newPublicKeyHex ?? result.publicKeyHex,
          };
        if (
          name === 'sync_full' &&
          result.push?.success &&
          result.pull?.success &&
          !result.push.rejected &&
          !result.pull.quarantined
        )
          summary = { pushed: result.push.pushed, pulled: result.pull.pulled };
        if (result.success === true) {
          if (name === 'sync_push' && result.rejected === 0 && Number.isSafeInteger(result.pushed))
            summary = { pushed: result.pushed };
          if (name === 'sync_pull' && !result.quarantined && Number.isSafeInteger(result.pulled))
            summary = { pulled: result.pulled, verified: result.verified };
          if (
            name === 'sync_rebase' &&
            result.failed === 0 &&
            Number.isSafeInteger(result.resolved)
          )
            summary = { resolved: result.resolved };
          if (name === 'sync_resolve' && result.conflictId === args.conflictId)
            summary = { conflictId: result.conflictId, strategy: result.strategy };
          if (name === 'sync_retry_failed' && Number.isSafeInteger(result.retriedCount))
            summary = { retried: result.retriedCount };
        }
        return { result, summary };
      } finally {
        await handle.close();
        await unlink(lock);
      }
    },
  };
}
