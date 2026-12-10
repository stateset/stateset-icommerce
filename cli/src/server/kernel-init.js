/**
 * Strict Kernel Governance Bootstrap for StateSet iCommerce Server.
 *
 * Generates operator-owned, mode-0600 `kernel-policy.json`,
 * `kernel-principal.json`, and `kernel-config.json` files inside the server's
 * state directory so `stateset-server start --strict --apply` enforces
 * deny-by-default kernel authority on `/mcp` out of the box.
 */

import fs from 'node:fs';
import path from 'node:path';
import { loadKernelConfig } from '../kernel-config.js';
import { getRuntimePaths, resolveDefaultStateDir } from './runtime.js';

export const DEFAULT_STRICT_CAPABILITIES = Object.freeze([
  'inventory.item.create',
  'checkout.commit',
  'payments.create',
  'payments.create_refund',
  'payments.complete',
  'payments.complete_refund',
  'products.create',
  'customers.create',
  'carts.create',
  'carts.item.add',
  'carts.shipping_address.set',
  'carts.payment_method.set',
  'carts.coupon.apply',
  'carts.tax.calculate',
  'shipments.create',
  'returns.create',
  'returns.tracking.add',
]);

function assertSafeIdentifier(value, label) {
  const clean = String(value ?? '').trim();
  if (!clean) {
    throw new Error(`${label} must be a non-empty string.`);
  }
  if (/[\r\n\t\0]/.test(clean) || clean.length > 160) {
    throw new Error(`${label} contains invalid characters or exceeds 160 characters.`);
  }
  return clean;
}

export function getDefaultStrictKernelPaths(stateDir = resolveDefaultStateDir()) {
  const paths = getRuntimePaths(stateDir);
  const kernelDir = path.join(paths.stateDir, 'kernel');
  return {
    kernelDir,
    policyPath: path.join(kernelDir, 'kernel-policy.json'),
    principalPath: path.join(kernelDir, 'kernel-principal.json'),
    configPath: path.join(kernelDir, 'kernel-config.json'),
  };
}

/**
 * Build strict kernel policy and principal documents matching
 * `kernel/examples/strict-policy.json` and `loadKernelConfig()`.
 */
export function buildStrictKernelArtifacts({
  tenantId = 'tenant:local',
  storeId = 'store:production',
  agentId = 'agent:icommerce-operator',
  delegatedBy = 'user:operator',
  policyVersion = 'production-v1',
  capabilities = DEFAULT_STRICT_CAPABILITIES,
  requireRefundApproval = true,
} = {}) {
  const cleanTenantId = assertSafeIdentifier(tenantId, 'tenantId');
  const cleanStoreId = assertSafeIdentifier(storeId, 'storeId');
  const cleanAgentId = assertSafeIdentifier(agentId, 'agentId');
  const cleanDelegatedBy = assertSafeIdentifier(delegatedBy, 'delegatedBy');
  const cleanPolicyVersion = assertSafeIdentifier(policyVersion, 'policyVersion');

  const capList = Array.from(
    new Set(
      (Array.isArray(capabilities) ? capabilities : DEFAULT_STRICT_CAPABILITIES)
        .map((c) => String(c || '').trim())
        .filter(Boolean),
    ),
  );
  if (capList.length === 0) {
    throw new Error('At least one strict kernel capability is required.');
  }

  const commands = {};
  for (const capability of capList) {
    commands[capability] = {
      required_capabilities: [capability],
      requires_approval:
        capability === 'payments.create_refund' ? Boolean(requireRefundApproval) : false,
      requires_tenant: true,
      requires_store: true,
      allowed_tenant_ids: [cleanTenantId],
      allowed_store_ids: [cleanStoreId],
      requires_agent_delegation: true,
      requires_signed_authority: false,
    };
  }

  const policy = {
    version: cleanPolicyVersion,
    commands,
    trusted_authority_keys: {},
  };

  const principal = {
    id: cleanAgentId,
    kind: 'agent',
    tenant_id: cleanTenantId,
    delegated_by: cleanDelegatedBy,
    capabilities: capList,
  };

  return {
    tenantId: cleanTenantId,
    storeId: cleanStoreId,
    agentId: cleanAgentId,
    delegatedBy: cleanDelegatedBy,
    policyVersion: cleanPolicyVersion,
    policy,
    principal,
  };
}

function writeRestrictedJson(filePath, value) {
  fs.writeFileSync(filePath, JSON.stringify(value, null, 2) + '\n', { mode: 0o600 });
  try {
    fs.chmodSync(filePath, 0o600);
  } catch {
    // Best effort on filesystems that do not enforce POSIX modes.
  }
}

/**
 * Persist operator-owned strict kernel policy, principal, and metadata files
 * into `<stateDir>/kernel/` and validate them through `loadKernelConfig()`.
 */
export function initStrictKernelFiles({
  stateDir = resolveDefaultStateDir(),
  tenantId = 'tenant:local',
  storeId = 'store:production',
  agentId = 'agent:icommerce-operator',
  delegatedBy = 'user:operator',
  policyVersion = 'production-v1',
  capabilities = DEFAULT_STRICT_CAPABILITIES,
  requireRefundApproval = true,
  force = false,
} = {}) {
  const kernelPaths = getDefaultStrictKernelPaths(stateDir);
  const existing = [
    kernelPaths.policyPath,
    kernelPaths.principalPath,
    kernelPaths.configPath,
  ].filter((p) => fs.existsSync(p));

  if (existing.length > 0 && !force) {
    throw new Error(
      `Strict kernel configuration already exists in ${kernelPaths.kernelDir}. Pass --force to overwrite.`,
    );
  }

  const artifacts = buildStrictKernelArtifacts({
    tenantId,
    storeId,
    agentId,
    delegatedBy,
    policyVersion,
    capabilities,
    requireRefundApproval,
  });

  fs.mkdirSync(kernelPaths.kernelDir, { recursive: true, mode: 0o700 });
  try {
    fs.chmodSync(kernelPaths.kernelDir, 0o700);
  } catch {
    // Best effort.
  }

  writeRestrictedJson(kernelPaths.policyPath, artifacts.policy);
  writeRestrictedJson(kernelPaths.principalPath, artifacts.principal);
  writeRestrictedJson(kernelPaths.configPath, {
    storeId: artifacts.storeId,
    tenantId: artifacts.tenantId,
    agentId: artifacts.agentId,
    delegatedBy: artifacts.delegatedBy,
    policyVersion: artifacts.policyVersion,
    requireRefundApproval: Boolean(requireRefundApproval),
    createdAt: new Date().toISOString(),
  });

  // Immediately verify the generated bundle passes the authoritative kernel loader.
  const loaded = loadKernelConfig({
    policyPath: kernelPaths.policyPath,
    principalPath: kernelPaths.principalPath,
    storeId: artifacts.storeId,
    allowLegacyWrites: false,
    requireForApply: true,
  });

  return {
    initialized: true,
    overwritten: existing.length > 0,
    ...kernelPaths,
    storeId: artifacts.storeId,
    tenantId: artifacts.tenantId,
    agentId: artifacts.agentId,
    delegatedBy: artifacts.delegatedBy,
    policyVersion: artifacts.policyVersion,
    capabilityCount: artifacts.principal.capabilities.length,
    requireRefundApproval: Boolean(requireRefundApproval),
    strict: Boolean(loaded?.strict),
  };
}

/**
 * Resolve kernel config inputs for `stateset-server run` / `start` / `install`.
 *
 * When `strict` is true and explicit `--kernel-*` flags (or `STATESET_KERNEL_*`
 * env vars) are omitted, loads the operator-owned files created by
 * `stateset-server init --strict` and fails closed if they do not exist.
 */
export function resolveStrictKernelConfig({
  stateDir = resolveDefaultStateDir(),
  policyPath = null,
  principalPath = null,
  storeId = null,
  hostEffectsPath = null,
  strict = false,
  env = process.env,
} = {}) {
  let effectivePolicyPath = policyPath || env.STATESET_KERNEL_POLICY || null;
  let effectivePrincipalPath = principalPath || env.STATESET_KERNEL_PRINCIPAL || null;
  let effectiveStoreId = storeId || env.STATESET_KERNEL_STORE_ID || null;

  const hasExplicit = Boolean(effectivePolicyPath || effectivePrincipalPath || effectiveStoreId);

  if (strict && !hasExplicit) {
    const defaults = getDefaultStrictKernelPaths(stateDir);
    if (
      !fs.existsSync(defaults.policyPath) ||
      !fs.existsSync(defaults.principalPath) ||
      !fs.existsSync(defaults.configPath)
    ) {
      throw new Error(
        `Strict kernel configuration not initialized in ${defaults.kernelDir}. ` +
          'Run `stateset-server init --strict` first (or pass --kernel-policy, --kernel-principal, and --kernel-store-id).',
      );
    }

    let meta = {};
    try {
      meta = JSON.parse(fs.readFileSync(defaults.configPath, 'utf8'));
    } catch (err) {
      throw new Error(
        `Unable to read strict kernel metadata at ${defaults.configPath}: ${err instanceof Error ? err.message : String(err)}`,
      );
    }

    effectivePolicyPath = defaults.policyPath;
    effectivePrincipalPath = defaults.principalPath;
    effectiveStoreId =
      typeof meta?.storeId === 'string' && meta.storeId.trim() ? meta.storeId.trim() : null;
  }

  return loadKernelConfig({
    policyPath: effectivePolicyPath,
    principalPath: effectivePrincipalPath,
    storeId: effectiveStoreId,
    hostEffectsPath,
    allowLegacyWrites: false,
    requireForApply: Boolean(strict),
    env,
  });
}
