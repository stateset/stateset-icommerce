#!/usr/bin/env node
/**
 * Seed starter recurring subscription plans for {{STORE_NAME}}.
 */
import { Commerce } from '@stateset/embedded';
import { STARTER_PLANS } from '../lib/subscriptions-portal.js';

const dbPath = process.env.STATESET_DB_PATH || './store.db';
const commerce = new Commerce(dbPath);

try {
  const created = [];
  for (const plan of STARTER_PLANS) {
    const record = await commerce.subscriptions.createPlan({
      code: plan.code,
      name: plan.name,
      billingInterval: plan.billingInterval,
      priceExact: plan.price,
      currency: plan.currency,
      trialDays: plan.trialDays,
    });
    created.push({ id: record.id, code: record.code, price: plan.price });
  }
  console.log(JSON.stringify({ ok: true, store: '{{STORE_NAME}}', plans: created }, null, 2));
} finally {
  commerce.close();
}
