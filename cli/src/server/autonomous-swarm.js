/**
 * Governed Autonomous Back-Office Swarm Orchestrator.
 *
 * Runs capability-isolated back-office playbooks (Auto-Replenishment,
 * AP/AR Reconciliation, Fraud & Return Defense, Month-End Close Readiness)
 * with preview-first semantics (`apply: false` by default), spending
 * escalation thresholds, and deterministic SHA-384 audit receipts.
 */

import crypto from 'node:crypto';

export const SWARM_PLAYBOOKS = Object.freeze([
  'auto_replenishment',
  'ap_ar_reconciliation',
  'fraud_return_defense',
  'month_end_close_readiness',
]);

function sha384Hex(value) {
  return crypto.createHash('sha384').update(JSON.stringify(value)).digest('hex');
}

function toCents(amountStr) {
  const num = Number(amountStr ?? 0);
  if (!Number.isFinite(num)) return 0;
  return Math.round(num * 100);
}

export function createAutonomousSwarm({ storeId = 'store:default', policy = {}, commerce }) {
  if (!commerce) throw new Error('commerce adapter is required');

  const maxAutoSpendCents = toCents(policy.maxAutoSpend ?? '5000.00');
  const maxAutoRefundCents = toCents(policy.maxAutoRefund ?? '250.00');
  const allowedCapabilities = new Set(policy.capabilities || SWARM_PLAYBOOKS);

  async function runPlaybook(playbook, { apply = false } = {}) {
    if (!SWARM_PLAYBOOKS.includes(playbook)) {
      throw new Error(`Unknown swarm playbook: ${playbook}`);
    }
    if (!allowedCapabilities.has(playbook)) {
      return {
        playbook,
        status: 'denied',
        reason: `Principal lacks capability for ${playbook}`,
        apply,
        actions: [],
        escalations: [],
      };
    }

    const actions = [];
    const escalations = [];

    if (playbook === 'auto_replenishment') {
      const items = (await commerce.inventory?.list?.()) || [];
      for (const item of items) {
        const onHand = Number(item.onHand ?? item.quantityOnHand ?? 0);
        const reorderPoint = Number(item.reorderPoint ?? 10);
        const reorderQty = Number(item.reorderQty ?? 50);
        const unitCost = String(item.unitCost ?? '20.00');
        if (onHand <= reorderPoint) {
          const estCents = Math.round(toCents(unitCost) * reorderQty);
          const estTotal = (estCents / 100).toFixed(2);
          if (estCents > maxAutoSpendCents) {
            escalations.push({
              type: 'approval_required',
              sku: item.sku,
              quantity: reorderQty,
              estimatedTotal: estTotal,
              reason: `Exceeds maxAutoSpend (${(maxAutoSpendCents / 100).toFixed(2)})`,
            });
          } else {
            const action = {
              type: 'purchase_order.create',
              sku: item.sku,
              quantity: reorderQty,
              estimatedTotal: estTotal,
              executed: false,
            };
            if (apply && commerce.purchaseOrders?.create) {
              await commerce.purchaseOrders.create({
                sku: item.sku,
                quantity: reorderQty,
                estimatedTotal: estTotal,
              });
              action.executed = true;
            }
            actions.push(action);
          }
        }
      }
    } else if (playbook === 'fraud_return_defense') {
      const pending = (await commerce.returns?.listPending?.()) || [];
      for (const ret of pending) {
        const amountCents = toCents(ret.amount ?? '0.00');
        const highRisk =
          amountCents > maxAutoRefundCents || Number(ret.customerReturnCount ?? 0) >= 5;
        if (highRisk) {
          escalations.push({
            type: 'manual_review_required',
            returnId: ret.id,
            amount: String(ret.amount ?? '0.00'),
            reason:
              amountCents > maxAutoRefundCents
                ? `Refund exceeds maxAutoRefund (${(maxAutoRefundCents / 100).toFixed(2)})`
                : 'Elevated customer return frequency',
          });
        } else {
          const action = {
            type: 'returns.approve',
            returnId: ret.id,
            amount: String(ret.amount ?? '0.00'),
            executed: false,
          };
          if (apply && commerce.returns?.approve) {
            await commerce.returns.approve(ret.id);
            action.executed = true;
          }
          actions.push(action);
        }
      }
    } else if (playbook === 'ap_ar_reconciliation') {
      const overdueInvoices = (await commerce.invoices?.listOverdue?.()) || [];
      for (const inv of overdueInvoices) {
        const action = {
          type: 'ar.dunning.send',
          invoiceId: inv.id,
          amountDue: String(inv.amountDue ?? '0.00'),
          executed: false,
        };
        if (apply && commerce.invoices?.sendReminder) {
          await commerce.invoices.sendReminder(inv.id);
          action.executed = true;
        }
        actions.push(action);
      }
    } else if (playbook === 'month_end_close_readiness') {
      const tb = (await commerce.gl?.trialBalance?.()) || {
        totalDebits: '0.00',
        totalCredits: '0.00',
        unpostedEntries: 0,
      };
      const balanced = toCents(tb.totalDebits) === toCents(tb.totalCredits);
      if (!balanced) {
        escalations.push({
          type: 'gl_out_of_balance',
          totalDebits: tb.totalDebits,
          totalCredits: tb.totalCredits,
          reason: 'General Ledger trial balance debits != credits',
        });
      }
      if (Number(tb.unpostedEntries ?? 0) > 0) {
        escalations.push({
          type: 'unposted_journals',
          count: Number(tb.unpostedEntries),
          reason: 'Unposted journal entries block period close',
        });
      }
      actions.push({
        type: 'close.readiness_report',
        ready: balanced && Number(tb.unpostedEntries ?? 0) === 0,
        totalDebits: tb.totalDebits,
        totalCredits: tb.totalCredits,
        executed: true,
      });
    }

    const generatedAt = new Date().toISOString();
    const receiptBody = {
      schema_version: 'stateset.swarm_receipt.v1',
      hash_algorithm: 'sha384-jcs-v1',
      store_id: storeId,
      playbook,
      mode: apply ? 'apply' : 'preview',
      actions,
      escalations,
      generated_at: generatedAt,
    };

    return {
      ...receiptBody,
      status: escalations.length > 0 ? 'completed_with_escalations' : 'completed',
      receipt_sha384: sha384Hex(receiptBody),
    };
  }

  return {
    listPlaybooks: () => [...SWARM_PLAYBOOKS],
    runPlaybook,
  };
}
