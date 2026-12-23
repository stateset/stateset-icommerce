/**
 * Multi-chain settlement service registry, finality tracker sync, and durable payment settlement.
 */

import {
  DEFAULT_ASSET,
  DEFAULT_NETWORK,
  fromSmallestUnitExact,
  getAssetDecimals,
  getDefaultAssetForNetwork,
} from '../assets.js';
import { verifySettlementBinding } from '../payment-money.js';

export function parseMetadata(value) {
  if (!value) return null;
  if (typeof value === 'object') return value;
  if (typeof value !== 'string') return null;
  try {
    const parsed = JSON.parse(value);
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}

export function parsePaymentAddresses(value) {
  const parsed = parseMetadata(value);
  if (!parsed || Array.isArray(parsed)) return null;
  return parsed;
}

export function createSettlementCoordinator({
  initialSettlement = null,
  supportedNetworks,
  supportedAssets,
  walletAddress,
  commerce,
  emitter,
}) {
  let settlement = null;
  const settlementServices = new Map();
  const configuredSupportedNetworks =
    Array.isArray(supportedNetworks) && supportedNetworks.length > 0 ? supportedNetworks : null;
  const configuredSupportedAssets =
    Array.isArray(supportedAssets) && supportedAssets.length > 0 ? supportedAssets : null;

  function registerSettlementService(nextSettlement, options = {}) {
    if (!nextSettlement || !nextSettlement.chainId) {
      return null;
    }
    settlementServices.set(nextSettlement.chainId, nextSettlement);
    if (options.makeDefault !== false) {
      settlement = nextSettlement;
    }
    return nextSettlement;
  }

  function clearSettlementServices() {
    settlement = null;
    settlementServices.clear();
  }

  function getSettlementService(chainId = null) {
    if (chainId) {
      return settlementServices.get(chainId) || null;
    }
    return settlement;
  }

  function getSettlementChains() {
    return [...settlementServices.keys()];
  }

  if (initialSettlement) {
    registerSettlementService(initialSettlement);
  }

  function getRuntimeDefaultNetwork() {
    return settlement?.chainId || DEFAULT_NETWORK;
  }

  function getRuntimeDefaultAsset() {
    return getDefaultAssetForNetwork(getRuntimeDefaultNetwork()) || DEFAULT_ASSET;
  }

  function getRuntimeSupportedNetworks() {
    if (configuredSupportedNetworks) {
      return configuredSupportedNetworks;
    }
    const settlementChains = getSettlementChains();
    return settlementChains.length > 0 ? settlementChains : [getRuntimeDefaultNetwork()];
  }

  function getRuntimeSupportedAssets() {
    if (configuredSupportedAssets) {
      return configuredSupportedAssets;
    }
    const settlementChains = getSettlementChains();
    if (settlementChains.length === 0) {
      return [getRuntimeDefaultAsset()];
    }
    return [...new Set(settlementChains.map((chainId) => getDefaultAssetForNetwork(chainId)))];
  }

  function normalizeAcceptedNetworks(value, fallback = getRuntimeDefaultNetwork()) {
    if (Array.isArray(value) && value.length > 0) {
      return value;
    }
    if (typeof value === 'string' && value.length > 0) {
      try {
        const parsed = JSON.parse(value);
        if (Array.isArray(parsed) && parsed.length > 0) {
          return parsed;
        }
      } catch (_err) {
        void _err;
      }
      return [value];
    }
    return [fallback];
  }

  async function getOwnReceiveAddress(network = getRuntimeDefaultNetwork()) {
    const settlementService = getSettlementService(network);
    if (settlementService) {
      try {
        const address = await settlementService.getAddress();
        if (address) return address;
      } catch {
        // Fall back to the identity wallet when settlement address derivation
        // is unavailable.
      }
    }
    return walletAddress;
  }

  function getFinalityTracker() {
    return commerce?._finalityTracker || null;
  }

  function getTrackedFinality(intentId) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId) return null;
    try {
      return tracker.getSettlementStatus(intentId);
    } catch {
      return null;
    }
  }

  function syncTrackedSettlement({
    intentId,
    txHash,
    chainId,
    blockNumber = 0,
    confirmations = 0,
  }) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId || !txHash || !chainId) {
      return null;
    }

    if (!getTrackedFinality(intentId)) {
      try {
        tracker.trackSettlement(intentId, txHash, chainId, blockNumber || 0);
      } catch {
        // Ignore duplicate/invalid tracking attempts and continue.
      }
    }

    const safeConfirmations = Math.max(0, Number(confirmations || 0));
    const latestBlock =
      blockNumber && safeConfirmations > 0 ? blockNumber + safeConfirmations - 1 : blockNumber || 0;

    try {
      tracker.updateConfirmations(intentId, safeConfirmations, latestBlock);
    } catch {
      // Best-effort only.
    }

    return getTrackedFinality(intentId);
  }

  function markTrackedSettlementFailed(intentId, reason) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId) {
      return null;
    }

    if (!getTrackedFinality(intentId)) {
      return null;
    }

    try {
      return tracker.markFailed(intentId, reason);
    } catch {
      return getTrackedFinality(intentId);
    }
  }

  function formatStoredPayment(payment) {
    if (!payment) return null;
    const decimals = getAssetDecimals(payment.asset);
    const metadata = parseMetadata(payment.metadata);
    return {
      id: payment.id,
      status: payment.status,
      from: payment.sender_address,
      to: payment.recipient_address,
      amount:
        payment.amount_decimal !== null && payment.amount_decimal !== undefined
          ? String(payment.amount_decimal)
          : fromSmallestUnitExact(payment.amount, decimals),
      amountSmallest: String(payment.amount),
      assetDecimals: payment.asset_decimals ?? decimals,
      moneyStatus: payment.money_status || 'legacy',
      reconciliationRequired:
        payment.money_status === 'reconciliation_required' ||
        ['processing', 'unknown'].includes(payment.status),
      intentId: payment.intent_id || null,
      settlementError: metadata?.settlement_error || metadata?.error || null,
      statusLookupError: metadata?.status_lookup_error || null,
      asset: payment.asset,
      network: payment.network,
      memo: payment.memo,
      txHash: payment.tx_hash,
      blockNumber: payment.block_number ?? null,
      explorerUrl: metadata?.explorer_url || null,
      confirmations:
        metadata?.confirmations !== undefined && metadata?.confirmations !== null
          ? Number(metadata.confirmations)
          : null,
      chainId: metadata?.chain_id || payment.network || null,
      simulated: metadata?.simulated ?? null,
      createdAt: payment.created_at,
      completedAt: payment.completed_at,
    };
  }

  async function resolveCounterpartyPaymentAddress(params) {
    const {
      agentId: counterpartyAgentId,
      identityAddress,
      network,
      metadata,
      metadataKey,
    } = params;
    const metadataRecord = parseMetadata(metadata);
    const fallbackAddress = metadataRecord?.[metadataKey] || identityAddress;

    let agent = null;
    if (counterpartyAgentId) {
      agent = await commerce.x402().getAgent(counterpartyAgentId);
    } else if (identityAddress) {
      agent = await commerce.x402().getAgentByWallet(identityAddress);
    }

    if (!agent) {
      return fallbackAddress;
    }

    const paymentAddresses = parsePaymentAddresses(agent?.payment_addresses);
    return paymentAddresses?.[network] || fallbackAddress;
  }

  async function ensureSettlementFunds(settlementService, amount, eventContext = {}) {
    if (!settlementService) {
      return null;
    }

    try {
      const fundCheck = await settlementService.hasSufficientFunds(amount, eventContext.asset);
      if (!fundCheck.sufficient) {
        emitter.emit('settlement:insufficient_funds', {
          ...eventContext,
          required: amount,
          available: fundCheck.balance,
          symbol: fundCheck.symbol,
          chainId: settlementService.chainId,
        });
        throw new Error(
          `Insufficient on-chain funds: need ${amount}, have ${fundCheck.balance} ${fundCheck.symbol}`,
        );
      }
      return fundCheck;
    } catch (prefErr) {
      if (!prefErr.message?.startsWith('Insufficient on-chain funds:')) {
        emitter.emit('settlement:failed', {
          ...eventContext,
          phase: 'preflight',
          error: prefErr.message,
        });
      }
      throw prefErr;
    }
  }

  async function settleRecordedPayment(params) {
    const {
      payment,
      amount: requestedAmount,
      asset,
      settlementService,
      memo,
      counterpartyAgentId,
      identityAddress,
      metadata,
      metadataKey,
      eventContext = {},
    } = params;

    if (!payment || !settlementService) {
      return { success: true, settled: false };
    }
    const amount =
      payment.amount_decimal !== null && payment.amount_decimal !== undefined
        ? String(payment.amount_decimal)
        : String(requestedAmount);

    if (typeof commerce.a2a().claimPayment !== 'function') {
      throw new Error('Payment store must support durable payment claims');
    }
    if (!(await commerce.a2a().claimPayment(payment.id))) {
      throw new Error('Payment is already claimed; reconcile its existing attempt');
    }

    let settlementStarted = false;
    let settlementEvidence = null;
    let committedSettlement = null;
    try {
      const authority = await commerce.a2a().getPaymentExecutionContext?.(payment.id);
      if (authority) {
        if (typeof settlementService.getAssetIdentity !== 'function') {
          throw new Error('Settlement adapter must verify its asset identity');
        }
        verifySettlementBinding(
          authority.binding,
          await settlementService.getAssetIdentity(payment.asset),
          settlementService.chainId,
        );
      }
      const payoutAddress =
        (await resolveCounterpartyPaymentAddress({
          agentId: counterpartyAgentId,
          identityAddress,
          network: settlementService.chainId,
          metadata,
          metadataKey,
        })) ||
        payment.recipient_address ||
        identityAddress;

      if (authority && payoutAddress !== payment.recipient_address) {
        throw new Error('Settlement recipient changed after authorization');
      }

      emitter.emit('settlement:pending', {
        ...eventContext,
        paymentId: payment.id,
        amount,
        toAddress: payoutAddress,
        chainId: settlementService.chainId,
      });

      settlementStarted = true;
      const sResult = await settlementService.settle({
        toAddress: payoutAddress,
        amount,
        asset: asset || payment.asset || getDefaultAssetForNetwork(settlementService.chainId),
        memo: memo || null,
        paymentId: payment.id,
        assetBinding: authority?.binding,
      });
      settlementEvidence = sResult;

      if (sResult?.success !== true || (!sResult.simulated && !sResult.txHash)) {
        throw new Error(
          sResult?.error || 'Settlement did not provide confirmed transaction evidence',
        );
      }

      await commerce.a2a().updatePayment(payment.id, {
        status: 'completed',
        tx_hash: sResult.txHash || null,
        block_number: sResult.blockNumber || null,
        completed_at: new Date().toISOString(),
        metadata: JSON.stringify({
          explorer_url: sResult.explorerUrl,
          confirmations: sResult.confirmations,
          chain_id: settlementService.chainId,
          simulated: sResult.simulated || false,
          asset_evidence: sResult.assetEvidence || null,
        }),
      });
      committedSettlement = sResult;

      if (!sResult.simulated && sResult.txHash) {
        syncTrackedSettlement({
          intentId: payment.id,
          txHash: sResult.txHash,
          chainId: settlementService.chainId,
          blockNumber: sResult.blockNumber || 0,
          confirmations: sResult.confirmations || 0,
        });
      }

      emitter.emit('settlement:confirmed', {
        ...eventContext,
        paymentId: payment.id,
        txHash: sResult.txHash,
        blockNumber: sResult.blockNumber,
        explorerUrl: sResult.explorerUrl,
        confirmations: sResult.confirmations,
        simulated: sResult.simulated || false,
      });

      return { success: true, settled: true, settlement: sResult };
    } catch (settleErr) {
      if (committedSettlement) {
        return {
          success: true,
          settled: true,
          settlement: committedSettlement,
          notificationError: settleErr.message,
        };
      }
      await commerce.a2a().updatePayment(payment.id, {
        status: settlementStarted ? 'unknown' : 'failed',
        ...(settlementEvidence?.txHash ? { tx_hash: settlementEvidence.txHash } : {}),
        metadata: JSON.stringify({
          settlement_error: settleErr.message,
          ...(settlementEvidence
            ? {
                settlement_evidence: {
                  txHash: settlementEvidence.txHash || null,
                  blockNumber:
                    settlementEvidence.blockNumber === null ||
                    settlementEvidence.blockNumber === undefined
                      ? null
                      : String(settlementEvidence.blockNumber),
                  simulated: settlementEvidence.simulated === true,
                },
              }
            : {}),
        }),
      });
      if (!settlementStarted) markTrackedSettlementFailed(payment.id, settleErr.message);

      emitter.emit('settlement:failed', {
        ...eventContext,
        paymentId: payment.id,
        error: settleErr.message,
      });
      throw settleErr;
    }
  }

  return {
    get defaultSettlement() {
      return settlement;
    },
    get settlementServices() {
      return settlementServices;
    },
    registerSettlementService,
    clearSettlementServices,
    getSettlementService,
    getSettlementChains,
    getRuntimeDefaultNetwork,
    getRuntimeDefaultAsset,
    getRuntimeSupportedNetworks,
    getRuntimeSupportedAssets,
    normalizeAcceptedNetworks,
    getOwnReceiveAddress,
    formatStoredPayment,
    ensureSettlementFunds,
    settleRecordedPayment,
  };
}
