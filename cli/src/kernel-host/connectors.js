import { lstat, realpath, open, unlink } from 'node:fs/promises';
import path from 'node:path';
import { Worker } from 'node:worker_threads';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { fileHash } from './files.js';
import {
  listConnectorMarketplace,
  getInstalledConnector,
  publishConnector,
  certifyConnector,
  signConnectorAttestation,
  installConnector,
  uninstallConnector,
} from '../connectors/wasm-marketplace.js';

const functions = {
  publish_wasm_connector: publishConnector,
  certify_wasm_connector: certifyConnector,
  sign_wasm_connector_attestation: signConnectorAttestation,
  install_wasm_connector: installConnector,
  uninstall_wasm_connector: uninstallConnector,
  execute_wasm_connector: runAction,
};
function runAction(options) {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./connector-worker.js', import.meta.url), {
      workerData: options,
      env: {},
      execArgv: [],
      resourceLimits: { maxOldGenerationSizeMb: 96 },
    });
    const timer = setTimeout(() => {
      void worker.terminate();
      reject(new Error('Connector execution timed out'));
    }, options.timeoutMs);
    worker.once('message', ({ result, error }) =>
      error ? reject(new Error(error)) : resolve(result),
    );
    worker.once('error', reject);
    worker.once('exit', () => {
      clearTimeout(timer);
      reject(new Error('Connector worker exited without a result'));
    });
  });
}

export async function prepareConnector(name, args, config) {
  if (!config?.home || !path.isAbsolute(config.home) || !config.identity || !config.keyId)
    throw new Error('A scoped connector home and signer identity are required');
  const home = await realpath(config.home);
  const stat = await lstat(home);
  if (home !== config.home || !stat.isDirectory() || stat.mode & 0o077)
    throw new Error('Connector home must be a private directory');
  if (
    !/^[a-z0-9][a-z0-9._-]{1,63}$/.test(args.connectorId) ||
    (args.version !== undefined && !/^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}$/.test(args.version))
  )
    throw new Error('Invalid connector identifier or version');
  for (const field of ['signedBy', 'publisher', 'assessor', 'keyId']) {
    if (
      args[field] !== undefined &&
      args[field] !== (field === 'keyId' ? config.keyId : config.identity)
    )
      throw new Error('Connector authority must match the configured signer');
  }
  const signingKey = process.env[config.signingKeyEnv];
  if (!signingKey || signingKey.length < 24)
    throw new Error('Connector signing credential is unavailable');
  const selected = { connectorHome: home, connectorId: args.connectorId, version: args.version };
  const installed = ['uninstall_wasm_connector', 'execute_wasm_connector'].includes(name);
  async function readBinding() {
    if (name === 'publish_wasm_connector') return { version: args.version ?? '0.1.0' };
    const entry = installed
      ? (await getInstalledConnector(selected)).connector
      : (await listConnectorMarketplace({ ...selected, limit: 500 })).connectors.find(
          (c) => !args.version || c.version === args.version,
        );
    if (!entry?.wasmSha256 || entry.id !== args.connectorId)
      throw new Error('Unknown connector version');
    if (installed && (await fileHash(entry.modulePath)) !== entry.wasmSha256)
      throw new Error('Connector module has changed');
    return {
      version: entry.version,
      sha256: entry.wasmSha256,
      attestation: entry.attestation?.payloadHash ?? null,
      certification: entry.certification?.status ?? null,
    };
  }
  const resolved = await readBinding();
  const minSafetyScore = Math.max(args.minSafetyScore ?? 0, config.minSafetyScore ?? 70);
  const timeoutMs = Math.min(args.timeoutMs ?? 30000, config.maxTimeoutMs ?? 30000);
  if (
    name === 'execute_wasm_connector' &&
    !config.allowedActions?.includes(args.connectorId + '@' + resolved.version + ':' + args.action)
  )
    throw new Error('The operator has not delegated this connector action');
  return {
    binding: {
      home,
      identity: config.identity,
      key_id: config.keyId,
      min_safety_score: minSafetyScore,
      connector: args.connectorId,
      ...resolved,
      timeout_ms: timeoutMs,
    },
    async execute(params) {
      const lock = path.join(home, '.kernel-connector.lock');
      const handle = await open(lock, 'wx', 0o600);
      try {
        if (hostEffectDigest(await readBinding()) !== hostEffectDigest(resolved))
          throw new Error('Connector changed since authorization');
        const result = await functions[name]({
          ...params,
          connectorHome: home,
          version: resolved.version,
          signingKey: name === 'publish_wasm_connector' ? '' : signingKey,
          signedBy: config.identity,
          assessor: config.identity,
          publisher: config.identity,
          keyId: config.keyId,
          verifyStrict: true,
          requireCertified: true,
          force: false,
          minSafetyScore,
          timeoutMs,
          isolatedWorkspace: true,
        });
        const ref = result.connector?.id ?? result.removed?.connectorId;
        if (
          result.success !== true ||
          ref !== args.connectorId ||
          (result.connector?.version ?? result.removed?.version) !== resolved.version
        )
          throw new Error('Connector state change was not confirmed');
        const summary = { connectorId: ref, version: resolved.version };
        if (name === 'execute_wasm_connector') {
          if (
            !result.connector.attestationVerified ||
            result.action !== args.action ||
            !result.execution?.requestId
          )
            throw new Error('Connector execution did not produce a verified result');
          summary.action = result.action;
          summary.requestId = result.execution.requestId;
          summary.output_digest = hostEffectDigest(result.output);
        }
        if (result.certification) summary.status = result.certification.status;
        return { result, summary };
      } finally {
        await handle.close();
        await unlink(lock);
      }
    },
  };
}
