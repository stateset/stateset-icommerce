import { randomUUID } from 'node:crypto';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { requireScopedA2AStore } from '../tools/scoped-store.js';
import { withKernelRuntime, agentRuntimeTools } from '../tools/agent-runtime.js';
import { createWorkflowService } from '../a2a/workflows.js';
import { formatDecimal } from '../utils/exact-decimal.js';

const runtimeTools = new Map(agentRuntimeTools.map((tool) => [tool.name, tool]));
const serializedRuntimeChanges = new Set([
  'agent_set_strategy',
  'agent_set_dynamic_pricing',
  'agent_enable_settlement',
]);
const parentFinancialTerms = new Set([
  'amount',
  'total',
  'fees',
  'tax',
  'percent',
  'percentage',
  'penaltyPercent',
]);
function cleanChild(value, key) {
  if (typeof value === 'number' && parentFinancialTerms.has(key)) return formatDecimal(value);
  if (value && !Array.isArray(value) && typeof value === 'object')
    return Object.fromEntries(
      Object.entries(value)
        .filter(([, v]) => v !== undefined)
        .map(([k, v]) => [k, cleanChild(v, k)]),
    );
  if (Array.isArray(value)) return value.map((v) => cleanChild(v, key));
  return value;
}
function workflowChild(child) {
  return {
    requireConfirmation: true,
    async requestQuote(args) {
      const r = await child('a2a_request_quote', args);
      return { quote: { id: r.reference } };
    },
    async pay(args) {
      const r = await child('a2a_pay', args);
      return { payment: { id: r.payment?.id ?? r.reference }, success: true };
    },
  };
}
function guardedOperations(child, wallet, store) {
  return {
    ...workflowChild(child),
    provideQuote: (quoteId, args) => child('a2a_provide_quote', { quoteId, ...args }),
    reviseQuote: (quoteId, args) => child('a2a_revise_quote', { quoteId, ...args }),
    counterQuote: (quoteId, args) => child('a2a_counter_quote', { quoteId, ...args }),
    declineQuote: (quoteId, reason) => child('a2a_decline_quote', { quoteId, reason }),
    acceptQuote: (quoteId) => child('a2a_accept_quote', { quoteId }),
    fulfillQuote: (quoteId) => child('a2a_fulfill_quote', { quoteId }),
    settleConditionalPayment: (escrowId) => child('a2a_settle_conditional_payment', { escrowId }),
    createConditionalPayment: async ({ memo: _memo, ...args }) => {
      const r = await child('a2a_create_conditional_payment', { ...args, buyerAddress: wallet });
      return { escrow: { id: r.escrow?.id ?? r.reference } };
    },
    rateCounterparty: (args) => child('a2a_rate_agent', args),
    enforceSLA: (serviceId) => child('a2a_sla_enforce', { serviceId }),
    maintainMarketplace: () => child('a2a_marketplace_maintenance', {}),
    async processSubscriptionBilling() {
      const now = new Date().toISOString();
      const due = [...store.getDueSubscriptions(now), ...store.getExpiredTrials(now)].filter(
        (row) => row.subscriber_address === wallet,
      );
      if (!due.length) return { processed: 0 };
      return child('a2a_process_subscription_billing', {});
    },
  };
}
function summaryFor(name, args, result) {
  if (!result || result.success === false || result.error) return null;
  switch (name) {
    case 'agent_create_runtime':
      return (
        result.agent?.walletAddress && {
          runtime: result.agent.name,
          agentId: result.agent.agentId,
          wallet: result.agent.walletAddress,
        }
      );
    case 'agent_destroy_runtime':
      return { runtime: args.name, destroyed: true };
    case 'agent_set_strategy':
      return { runtime: args.name, strategy: args.strategy };
    case 'agent_set_dynamic_pricing':
      return (
        result.config && { runtime: args.name, config_digest: hostEffectDigest(result.config) }
      );
    case 'agent_enable_settlement':
      return (
        result.settlement?.walletAddress && {
          wallet: result.settlement.walletAddress,
          chain: result.settlement.chainId,
          simulation: result.settlement.simulate,
        }
      );
    case 'agent_broadcast_rfq':
      return result.rfq?.id && { rfqId: result.rfq.id, sellers_contacted: result.sellersContacted };
    case 'agent_award_rfq':
      return (
        result.winningQuoteId && { rfqId: result.rfqId, winningQuoteId: result.winningQuoteId }
      );
    case 'agent_register_service':
      return result.service?.id && { serviceId: result.service.id };
    case 'agent_attach_sla':
      return result.sla?.id && { slaId: result.sla.id, serviceId: args.serviceId };
    case 'agent_subscribe_to_service':
      return result.subscription?.id && { subscriptionId: result.subscription.id };
    case 'agent_rate_counterparty':
      return result.feedback?.id && { feedbackId: result.feedback.id };
    case 'agent_create_split_deal':
      return result.split?.id && { splitId: result.split.id };
    case 'agent_create_escrow_deal':
      return result.escrow?.id && { escrowId: result.escrow.id };
    case 'agent_create_workflow':
      return result.workflow?.id && { workflowId: result.workflow.id, steps: result.steps.length };
    case 'agent_execute_workflow':
      return (
        result.status === 'completed' && {
          workflowId: args.workflowId,
          completed_steps: result.completedSteps,
          total_cost: result.totalCostDecimal,
        }
      );
    case 'agent_tick':
      return Number.isSafeInteger(result.processed) && { processed: result.processed };
  }
  return null;
}
function initialize(db) {
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_runtime_definitions (
    scope TEXT NOT NULL,name TEXT NOT NULL,agent_id TEXT NOT NULL,creation TEXT NOT NULL,settings TEXT NOT NULL,
    PRIMARY KEY(scope,name), UNIQUE(scope,agent_id));
    CREATE TABLE IF NOT EXISTS kernel_runtime_locks(scope TEXT NOT NULL,name TEXT NOT NULL,command_id TEXT NOT NULL,PRIMARY KEY(scope,name));
    CREATE TABLE IF NOT EXISTS kernel_runtime_workflows(scope TEXT NOT NULL,agent_id TEXT NOT NULL,workflow_id TEXT PRIMARY KEY,execution TEXT)`);
}
export function prepareRuntime(name, args, ctx, scope, settings) {
  const wallet = ctx.agentConfig?.walletAddress;
  if (!wallet) throw new Error('Runtime operations require a bound wallet');
  const runtimeName =
    args.name ?? args.raterName ?? args.buyerName ?? args.subscriberName ?? args.payerName;
  const scopeKey = hostEffectDigest({ ...scope, wallet });
  if (name === 'agent_enable_settlement' && !settings.sync?.projectRoot)
    throw new Error('A scoped signer key directory is required');
  return {
    binding: {
      runtime: runtimeName,
      wallet,
      scope: scopeKey,
      signer: ctx.agentConfig.signingKey?.publicKey ?? null,
      keys: settings.sync?.projectRoot ?? null,
    },
    async execute(params, identity) {
      const store = requireScopedA2AStore(ctx),
        db = store.db;
      initialize(db);
      const get = () =>
        db
          .prepare(
            'SELECT * FROM kernel_runtime_definitions WHERE scope=? AND (name=? OR agent_id=?)',
          )
          .get(scopeKey, runtimeName, runtimeName);
      const row = get();
      const actualName = row?.name ?? runtimeName;
      db.prepare('INSERT INTO kernel_runtime_locks VALUES(?,?,?)').run(
        scopeKey,
        actualName,
        identity.commandId,
      );
      try {
        const current = get();
        if (
          name === 'agent_create_runtime' ? current : !current || current.agent_id !== row?.agent_id
        )
          throw new Error('Runtime is unavailable in this scope');
        const receipts = [];
        async function child(tool, raw) {
          const output = await ctx.executeKernelChild(
            tool,
            cleanChild(raw),
            identity,
            receipts.length,
          );
          if (!output?.receiptId || output.result?.success !== true)
            throw new Error('Child operation did not succeed');
          receipts.push(output.receiptId);
          return output.result;
        }
        const registry = new Map(),
          definition = current ? JSON.parse(current.creation) : params,
          saved = current ? JSON.parse(current.settings) : {};
        const agentId = current?.agent_id ?? randomUUID();
        const binding = {
          registry,
          agentId,
          walletAddress: wallet,
          signingKey: ctx.agentConfig.signingKey,
          configDir: settings.sync?.projectRoot ? settings.sync.projectRoot + '/.stateset' : null,
          operations: guardedOperations(child, wallet, store),
        };
        if (saved.agent_enable_settlement) {
          const { createSettlementService } = await import('../a2a/settlement.js');
          const savedRail = saved.agent_enable_settlement;
          if (!binding.configDir) throw new Error('Configured settlement keys are unavailable');
          binding.settlement = createSettlementService({
            chainId: savedRail.chainId,
            agentId,
            simulate: savedRail.simulate,
            tokenSymbol: savedRail.tokenSymbol,
            configDir: binding.configDir,
          });
        }
        const run = (operation, values) =>
          runtimeTools.get(operation).handler({ ...ctx, params: values, allowApply: true });
        return await withKernelRuntime(binding, async () => {
          const created = await run('agent_create_runtime', definition);
          if (created?.agent?.agentId !== agentId)
            throw new Error('Scoped runtime could not initialize');
          let result;
          if (name === 'agent_create_runtime') {
            db.prepare('INSERT INTO kernel_runtime_definitions VALUES(?,?,?,?,?)').run(
              scopeKey,
              actualName,
              agentId,
              JSON.stringify(definition),
              '{}',
            );
            result = created;
          } else {
            for (const [setting, values] of Object.entries(saved)) {
              if (setting === 'agent_enable_settlement') continue;
              if (
                !serializedRuntimeChanges.has(setting) ||
                (await run(setting, values)).success !== true
              )
                throw new Error('Could not restore runtime configuration');
            }
            if (
              name === 'agent_attach_sla' &&
              store.getService(params.serviceId)?.agent_address !== wallet
            )
              throw new Error('Service belongs to another wallet');
            if (name === 'agent_award_rfq' && store.getRFQ(params.rfqId)?.buyer_address !== wallet)
              throw new Error('RFQ belongs to another buyer');
            if (name === 'agent_create_workflow' || name === 'agent_execute_workflow') {
              const workflow = createWorkflowService(store, workflowChild(child));
              if (name === 'agent_create_workflow') {
                result = db
                  .transaction(() => {
                    const wf = workflow.createWorkflow({
                      name: params.workflowName,
                      steps: params.steps,
                    });
                    db.prepare(
                      'INSERT INTO kernel_runtime_workflows(scope,agent_id,workflow_id) VALUES(?,?,?)',
                    ).run(scopeKey, agentId, wf.workflow.id);
                    return wf;
                  })
                  .immediate();
              } else {
                const reserved = db
                  .prepare(
                    'UPDATE kernel_runtime_workflows SET execution=? WHERE scope=? AND agent_id=? AND workflow_id=? AND execution IS NULL',
                  )
                  .run(identity.commandId, scopeKey, agentId, params.workflowId);
                if (!reserved.changes)
                  throw new Error('Workflow is outside scope or has already been claimed');
                result = await workflow.executeWorkflow(params.workflowId, params.context);
              }
            } else result = await run(name, params);
            if (result?.success === true && serializedRuntimeChanges.has(name)) {
              if (!summaryFor(name, params, result))
                throw new Error('Runtime configuration did not take effect');
              if (name !== 'agent_enable_settlement') {
                delete saved.agent_set_strategy;
                delete saved.agent_set_dynamic_pricing;
              }
              saved[name] = params;
              db.prepare(
                'UPDATE kernel_runtime_definitions SET settings=? WHERE scope=? AND agent_id=?',
              ).run(JSON.stringify(saved), scopeKey, agentId);
            }
            if (name === 'agent_destroy_runtime' && result?.success === true)
              db.prepare('DELETE FROM kernel_runtime_definitions WHERE scope=? AND agent_id=?').run(
                scopeKey,
                agentId,
              );
          }
          const summary = summaryFor(name, params, result);
          return {
            result,
            summary: summary && {
              ...summary,
              ...(receipts.length && { child_receipts: receipts }),
            },
          };
        });
      } finally {
        db.prepare(
          'DELETE FROM kernel_runtime_locks WHERE scope=? AND name=? AND command_id=?',
        ).run(scopeKey, actualName, identity.commandId);
      }
    },
  };
}
