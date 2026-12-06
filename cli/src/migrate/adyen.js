/**
 * Adyen → StateSet iCommerce deterministic importer.
 *
 * Imports Adyen JSON exports (`customers.json` / `shoppers.json`,
 * `payments.json`, `notifications.json` / `webhooks.json`, `refunds.json`)
 * into a StateSet store with exact currency-aware minor-unit conversion
 * (0/2/3-decimal currencies via `minorToDecimal`), preview-by-default
 * rehearsal, and idempotent re-runs via `IdMapStore`.
 */

import fs from 'node:fs';
import path from 'node:path';
import { decimal } from '../tools/providers/money.js';
import {
  mapNotificationToStateSet,
  mapPaymentToStateSet,
  minorToDecimal,
} from '../adapters/adyen/mapper.js';

const PLATFORM = 'adyen';

const ADYEN_FILES = {
  customers: ['customers.json', 'shoppers.json'],
  payments: ['payments.json'],
  notifications: ['notifications.json', 'webhooks.json'],
  refunds: ['refunds.json'],
};

function unwrapNotificationItems(entry) {
  if (Array.isArray(entry?.notificationItems)) {
    return entry.notificationItems.map((item) => item?.NotificationRequestItem || item);
  }
  if (entry?.NotificationRequestItem && typeof entry.NotificationRequestItem === 'object') {
    return [entry.NotificationRequestItem];
  }
  return [entry];
}

function readAdyenList(filePath) {
  const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
  if (Array.isArray(parsed)) {
    return parsed.flatMap((entry) => unwrapNotificationItems(entry));
  }
  if (Array.isArray(parsed?.notificationItems)) {
    return unwrapNotificationItems(parsed);
  }
  if (Array.isArray(parsed?.data)) return parsed.data;
  if (Array.isArray(parsed?.items)) return parsed.items;
  if (Array.isArray(parsed?.payments)) return parsed.payments;
  if (Array.isArray(parsed?.customers)) return parsed.customers;
  if (Array.isArray(parsed?.shoppers)) return parsed.shoppers;
  if (Array.isArray(parsed?.refunds)) return parsed.refunds;
  return [];
}

function isSuccess(value) {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'string') return value.toLowerCase() === 'true';
  return false;
}

function splitName(fullName) {
  const clean = String(fullName || '').trim();
  if (!clean) return { firstName: '', lastName: '' };
  const parts = clean.split(/\s+/);
  return {
    firstName: parts[0] || '',
    lastName: parts.slice(1).join(' ') || '',
  };
}

/**
 * Discover Adyen JSON export files inside `directory`.
 */
export function adyenFileSource(directory) {
  const files = {};
  for (const [entity, names] of Object.entries(ADYEN_FILES)) {
    const found = names.map((n) => path.join(directory, n)).find((p) => fs.existsSync(p));
    if (found) files[entity] = found;
  }
  return {
    kind: 'files',
    description: directory,
    files,
    has: (entity) => Boolean(files[entity]),
    read: (entity) => (files[entity] ? readAdyenList(files[entity]) : []),
  };
}

/**
 * Deterministically import Adyen JSON records into `commerce`.
 */
export async function migrateAdyen({ commerce, idMap, source }) {
  const report = {
    platform: PLATFORM,
    source: source.description,
    customers: { created: 0, skipped: 0, errors: [] },
    payments: { created: 0, skipped: 0, errors: [] },
    refunds: { created: 0, skipped: 0, errors: [] },
  };

  const customerByExtId = new Map();
  const paymentByExtId = new Map();

  // 1. Customers / Shoppers
  for (const raw of source.read('customers')) {
    try {
      const extId = String(raw.shopperReference || raw.id || '');
      if (extId) {
        const hit = idMap.lookup(PLATFORM, 'customers', extId);
        if (hit) {
          customerByExtId.set(extId, hit.statesetId);
          report.customers.skipped++;
          continue;
        }
      }
      const email = String(raw.shopperEmail || raw.email || '')
        .trim()
        .toLowerCase();
      if (!email) {
        report.customers.skipped++;
        continue;
      }
      const fallbackNames = splitName(raw.name);
      const firstName =
        raw.shopperName?.firstName || raw.firstName || fallbackNames.firstName || 'Adyen';
      const lastName =
        raw.shopperName?.lastName || raw.lastName || fallbackNames.lastName || 'Shopper';

      const existing = await commerce.customers.getByEmail(email).catch(() => null);
      let target = existing;
      if (!target) {
        target = await commerce.customers.create({
          email,
          firstName,
          lastName,
          phone: raw.telephoneNumber || raw.phone || undefined,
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
      report.customers.errors.push({
        id: raw?.shopperReference || raw?.id,
        error: err.message,
      });
    }
  }

  // Separate notification records by event type so authorizations precede captures/refunds.
  const notifications = source.read('notifications');
  const authNotifications = [];
  const captureNotifications = [];
  const cancelNotifications = [];
  const refundNotifications = [];
  for (const item of notifications) {
    const code = String(item?.eventCode || '').toUpperCase();
    if (code === 'AUTHORISATION') authNotifications.push(item);
    else if (code === 'CAPTURE') captureNotifications.push(item);
    else if (code === 'CANCELLATION') cancelNotifications.push(item);
    else if (code === 'REFUND' || code === 'CANCEL_OR_REFUND') refundNotifications.push(item);
  }

  // 2. Payments (payments.json + AUTHORISATION notifications)
  const paymentRecords = [...source.read('payments'), ...authNotifications];
  for (const raw of paymentRecords) {
    try {
      const extId = String(raw.pspReference || raw.id || '');
      if (extId) {
        const hit = idMap.lookup(PLATFORM, 'payments', extId);
        if (hit) {
          paymentByExtId.set(extId, hit.statesetId);
          report.payments.skipped++;
          continue;
        }
      }

      const isNotification = Boolean(raw.eventCode);
      const mapped = extId
        ? isNotification
          ? mapNotificationToStateSet(raw)
          : mapPaymentToStateSet(raw)
        : null;
      const currency = String(
        mapped?.data?.currency || raw.amount?.currency || raw.currency || 'EUR',
      ).toUpperCase();
      const amountValue =
        raw.amount && typeof raw.amount === 'object' ? raw.amount.value : raw.amount;
      const amountStr =
        mapped?.data?.amount ||
        minorToDecimal(
          typeof amountValue === 'number' ? amountValue : Number.parseInt(String(amountValue), 10),
          currency,
        );
      if (decimal(amountStr).lte(0)) {
        report.payments.skipped++;
        continue;
      }

      const shopperRef = raw.shopperReference || raw.additionalData?.shopperReference || null;
      let customerId =
        (shopperRef && customerByExtId.get(shopperRef)) ||
        (shopperRef && idMap.lookup(PLATFORM, 'customers', shopperRef)?.statesetId) ||
        undefined;
      const shopperEmail = raw.shopperEmail || raw.additionalData?.shopperEmail || null;
      if (!customerId && shopperEmail) {
        const found = await commerce.customers
          .getByEmail(String(shopperEmail).trim().toLowerCase())
          .catch(() => null);
        if (found) customerId = found.id;
      }

      const createPayload = {
        customerId,
        currency,
        paymentMethod: 'credit_card',
        externalId: extId || undefined,
        idempotencyKey: extId ? `migrate:adyen:${extId}` : undefined,
      };
      let payment =
        typeof commerce.payments.createExact === 'function'
          ? await commerce.payments.createExact({ ...createPayload, amount: amountStr })
          : await commerce.payments.create({
              ...createPayload,
              amount: Number(amountStr),
              notes: raw.merchantReference || `Imported from Adyen ${extId}`,
            });

      const settledStatus =
        raw.captured === true ||
        raw.status === 'Captured' ||
        raw.status === 'Settled' ||
        mapped?.data?.status === 'completed';
      const failedStatus = mapped?.data?.status === 'failed';
      const cancelledStatus = mapped?.data?.status === 'cancelled';

      if (settledStatus && typeof commerce.payments.markCompleted === 'function') {
        payment = await commerce.payments.markCompleted(payment.id);
      } else if (failedStatus && typeof commerce.payments.markFailed === 'function') {
        payment = await commerce.payments.markFailed(
          payment.id,
          raw.refusalReason || raw.reason || 'Refused in Adyen',
          raw.refusalReasonCode || undefined,
        );
      } else if (cancelledStatus && typeof commerce.payments.cancel === 'function') {
        payment = await commerce.payments.cancel(payment.id);
      }

      if (extId) {
        idMap.store(PLATFORM, 'payments', extId, payment.id, raw);
        paymentByExtId.set(extId, payment.id);
      }
      report.payments.created++;
    } catch (err) {
      report.payments.errors.push({ id: raw?.pspReference || raw?.id, error: err.message });
    }
  }

  // Apply CAPTURE and CANCELLATION notifications against imported payments.
  for (const cap of captureNotifications) {
    if (!isSuccess(cap.success)) continue;
    const origRef = String(cap.originalReference || '');
    const paymentId =
      (origRef && paymentByExtId.get(origRef)) ||
      (origRef && idMap.lookup(PLATFORM, 'payments', origRef)?.statesetId) ||
      null;
    if (!paymentId) continue;
    try {
      const current = await commerce.payments.get(paymentId);
      if (
        current &&
        !['completed', 'refunded', 'partially_refunded'].includes(current.status) &&
        typeof commerce.payments.markCompleted === 'function'
      ) {
        await commerce.payments.markCompleted(paymentId);
      }
    } catch (err) {
      report.payments.errors.push({ id: cap.pspReference || origRef, error: err.message });
    }
  }

  for (const cancelItem of cancelNotifications) {
    if (!isSuccess(cancelItem.success)) continue;
    const origRef = String(cancelItem.originalReference || '');
    const paymentId =
      (origRef && paymentByExtId.get(origRef)) ||
      (origRef && idMap.lookup(PLATFORM, 'payments', origRef)?.statesetId) ||
      null;
    if (!paymentId) continue;
    try {
      const current = await commerce.payments.get(paymentId);
      if (
        current &&
        !['cancelled', 'completed', 'refunded'].includes(current.status) &&
        typeof commerce.payments.cancel === 'function'
      ) {
        await commerce.payments.cancel(paymentId);
      }
    } catch (err) {
      report.payments.errors.push({ id: cancelItem.pspReference || origRef, error: err.message });
    }
  }

  // 3. Refunds (refunds.json + REFUND notifications)
  for (const raw of [...source.read('refunds'), ...refundNotifications]) {
    try {
      const extId = String(raw.pspReference || raw.id || '');
      if (!extId) {
        report.refunds.skipped++;
        continue;
      }
      if (idMap.lookup(PLATFORM, 'refunds', extId)) {
        report.refunds.skipped++;
        continue;
      }

      const paymentExtId = String(raw.originalReference || raw.paymentPspReference || '');
      const paymentId =
        (paymentExtId && paymentByExtId.get(paymentExtId)) ||
        (paymentExtId && idMap.lookup(PLATFORM, 'payments', paymentExtId)?.statesetId) ||
        null;
      if (!paymentId) {
        report.refunds.skipped++;
        continue;
      }

      const currency = String(raw.amount?.currency || raw.currency || 'EUR').toUpperCase();
      const amountValue =
        raw.amount && typeof raw.amount === 'object' ? raw.amount.value : raw.amount;
      const amountStr = minorToDecimal(
        typeof amountValue === 'number' ? amountValue : Number.parseInt(String(amountValue), 10),
        currency,
      );
      if (decimal(amountStr).lte(0)) {
        report.refunds.skipped++;
        continue;
      }

      const refundInput = {
        paymentId,
        reason: raw.merchantReference || raw.reason || `Imported from Adyen refund ${extId}`,
        idempotencyKey: `migrate:adyen:refund:${extId}`,
      };
      let refund =
        typeof commerce.payments.createRefundExact === 'function'
          ? await commerce.payments.createRefundExact({ ...refundInput, amount: amountStr })
          : await commerce.payments.createRefund({ ...refundInput, amountExact: amountStr });

      const failed =
        (raw.success !== undefined && !isSuccess(raw.success)) ||
        raw.status === 'failed' ||
        raw.status === 'Failed';
      if (!failed && typeof commerce.payments.completeRefund === 'function') {
        refund = await commerce.payments.completeRefund(refund.id);
      }

      idMap.store(PLATFORM, 'refunds', extId, refund.id, raw);
      report.refunds.created++;
    } catch (err) {
      report.refunds.errors.push({ id: raw?.pspReference || raw?.id, error: err.message });
    }
  }

  report.ok =
    report.customers.errors.length === 0 &&
    report.payments.errors.length === 0 &&
    report.refunds.errors.length === 0;
  return report;
}

export function formatAdyenReport(report) {
  return [
    `Adyen Import Report (${report.source})`,
    `  Customers: ${report.customers.created} created, ${report.customers.skipped} skipped, ${report.customers.errors.length} errors`,
    `  Payments:  ${report.payments.created} created, ${report.payments.skipped} skipped, ${report.payments.errors.length} errors`,
    `  Refunds:   ${report.refunds.created} created, ${report.refunds.skipped} skipped, ${report.refunds.errors.length} errors`,
    `  Status:    ${report.ok ? 'CLEAN' : 'ERRORS'}`,
  ].join('\n');
}
