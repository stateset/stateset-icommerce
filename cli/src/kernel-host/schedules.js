// Recurring jobs outlive an HTTP request. A separate operator worker invokes the
// same strict MCP endpoint for each occurrence, so revoking a child grant takes
// effect before the next payment or billing cycle.
import { randomUUID } from 'node:crypto';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { requireScopedA2AStore } from '../tools/scoped-store.js';

export const scheduleOperations = new Set([
  'a2a_schedule_action',
  'a2a_cancel_scheduled',
  'a2a_billing_start',
  'a2a_billing_stop',
  'a2a_dispute_resolver_start',
  'agent_start_loop',
  'agent_stop_loop',
]);
const kinds = {
  payment: 'a2a_pay',
  quote_request: 'a2a_request_quote',
  escrow_check: 'a2a_get_escrow',
  status_check: 'agent_get_status',
  reminder: 'a2a_send_message',
  billing: 'a2a_billing_tick',
  sla_check: 'agent_check_sla_compliance',
};
const readTools = new Set(['a2a_get_escrow', 'agent_get_status', 'agent_check_sla_compliance']);
const loops = {
  a2a_billing_start: 'a2a_billing_tick',
  a2a_billing_stop: 'a2a_billing_tick',
  a2a_dispute_resolver_start: 'a2a_dispute_resolver_tick',
  agent_start_loop: 'agent_tick',
  agent_stop_loop: 'agent_tick',
};
function schema(db) {
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_host_jobs(
    id TEXT PRIMARY KEY,scope TEXT NOT NULL,job_key TEXT,tool TEXT NOT NULL,arguments TEXT NOT NULL,
    due_ms INTEGER NOT NULL,interval_ms INTEGER,limit_count INTEGER,run_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,lease_until INTEGER, evidence TEXT,parent_command TEXT NOT NULL,action_kind TEXT,description TEXT,
    UNIQUE(scope,job_key));
    CREATE INDEX IF NOT EXISTS kernel_host_jobs_due ON kernel_host_jobs(scope,status,due_ms);`);
}
export function prepareSchedule(name, args, ctx, scope, config) {
  const generic = name === 'a2a_schedule_action',
    cancel =
      name === 'a2a_cancel_scheduled' || name.endsWith('_stop') || name === 'agent_stop_loop';
  let tool = generic ? kinds[args.actionType] : loops[name],
    params = generic ? args.payload : args.name ? { name: args.name } : {};
  if (generic && args.actionType === 'custom') {
    tool = config?.customTool;
    if (!tool || !Object.values(kinds).includes(tool))
      throw new Error('A custom schedule requires a bound child operation');
  }
  if (generic && args.actionType === 'reminder') {
    if (!ctx.agentConfig?.walletAddress) throw new Error('A reminder requires a bound recipient');
    params = { to: ctx.agentConfig.walletAddress, type: 'text', payload: args.payload };
  }
  const first = generic ? Date.parse(args.executeAt) : null;
  const interval = generic ? args.repeatInterval : (args.intervalMs ?? config?.intervalMs ?? 60000);
  if (
    !cancel &&
    ((first !== null && !Number.isSafeInteger(first)) ||
      (interval !== undefined && (!Number.isSafeInteger(interval) || interval <= 0)) ||
      (args.maxExecutions !== undefined &&
        (!Number.isSafeInteger(args.maxExecutions) || args.maxExecutions <= 0)))
  )
    throw new Error('Invalid schedule time or repetition count');
  const key = hostEffectDigest(scope);
  const jobKey = generic ? null : tool && hostEffectDigest([tool, params]);
  return {
    binding: {
      scope: key,
      operation: tool ?? null,
      schedule: jobKey,
      interval_ms: interval ?? null,
    },
    async execute(_, identity) {
      const db = requireScopedA2AStore(ctx).db;
      schema(db);
      if (cancel) {
        const existing = db
          .prepare('SELECT id,status FROM kernel_host_jobs WHERE scope=? AND (id=? OR job_key=?)')
          .get(key, args.actionId ?? null, jobKey ?? null);
        if (!existing || existing.status === 'running')
          throw new Error('Job is missing or has a dispatched occurrence');
        const r = db
          .prepare(
            "UPDATE kernel_host_jobs SET status='cancelled',job_key=NULL WHERE id=? AND scope=? AND status!='running'",
          )
          .run(existing.id, key);
        if (!r.changes) throw new Error('Job has already started');
        return { actionId: existing.id, status: 'cancelled' };
      }
      if (
        name === 'agent_start_loop' &&
        !db
          .prepare(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='kernel_runtime_definitions'",
          )
          .get()
      )
        throw new Error('Unknown governed runtime');
      if (
        name === 'agent_start_loop' &&
        !db
          .prepare(
            'SELECT 1 FROM kernel_runtime_definitions WHERE scope=? AND (name=? OR agent_id=?)',
          )
          .get(
            hostEffectDigest({ ...scope, wallet: ctx.agentConfig?.walletAddress }),
            args.name,
            args.name,
          )
      )
        throw new Error('Runtime belongs to a different scope');
      const id = randomUUID();
      db.prepare(
        `INSERT INTO kernel_host_jobs(id,scope,job_key,tool,arguments,due_ms,interval_ms,limit_count,status,parent_command,action_kind,description) VALUES(?,?,?,?,?,?,?,?,'pending',?,?,?)`,
      ).run(
        id,
        key,
        jobKey ?? null,
        tool,
        JSON.stringify(params),
        first ?? Date.now(),
        interval ?? null,
        args.maxExecutions ?? null,
        identity.commandId,
        args.actionType ?? null,
        args.description ?? null,
      );
      return { actionId: id, status: 'pending', tool };
    },
  };
}
export function createHostScheduleWorker({ db, scope, client, leaseMs = 60000 }) {
  if (
    typeof client?.callTool !== 'function' ||
    !scope?.principal ||
    !scope?.tenant ||
    !scope?.store ||
    !Number.isSafeInteger(leaseMs) ||
    leaseMs < 1000
  )
    throw new TypeError('A scoped strict MCP client, SQLite handle and lease are required');
  schema(db);
  const key = hostEffectDigest(scope);
  const claim = db.transaction((now) => {
    const job = db
      .prepare(
        `SELECT * FROM kernel_host_jobs WHERE scope=? AND due_ms<=? AND
      (status='pending' OR (status='running' AND lease_until<=?)) ORDER BY due_ms,id LIMIT 1`,
      )
      .get(key, now, now);
    if (!job) return null;
    db.prepare("UPDATE kernel_host_jobs SET status='running',lease_until=? WHERE id=?").run(
      now + leaseMs,
      job.id,
    );
    return job;
  });
  return {
    async runDue({ now = Date.now(), limit = 100 } = {}) {
      if (!Number.isSafeInteger(limit) || limit < 1 || limit > 1000)
        throw new Error('Invalid job limit');
      let handled = 0;
      while (handled < limit) {
        const job = claim.immediate(now);
        if (!job) break;
        const occurrence = 'schedule:' + job.id + ':' + job.run_count;
        try {
          const wire = await client.callTool({
            name: job.tool,
            arguments: JSON.parse(job.arguments),
            _meta: { 'stateset.com/idempotency-key': occurrence },
          });
          if (wire.isError) throw new Error('Scheduled child failed');
          const result =
            wire.structuredContent ?? JSON.parse(wire.content.find((c) => c.type === 'text').text);
          if (
            result.success === false ||
            (!readTools.has(job.tool) &&
              (result.receipt?.status !== 'succeeded' ||
                !result.receipt.audit_hash ||
                result.receipt.idempotency_key !== occurrence))
          )
            throw new Error('Scheduled child was not confirmed');
          const completed = job.run_count + 1,
            next = job.interval_ms && (!job.limit_count || completed < job.limit_count);
          const evidence = result.receipt?.audit_hash ?? hostEffectDigest(result);
          db.prepare(
            "UPDATE kernel_host_jobs SET status=?,due_ms=?,run_count=?,lease_until=NULL,evidence=? WHERE scope=? AND id=? AND status='running' AND run_count=?",
          ).run(
            next ? 'pending' : 'completed',
            next ? Math.max(now + 1, job.due_ms + job.interval_ms) : job.due_ms,
            completed,
            evidence,
            key,
            job.id,
            job.run_count,
          );
        } catch {
          // A crashed connection may follow a successful debit. A retry of this
          // occurrence always presents exactly the same provider idempotency key.
          db.prepare(
            "UPDATE kernel_host_jobs SET lease_until=? WHERE scope=? AND id=? AND status='running' AND run_count=?",
          ).run(now + leaseMs, key, job.id, job.run_count);
        }
        handled++;
      }
      return { handled };
    },
  };
}
