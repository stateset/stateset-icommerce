import { withKernelRuntime, agentRuntimeTools } from '../tools/agent-runtime.js';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { createMarketplaceService } from '../a2a/marketplace.js';
import { isIntelligenceRead, scopedIntelligence } from './intelligence.js';
import { createWorkflowService } from '../a2a/workflows.js';
import { createSettlementService } from '../a2a/settlement.js';

const runtimeReads = new Set([
  'agent_list_runtimes',
  'agent_get_status',
  'agent_get_budget',
  'agent_discover_services',
  'agent_get_event_history',
  'agent_get_chain_balance',
  'agent_collect_rfq_responses',
  'agent_get_workflow_status',
]);
const scheduleReads = new Set(['a2a_list_scheduled', 'a2a_scheduler_metrics']);
const tenantScopedX402Reads = new Set([
  'x402_get_credit_terms',
  'x402_list_credit_terms',
  'x402_list_credit_terms_entries',
  'x402_get_agent_message',
]);
const tools = new Map(agentRuntimeTools.map((t) => [t.name, t]));
const hasTable = (db, table) =>
  db?.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?").get(table);
export function strictHostReadDefinition(tool, getContext, kernel) {
  if (tenantScopedX402Reads.has(tool.name)) {
    return {
      ...tool,
      async handler(input) {
        const tenant = kernel.principal.tenantId ?? kernel.principal.tenant_id;
        const params = input.params ?? {};
        if (params.tenantId !== undefined && params.tenantId !== tenant) {
          throw new Error('Requested tenantId is outside the kernel principal tenant scope');
        }
        return tool.handler({ ...input, params: { ...params, tenantId: tenant } });
      },
    };
  }
  if (
    !runtimeReads.has(tool.name) &&
    !scheduleReads.has(tool.name) &&
    !isIntelligenceRead(tool.name)
  )
    return tool;
  return {
    ...tool,
    async handler(input) {
      const ctx = getContext(),
        wallet = ctx.agentConfig?.walletAddress;
      const scope = {
        tenant: kernel.principal.tenantId ?? kernel.principal.tenant_id,
        store: kernel.storeId ?? kernel.store_id,
        principal: kernel.principal.id,
      };
      const store = ctx.a2aStore,
        db = store?.db;
      const params = input.params ?? {};
      if (isIntelligenceRead(tool.name)) return scopedIntelligence(tool.name, params, ctx, scope);
      if (scheduleReads.has(tool.name)) {
        const rows = hasTable(db, 'kernel_host_jobs')
          ? db
              .prepare(
                'SELECT * FROM kernel_host_jobs WHERE scope=? AND action_kind IS NOT NULL ORDER BY due_ms,id',
              )
              .all(hostEffectDigest(scope))
          : [];
        if (tool.name === 'a2a_scheduler_metrics')
          return {
            totalScheduled: rows.length,
            totalExecuted: rows.reduce((n, r) => n + r.run_count, 0),
            totalFailed: rows.filter((r) => r.status === 'failed').length,
            pendingCount: rows.filter((r) => r.status === 'pending').length,
            recurringCount: rows.filter(
              (r) => r.interval_ms && ['running', 'pending'].includes(r.status),
            ).length,
            running: rows.some((r) => r.status === 'running'),
          };
        return rows
          .filter(
            (r) =>
              (!params.status ||
                params.status === r.status ||
                (params.status === 'executing' && r.status === 'running')) &&
              (!params.actionType || params.actionType === r.action_kind),
          )
          .map((r) => ({
            id: r.id,
            agentAddress: wallet,
            actionType: r.action_kind,
            payload: JSON.parse(r.arguments),
            description: r.description,
            status: r.status === 'running' ? 'executing' : r.status,
            executionCount: r.run_count,
            executeAt: new Date(r.due_ms).toISOString(),
            repeatInterval: r.interval_ms,
            maxExecutions: r.limit_count,
          }));
      }
      const key = hostEffectDigest({ ...scope, wallet: wallet ?? null });
      const rows = hasTable(db, 'kernel_runtime_definitions')
        ? db
            .prepare(
              'SELECT * FROM kernel_runtime_definitions WHERE scope=? AND (? IS NULL OR name=? OR agent_id=?)',
            )
            .all(key, params.name ?? null, params.name ?? null, params.name ?? null)
        : [];
      if (tool.name === 'agent_get_workflow_status') {
        if (
          !hasTable(db, 'kernel_runtime_workflows') ||
          !db
            .prepare('SELECT 1 FROM kernel_runtime_workflows WHERE scope=? AND workflow_id=?')
            .get(key, params.workflowId)
        )
          throw new Error('Workflow is outside scope');
        return {
          success: true,
          ...createWorkflowService(store, null).getWorkflowStatus(params.workflowId),
        };
      }
      if (tool.name === 'agent_collect_rfq_responses') {
        if (!rows.length || store.getRFQ(params.rfqId)?.buyer_address !== wallet)
          throw new Error('RFQ is outside scope');
        return {
          success: true,
          ...createMarketplaceService(store, null).collectRFQResponses(params.rfqId, {
            persist: false,
          }),
        };
      }
      const registry = new Map(),
        binding = { registry, walletAddress: wallet, signingKey: ctx.agentConfig?.signingKey };
      return withKernelRuntime(binding, async () => {
        for (const row of rows) {
          binding.agentId = row.agent_id;
          const settings = JSON.parse(row.settings),
            saved = settings.agent_enable_settlement;
          binding.settlement =
            saved && kernel.hostEffects?.sync?.projectRoot
              ? createSettlementService({
                  createIfMissing: false,
                  chainId: saved.chainId,
                  agentId: row.agent_id,
                  simulate: saved.simulate,
                  tokenSymbol: saved.tokenSymbol,
                  configDir: kernel.hostEffects.sync.projectRoot + '/.stateset',
                })
              : null;
          await tools
            .get('agent_create_runtime')
            .handler({ ...ctx, params: JSON.parse(row.creation), allowApply: true });
          for (const name of ['agent_set_strategy', 'agent_set_dynamic_pricing'])
            if (settings[name])
              await tools.get(name).handler({ ...ctx, params: settings[name], allowApply: true });
        }
        const result = await tool.handler({ ...ctx, params });
        if (['agent_list_runtimes', 'agent_get_status'].includes(tool.name)) {
          const active = hasTable(db, 'kernel_host_jobs')
            ? db
                .prepare(
                  "SELECT arguments FROM kernel_host_jobs WHERE scope=? AND tool='agent_tick' AND status IN ('running','pending')",
                )
                .all(hostEffectDigest(scope))
                .map((r) => JSON.parse(r.arguments).name)
            : [];
          for (const agent of result.agents ?? (result.agent ? [result.agent] : []))
            agent.running = active.includes(agent.name) || active.includes(agent.agentId);
        }
        return result;
      });
    },
  };
}
