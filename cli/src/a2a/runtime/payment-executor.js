/**
 * Settlement-aware payment, quote, and document payment execution helpers.
 */

import { getDefaultAssetForNetwork } from '../assets.js';
import { payDocument } from '../document-payments.js';

export function createPaymentExecutor({
  walletAddress,
  commerce,
  a2a,
  budgetTracker,
  settlementCoordinator,
  emitter,
  governedOperations,
}) {
  async function requestQuote(params) {
    const network = params.network || settlementCoordinator.getRuntimeDefaultNetwork();
    const asset =
      params.asset ||
      getDefaultAssetForNetwork(network) ||
      settlementCoordinator.getRuntimeDefaultAsset();
    return a2a.requestQuote({
      ...params,
      asset,
      network,
    });
  }

  async function requestPayment(params) {
    const network = params.network || settlementCoordinator.getRuntimeDefaultNetwork();
    const asset =
      params.asset ||
      getDefaultAssetForNetwork(network) ||
      settlementCoordinator.getRuntimeDefaultAsset();
    return a2a.requestPayment({
      ...params,
      asset,
      network,
    });
  }

  async function pay(params) {
    const {
      to,
      amount,
      asset: requestedAsset,
      network: requestedNetwork,
      memo,
      referenceType,
      referenceId,
      referenceFingerprint,
      idempotencyKey,
      eventContext = {},
    } = params;

    if (!to) {
      throw new Error('Recipient (to) is required');
    }
    if (amount === undefined || amount === null) {
      throw new Error('Amount is required');
    }
    if (amount <= 0) {
      throw new Error('Amount must be positive');
    }

    const network = String(requestedNetwork || settlementCoordinator.getRuntimeDefaultNetwork())
      .trim()
      .toLowerCase();
    const asset = String(
      requestedAsset ||
        getDefaultAssetForNetwork(network) ||
        settlementCoordinator.getRuntimeDefaultAsset(),
    )
      .trim()
      .toUpperCase();
    const settlementService = settlementCoordinator.getSettlementService(network);

    // Returning a durable prior attempt must not depend on the remaining
    // advisory budget or a live balance RPC.
    const existingPayment = idempotencyKey
      ? await commerce.a2a().getPaymentByIdempotencyKey?.(idempotencyKey)
      : null;
    if (existingPayment && existingPayment.status !== 'pending') {
      const replay = await a2a.pay({
        to,
        amount,
        asset,
        network,
        memo,
        referenceType,
        referenceId,
        referenceFingerprint,
        idempotencyKey,
      });
      if (!replay?.replayed) throw new Error('Expected the existing durable payment');
      if (replay.success === false || !replay.payment) {
        throw new Error(replay.error || 'Payment returned unsuccessful');
      }
      return { ...replay, viaRuntime: true };
    }

    const budgetCheck = budgetTracker.evaluateBudget(amount, { asset, network });
    if (!budgetCheck.allowed) {
      budgetTracker.emitBudgetExceeded(budgetCheck, {
        referenceType: referenceType || null,
        referenceId: referenceId || null,
        operation: referenceType || 'payment',
      });
      throw new Error(
        `Cannot afford payment amount ${amount} (${budgetCheck.type} budget exceeded)`,
      );
    }

    if (settlementCoordinator.settlementServices.size > 0 && !settlementService) {
      const errorMessage = `No settlement service configured for network ${network}`;
      emitter.emit('settlement:failed', {
        ...eventContext,
        phase: 'selection',
        error: errorMessage,
      });
      throw new Error(errorMessage);
    }

    if (settlementService) {
      await settlementCoordinator.ensureSettlementFunds(settlementService, amount, {
        ...eventContext,
        asset,
        referenceType: referenceType || null,
        referenceId: referenceId || null,
      });
    }

    const payResult = await a2a.pay({
      to,
      amount,
      asset,
      network,
      memo,
      referenceType,
      referenceId,
      referenceFingerprint,
      idempotencyKey,
    });

    if (!payResult || payResult.success === false || !payResult.payment) {
      throw new Error(payResult?.error || 'Payment returned unsuccessful');
    }

    if (payResult.replayed && payResult.payment.status !== 'pending') {
      return { ...payResult, viaRuntime: true };
    }

    let storedPayment = await commerce.a2a().getPayment(payResult.payment.id);
    let settlementResult = null;
    if (settlementService) {
      const objectRecipient =
        to && typeof to === 'object'
          ? to.wallet_address || to.walletAddress || to.address || null
          : null;
      settlementResult = await settlementCoordinator.settleRecordedPayment({
        payment: storedPayment || {
          id: payResult.payment.id,
          recipient_address: payResult.payment.to,
          asset,
          memo: memo || null,
        },
        amount,
        asset,
        settlementService,
        memo,
        counterpartyAgentId:
          storedPayment?.recipient_agent_id ||
          (typeof to === 'object' ? to.id || to.agentId || null : null),
        identityAddress:
          storedPayment?.recipient_address || payResult.payment.to || objectRecipient || null,
        eventContext: {
          ...eventContext,
          referenceType: referenceType || null,
          referenceId: referenceId || null,
        },
      });
      storedPayment = await commerce.a2a().getPayment(payResult.payment.id);
    }

    budgetTracker.recordSpend(amount, {
      type: referenceType || 'payment',
      paymentId: payResult.payment.id,
      referenceType: referenceType || null,
      referenceId: referenceId || null,
      network,
      asset,
    });

    return {
      ...payResult,
      payment: settlementCoordinator.formatStoredPayment(storedPayment) || payResult.payment,
      settlement: settlementResult?.settlement || null,
      viaRuntime: true,
    };
  }

  async function payRequest(requestId, options = {}) {
    return payDocument({
      commerce,
      walletAddress,
      pay,
      type: 'payment_request',
      id: requestId,
      options,
    });
  }

  async function acceptQuote(quoteId) {
    return payDocument({ commerce, walletAddress, pay, type: 'quote', id: quoteId });
  }

  async function getPayment(paymentId) {
    return a2a.getPayment(paymentId);
  }

  async function refreshPayment(paymentId) {
    return a2a.refreshPayment(paymentId);
  }

  const settlementAwareA2A = {
    ...a2a,
    requestQuote,
    requestPayment,
    pay,
    payRequest,
    acceptQuote,
    getPayment,
    refreshPayment,
    ...governedOperations,
  };

  return {
    requestQuote,
    requestPayment,
    pay,
    payRequest,
    acceptQuote,
    getPayment,
    refreshPayment,
    settlementAwareA2A,
  };
}
