// Only store-bound implementations with a verifiable completion result are callable here.
import { hostEffectDigest } from '../kernel-host-digest.js';

import { x402LedgerOperations, runX402Ledger } from './x402.js';
import { batchOperations, runChildBatch } from './batches.js';
const entityFields = {
  a2a_request_payment: 'request',
  a2a_request_quote: 'quote',
  a2a_provide_quote: 'quote',
  a2a_decline_quote: 'quote',
  a2a_counter_quote: 'quote',
  a2a_revise_quote: 'quote',
  a2a_fulfill_quote: 'quote',
  a2a_rate_agent: 'feedback',
  a2a_respond_to_feedback: 'feedback',
  a2a_register_service: 'service',
  a2a_create_agent_subscription: 'subscription',
  a2a_pause_agent_subscription: 'subscription',
  a2a_resume_agent_subscription: 'subscription',
  a2a_cancel_agent_subscription: 'subscription',
  a2a_create_split_payment: 'splitPayment',
  a2a_subscribe_events: 'subscription',
  register_agent_card: 'agent',
  verify_agent: 'agent',
  register_policy_template: 'policySet',
  load_policy_file: 'policySet',
};
const ownWallet = {
  a2a_create_agent_subscription: 'subscriberAddress',
  a2a_create_split_payment: 'senderAddress',
  a2a_create_conditional_payment: 'buyerAddress',
  a2a_subscribe_events: 'agentAddress',
  a2a_configure_webhooks: 'agentAddress',
  register_agent_card: 'walletAddress',
  agent_instant_checkout: 'buyerAgent',
  checkout_with_crypto: 'walletAddress',
  x402_create_payment_intent: 'payerAddress',
  x402_credit_deposit: 'payerAddress',
  x402_credit_debit: 'payerAddress',
  erc8004_link_wallet: 'agentWallet',
  erc8004_register_identity: 'agentWallet',
  x402_execute_agent_payment: 'payerAddress',
};
function storeIdField(row, key) {
  return row?.[key] ?? row?.[key.replace(/_([a-z])/g, (_, c) => c.toUpperCase())];
}
const owners = {
  a2a_pause_agent_subscription: ['getSubscription', 'subscriptionId', 'subscriber_address'],
  a2a_resume_agent_subscription: ['getSubscription', 'subscriptionId', 'subscriber_address'],
  a2a_cancel_agent_subscription: ['getSubscription', 'subscriptionId', 'subscriber_address'],
  a2a_respond_to_feedback: ['getFeedback', 'feedbackId', 'agent_address'],
};
const direct = new Set([
  ...Object.keys(entityFields),
  ...x402LedgerOperations,
  ...batchOperations,
  'erc8004_link_wallet',
  'erc8004_register_identity',
  'agent_trip_breaker',
  'agent_reset_breaker',
  'agent_trip_all_breakers',
  'agent_reset_all_breakers',
  'agent_set_spending_limits',
  'a2a_save_checkpoint',
  'a2a_list_webhook_dlq',
  'a2a_quarantine_failed_webhooks',
  'a2a_purge_dlq',
  'a2a_replay_dlq_entry',
  'audit_anchor_pq_finality',
  'audit_export',
  'audit_retention',
  'kernel_create_approval',
  'kernel_decide_approval',
  'outbox_redrive_dead_letter',
  'add_order_item',
  'remove_order_item',
  'add_shipment_event',
  'update_gl_account',
  'update_receipt',
  'mark_payment_processing',
  'update_payment',
  'update_return',
  'set_return_item_disposition',
  'export_audit_trail',
  'generate_1099k',
  'export_gdpr_data',
  'delete_gdpr_data',
  'soc2_evidence',
  'backup_database',
  'restore_database',
  'import_full_data',
  'export_full_data',
  'publish_product_catalog',
  'vector_index_product',
  'vector_index_customer',
  'vector_index_order',
  'vector_index_inventory',
  'vector_index_all_products',
  'vector_index_all_customers',
  'vector_index_all_orders',
  'vector_index_all_inventory',
  'vector_clear',
  'vector_clear_all',
  'vector_reindex_all',
]);

export function checkActor(tool, args, ctx) {
  const wallet = ctx.agentConfig?.walletAddress;
  const walletField = ownWallet[tool];
  if (walletField && args[walletField] !== undefined && (!wallet || args[walletField] !== wallet))
    throw new Error('Requested wallet does not match the operator-bound principal wallet');
  return wallet;
}

export function supportsLocal(tool) {
  return direct.has(tool);
}

export async function executeLocal(tool, args, ctx, toolDef, execution) {
  if (batchOperations.has(tool)) return runChildBatch(tool, args, ctx, execution);
  if (x402LedgerOperations.has(tool)) return runX402Ledger(tool, args, ctx, execution);
  if (tool.startsWith('erc8004_') && (!ctx.dbPath || ctx.dbPath === ':memory:'))
    throw new Error('ERC-8004 identities require the endpoint’s persistent SQLite database');
  if (tool.startsWith('a2a_')) {
    if (!ctx.a2aStore || !ctx.agentConfig?.walletAddress)
      throw new Error('A store-scoped A2A service and bound wallet are required');
    const [getter, field, ownerKey] = owners[tool] ?? [];
    if (getter) {
      const row = await ctx.a2aStore[getter]?.(args[field]);
      if (storeIdField(row, ownerKey) !== ctx.agentConfig.walletAddress)
        throw new Error('Resource is outside the delegated wallet');
    }
  }
  return toolDef.handler({
    ...ctx,
    agentConfig: ctx.agentConfig ? { ...ctx.agentConfig, kernelGoverned: true } : undefined,
    params: args,
    allowApply: true,
    extra: {
      idempotencyKey: execution.idempotencyKey,
      commandId: execution.commandId,
      principalId: execution.principalId,
      tenantId: execution.tenantId,
      storeId: execution.storeId,
    },
  });
}

export function localSummary(name, args, result) {
  if (!result || result.success === false || result.error || result.preview || result.dryRun)
    return null;
  if (batchOperations.has(name)) return result;
  if (x402LedgerOperations.has(name)) return result;
  if (
    name.startsWith('erc8004_') &&
    result.identity?.agent_registry === args.registry &&
    result.identity.agent_id === args.agentId &&
    (!args.agentWallet || result.identity.agent_wallet === args.agentWallet)
  )
    return { id: result.identity.id, registry: args.registry, agentId: args.agentId };
  if (
    ['agent_trip_breaker', 'agent_reset_breaker'].includes(name) &&
    result.state === (name === 'agent_trip_breaker' ? 'open' : 'closed')
  )
    return { agentName: args.agentName, state: result.state };
  if (
    ['agent_trip_all_breakers', 'agent_reset_all_breakers'].includes(name) &&
    Number.isSafeInteger(result.count) &&
    result.agents?.length === result.count
  )
    return { globalKillSwitch: name === 'agent_trip_all_breakers', count: result.count };
  if (
    name === 'agent_set_spending_limits' &&
    Object.entries(args).length &&
    Object.entries(args).every(([k, v]) => result.config?.[k] === v)
  )
    return { limits: { ...args } };
  const ref = result[entityFields[name]]?.id;
  if (typeof ref === 'string' && ref.length > 0) return { reference: ref };
  if (
    name.startsWith('vector_') &&
    result.success === true &&
    (result.message || result.indexed !== undefined || result.reindexed !== undefined)
  )
    return { result_digest: hostEffectDigest(result) };
  switch (name) {
    case 'a2a_save_checkpoint':
      if (result.agentAddress) return { wallet: result.agentAddress };
      break;
    case 'backup_database':
      if (result.checksum && result.sizeBytes > 0)
        return { checksum: result.checksum, size_bytes: result.sizeBytes };
      break;
    case 'restore_database':
      if (result.checksumVerified === true)
        return { checksum_verified: true, target: args.targetPath };
      break;
    case 'export_full_data':
      if (Number.isSafeInteger(result.total)) return { exported: result.total };
      break;
    case 'import_full_data':
      if (Number.isSafeInteger(result.totalCreated)) return { created: result.totalCreated };
      break;
    case 'a2a_replay_dlq_entry':
      if (result.replayed === true) return { reference: args.dlqId };
      break;
    case 'a2a_list_webhook_dlq':
      if (Array.isArray(result.entries)) return { count: result.entries.length };
      break;
    case 'a2a_quarantine_failed_webhooks':
      if (Number.isSafeInteger(result.quarantined)) return { quarantined: result.quarantined };
      break;
    case 'a2a_purge_dlq':
      if (Number.isSafeInteger(result.purged)) return { purged: result.purged };
      break;
    case 'audit_anchor_pq_finality':
      if (result.anchored && result.record)
        return {
          epoch: result.record.epoch,
          checkpoint_sha384: result.record.checkpoint_sha384,
        };
      break;
    case 'kernel_create_approval':
      if (result.approval?.id && result.approval?.status)
        return {
          approval_id: result.approval.id,
          status: result.approval.status,
          command_type: result.approval.commandType,
        };
      break;
    case 'kernel_decide_approval':
      if (result.approval?.id && result.approval?.status && result.approval?.decidedBy)
        return {
          approval_id: result.approval.id,
          status: result.approval.status,
          decided_by: result.approval.decidedBy,
        };
      break;
    case 'outbox_redrive_dead_letter':
      if (result.eventId && typeof result.redriven === 'boolean')
        return {
          event_id: result.eventId,
          redriven: result.redriven,
        };
      break;
    case 'add_order_item':
      if (result.item?.id && result.item?.sku)
        return {
          order_id: args.orderId,
          item_id: result.item.id,
          sku: result.item.sku,
        };
      break;
    case 'remove_order_item':
      if (result.orderId === args.orderId && result.itemId === args.itemId)
        return {
          order_id: args.orderId,
          item_id: args.itemId,
          removed: true,
        };
      break;
    case 'add_shipment_event':
      if (result.event?.id)
        return {
          shipment_id: args.shipmentId,
          event_id: result.event.id,
          event_type: args.eventType,
        };
      break;
    case 'update_gl_account':
      if (result.account?.id)
        return {
          account_id: result.account.id,
          status: result.account.status,
        };
      break;
    case 'update_receipt':
      if (result.receipt?.id)
        return {
          receipt_id: result.receipt.id,
          status: result.receipt.status,
        };
      break;
    case 'mark_payment_processing':
    case 'update_payment':
      if (result.payment?.id)
        return {
          payment_id: result.payment.id,
          status: result.payment.status,
        };
      break;
    case 'update_return':
      if (result.return?.id)
        return {
          return_id: result.return.id,
          status: result.return.status,
        };
      break;
    case 'set_return_item_disposition':
      if (result.item?.id)
        return {
          return_id: args.returnId,
          item_id: result.item.id,
          disposition: result.item.disposition,
        };
      break;
    case 'audit_export':
      if (Number.isSafeInteger(result.exportedEntries)) return { entries: result.exportedEntries };
      break;
    case 'audit_retention':
      if (Number.isSafeInteger(result.entriesRemoved)) return { removed: result.entriesRemoved };
      break;
    case 'generate_1099k':
      if (result.year === args.year && result.generatedAt) return { year: result.year };
      break;
    case 'export_gdpr_data':
      if (result.customerId === args.customerId && result.personalData !== undefined)
        return { exported: true };
      break;
    case 'delete_gdpr_data':
      if (result.customerId === args.customerId && result.deletedAt) return { erased: true };
      break;
    case 'soc2_evidence':
      if (result.controls && result.generatedAt) return { generated: true };
      break;
    case 'export_audit_trail':
      if (result.entries || result.data || result.csv || result.format) return { exported: true };
      break;
    case 'publish_product_catalog':
      if (
        result.catalogEntryId &&
        result.productId === args.productId &&
        result.status === 'active'
      )
        return { product_id: args.productId, reference: result.catalogEntryId };
      break;
  }
  return null;
}
