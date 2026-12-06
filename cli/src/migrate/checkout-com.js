/**
 * Checkout.com → StateSet iCommerce deterministic importer.
 *
 * Imports Checkout.com JSON exports (`customers.json`, `payments.json`,
 * `actions.json`, `refunds.json`) into a StateSet store with exact
 * currency-aware minor-unit conversion (0/2/3-decimal currencies via
 * `minorToDecimal`), preview-by-default rehearsal, and idempotent re-runs via
 * `IdMapStore`.
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';
import {
  mapCustomerToStateSet,
  mapPaymentToStateSet,
  minorToDecimal,
} from '../adapters/checkout-com/mapper.js';

const PLATFORM = 'checkout-com';

const CHECKOUT_COM_FILES = {
  customers: ['customers.json'],
  payments: ['payments.json', 'actions.json'],
  refunds: ['refunds.json'],
};

function readCheckoutComList(filePath) {
  const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
  if (Array.isArray(parsed)) return parsed;
  if (Array.isArray(parsed?.data)) return parsed.data;
  if (Array.isArray(parsed?.items)) return parsed.items;
  if (Array.isArray(parsed?.payments)) return parsed.payments;
  if (Array.isArray(parsed?.customers)) return parsed.customers;
  if (Array.isArray(parsed?.refunds)) return parsed.refunds;
  if (Array.isArray(parsed?.actions)) return parsed.actions;
  return [];
}

function unwrapPayload(raw) {
  if (raw?.data && typeof raw.data === 'object') {
    return { data: raw.data, eventType: raw.type || null };
  }
  return { data: raw || {}, eventType: null };
}

function isRefundRecord(raw) {
  const { data, eventType } = unwrapPayload(raw);
  if (eventType === 'payment_refunded' || eventType === 'payment_refund_pending') return true;
  if (typeof data.type === 'string' && data.type.toLowerCase() === 'refund') return true;
  return false;
}

/**
 * Discover Checkout.com JSON export files inside `directory`.
 */
export function checkoutComFileSource(directory) {
  const files = {};
  for (const [entity, names] of Object.entries(CHECKOUT_COM_FILES)) {
    const found = names.map((n) => path.join(directory, n)).find((p) => fs.existsSync(p));
    if (found) files[entity] = found;
  }
  return {
    kind: 'files',
    description: directory,
    files,
    has: (entity) => Boolean(files[entity]),
    read: (entity) => (files[entity] ? readCheckoutComList(files[entity]) : []),
  };
}

/**
 * Deterministically import Checkout.com JSON records into `commerce`.
 */
export async function migrateCheckoutCom({ commerce, idMap, source }) {
  const report = {
    platform: PLATFORM,
    source: source.description,
    customers: { created: 0, skipped: 0, errors: [] },
    payments: { created: 0, skipped: 0, errors: [] },
    refunds: { created: 0, skipped: 0, errors: [] },
  };

  const customerByExtId = new Map();
  const paymentByExtId = new Map();
  const inlineRefunds = [];

  // 1. Customers
  for (const raw of source.read('customers')) {
    try {
      const extId = String(raw.id || '');
      if (extId) {
        const hit = idMap.lookup(PLATFORM, 'customers', extId);
        if (hit) {
          customerByExtId.set(extId, hit.statesetId);
          report.customers.skipped++;
          continue;
        }
      }
      const mapped = extId ? mapCustomerToStateSet(raw) : { data: raw };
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
          firstName: mapped.data?.firstName || 'Checkout.com',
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
        customerByExtId.set(extId, target.id);
      }
    } catch (err) {
      report.customers.errors.push({ id: raw?.id, error: err.message });
    }
  }

  // 2. Payments
  for (const raw of source.read('payments')) {
    if (isRefundRecord(raw)) {
      inlineRefunds.push(raw);
      continue;
    }
    try {
      const { data, eventType } = unwrapPayload(raw);
      const extId = String(data.id || '');
      if (extId) {
        const hit = idMap.lookup(PLATFORM, 'payments', extId);
        if (hit) {
          paymentByExtId.set(extId, hit.statesetId);
          report.payments.skipped++;
          continue;
        }
      }

      const mapped = extId ? mapPaymentToStateSet(raw, eventType) : null;
      const currency = String(mapped?.data?.currency || data.currency || 'USD').toUpperCase();
      const amountStr =
        mapped?.data?.amount ||
        minorToDecimal(
          typeof data.amount === 'number' ? data.amount : Number.parseInt(String(data.amount), 10),
          currency,
        );
      if (decimal(amountStr).lte(0)) {
        report.payments.skipped++;
        continue;
      }

      const ckoCustId =
        typeof data.customer === 'string' ? data.customer : data.customer?.id || null;
      let customerId =
        (ckoCustId && customerByExtId.get(ckoCustId)) ||
        (ckoCustId && idMap.lookup(PLATFORM, 'customers', ckoCustId)?.statesetId) ||
        undefined;
      if (!customerId && data.customer?.email) {
        const email = String(data.customer.email).trim().toLowerCase();
        const found = await commerce.customers.getByEmail(email).catch(() => null);
        if (found) customerId = found.id;
      }

      const createPayload = {
        customerId,
        currency,
        paymentMethod: 'credit_card',
        externalId: extId || undefined,
        idempotencyKey: extId ? `migrate:checkout-com:${extId}` : undefined,
      };
      let payment =
        typeof commerce.payments.createExact === 'function'
          ? await commerce.payments.createExact({ ...createPayload, amount: amountStr })
          : await commerce.payments.create({
              ...createPayload,
              amount: Number(amountStr),
              notes: data.reference || `Imported from Checkout.com ${extId}`,
            });

      const status = mapped?.data?.status || 'pending';
      if (
        ['completed', 'refunded', 'partially_refunded'].includes(status) &&
        typeof commerce.payments.markCompleted === 'function'
      ) {
        payment = await commerce.payments.markCompleted(payment.id);
      } else if (status === 'failed' && typeof commerce.payments.markFailed === 'function') {
        payment = await commerce.payments.markFailed(
          payment.id,
          data.response_summary || 'Declined in Checkout.com',
          data.response_code || undefined,
        );
      } else if (status === 'cancelled' && typeof commerce.payments.cancel === 'function') {
        payment = await commerce.payments.cancel(payment.id);
      }

      if (extId) {
        idMap.store(PLATFORM, 'payments', extId, payment.id, raw);
        paymentByExtId.set(extId, payment.id);
      }
      report.payments.created++;
    } catch (err) {
      const { data } = unwrapPayload(raw);
      report.payments.errors.push({ id: data?.id || raw?.id, error: err.message });
    }
  }

  // 3. Refunds (explicit refunds.json + inline refund actions)
  for (const raw of [...source.read('refunds'), ...inlineRefunds]) {
    try {
      const { data } = unwrapPayload(raw);
      const extId = String(data.action_id || data.id || '');
      if (!extId) {
        report.refunds.skipped++;
        continue;
      }
      if (idMap.lookup(PLATFORM, 'refunds', extId)) {
        report.refunds.skipped++;
        continue;
      }

      const paymentExtId = String(data.payment_id || (data.action_id ? data.id : '') || '');
      const paymentId =
        (paymentExtId && paymentByExtId.get(paymentExtId)) ||
        (paymentExtId && idMap.lookup(PLATFORM, 'payments', paymentExtId)?.statesetId) ||
        null;
      if (!paymentId) {
        report.refunds.skipped++;
        continue;
      }

      const currency = String(data.currency || 'USD').toUpperCase();
      const amountMinor =
        typeof data.amount === 'number' ? data.amount : Number.parseInt(String(data.amount), 10);
      const amountStr = minorToDecimal(amountMinor, currency);
      if (decimal(amountStr).lte(0)) {
        report.refunds.skipped++;
        continue;
      }

      const refundInput = {
        paymentId,
        reason: data.reference || `Imported from Checkout.com refund ${extId}`,
        idempotencyKey: `migrate:checkout-com:refund:${extId}`,
      };
      let refund =
        typeof commerce.payments.createRefundExact === 'function'
          ? await commerce.payments.createRefundExact({ ...refundInput, amount: amountStr })
          : await commerce.payments.createRefund({ ...refundInput, amountExact: amountStr });

      const failed =
        data.approved === false ||
        data.status === 'Declined' ||
        data.status === 'Failed' ||
        raw?.type === 'payment_refund_declined';
      if (!failed && typeof commerce.payments.completeRefund === 'function') {
        refund = await commerce.payments.completeRefund(refund.id);
      }

      idMap.store(PLATFORM, 'refunds', extId, refund.id, raw);
      report.refunds.created++;
    } catch (err) {
      const { data } = unwrapPayload(raw);
      report.refunds.errors.push({
        id: data?.action_id || data?.id || raw?.id,
        error: err.message,
      });
    }
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.payments.errors.length === 0 &&
    report.refunds.errors.length === 0;
  return report;
}

export function formatCheckoutComReport(report) {
  return [
    `Checkout.com Import Report (${report.source})`,
    `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped, ${report.customers.errors.length} errors`,
    `  Payments:  ${report.payments.created} created, ${report.payments.skipped} skipped, ${report.payments.errors.length} errors`,
    `  Refunds:   ${report.refunds.created} created, ${report.refunds.skipped} skipped, ${report.refunds.errors.length} errors`,
    `  Status:    ${report.ok ? 'CLEAN' : 'ERRORS'}`,
  ].join('\n');
}
