/**
 * Deal services: escrows, counterparty ratings, subscriptions & billing, and split deals.
 */

import { randomUUID } from 'node:crypto';
import { computeNextBillingDate } from '../subscriptions.js';
import { DEFAULT_NETWORK, getDefaultAssetForNetwork } from '../assets.js';
import { addDecimals } from '../../utils/exact-decimal.js';
import { addSubscriptionBillingExact } from '../subscription-money.js';

const BILLING_INTERVAL_DAYS = {
  weekly: 7,
  biweekly: 14,
  monthly: 30,
  quarterly: 90,
  annual: 365,
};

function countPastDueCycles(sinceIso, interval) {
  const since = new Date(sinceIso).getTime();
  const now = Date.now();
  const daysPassed = (now - since) / (24 * 60 * 60 * 1000);
  const intervalDays = BILLING_INTERVAL_DAYS[interval] || 30;
  return Math.floor(daysPassed / intervalDays);
}

export function createDealServices({
  walletAddress,
  commerce,
  a2a,
  pay,
  governedOperations,
  budgetTracker,
  settlementCoordinator,
  emitter,
  getReputationSvc,
  getSubscriptionSvc,
  getSplitsSvc,
}) {
  // ── Escrow ──

  async function createEscrowDeal(params) {
    const {
      sellerAddress,
      amount,
      asset,
      network,
      quoteId,
      conditions,
      expiresInHours = 72,
      memo,
    } = params;
    const budgetCheck = budgetTracker.evaluateBudget(amount, { asset, network });
    if (!budgetCheck.allowed) {
      budgetTracker.emitBudgetExceeded(budgetCheck, {
        operation: 'escrow:create',
        referenceType: quoteId ? 'quote' : 'escrow',
        referenceId: quoteId || null,
        sellerAddress,
      });
      throw new Error(`Cannot afford amount ${amount} (budget exceeded: ${budgetCheck.type})`);
    }
    const resolvedAsset = asset || settlementCoordinator.getRuntimeDefaultAsset();
    const resolvedNetwork = network || settlementCoordinator.getRuntimeDefaultNetwork();
    const result = await a2a.createConditionalPayment({
      sellerAddress,
      amount,
      asset: resolvedAsset,
      network: resolvedNetwork,
      quoteId,
      conditions,
      expiresInHours,
      memo,
    });
    budgetTracker.recordSpend(amount, {
      type: 'escrow',
      escrowId: result.escrow?.id,
      asset: resolvedAsset,
      network: resolvedNetwork,
    });
    emitter.emit('escrow:created', { escrow: result.escrow, amount });
    return result;
  }

  // ── Reputation ──

  async function rateCounterparty(params) {
    const { ratedAddress, score, transactionId, comment, dimensions } = params;
    const feedback = await getReputationSvc().rateAgent({
      agentAddress: ratedAddress,
      reviewerAddress: walletAddress,
      transactionType: 'quote',
      transactionId: transactionId || randomUUID(),
      score,
      dimensions: dimensions || {},
      comment: comment || '',
    });
    emitter.emit('reputation:rated', { ratedAddress, score, feedback });
    return { feedback };
  }

  async function getReputation(address) {
    const rep = await getReputationSvc().getReputation(address);
    const summary = await getReputationSvc().getFeedbackSummary(address);
    return { reputation: rep, summary };
  }

  // ── Subscriptions ──

  async function subscribeTo(params) {
    const {
      providerAddress,
      planName,
      amount,
      asset,
      network,
      interval = 'monthly',
      trialDays = 0,
    } = params;
    const budgetCheck = budgetTracker.evaluateBudget(amount, { asset, network });
    if (!budgetCheck.allowed) {
      budgetTracker.emitBudgetExceeded(budgetCheck, {
        operation: 'subscription:create',
        planName,
        providerAddress,
      });
      throw new Error(
        `Cannot afford subscription amount ${amount} (${budgetCheck.type} budget exceeded)`,
      );
    }
    const result = await getSubscriptionSvc().createSubscription({
      subscriberAddress: walletAddress,
      providerAddress,
      planName,
      amount,
      asset: asset || settlementCoordinator.getRuntimeDefaultAsset(),
      network: network || settlementCoordinator.getRuntimeDefaultNetwork(),
      billingInterval: interval,
      trialDays,
    });
    emitter.emit('subscription:created', { subscription: result.subscription });
    return result;
  }

  async function pauseSubscription(id) {
    const result = await getSubscriptionSvc().pauseSubscription(id);
    emitter.emit('subscription:paused', { subscriptionId: id });
    return result;
  }

  async function resumeSubscription(id) {
    const result = await getSubscriptionSvc().resumeSubscription(id);
    emitter.emit('subscription:resumed', { subscriptionId: id });
    return result;
  }

  async function cancelSubscription(id, opts = {}) {
    const result = await getSubscriptionSvc().cancelSubscription(id, opts);
    emitter.emit('subscription:cancelled', { subscriptionId: id });
    return result;
  }

  async function processSubscriptionBilling() {
    const now = new Date();
    const nowIso = now.toISOString();
    const store = commerce.a2a();

    let processed = 0;
    let billed = 0;
    let failed = 0;
    let cancelled = 0;
    let trialsActivated = 0;
    let totalBilledDecimal = '0';

    const dueSubscriptions = (await store.getDueSubscriptions(nowIso)).filter(
      (sub) => sub.subscriber_address === walletAddress,
    );
    const expiredTrials = (await store.getExpiredTrials(nowIso)).filter(
      (trial) => trial.subscriber_address === walletAddress,
    );

    async function markPastDue(sub, errorMessage) {
      const updates = {};
      if (!sub.past_due_since) {
        updates.past_due_since = nowIso;
      }
      updates.next_billing_date = computeNextBillingDate(now, sub.billing_interval);
      await store.updateSubscription(sub.id, updates);
      emitter.emit('subscription:billing_failed', {
        subscriptionId: sub.id,
        error: errorMessage,
        pastDueSince: sub.past_due_since || nowIso,
      });
    }

    for (const sub of dueSubscriptions) {
      processed++;

      if (
        sub.cancel_at_period_end &&
        sub.current_period_end &&
        new Date(sub.current_period_end) <= now
      ) {
        await store.updateSubscription(sub.id, {
          status: 'cancelled',
          cancelled_at: nowIso,
          cancel_at_period_end: false,
        });
        cancelled++;
        emitter.emit('subscription:cancelled', {
          subscriptionId: sub.id,
          reason: 'cancel_at_period_end',
        });
        continue;
      }

      if (sub.past_due_since) {
        const pastDueCycles = countPastDueCycles(sub.past_due_since, sub.billing_interval);
        const maxCycles = sub.max_past_due_cycles || 3;
        if (pastDueCycles >= maxCycles) {
          await store.updateSubscription(sub.id, {
            status: 'cancelled',
            cancelled_at: nowIso,
          });
          cancelled++;
          emitter.emit('subscription:cancelled', {
            subscriptionId: sub.id,
            reason: 'max_past_due_cycles_exceeded',
            pastDueCycles,
          });
          continue;
        }
      }

      const amount = sub.amount_decimal || 0;
      const network = sub.network || DEFAULT_NETWORK;
      const asset = sub.asset || getDefaultAssetForNetwork(network);

      const budgetCheck = budgetTracker.evaluateBudget(amount, { asset, network });
      if (!budgetCheck.allowed) {
        budgetTracker.emitBudgetExceeded(budgetCheck, {
          operation: 'subscription:billing',
          referenceType: 'subscription',
          referenceId: sub.id,
          subscriptionId: sub.id,
          providerAddress: sub.provider_address,
        });
        failed++;
        await markPastDue(sub, `Budget exceeded for subscription amount ${amount}`);
        continue;
      }

      try {
        const payResult = await (governedOperations?.pay ?? pay)({
          to: sub.provider_address,
          amount,
          asset,
          network,
          memo: `Subscription billing: ${sub.plan_name} (${sub.billing_interval})`,
          referenceType: 'subscription',
          referenceId: sub.id,
          idempotencyKey: `sub-${sub.id}-${nowIso}`,
          eventContext: { subscriptionId: sub.id },
        });

        const exact = addSubscriptionBillingExact(sub);
        const newBillingCount = (sub.billing_count || 0) + 1;
        const nextBilling = computeNextBillingDate(now, sub.billing_interval);

        await store.updateSubscription(sub.id, {
          total_billed: exact.total_billed,
          total_billed_decimal: exact.total_billed_decimal,
          billing_count: newBillingCount,
          last_payment_id: payResult.payment.id,
          current_period_start: nowIso,
          current_period_end: nextBilling,
          next_billing_date: nextBilling,
          past_due_since: null,
        });

        billed++;
        totalBilledDecimal = addDecimals(totalBilledDecimal, amount);
      } catch (err) {
        failed++;
        await markPastDue(sub, err.message);
      }
    }

    for (const trial of expiredTrials) {
      processed++;
      try {
        const nextBilling = computeNextBillingDate(now, trial.billing_interval);
        await store.updateSubscription(trial.id, {
          status: 'active',
          current_period_start: nowIso,
          current_period_end: nextBilling,
          next_billing_date: nextBilling,
        });
        trialsActivated++;
      } catch {
        failed++;
      }
    }

    const totalBilled = Number(totalBilledDecimal);

    if (billed > 0) {
      emitter.emit('subscription:billed', {
        count: billed,
        total: totalBilled,
        totalDecimal: totalBilledDecimal,
      });
    }

    return {
      processed,
      succeeded: billed + trialsActivated,
      failed,
      cancelled,
      billed,
      billingCount: billed,
      totalBilled,
      totalBilledDecimal,
      trialsActivated,
    };
  }

  // ── Split Payments ──

  async function createSplitDeal(params) {
    const {
      totalAmount,
      recipients,
      asset,
      network,
      splitType = 'percentage',
      platformFeePercent,
      platformFeeAddress,
      memo,
    } = params;
    const budgetCheck = budgetTracker.evaluateBudget(totalAmount, { asset, network });
    if (!budgetCheck.allowed) {
      budgetTracker.emitBudgetExceeded(budgetCheck, {
        operation: 'split:create',
        recipientCount: Array.isArray(recipients) ? recipients.length : 0,
      });
      throw new Error(
        `Cannot afford split amount ${totalAmount} (${budgetCheck.type} budget exceeded)`,
      );
    }
    const result = await getSplitsSvc().createSplitPayment({
      senderAddress: walletAddress,
      totalAmount,
      asset: asset || settlementCoordinator.getRuntimeDefaultAsset(),
      network: network || settlementCoordinator.getRuntimeDefaultNetwork(),
      splitType,
      platformFeePercent: platformFeePercent || 0,
      platformFeeAddress: platformFeeAddress || null,
      recipients,
      memo: memo || '',
    });
    emitter.emit('split:created', { splitPayment: result.splitPayment });
    return result;
  }

  async function executeSplitDeal(splitId) {
    const split = await getSplitsSvc().getSplitPayment(splitId);
    if (!split) {
      throw new Error('Split payment not found');
    }
    const budgetCheck = budgetTracker.evaluateBudget(split.totalAmountDecimal, {
      asset: split.asset,
      network: split.network,
    });
    if (!budgetCheck.allowed) {
      budgetTracker.emitBudgetExceeded(budgetCheck, {
        operation: 'split:execute',
        referenceType: 'split',
        referenceId: splitId,
        splitId,
      });
      throw new Error(
        `Cannot afford split amount ${split.totalAmountDecimal} (${budgetCheck.type} budget exceeded)`,
      );
    }

    const result = await getSplitsSvc().executeSplitPayment(
      splitId,
      async (to, amount, asset, network, splitMemo, { idempotencyKey }) => {
        const payResult = await (governedOperations?.pay ?? pay)({
          to,
          amount,
          asset,
          network,
          memo: splitMemo,
          idempotencyKey,
          referenceType: 'split',
          referenceId: splitId,
          eventContext: {
            splitPaymentId: splitId,
            recipientAddress: to,
          },
        });

        return payResult.payment;
      },
    );
    emitter.emit('split:executed', { splitId, result });
    return result;
  }

  return {
    createEscrowDeal,
    rateCounterparty,
    getReputation,
    subscribeTo,
    pauseSubscription,
    resumeSubscription,
    cancelSubscription,
    processSubscriptionBilling,
    createSplitDeal,
    executeSplitDeal,
  };
}
