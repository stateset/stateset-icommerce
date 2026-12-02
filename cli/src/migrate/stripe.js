/**
 * Stripe → StateSet iCommerce deterministic importer.
 *
 * Imports Stripe JSON exports (`customers.json`, `payment_intents.json`,
 * `charges.json`, `invoices.json`) into a StateSet store with exact-decimal
 * cent-to-major-unit conversion (`decimal(cents).div(100)`), preview-by-default
 * rehearsal, and idempotent re-runs via `IdMapStore`.
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';
import { mapCustomerToStateSet } from '../adapters/stripe/mapper.js';

const PLATFORM = 'stripe';

const STRIPE_FILES = {
  customers: ['customers.json'],
  payments: ['payment_intents.json', 'charges.json', 'payments.json'],
  invoices: ['invoices.json'],
};

function readStripeList(filePath) {
  const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
  if (Array.isArray(parsed)) return parsed;
  if (Array.isArray(parsed?.data)) return parsed.data;
  return [];
}

function exactFromCents(cents) {
  if (cents === null || cents === undefined) return '0.00';
  return decimal(String(cents)).div(100).toFixed(2);
}

/**
 * Discover Stripe JSON export files inside `directory`.
 */
export function stripeFileSource(directory) {
  const files = {};
  for (const [entity, names] of Object.entries(STRIPE_FILES)) {
    const found = names.map((n) => path.join(directory, n)).find((p) => fs.existsSync(p));
    if (found) files[entity] = found;
  }
  return {
    kind: 'files',
    description: directory,
    files,
    has: (entity) => Boolean(files[entity]),
    read: (entity) => (files[entity] ? readStripeList(files[entity]) : []),
  };
}

/**
 * Deterministically import Stripe JSON records into `commerce`.
 */
export async function migrateStripe({ commerce, idMap, source }) {
  const report = {
    platform: PLATFORM,
    source: source.description,
    customers: { created: 0, skipped: 0, errors: [] },
    payments: { created: 0, skipped: 0, errors: [] },
    invoices: { created: 0, skipped: 0, errors: [] },
  };

  const customerByStripeId = new Map();

  // 1. Customers
  for (const raw of source.read('customers')) {
    try {
      const extId = String(raw.id || '');
      if (extId && idMap.lookup(PLATFORM, 'customers', extId)) {
        const hit = idMap.lookup(PLATFORM, 'customers', extId);
        customerByStripeId.set(extId, hit.statesetId);
        report.customers.skipped++;
        continue;
      }
      const mapped = mapCustomerToStateSet(raw);
      const email = String(mapped.data?.email || raw.email || '')
        .trim()
        .toLowerCase();
      if (!email) {
        report.customers.skipped++;
        continue;
      }
      const existing = await commerce.customers.getByEmail(email).catch(() => null);
      let target = existing;
      if (!target) {
        target = await commerce.customers.create({
          email,
          firstName: mapped.data?.firstName || 'Stripe',
          lastName: mapped.data?.lastName || 'Customer',
          phone: mapped.data?.phone || undefined,
          acceptsMarketing: false,
        });
        report.customers.created++;
      } else {
        report.customers.skipped++;
      }
      if (extId) {
        idMap.store(PLATFORM, 'customers', extId, target.id, raw);
        customerByStripeId.set(extId, target.id);
      }
    } catch (err) {
      report.customers.errors.push({ id: raw.id, error: err.message });
    }
  }

  // 2. Payments (PaymentIntents / Charges)
  for (const raw of source.read('payments')) {
    try {
      const extId = String(raw.id || '');
      if (extId && idMap.lookup(PLATFORM, 'payments', extId)) {
        report.payments.skipped++;
        continue;
      }
      const amountStr = exactFromCents(raw.amount_received ?? raw.amount ?? 0);
      if (decimal(amountStr).lte(0)) {
        report.payments.skipped++;
        continue;
      }
      const stripeCustId = typeof raw.customer === 'string' ? raw.customer : raw.customer?.id;
      const customerId =
        (stripeCustId && customerByStripeId.get(stripeCustId)) ||
        (stripeCustId && idMap.lookup(PLATFORM, 'customers', stripeCustId)?.statesetId) ||
        undefined;
      const currency = String(raw.currency || 'usd').toUpperCase();

      let payment = await commerce.payments.create({
        customerId,
        amount: Number(amountStr),
        currency,
        paymentMethod: 'credit_card',
        externalId: extId || undefined,
        notes: raw.description || `Imported from Stripe ${extId}`,
      });
      if (raw.status === 'succeeded' && commerce.payments.markCompleted) {
        payment = await commerce.payments.markCompleted(payment.id);
      }
      if (extId) idMap.store(PLATFORM, 'payments', extId, payment.id, raw);
      report.payments.created++;
    } catch (err) {
      report.payments.errors.push({ id: raw.id, error: err.message });
    }
  }

  // 3. Invoices
  for (const raw of source.read('invoices')) {
    try {
      const extId = String(raw.id || '');
      if (extId && idMap.lookup(PLATFORM, 'invoices', extId)) {
        report.invoices.skipped++;
        continue;
      }
      const stripeCustId = typeof raw.customer === 'string' ? raw.customer : raw.customer?.id;
      const customerId =
        (stripeCustId && customerByStripeId.get(stripeCustId)) ||
        (stripeCustId && idMap.lookup(PLATFORM, 'customers', stripeCustId)?.statesetId) ||
        null;
      if (!customerId) {
        report.invoices.skipped++;
        continue;
      }
      const amountStr = exactFromCents(raw.total ?? raw.amount_due ?? 0);
      const currency = String(raw.currency || 'usd').toUpperCase();
      const lines =
        Array.isArray(raw.lines?.data) && raw.lines.data.length > 0
          ? raw.lines.data.map((l) => ({
              description: l.description || `Stripe line ${l.id || ''}`.trim(),
              quantity: String(l.quantity ?? 1),
              unitPrice: exactFromCents(l.amount ?? 0),
            }))
          : [
              {
                description: `Stripe Invoice ${raw.number || extId}`,
                quantity: '1',
                unitPrice: amountStr,
              },
            ];

      const invoice = await commerce.invoices.create({
        customerId,
        currency,
        items: lines,
        notes: `Imported from Stripe invoice ${raw.number || extId} (status: ${raw.status || 'unknown'})`,
      });
      if (extId) idMap.store(PLATFORM, 'invoices', extId, invoice.id, raw);
      report.invoices.created++;
    } catch (err) {
      report.invoices.errors.push({ id: raw.id, error: err.message });
    }
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.payments.errors.length === 0 &&
    report.invoices.errors.length === 0;
  return report;
}

export function formatStripeReport(report) {
  return [
    `Stripe Import Report (${report.source})`,
    `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped, ${report.customers.errors.length} errors`,
    `  Payments:  ${report.payments.created} created, ${report.payments.skipped} skipped, ${report.payments.errors.length} errors`,
    `  Invoices:  ${report.invoices.created} created, ${report.invoices.skipped} skipped, ${report.invoices.errors.length} errors`,
    `  Status:    ${report.ok ? 'CLEAN' : 'ERRORS'}`,
  ].join('\n');
}
