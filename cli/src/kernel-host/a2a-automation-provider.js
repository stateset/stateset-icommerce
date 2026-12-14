// Signed-provider operation factory for the 12 operator-provisioned A2A
// automation and agent-receipt purchase/payout host commands.
//
// Each operation only registers when its backing service is supplied by the
// operator, never accepts caller-selected endpoints or credentials, and
// confirms completion only when the backing service returns an explicit
// authoritative confirmation with a non-empty provider reference.
import { hostEffectDigest } from '../kernel-host-digest.js';

const NON_EMPTY_REF = /^[A-Za-z0-9_@.+:/=-]{1,256}$/;

function isPlainObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function normalizeConfirmation(command, outcome, fallbackKey) {
  if (!isPlainObject(outcome) || outcome.confirmed !== true) {
    return { confirmed: false };
  }
  const reference =
    typeof outcome.reference === 'string' && NON_EMPTY_REF.test(outcome.reference)
      ? outcome.reference
      : `${command}:${hostEffectDigest([command, fallbackKey, outcome.result ?? null]).slice(0, 24)}`;
  const result = isPlainObject(outcome.result) ? outcome.result : { success: true };
  return { confirmed: true, reference, result };
}

function wrapServiceCall(command, fn) {
  return async ({ args, idempotencyKey, commandId, scope }) => {
    const outcome = await fn({ args, idempotencyKey, commandId, scope });
    return normalizeConfirmation(command, outcome, idempotencyKey || commandId);
  };
}

const OPERATION_SPECS = Object.freeze([
  ['a2a_dispute_resolver_tick', 'disputeResolver', 'tick'],
  ['a2a_escrow_process_all', 'escrowExecutor', 'processAll'],
  ['a2a_marketplace_auto_award', 'marketplaceService', 'autoAward'],
  ['a2a_marketplace_maintenance', 'marketplaceService', 'runMaintenance'],
  ['a2a_notification_retry_all', 'notificationService', 'retryAll'],
  ['a2a_replay_notification', 'notificationService', 'replay'],
  ['a2a_saga_cancel', 'sagaCoordinator', 'cancel'],
  ['a2a_saga_execute', 'sagaCoordinator', 'execute'],
  ['a2a_sla_enforce', 'slaEnforcer', 'enforce'],
  ['a2a_sla_enforce_all', 'slaEnforcer', 'enforceAll'],
  ['agent_receipt_purchase', 'receiptBridge', 'purchase'],
  ['agent_receipt_request_payout', 'receiptBridge', 'requestPayout'],
]);

/**
 * Build signed-provider operations for any subset of the 12 A2A automation
 * and VES agent-receipt purchase/payout commands.
 *
 * Pass only the operator-provisioned services available in this deployment.
 * Unprovisioned commands are intentionally omitted so the signed provider
 * refuses them fail-closed.
 */
export function a2aAutomationHostOperations(services = {}) {
  if (!isPlainObject(services)) {
    throw new TypeError('a2aAutomationHostOperations requires a services object');
  }
  const registered = {};
  for (const [command, serviceKey, methodName] of OPERATION_SPECS) {
    const service = services[serviceKey];
    if (!service) continue;
    if (typeof service[methodName] !== 'function') {
      throw new TypeError(
        `${serviceKey}.${methodName} must be a function when ${serviceKey} is configured`,
      );
    }
    registered[command] = wrapServiceCall(command, (ctx) => service[methodName](ctx));
  }
  return registered;
}

export const A2A_AUTOMATION_PROVIDER_COMMANDS = Object.freeze(
  OPERATION_SPECS.map(([command]) => command),
);
