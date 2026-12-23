/**
 * Agent Runtime — Autonomous AI Agent Lifecycle Manager
 *
 * Wraps an A2A service with budget enforcement, pluggable negotiation
 * strategies, service registration/discovery, and an event-driven
 * service loop for processing incoming quotes and payment requests.
 */

import { randomUUID } from 'node:crypto';
import { EventEmitter } from 'node:events';
import { createA2AService } from './index.js';
import { createAlwaysAcceptStrategy } from './strategies.js';
import { createReputationService } from './reputation.js';
import { createA2ASubscriptionService } from './subscriptions.js';
import { createSplitPaymentService } from './splits.js';
import { createMarketplaceService } from './marketplace.js';
import { createSLAService } from './sla.js';
import { createWorkflowService } from './workflows.js';
import { adaptCommerceApis } from '../commerce.js';

import { makeCommerceProxy } from './runtime/commerce-proxy.js';
import { createBudgetTracker } from './runtime/budget-tracker.js';
import { createSettlementCoordinator } from './runtime/settlement-coordinator.js';
import { createAgentCardManager } from './runtime/agent-card.js';
import { createPaymentExecutor } from './runtime/payment-executor.js';
import { createDealServices } from './runtime/deal-services.js';
import { createServiceLoop } from './runtime/service-loop.js';

export { makeCommerceProxy };

/**
 * Create an autonomous agent runtime.
 *
 * @param {Object} params
 * @returns {Object} Agent runtime instance
 */
export function createAgentRuntime(params) {
  const {
    name,
    walletAddress,
    signingKey,
    agentId = randomUUID(),
    commerce: initialCommerce,
    budget: budgetConfig = {},
    strategy: initialStrategy,
    pollIntervalMs = 5000,
    logger = console.debug,
    autoRegisterCard = false,
    agentDescription = '',
    agentSkills = ['buy', 'sell', 'quote'],
    supportedNetworks,
    supportedAssets,
    settlement: initialSettlement = null,
    governedOperations,
    circuitBreaker: circuitBreakerSvc = null,
  } = params;

  if (!walletAddress) throw new Error('walletAddress is required');
  if (!initialCommerce) throw new Error('commerce is required');
  const commerce = adaptCommerceApis(initialCommerce, ['a2a', 'x402']);

  const emitter = new EventEmitter();

  const settlementCoordinator = createSettlementCoordinator({
    initialSettlement,
    supportedNetworks,
    supportedAssets,
    walletAddress,
    commerce,
    emitter,
  });

  const localA2a = createA2AService(commerce, {
    agentId,
    walletAddress,
    signingKey: signingKey || { privateKey: '', publicKey: '' },
    defaultAsset: settlementCoordinator.getRuntimeDefaultAsset(),
    defaultNetwork: settlementCoordinator.getRuntimeDefaultNetwork(),
    receiveAddressForNetwork: (network) => settlementCoordinator.getOwnReceiveAddress(network),
  });

  const a2a = governedOperations ? { ...localA2a, ...governedOperations } : localA2a;

  const budgetTracker = createBudgetTracker({
    budgetConfig,
    getRuntimeDefaultAsset: settlementCoordinator.getRuntimeDefaultAsset,
    getRuntimeDefaultNetwork: settlementCoordinator.getRuntimeDefaultNetwork,
    commerce,
    emitter,
  });

  let strategy = initialStrategy || createAlwaysAcceptStrategy();
  const registeredServiceIds = new Set();

  function registerService(config) {
    const service = commerce.a2a().createService({
      id: config.id || randomUUID(),
      agent_address: walletAddress,
      name: config.name,
      description: config.description || '',
      category: config.category || 'other',
      pricing_model: config.pricingModel || 'quote',
      pricing_details: config.pricingDetails ? JSON.stringify(config.pricingDetails) : null,
      active: 1,
      input_schema: config.inputSchema ? JSON.stringify(config.inputSchema) : null,
      output_schema: config.outputSchema ? JSON.stringify(config.outputSchema) : null,
      endpoint_url: config.endpointUrl || null,
      avg_response_time: config.avgResponseTime || null,
      success_rate: config.successRate || null,
      transaction_count: 0,
      metadata: config.metadata ? JSON.stringify(config.metadata) : null,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    });
    registeredServiceIds.add(service.id);
    emitter.emit('service:registered', { service });
    return service;
  }

  function listMyServices() {
    return commerce.a2a().listServices({ agent_address: walletAddress });
  }

  function discoverServices(filter = {}) {
    return commerce.a2a().listServices({ ...filter, active: 1 });
  }

  const ctx = () => ({
    runtime: { canAfford: budgetTracker.canAfford, getBudget: budgetTracker.getBudget },
    budget: budgetTracker.getBudget(),
  });

  function evaluateQuote(quote) {
    return strategy.evaluateReceivedQuote(quote, ctx());
  }

  function evaluatePaymentRequest(request) {
    return strategy.evaluatePaymentRequest(request, ctx());
  }

  const paymentExecutor = createPaymentExecutor({
    walletAddress,
    commerce,
    a2a,
    budgetTracker,
    settlementCoordinator,
    emitter,
    governedOperations,
  });

  // Lazy-initialized advanced services
  let reputationSvc = null;
  let subscriptionSvc = null;
  let splitsSvc = null;
  let marketplaceSvc = null;
  let slaSvc = null;
  let workflowSvc = null;

  const getReputationSvc = () => {
    if (!reputationSvc) reputationSvc = createReputationService(commerce.a2a());
    return reputationSvc;
  };
  const getSubscriptionSvc = () => {
    if (!subscriptionSvc) subscriptionSvc = createA2ASubscriptionService(commerce.a2a());
    return subscriptionSvc;
  };
  const getSplitsSvc = () => {
    if (!splitsSvc) splitsSvc = createSplitPaymentService(commerce.a2a());
    return splitsSvc;
  };
  const getMarketplaceSvc = () => {
    if (!marketplaceSvc) {
      marketplaceSvc = createMarketplaceService(commerce.a2a(), paymentExecutor.settlementAwareA2A);
    }
    return marketplaceSvc;
  };
  const getSLASvc = () => {
    if (!slaSvc) slaSvc = createSLAService(commerce.a2a());
    return slaSvc;
  };
  const getWorkflowSvc = () => {
    if (!workflowSvc) {
      workflowSvc = createWorkflowService(commerce.a2a(), paymentExecutor.settlementAwareA2A);
    }
    return workflowSvc;
  };

  const dealServices = createDealServices({
    walletAddress,
    commerce,
    a2a,
    pay: paymentExecutor.pay,
    governedOperations,
    budgetTracker,
    settlementCoordinator,
    emitter,
    getReputationSvc,
    getSubscriptionSvc,
    getSplitsSvc,
  });

  const agentCardManager = createAgentCardManager({
    agentId,
    name,
    walletAddress,
    signingKey,
    agentSkills,
    agentDescription,
    commerce,
    emitter,
    settlementCoordinator,
  });

  if (autoRegisterCard) {
    try {
      agentCardManager.ensureAgentCard();
      if (settlementCoordinator.defaultSettlement) {
        Promise.resolve(agentCardManager.syncAgentCard()).catch((err) => {
          logger(`[${name}] Agent card sync failed: ${err.message}`);
        });
      }
    } catch (err) {
      logger(`[${name}] Auto-register card failed: ${err.message}`);
    }
  }

  const serviceLoop = createServiceLoop({
    name,
    walletAddress,
    pollIntervalMs,
    autoRegisterCard,
    logger,
    commerce,
    a2a,
    settlementAwareA2A: paymentExecutor.settlementAwareA2A,
    governedOperations,
    circuitBreakerSvc,
    budgetTracker,
    settlementCoordinator,
    agentCardManager,
    getStrategy: () => strategy,
    ctx,
    emitter,
    registeredServiceIds,
    rateCounterparty: dealServices.rateCounterparty,
    processSubscriptionBilling: dealServices.processSubscriptionBilling,
    getSLASvc,
    getMarketplaceSvc,
  });

  return {
    // Identity
    name,
    agentId,
    walletAddress,

    // Underlying A2A service
    a2a: paymentExecutor.settlementAwareA2A,

    // Budget
    canAfford: budgetTracker.canAfford,
    recordSpend: budgetTracker.recordSpend,
    getBudget: budgetTracker.getBudget,

    // Strategy
    setStrategy(s) {
      strategy = s;
    },
    getStrategy() {
      return strategy;
    },
    evaluateQuote,
    evaluatePaymentRequest,
    requestQuote: paymentExecutor.requestQuote,
    requestPayment: paymentExecutor.requestPayment,
    pay: paymentExecutor.pay,
    payRequest: paymentExecutor.payRequest,
    acceptQuote: paymentExecutor.acceptQuote,
    getPayment: paymentExecutor.getPayment,
    refreshPayment: paymentExecutor.refreshPayment,

    // Services
    registerService,
    listMyServices,
    discoverServices,

    // Escrow, Reputation, Subscriptions, Splits
    createEscrowDeal: dealServices.createEscrowDeal,
    rateCounterparty: dealServices.rateCounterparty,
    getReputation: dealServices.getReputation,
    subscribeTo: dealServices.subscribeTo,
    pauseSubscription: dealServices.pauseSubscription,
    resumeSubscription: dealServices.resumeSubscription,
    cancelSubscription: dealServices.cancelSubscription,
    processSubscriptionBilling: dealServices.processSubscriptionBilling,
    createSplitDeal: dealServices.createSplitDeal,
    executeSplitDeal: dealServices.executeSplitDeal,

    // Settlement
    get settlement() {
      return settlementCoordinator.defaultSettlement;
    },
    set settlement(nextSettlement) {
      if (!nextSettlement) {
        settlementCoordinator.clearSettlementServices();
        return;
      }
      settlementCoordinator.registerSettlementService(nextSettlement);
    },
    setSettlement(nextSettlement) {
      if (!nextSettlement) {
        settlementCoordinator.clearSettlementServices();
        return null;
      }
      return settlementCoordinator.registerSettlementService(nextSettlement);
    },
    getSettlement(chainId) {
      return settlementCoordinator.getSettlementService(chainId);
    },
    listSettlementChains() {
      return settlementCoordinator.getSettlementChains();
    },
    getDefaultPaymentConfig() {
      return {
        asset: settlementCoordinator.getRuntimeDefaultAsset(),
        network: settlementCoordinator.getRuntimeDefaultNetwork(),
      };
    },
    async getOnChainBalance(chainId) {
      const settlementService = settlementCoordinator.getSettlementService(chainId);
      if (!settlementService) return null;
      return settlementService.getBalance();
    },
    async getChainWalletAddress(chainId) {
      const settlementService = settlementCoordinator.getSettlementService(chainId);
      if (!settlementService) return null;
      return settlementService.getAddress();
    },

    // Marketplace
    async broadcastRFQ(rfqParams) {
      const result = await getMarketplaceSvc().broadcastRFQ({
        ...rfqParams,
        buyerAddress: walletAddress,
        buyerAgentId: agentId,
      });
      emitter.emit('rfq:broadcast', {
        rfqId: result.rfq.id,
        sellersContacted: result.sellersContacted,
      });
      return result;
    },
    collectRFQResponses(rfqId) {
      return getMarketplaceSvc().collectRFQResponses(rfqId, { persist: false });
    },
    async awardRFQ(rfqId, winnerId) {
      getMarketplaceSvc().collectRFQResponses(rfqId);
      const result = await getMarketplaceSvc().awardRFQ(rfqId, winnerId);
      emitter.emit('rfq:awarded', {
        rfqId,
        winnerId: result.winnerId,
        winnerAddress: result.winnerAddress,
      });
      return result;
    },
    getMarketMetrics(serviceId) {
      return getMarketplaceSvc().getServiceMetrics(serviceId);
    },

    // SLA
    attachSLA(slaParams) {
      const result = getSLASvc().attachSLA(slaParams);
      emitter.emit('sla:attached', { slaId: result.sla.id, serviceId: slaParams.serviceId });
      return result;
    },
    checkSLACompliance(serviceId) {
      return getSLASvc().checkCompliance(serviceId);
    },

    // Workflows
    createWorkflow(wfParams) {
      return getWorkflowSvc().createWorkflow(wfParams);
    },
    async executeWorkflow(workflowId, context) {
      emitter.emit('workflow:started', { workflowId });
      const result = await getWorkflowSvc().executeWorkflow(workflowId, context);
      if (result.status === 'completed') {
        emitter.emit('workflow:completed', { workflowId, totalCost: result.totalCost });
      }
      return result;
    },
    getWorkflowStatus(workflowId) {
      return getWorkflowSvc().getWorkflowStatus(workflowId);
    },

    // Circuit Breaker
    getCircuitBreakerState() {
      return circuitBreakerSvc?.getState(name) ?? { state: 'closed', reason: null };
    },
    tripBreaker(reason) {
      if (circuitBreakerSvc) {
        circuitBreakerSvc.trip(name, reason);
        emitter.emit('circuit:tripped', { agentName: name, reason });
      }
    },
    emergencyHalt(reason) {
      if (circuitBreakerSvc) {
        circuitBreakerSvc.tripAll(reason);
        emitter.emit('circuit:kill_switch', { reason });
      }
    },

    // Agent Card
    ensureAgentCard: agentCardManager.ensureAgentCard,
    syncAgentCard: agentCardManager.syncAgentCard,
    checkCardActive: agentCardManager.checkCardActive,
    getAgentCard: agentCardManager.getAgentCard,

    // Service Loop
    start: serviceLoop.start,
    stop: serviceLoop.stop,
    isRunning: serviceLoop.isRunning,
    tick: serviceLoop.tick,

    // Events
    on: emitter.on.bind(emitter),
    off: emitter.off.bind(emitter),
    once: emitter.once.bind(emitter),
    emit: emitter.emit.bind(emitter),

    // Lifecycle
    destroy: serviceLoop.destroy,
  };
}
