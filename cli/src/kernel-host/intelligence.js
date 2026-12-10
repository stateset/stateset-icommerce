import { setTimeout as delay } from 'node:timers/promises';
import { createRulesEngine } from '../a2a/rules-engine.js';
import { createAgentMemory } from '../a2a/agent-memory.js';
import { createMessagingService } from '../a2a/messaging.js';
import { createFanOutCoordinator } from '../a2a/fan-out.js';
import { requireScopedA2AStore } from '../tools/scoped-store.js';
import { hostEffectDigest } from '../kernel-host-digest.js';

const rules = new Set([
  'a2a_add_rule',
  'a2a_list_rules',
  'a2a_evaluate_rules',
  'a2a_rule_audit_log',
]);
const memory = new Set([
  'a2a_remember_interaction',
  'a2a_counterparty_profile',
  'a2a_should_transact',
  'a2a_agent_insights',
  'a2a_top_counterparties',
]);
const messaging = new Set([
  'a2a_send_message',
  'a2a_respond_to_task',
  'a2a_delegate_task',
  'a2a_get_inbox',
  'a2a_get_thread',
  'a2a_messaging_metrics',
]);
const fanOut = new Set([
  'a2a_scatter',
  'a2a_submit_response',
  'a2a_coordination_status',
  'a2a_join_results',
]);
export const intelligenceWrites = new Set([
  'a2a_add_rule',
  'a2a_remember_interaction',
  'a2a_send_message',
  'a2a_respond_to_task',
  'a2a_delegate_task',
  'a2a_scatter',
  'a2a_submit_response',
]);
export function isIntelligenceRead(name) {
  return (
    !intelligenceWrites.has(name) &&
    (rules.has(name) || memory.has(name) || messaging.has(name) || fanOut.has(name))
  );
}

export function scopedIntelligence(tool, args, ctx, scope) {
  const wallet = ctx.agentConfig?.walletAddress;
  if (!wallet) throw new Error('An operator-bound agent wallet is required');
  const write = intelligenceWrites.has(tool);
  const db = write ? requireScopedA2AStore(ctx).db : ctx.a2aStore?.db;
  const key = hostEffectDigest({ tenant: scope.tenant, store: scope.store });
  if (write)
    db.exec(
      'CREATE TABLE IF NOT EXISTS kernel_agent_records(scope TEXT NOT NULL,kind TEXT NOT NULL,id TEXT NOT NULL,owner TEXT NOT NULL,peer TEXT,data TEXT NOT NULL,PRIMARY KEY(scope,kind,id))',
    );
  const exists = db
    ?.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='kernel_agent_records'")
    .get();
  const related = (kind) =>
    exists
      ? db
          .prepare(
            'SELECT data FROM kernel_agent_records WHERE scope=? AND kind=? AND (owner=? OR peer=?) ORDER BY rowid',
          )
          .all(key, kind, wallet, wallet)
          .map((r) => JSON.parse(r.data))
      : [];
  function store(kind, record, owner, peer = null) {
    db.prepare(
      'INSERT INTO kernel_agent_records VALUES(?,?,?,?,?,?) ON CONFLICT(scope,kind,id) DO UPDATE SET data=excluded.data WHERE owner=excluded.owner AND peer IS excluded.peer',
    ).run(key, kind, record.id, owner, peer, JSON.stringify(record));
  }
  function coordination() {
    const saved =
      exists &&
      db
        .prepare(
          "SELECT data FROM kernel_agent_records WHERE scope=? AND kind='coordination' AND id=?",
        )
        .get(key, args.coordinationId);
    if (!saved) throw new Error('Unknown coordination');
    const value = JSON.parse(saved.data);
    if (value.agentAddress !== wallet && !value.targets.includes(wallet))
      throw new Error('Coordination belongs to another wallet');
    return createFanOutCoordinator(value);
  }
  function run() {
    if (rules.has(tool)) {
      const svc = createRulesEngine(related('rule'));
      if (tool === 'a2a_list_rules') return svc.listRules({ ...args, agentAddress: wallet });
      if (tool === 'a2a_evaluate_rules') return svc.evaluate(args.context);
      if (tool === 'a2a_rule_audit_log') return svc.getAuditLog(args.limit);
      const id = svc.addRule({ ...args, enabled: true, agentAddress: wallet });
      store('rule', svc.getRule(id), wallet);
      return { reference: id };
    }
    if (memory.has(tool)) {
      const svc = createAgentMemory(related('interaction'));
      if (tool === 'a2a_counterparty_profile')
        return svc.getCounterpartyProfile(wallet, args.counterpartyAddress);
      if (tool === 'a2a_should_transact')
        return svc.getRecommendation(wallet, args.counterpartyAddress, args.actionType);
      if (tool === 'a2a_agent_insights') return svc.getAgentInsights(wallet);
      if (tool === 'a2a_top_counterparties') return svc.getTopCounterparties(wallet, args);
      const { id } = svc.recordInteraction({ ...args, agentAddress: wallet });
      store(
        'interaction',
        svc.getInteractionHistory(wallet, args.counterpartyAddress, 1)[0],
        wallet,
      );
      return { reference: id };
    }
    if (messaging.has(tool)) {
      const svc = createMessagingService(related('message'));
      if (tool === 'a2a_get_inbox') return svc.getInbox(wallet, args);
      if (tool === 'a2a_get_thread') return svc.getThread(args.parentMessageId);
      if (tool === 'a2a_messaging_metrics') return svc.getMetrics();
      let message;
      if (tool === 'a2a_respond_to_task') {
        const parent = svc.getMessage(args.messageId);
        if (parent?.to !== wallet) throw new Error('Only the task recipient can respond');
        message = svc.respondToTask(args.messageId, args);
        store('message', parent, parent.from, parent.to);
      } else if (tool === 'a2a_delegate_task') {
        message = svc.delegateTask({
          ...args,
          from: wallet,
          reward: args.reward ?? '0',
          deadline: args.deadline ?? new Date(Date.now() + 86400000).toISOString(),
        });
      } else {
        if (args.parentMessageId && !svc.getMessage(args.parentMessageId))
          throw new Error('Parent message is outside wallet scope');
        message = svc.sendMessage({ ...args, from: wallet });
      }
      store('message', message, message.from, message.to);
      return { reference: message.id };
    }
    const svc = tool === 'a2a_scatter' ? createFanOutCoordinator() : coordination();
    try {
      if (tool === 'a2a_scatter') {
        if (
          !Number.isSafeInteger(args.timeoutMs) ||
          args.timeoutMs <= 0 ||
          args.timeoutMs > 2147483647
        )
          throw new Error('Invalid fan-out deadline');
        const id = svc.scatter({ ...args, agentAddress: wallet });
        store('coordination', svc.snapshot(id), wallet);
        return { reference: id };
      }
      if (tool === 'a2a_submit_response') {
        const response = svc.registerResponse(args.coordinationId, wallet, args.response);
        if (!response.accepted) throw new Error('Agent response was not accepted');
        const saved = svc.snapshot(args.coordinationId);
        store('coordination', saved, saved.agentAddress);
        return { coordinationId: args.coordinationId, accepted: true };
      }
      return svc.getStatus(args.coordinationId);
    } finally {
      svc.destroy();
    }
  }
  if (tool === 'a2a_join_results')
    return (async () => {
      for (;;) {
        const svc = coordination();
        try {
          if (svc.getStatus(args.coordinationId).status === 'completed')
            return await svc.join(args.coordinationId);
        } finally {
          svc.destroy();
        }
        await delay(100);
      }
    })();
  return write ? db.transaction(run).immediate() : run();
}
