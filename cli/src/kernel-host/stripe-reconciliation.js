import { hostEffectDigest } from '../kernel-host-digest.js';
import { fromSignedMinorUnits } from '../tools/providers/money.js';

// Stripe authenticates the exact HTTP bytes, including whitespace. A caller can
// present the original message; the rail owns the secret and verifies it.
async function ingest(rail, { args, commandId }) {
  const { rawBody, signature } = args.payload ?? {};
  if (typeof rawBody !== 'string' || typeof signature !== 'string')
    throw new Error('Provide the original Stripe webhook body and signature');
  const event = JSON.parse(rawBody);
  const account = rail.adapter.config.stripeAccountId;
  if (
    (args.providerId && args.providerId !== 'stripe') ||
    (args.eventId && args.eventId !== event.id) ||
    !event.id ||
    event.type !== args.eventType ||
    (event.account && event.account !== account)
  )
    throw new Error('Stripe event does not match the requested scope');
  const received = await rail.processWebhook(rawBody, signature, {
    actor: 'kernel:' + commandId,
    retryIncomplete: false,
  });
  const stored = rail.store.getWebhookEvent(event.id);
  if (
    received.eventId !== event.id ||
    received.eventType !== event.type ||
    stored?.status !== 'processed' ||
    typeof received.result?.action !== 'string' ||
    received.result.action.startsWith('ignored')
  )
    throw new Error('Stripe has no matching processed event');
  return {
    confirmed: true,
    reference: event.id,
    result: {
      success: true,
      eventId: event.id,
      eventType: event.type,
      action: received.result.action,
    },
  };
}

async function payoutEntries(adapter, payout) {
  const rows = new Map();
  let cursor;
  do {
    const page = await adapter.listBalanceTransactions({
      payout: payout.id,
      limit: 100,
      expand: ['data.source'],
      ...(cursor && { starting_after: cursor }),
    });
    if (
      !Array.isArray(page.data) ||
      typeof page.has_more !== 'boolean' ||
      (page.has_more && !page.data.length)
    )
      throw new Error('Incomplete Stripe payout entries');
    for (const item of page.data) {
      if (
        !item.id ||
        rows.has(item.id) ||
        !Number.isSafeInteger(item.net) ||
        item.currency !== payout.currency
      )
        throw new Error('Invalid Stripe payout transaction');
      const source = item.source;
      const intent = source?.payment_intent;
      rows.set(item.id, {
        id: item.id,
        net: item.net,
        intent: typeof intent === 'string' ? intent : (intent?.id ?? null),
      });
    }
    cursor = page.has_more ? page.data.at(-1).id : null;
  } while (cursor);
  return [...rows.values()].sort((a, b) => a.id.localeCompare(b.id));
}

async function settle(rail, { args }) {
  if (
    (args.providerId && args.providerId !== 'stripe') ||
    !/^po_[A-Za-z0-9]+$/.test(args.payoutReference ?? '')
  )
    throw new Error('Stripe settlement requires a provider payout reference');
  const payout = await rail.adapter.retrievePayout(args.payoutReference);
  if (
    payout.id !== args.payoutReference ||
    payout.status !== 'paid' ||
    !Number.isSafeInteger(payout.arrival_date)
  )
    throw new Error('A paid Stripe payout is required');
  const settledAt = new Date(payout.arrival_date * 1000).toISOString();
  if (args.settledAt !== undefined && Date.parse(args.settledAt) !== Date.parse(settledAt))
    throw new Error('Settlement time must match the provider payout');
  const entries = await payoutEntries(rail.adapter, payout);
  const intents = args.intentIds && new Set(args.intentIds);
  const selected = entries.filter(
    (item) =>
      item.intent &&
      (!intents || intents.has(item.intent)) &&
      (item.net !== 0 || args.includeZeroBalances),
  );
  const found = new Set(selected.map((item) => item.intent));
  if (!selected.length || (intents && [...intents].some((id) => !found.has(id))))
    throw new Error('Selected intents have no matching settleable payout transactions');
  const account = rail.adapter.config.stripeAccountId ?? 'default';
  const batchId = 'stlb_' + hostEffectDigest([account, payout.id, selected.map((row) => row.id)]);
  const currency = payout.currency.toUpperCase();
  const net = selected.reduce((total, item) => total + BigInt(item.net), 0n);
  const summary = {
    success: true,
    batchId,
    payoutReference: payout.id,
    settledAt,
    count: selected.length,
    currency,
    totalSettledAmount: fromSignedMinorUnits(net.toString(), currency),
  };
  const db = rail.store.db;
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_stripe_settlement_batches(
    id TEXT PRIMARY KEY, source_digest TEXT NOT NULL, summary TEXT NOT NULL
  ); CREATE TABLE IF NOT EXISTS kernel_stripe_settlement_items(
    account TEXT NOT NULL, transaction_id TEXT NOT NULL, intent_id TEXT NOT NULL,
    net_minor TEXT NOT NULL, batch_id TEXT NOT NULL REFERENCES kernel_stripe_settlement_batches(id),
    PRIMARY KEY(account, transaction_id)
  )`);
  const digest = hostEffectDigest({ summary, selected });
  db.exec('BEGIN IMMEDIATE');
  try {
    const previous = db
      .prepare('SELECT source_digest FROM kernel_stripe_settlement_batches WHERE id=?')
      .get(batchId);
    if (previous && previous.source_digest !== digest)
      throw new Error('Payout no longer matches the recorded batch');
    if (!previous) {
      db.prepare('INSERT INTO kernel_stripe_settlement_batches VALUES(?,?,?)').run(
        batchId,
        digest,
        JSON.stringify(summary),
      );
      const add = db.prepare('INSERT INTO kernel_stripe_settlement_items VALUES(?,?,?,?,?)');
      for (const item of selected)
        add.run(account, item.id, item.intent, String(item.net), batchId);
    }
    db.exec('COMMIT');
  } catch (error) {
    db.exec('ROLLBACK');
    throw error;
  }
  return { confirmed: true, reference: batchId, result: summary };
}

export function stripeReconciliationOperations(rail) {
  return {
    ingest_payment_provider_webhook: (request) => ingest(rail, request),
    create_payment_settlement_batch: (request) => settle(rail, request),
  };
}
