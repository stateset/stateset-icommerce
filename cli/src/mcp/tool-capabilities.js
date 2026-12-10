import { repositoryCommands } from '../kernel-repository-commands.js';
import { KERNEL_CAPABILITY_BY_TOOL, kernelCapabilityForCall } from '../kernel-tool-execution.js';
import { normalizeToolName } from './policy-helpers.js';

/** Operator-supplied capabilities constrain discovery and every execution path. */
export function normalizeToolCapabilities(capabilities) {
  if (capabilities === null || capabilities === undefined) return null;
  if (!Array.isArray(capabilities)) {
    throw new TypeError('capabilities must be an array');
  }
  return new Set(capabilities.map((capability) => String(capability).trim()).filter(Boolean));
}

export function capabilityAllowsTool(tool, capabilities, params) {
  if (!capabilities) return true;
  const name = normalizeToolName(tool?.name);
  const permission = String(tool?.permission || 'read');
  const domain = String(tool?.policyDomain || '').trim();
  return (
    capabilities.has('*') ||
    capabilities.has(name) ||
    capabilities.has(`permission:${permission}`) ||
    (permission === 'read' && capabilities.has('read:*')) ||
    (domain && capabilities.has(`${domain}.*`)) ||
    (params === undefined
      ? capabilities.has(KERNEL_CAPABILITY_BY_TOOL[name]) ||
        capabilities.has(repositoryCommands[name]?.variant?.capability)
      : capabilities.has(kernelCapabilityForCall(name, params)))
  );
}
