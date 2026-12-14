import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, isAbsolute, resolve } from 'node:path';

import { hostToolDomains } from './kernel-host/tools.js';
import { BUILT_IN_COMMANDS } from './kernel-proof-approver.js';

function readJsonFile(filePath, label) {
  const resolved = resolve(filePath);
  let value;
  try {
    value = JSON.parse(readFileSync(resolved, 'utf8'));
  } catch (error) {
    throw new Error(`Unable to load ${label} JSON from ${resolved}: ${error.message}`);
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error(`${label} JSON must contain an object.`);
  }
  return value;
}

function isPlainObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function rejectUnknownFields(value, allowed, label) {
  const unknown = Object.keys(value).filter((key) => !allowed.includes(key));
  if (unknown.length > 0) throw new Error(`${label} has unknown fields: ${unknown.join(', ')}.`);
}

const isUnitInterval = (value) => typeof value === 'number' && value >= 0 && value <= 1;

function resolveEngineModule(specifier, approverFile) {
  const target =
    specifier.startsWith('.') || isAbsolute(specifier)
      ? resolve(dirname(approverFile), specifier)
      : specifier;
  // A package is looked for beside the approver file, then beside this CLI.
  for (const from of [approverFile, import.meta.url]) {
    try {
      return createRequire(from).resolve(target);
    } catch {
      // Try the next place.
    }
  }
  throw new Error(`Kernel approver engine ${specifier} cannot be found.`);
}

/**
 * An operator's approver file: which NSR engine decides, where its proofs are
 * kept, and the policy that decides each command. Paths are relative to the
 * file. Every field is checked here, so a typo stops the server rather than
 * quietly approving nothing (or something).
 *
 *   {
 *     "engine": "@stateset/nsr-embedded",
 *     "proofs": "./proofs",
 *     "ttl_seconds": 300,
 *     "commands": {
 *       "payments.create_refund": {
 *         "policy": "./refund-policy.json",
 *         "routing_thresholds": { "act": 0.8, "confirm": 0.5 }
 *       }
 *     }
 *   }
 */
function readApproverConfig(approverPath, kernelPolicy) {
  const file = resolve(approverPath);
  const config = readJsonFile(file, 'kernel approver');
  rejectUnknownFields(config, ['engine', 'proofs', 'ttl_seconds', 'commands'], 'Kernel approver');
  if (typeof config.engine !== 'string' || !config.engine.trim()) {
    throw new Error('Kernel approver requires an engine module.');
  }
  if (typeof config.proofs !== 'string' || !config.proofs.trim()) {
    throw new Error('Kernel approver requires a proofs directory.');
  }
  const ttlSeconds = config.ttl_seconds ?? 300;
  if (typeof ttlSeconds !== 'number' || !(ttlSeconds > 0 && ttlSeconds <= 3600)) {
    throw new Error('Kernel approver ttl_seconds must be between 1 and 3600.');
  }
  if (!isPlainObject(config.commands) || Object.keys(config.commands).length === 0) {
    throw new Error('Kernel approver requires at least one command.');
  }

  const commands = {};
  for (const [commandType, entry] of Object.entries(config.commands)) {
    const label = `Kernel approver command ${commandType}`;
    if (!Object.hasOwn(BUILT_IN_COMMANDS, commandType)) {
      throw new Error(
        `${label} has no built-in facts; supported: ${Object.keys(BUILT_IN_COMMANDS).join(', ')}.`,
      );
    }
    // An approval the kernel does not ask for is never checked against.
    if (kernelPolicy.commands?.[commandType]?.requires_approval !== true) {
      throw new Error(
        `${label}: the kernel policy must set requires_approval for it, or its decisions would not be enforced.`,
      );
    }
    if (!isPlainObject(entry)) throw new Error(`${label} must be an object.`);
    rejectUnknownFields(entry, ['policy', 'routing_thresholds'], label);
    if (typeof entry.policy !== 'string' || !entry.policy.trim()) {
      throw new Error(`${label} requires a policy file.`);
    }
    const policyPath = resolve(dirname(file), entry.policy);
    const policy = readJsonFile(policyPath, `${commandType} decision policy`);
    if (typeof policy.goal !== 'string' || !policy.goal || !Array.isArray(policy.rules)) {
      throw new Error(`${label}: ${policyPath} is not an NSR policy; it needs a goal and rules.`);
    }
    const thresholds = entry.routing_thresholds;
    if (
      !isPlainObject(thresholds) ||
      !isUnitInterval(thresholds.act) ||
      !isUnitInterval(thresholds.confirm) ||
      thresholds.confirm > thresholds.act
    ) {
      throw new Error(
        `${label} requires routing_thresholds: act and confirm between 0 and 1, confirm no higher than act.`,
      );
    }
    rejectUnknownFields(thresholds, ['act', 'confirm'], `${label} routing_thresholds`);
    commands[commandType] = {
      policy,
      policyPath,
      routingThresholds: { act: thresholds.act, confirm: thresholds.confirm },
    };
  }

  return {
    file,
    engine: resolveEngineModule(config.engine, file),
    proofs: resolve(dirname(file), config.proofs),
    ttlSeconds,
    commands,
  };
}

function readHostEffectsConfig(path) {
  const config = readJsonFile(path, 'kernel host effects');
  const sections = ['commands', 'providers', 'fileRoots', 'connectors', 'sync', 'imports'];
  rejectUnknownFields(config, sections, 'Kernel host effects');
  for (const key of sections) {
    if (config[key] !== undefined && !isPlainObject(config[key]))
      throw new Error('Invalid kernel host effects ' + key);
  }
  for (const [name, entry] of Object.entries(config.commands ?? {})) {
    if (!Object.hasOwn(hostToolDomains, name) || !isPlainObject(entry))
      throw new Error('Unknown kernel host effect ' + name);
    rejectUnknownFields(
      entry,
      [
        'provider',
        'bindings',
        'allowedUrls',
        'customerId',
        'sellerWallet',
        'asset',
        'network',
        'intervalMs',
        'customTool',
        'secretEnv',
      ],
      'Kernel host command ' + name,
    );
    if (
      entry.secretEnv !== undefined &&
      (name !== 'a2a_configure_webhooks' || !/^[A-Z][A-Z0-9_]+$/.test(entry.secretEnv))
    )
      throw new Error('Invalid operator webhook secret binding');
    if (
      entry.intervalMs !== undefined &&
      (!['agent_start_loop', 'a2a_billing_start', 'a2a_dispute_resolver_start'].includes(name) ||
        !Number.isSafeInteger(entry.intervalMs) ||
        entry.intervalMs <= 0)
    )
      throw new Error('Invalid governed schedule interval');
    if (
      entry.customTool !== undefined &&
      (name !== 'a2a_schedule_action' ||
        ![
          'a2a_pay',
          'a2a_request_quote',
          'a2a_get_escrow',
          'agent_get_status',
          'a2a_send_message',
          'a2a_billing_tick',
          'agent_check_sla_compliance',
        ].includes(entry.customTool))
    )
      throw new Error('Invalid governed custom schedule tool');
    for (const key of ['customerId', 'sellerWallet', 'asset', 'network']) {
      if (entry[key] !== undefined && (typeof entry[key] !== 'string' || !entry[key].trim()))
        throw new Error(`Invalid host command ${key} for ${name}`);
    }
    if (
      entry.provider !== undefined &&
      (typeof entry.provider !== 'string' || !Object.hasOwn(config.providers ?? {}, entry.provider))
    )
      throw new Error('Unconfigured provider for ' + name);
    if (entry.bindings !== undefined && !isPlainObject(entry.bindings))
      throw new Error('Invalid operator bindings for ' + name);
    if (
      entry.allowedUrls !== undefined &&
      (!Array.isArray(entry.allowedUrls) || entry.allowedUrls.some((v) => typeof v !== 'string'))
    )
      throw new Error('Invalid URL bindings for ' + name);
  }
  for (const [name, provider] of Object.entries(config.providers ?? {})) {
    if (!isPlainObject(provider) || provider.id !== name)
      throw new Error('Kernel provider name must match its ID');
    rejectUnknownFields(
      provider,
      ['id', 'url', 'publicKey', 'tokenEnv'],
      'Kernel host provider ' + name,
    );
  }
  if (config.fileRoots) {
    rejectUnknownFields(config.fileRoots, ['input', 'output', 'reports'], 'Host file roots');
    for (const [key, dir] of Object.entries(config.fileRoots)) {
      if (typeof dir !== 'string' || !dir.trim())
        throw new Error('Kernel host file roots require a directory');
      config.fileRoots[key] = resolve(dirname(resolve(path)), dir);
    }
  }
  if (config.imports) {
    rejectUnknownFields(config.imports, ['shopify', 'woocommerce'], 'Kernel import sources');
    for (const [source, entry] of Object.entries(config.imports)) {
      if (!isPlainObject(entry)) throw new Error('Invalid kernel import source ' + source);
      const fields =
        source === 'shopify'
          ? ['shopDomain', 'apiVersion', 'accessTokenEnv']
          : ['siteUrl', 'consumerKeyEnv', 'consumerSecretEnv'];
      rejectUnknownFields(entry, fields, 'Kernel import source ' + source);
      if (
        fields.some(
          (k) =>
            typeof entry[k] !== 'string' ||
            !entry[k].trim() ||
            (k.endsWith('Env') && !/^[A-Z][A-Z0-9_]*$/.test(entry[k])),
        )
      )
        throw new Error('Incomplete kernel import source ' + source);
    }
  }
  if (config.connectors) {
    const c = config.connectors;
    rejectUnknownFields(
      c,
      [
        'home',
        'signingKeyEnv',
        'keyId',
        'identity',
        'minSafetyScore',
        'maxTimeoutMs',
        'allowedActions',
      ],
      'Kernel connectors',
    );
    if (typeof c.home !== 'string' || !isAbsolute(c.home))
      throw new Error('Kernel connectors require an absolute home directory');
    for (const key of ['identity', 'keyId']) {
      if (c[key] !== undefined && (typeof c[key] !== 'string' || !c[key].trim()))
        throw new Error('Invalid kernel connector ' + key);
    }
    if (
      c.signingKeyEnv !== undefined &&
      (typeof c.signingKeyEnv !== 'string' || !/^[A-Z][A-Z0-9_]*$/.test(c.signingKeyEnv))
    )
      throw new Error('Invalid kernel connector signingKeyEnv');
    for (const [key, min, max] of [
      ['minSafetyScore', 0, 100],
      ['maxTimeoutMs', 50, 300000],
    ]) {
      if (c[key] !== undefined && (!Number.isSafeInteger(c[key]) || c[key] < min || c[key] > max))
        throw new Error('Invalid kernel connector ' + key);
    }
    if (
      c.allowedActions !== undefined &&
      (!Array.isArray(c.allowedActions) ||
        c.allowedActions.some(
          (value) => typeof value !== 'string' || !/^[^\s@:]+@[^\s@:]+:[^\s@:]+$/.test(value),
        ))
    )
      throw new Error('Invalid kernel connector allowedActions');
  }
  if (config.sync) {
    rejectUnknownFields(config.sync, ['projectRoot'], 'Kernel sync');
    const root = config.sync.projectRoot;
    if (typeof root !== 'string' || !root.trim())
      throw new Error('Kernel sync requires a project root');
    config.sync.projectRoot = resolve(dirname(resolve(path)), root);
  }
  return config;
}

/**
 * Load trusted kernel configuration from operator-controlled files.
 * No policy, principal, or store scope is accepted from model tool arguments.
 */
export function loadKernelConfig({
  policyPath,
  principalPath,
  storeId,
  approverPath,
  hostEffectsPath,
  allowLegacyWrites = false,
  requireForApply = false,
  env = process.env,
} = {}) {
  const effectivePolicyPath = policyPath || env.STATESET_KERNEL_POLICY || null;
  const effectivePrincipalPath = principalPath || env.STATESET_KERNEL_PRINCIPAL || null;
  const effectiveStoreId = storeId || env.STATESET_KERNEL_STORE_ID || null;
  const effectiveApproverPath = approverPath || env.STATESET_KERNEL_APPROVER || null;
  const effectiveHostEffectsPath = hostEffectsPath || env.STATESET_KERNEL_HOST_EFFECTS || null;
  const configured = Boolean(
    effectivePolicyPath ||
    effectivePrincipalPath ||
    effectiveStoreId ||
    effectiveApproverPath ||
    effectiveHostEffectsPath,
  );
  if (!configured) {
    if (requireForApply && !allowLegacyWrites) {
      throw new Error(
        'Apply mode requires trusted kernel configuration. Provide --kernel-policy, ' +
          '--kernel-principal, and --kernel-store-id, or explicitly use ' +
          '--kernel-allow-legacy-writes for a controlled migration.',
      );
    }
    return null;
  }

  const missing = [];
  if (!effectivePolicyPath) missing.push('--kernel-policy');
  if (!effectivePrincipalPath) missing.push('--kernel-principal');
  if (!effectiveStoreId) missing.push('--kernel-store-id');
  if (missing.length > 0) {
    throw new Error(`Incomplete trusted kernel configuration; missing ${missing.join(', ')}.`);
  }

  const policy = readJsonFile(effectivePolicyPath, 'kernel policy');
  const principal = readJsonFile(effectivePrincipalPath, 'kernel principal');
  if (typeof policy.version !== 'string' || !policy.version.trim()) {
    throw new Error('Kernel policy requires a non-empty version.');
  }
  if (!policy.commands || typeof policy.commands !== 'object' || Array.isArray(policy.commands)) {
    throw new Error('Kernel policy requires a commands object.');
  }
  if (typeof principal.id !== 'string' || !principal.id.trim()) {
    throw new Error('Kernel principal requires a non-empty id.');
  }
  if (!Array.isArray(principal.capabilities)) {
    throw new Error('Kernel principal requires a capabilities array.');
  }

  return {
    policy,
    principal,
    storeId: String(effectiveStoreId),
    strict: !allowLegacyWrites,
    ...(effectiveHostEffectsPath
      ? { hostEffects: readHostEffectsConfig(effectiveHostEffectsPath) }
      : {}),
    ...(effectiveApproverPath
      ? { approver: readApproverConfig(effectiveApproverPath, policy) }
      : {}),
  };
}

export default { loadKernelConfig };
