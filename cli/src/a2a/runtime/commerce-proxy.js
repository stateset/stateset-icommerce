/**
 * Commerce Proxy Helper — builds a commerce-compatible proxy from an A2AStore instance.
 */

import { adaptCommerceApis } from '../../commerce.js';

/**
 * Build a commerce proxy object from an A2AStore instance.
 * This is the same shape that mcp-server.js builds internally.
 *
 * @param {import('../store.js').A2AStore} a2aStore
 * @returns {Object} Commerce-compatible proxy
 */
export function makeCommerceProxy(a2aStore) {
  return adaptCommerceApis({
    a2a: () => ({
      // Payments
      createPayment: (p) => a2aStore.createPayment(p),
      claimPayment: (id) => a2aStore.claimPayment(id),
      getPaymentExecutionContext: (id) => a2aStore.getPaymentExecutionContext(id),
      getPaymentBudgetStatus: () => a2aStore.getPaymentBudgetStatus(),
      getPaymentByIdempotencyKey: (key) => a2aStore.getPaymentByIdempotencyKey(key),
      getPayment: (id) => a2aStore.getPayment(id),
      updatePayment: (id, u) => a2aStore.updatePayment(id, u),
      listPayments: (f) => a2aStore.listPayments(f),
      sumPayments: (f) => a2aStore.sumPayments(f),
      summarizePayments: (f) => a2aStore.summarizePayments(f),
      // Payment Requests
      createPaymentRequest: (r) => a2aStore.createPaymentRequest(r),
      getPaymentRequest: (id) => a2aStore.getPaymentRequest(id),
      updatePaymentRequest: (id, u) => a2aStore.updatePaymentRequest(id, u),
      listPaymentRequests: (f) => a2aStore.listPaymentRequests(f),
      // Quotes
      createQuote: (q) => a2aStore.createQuote(q),
      getQuote: (id) => a2aStore.getQuote(id),
      updateQuote: (id, u) => a2aStore.updateQuote(id, u),
      listQuotes: (f) => a2aStore.listQuotes(f),
      // Escrow
      createEscrow: (e) => a2aStore.createEscrow(e),
      getEscrow: (id) => a2aStore.getEscrow(id),
      updateEscrow: (id, u) => a2aStore.updateEscrow(id, u),
      listEscrows: (f) => a2aStore.listEscrows(f),
      // Feedback / Reputation
      createFeedback: (f) => a2aStore.createFeedback(f),
      getFeedback: (id) => a2aStore.getFeedback(id),
      updateFeedback: (id, u) => a2aStore.updateFeedback(id, u),
      listFeedback: (f) => a2aStore.listFeedback(f),
      getReputationScore: (addr) => a2aStore.getReputationScore(addr),
      upsertReputationScore: (s) => a2aStore.upsertReputationScore(s),
      // Services
      createService: (s) => a2aStore.createService(s),
      getService: (id) => a2aStore.getService(id),
      updateService: (id, u) => a2aStore.updateService(id, u),
      listServices: (f) => a2aStore.listServices(f),
      // Disputes
      createDispute: (d) => a2aStore.createDispute(d),
      getDispute: (id) => a2aStore.getDispute(id),
      updateDispute: (id, u) => a2aStore.updateDispute(id, u),
      listDisputes: (f) => a2aStore.listDisputes(f),
      createEvidence: (e) => a2aStore.createEvidence(e),
      getEvidence: (id) => a2aStore.getEvidence(id),
      listEvidenceByDispute: (id) => a2aStore.listEvidenceByDispute(id),
      // Subscriptions
      createSubscription: (s) => a2aStore.createSubscription(s),
      getSubscription: (id) => a2aStore.getSubscription(id),
      updateSubscription: (id, u) => a2aStore.updateSubscription(id, u),
      listSubscriptions: (f) => a2aStore.listSubscriptions(f),
      getDueSubscriptions: (now) => a2aStore.getDueSubscriptions(now),
      getExpiredTrials: (now) => a2aStore.getExpiredTrials(now),
      // Splits
      createSplitPayment: (s) => a2aStore.createSplitPayment(s),
      createSplitPaymentWithRecipients: (s, r) => a2aStore.createSplitPaymentWithRecipients(s, r),
      getSplitPayment: (id) => a2aStore.getSplitPayment(id),
      claimSplitPayment: (id) => a2aStore.claimSplitPayment(id),
      reconcileSplitPayment: (id) => a2aStore.reconcileSplitPayment(id),
      updateSplitPayment: (id, u) => a2aStore.updateSplitPayment(id, u),
      listSplitPayments: (f) => a2aStore.listSplitPayments(f),
      createSplitRecipient: (r) => a2aStore.createSplitRecipient(r),
      getSplitRecipient: (id) => a2aStore.getSplitRecipient(id),
      updateSplitRecipient: (id, u) => a2aStore.updateSplitRecipient(id, u),
      listSplitRecipients: (f) => a2aStore.listSplitRecipients(f),
      // Notifications
      createNotificationLog: (n) => a2aStore.createNotificationLog(n),
      getNotificationLog: (id) => a2aStore.getNotificationLog(id),
      updateNotificationLog: (id, u) => a2aStore.updateNotificationLog(id, u),
      listNotificationLog: (f) => a2aStore.listNotificationLog(f),
      getPendingNotifications: (max, lim) => a2aStore.getPendingNotifications(max, lim),
      upsertWebhookConfig: (c) => a2aStore.upsertWebhookConfig(c),
      getWebhookConfig: (addr) => a2aStore.getWebhookConfig(addr),
      listWebhookConfigs: (f) => a2aStore.listWebhookConfigs(f),
      // Events
      createEventSubscription: (s) => a2aStore.createEventSubscription(s),
      getEventSubscription: (id) => a2aStore.getEventSubscription(id),
      updateEventSubscription: (id, u) => a2aStore.updateEventSubscription(id, u),
      listEventSubscriptions: (f) => a2aStore.listEventSubscriptions(f),
      createEventLog: (e) => a2aStore.createEventLog(e),
      getEventLog: (id) => a2aStore.getEventLog(id),
      listEventLog: (f) => a2aStore.listEventLog(f),
      // RFQs
      createRFQ: (r) => a2aStore.createRFQ(r),
      getRFQ: (id) => a2aStore.getRFQ(id),
      updateRFQ: (id, u) => a2aStore.updateRFQ(id, u),
      listRFQs: (f) => a2aStore.listRFQs(f),
      createRFQResponse: (r) => a2aStore.createRFQResponse(r),
      getRFQResponse: (id) => a2aStore.getRFQResponse(id),
      updateRFQResponse: (id, u) => a2aStore.updateRFQResponse(id, u),
      listRFQResponses: (f) => a2aStore.listRFQResponses(f),
      // SLAs
      createSLADefinition: (s) => a2aStore.createSLADefinition(s),
      getSLADefinition: (id) => a2aStore.getSLADefinition(id),
      updateSLADefinition: (id, u) => a2aStore.updateSLADefinition(id, u),
      listSLADefinitions: (f) => a2aStore.listSLADefinitions(f),
      createSLAViolation: (v) => a2aStore.createSLAViolation(v),
      getSLAViolation: (id) => a2aStore.getSLAViolation(id),
      updateSLAViolation: (id, u) => a2aStore.updateSLAViolation(id, u),
      listSLAViolations: (f) => a2aStore.listSLAViolations(f),
      // Workflows
      createWorkflow: (w) => a2aStore.createWorkflow(w),
      getWorkflow: (id) => a2aStore.getWorkflow(id),
      updateWorkflow: (id, u) => a2aStore.updateWorkflow(id, u),
      listWorkflows: (f) => a2aStore.listWorkflows(f),
      createWorkflowStep: (s) => a2aStore.createWorkflowStep(s),
      getWorkflowStep: (id) => a2aStore.getWorkflowStep(id),
      updateWorkflowStep: (id, u) => a2aStore.updateWorkflowStep(id, u),
      listWorkflowSteps: (f) => a2aStore.listWorkflowSteps(f),
    }),
    // x402 — agent card methods proxied from A2AStore
    x402: () => ({
      getAgent: (id) => a2aStore.getAgent?.(id) ?? null,
      getAgentByWallet: (addr) => a2aStore.getAgentByWallet?.(addr) ?? null,
      registerAgent: (card) => a2aStore.registerAgent?.(card) ?? null,
      listAgents: (f) => a2aStore.listAgents?.(f) ?? [],
      discoverAgents: (...args) => a2aStore.discoverAgents?.(...args) ?? [],
      verifyAgent: (id) => a2aStore.verifyAgent?.(id) ?? null,
      updateAgent: (id, u) => a2aStore.updateAgent?.(id, u) ?? null,
    }),
  });
}
