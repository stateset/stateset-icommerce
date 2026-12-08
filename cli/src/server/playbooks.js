/**
 * Built-in Autonomous Operations Playbooks for StateSet iCommerce Server.
 *
 * Maps curated store-operator routines onto persistent `schedules` rows
 * (`sched_pb_<id>`) so operators can enable, tune intervals, disable, or run
 * playbooks immediately from CLI, Web Dashboard, or StateSet Console Mobile.
 */

export const OPS_PLAYBOOKS = Object.freeze([
  Object.freeze({
    id: 'low-stock-watchdog',
    name: 'Low-Stock Reorder Watchdog',
    category: 'inventory',
    defaultIntervalMinutes: 360,
    description:
      'Inspects SKUs below reorder thresholds, computes restock quantities, and escalates critical stockouts.',
    task: 'Audit inventory items below reorder point, compute recommended restock quantities per SKU, and summarize urgent replenishment actions.',
  }),
  Object.freeze({
    id: 'overdue-invoice-followup',
    name: 'Overdue B2B Invoice Follow-Up',
    category: 'billing',
    defaultIntervalMinutes: 1440,
    description:
      'Reviews overdue B2B invoices, totals exact-decimal balances due, and prepares polite collection follow-ups.',
    task: 'Review all overdue B2B invoices, total the overdue balance using exact decimals, and draft customer follow-up reminders.',
  }),
  Object.freeze({
    id: 'abandoned-cart-digest',
    name: 'Abandoned Cart Recovery Digest',
    category: 'conversion',
    defaultIntervalMinutes: 720,
    description:
      'Identifies high-value abandoned carts and compiles prioritized checkout recovery outreach.',
    task: 'Inspect active and abandoned carts, prioritize high-value recovery opportunities, and summarize recommended outreach.',
  }),
  Object.freeze({
    id: 'pending-returns-triage',
    name: 'Pending Returns & RMA Triage',
    category: 'returns',
    defaultIntervalMinutes: 240,
    description:
      'Triages open return requests against refund spend caps and surfaces items needing operator approval.',
    task: 'Review all pending return requests, check expected refund amounts against operator spend caps, and recommend approve or reject actions.',
  }),
  Object.freeze({
    id: 'daily-store-briefing',
    name: 'Daily Executive Store Briefing',
    category: 'executive',
    defaultIntervalMinutes: 1440,
    description:
      'Generates a daily store pulse covering orders, revenue, low stock, pending returns, overdue invoices, and backup health.',
    task: 'Compile an executive store briefing covering recent orders, sales analytics, low-stock SKUs, pending returns, overdue invoices, and operational alerts.',
  }),
]);

export function playbookScheduleId(id) {
  return `sched_pb_${String(id || '')
    .trim()
    .toLowerCase()}`;
}

export function getPlaybookById(id) {
  const clean = String(id || '')
    .trim()
    .toLowerCase();
  return OPS_PLAYBOOKS.find((pb) => pb.id === clean) || null;
}

function hydratePlaybook(template, schedule) {
  return {
    id: template.id,
    name: template.name,
    category: template.category,
    description: template.description,
    task: template.task,
    defaultIntervalMinutes: template.defaultIntervalMinutes,
    scheduleId: schedule?.id || playbookScheduleId(template.id),
    enabled: Boolean(schedule?.is_active),
    intervalMinutes: schedule?.interval_minutes ?? template.defaultIntervalMinutes,
    nextRunAt: schedule?.next_run_at || null,
    lastRunAt: schedule?.last_run_at || null,
    runCount: Number(schedule?.run_count || 0),
  };
}

export function listPlaybooksWithState(store) {
  return OPS_PLAYBOOKS.map((pb) => {
    const schedule = store.getSchedule(playbookScheduleId(pb.id));
    return hydratePlaybook(pb, schedule);
  });
}

export function enablePlaybook(store, id, { intervalMinutes = null } = {}) {
  const template = getPlaybookById(id);
  if (!template) {
    throw new Error(`Unknown playbook: ${id}`);
  }
  let resolvedInterval = template.defaultIntervalMinutes;
  if (intervalMinutes !== null && intervalMinutes !== undefined && intervalMinutes !== '') {
    const parsed = Number.parseInt(String(intervalMinutes), 10);
    if (!Number.isInteger(parsed) || parsed < 1 || parsed > 43200) {
      throw new Error('intervalMinutes must be an integer between 1 and 43200 (30 days).');
    }
    resolvedInterval = parsed;
  }

  const schedId = playbookScheduleId(template.id);
  const existing = store.getSchedule(schedId);
  const schedule = existing
    ? store.updateSchedule(schedId, {
        name: template.name,
        task: template.task,
        intervalMinutes: resolvedInterval,
        isActive: true,
        next_run_at: new Date(Date.now() + resolvedInterval * 60_000).toISOString(),
      })
    : store.createSchedule({
        id: schedId,
        name: template.name,
        task: template.task,
        intervalMinutes: resolvedInterval,
        isActive: true,
      });

  return hydratePlaybook(template, schedule);
}

export function disablePlaybook(store, id) {
  const template = getPlaybookById(id);
  if (!template) {
    throw new Error(`Unknown playbook: ${id}`);
  }
  const schedId = playbookScheduleId(template.id);
  const existing = store.getSchedule(schedId);
  const schedule = existing ? store.updateSchedule(schedId, { isActive: false }) : null;
  return hydratePlaybook(template, schedule);
}
