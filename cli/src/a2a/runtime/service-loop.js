/**
 * Autonomous service loop for quote negotiation, fulfillment, escrow settlement,
 * subscription billing, SLA breach detection, and RFQ expiry.
 */

import { getDefaultAssetForNetwork } from '../assets.js';

const MAX_PROCESSED_QUOTE_IDS = 10_000;

export function createServiceLoop({
  name,
  walletAddress,
  pollIntervalMs,
  autoRegisterCard,
  logger,
  commerce,
  a2a,
  settlementAwareA2A,
  governedOperations,
  circuitBreakerSvc,
  budgetTracker,
  settlementCoordinator,
  agentCardManager,
  getStrategy,
  ctx,
  emitter,
  registeredServiceIds,
  rateCounterparty,
  processSubscriptionBilling,
  getSLASvc,
  getMarketplaceSvc,
}) {
  let loopTimer = null;
  let running = false;
  let tickInProgress = false;
  const processedQuoteIds = new Set();

  function markProcessedQuote(key) {
    if (processedQuoteIds.size >= MAX_PROCESSED_QUOTE_IDS) {
      const oldest = processedQuoteIds.values().next().value;
      if (oldest !== undefined) {
        processedQuoteIds.delete(oldest);
      }
    }
    processedQuoteIds.add(key);
  }

  async function tick() {
    if (tickInProgress) {
      emitter.emit('loop:tick', { processed: 0, skipped: true, reason: 'tick_in_progress' });
      return 0;
    }
    tickInProgress = true;
    let processed = 0;

    try {
      if (autoRegisterCard) {
        const cardStatus = agentCardManager.checkCardActive();
        if (!cardStatus.active) {
          emitter.emit('loop:tick', { processed: 0, skipped: true, reason: cardStatus.reason });
          return 0;
        }
      }

      try {
        const strategy = getStrategy();

        // 1. Seller: respond to incoming quote requests
        const pendingRequests = commerce.a2a().listQuotes({
          seller_address: walletAddress,
          status: 'requested',
        });

        for (const quote of pendingRequests) {
          if (processedQuoteIds.has(quote.id + ':requested')) continue;
          markProcessedQuote(quote.id + ':requested');

          try {
            emitter.emit('quote:received', { quote, role: 'seller' });
            const pricing = strategy.evaluateIncomingQuote(quote, ctx());
            await a2a.provideQuote(quote.id, {
              total: pricing.total,
              fees: pricing.fees || 0,
              tax: pricing.tax || 0,
              terms: pricing.terms || '',
              message: pricing.message || '',
            });
            emitter.emit('quote:provided', { quoteId: quote.id, pricing });
            processed++;
          } catch (err) {
            if (governedOperations) throw err;
            logger(`[${name}] Error providing quote ${quote.id}: ${err.message}`);
            emitter.emit('loop:error', { error: err, context: 'provideQuote', quoteId: quote.id });
          }
        }

        // 2. Seller: handle counter-offers
        const counterOffers = commerce.a2a().listQuotes({
          seller_address: walletAddress,
          status: 'counter_offered',
        });

        for (const quote of counterOffers) {
          if (processedQuoteIds.has(quote.id + ':counter_offered')) continue;
          markProcessedQuote(quote.id + ':counter_offered');

          try {
            const decision = strategy.evaluateCounterOffer(quote, ctx());
            if (decision.action === 'accept') {
              await a2a.reviseQuote(quote.id, {
                total: quote.total_decimal ?? quote.total,
                message: 'Accepted your offer.',
              });
            } else if (decision.action === 'revise') {
              await a2a.reviseQuote(quote.id, {
                total: decision.total,
                fees: decision.fees || 0,
                tax: decision.tax || 0,
                message: decision.message || '',
              });
            } else {
              await a2a.declineQuote(quote.id, decision.reason || 'Offer too low');
              emitter.emit('quote:declined', { quote, reason: decision.reason });
            }
            processed++;
          } catch (err) {
            if (governedOperations) throw err;
            logger(`[${name}] Error handling counter ${quote.id}: ${err.message}`);
            emitter.emit('loop:error', { error: err, context: 'counterOffer', quoteId: quote.id });
          }
        }

        // 3. Buyer: evaluate received quotes
        const receivedQuotes = commerce.a2a().listQuotes({
          buyer_address: walletAddress,
          status: 'quoted',
        });

        for (const quote of receivedQuotes) {
          if (processedQuoteIds.has(quote.id + ':quoted')) continue;
          markProcessedQuote(quote.id + ':quoted');

          try {
            emitter.emit('quote:received', { quote, role: 'buyer' });
            const decision = strategy.evaluateReceivedQuote(quote, ctx());

            if (decision.action === 'accept') {
              const total = quote.total_decimal ?? quote.total ?? 0;
              const quoteNetwork = settlementCoordinator.normalizeAcceptedNetworks(
                quote.accepted_networks,
                quote.network || settlementCoordinator.getRuntimeDefaultNetwork(),
              )[0];
              const quoteSettlement = settlementCoordinator.getSettlementService(quoteNetwork);

              // Circuit breaker pre-check
              if (circuitBreakerSvc) {
                const cbCheck = circuitBreakerSvc.checkTransaction(name, total);
                if (!cbCheck.allowed) {
                  emitter.emit('circuit:blocked', {
                    quoteId: quote.id,
                    amount: total,
                    reason: cbCheck.reason,
                    state: cbCheck.state,
                  });
                  logger(`[${name}] Circuit breaker blocked: ${cbCheck.reason}`);
                  continue;
                }
              }

              const quoteAsset =
                quote.asset ||
                getDefaultAssetForNetwork(quoteNetwork) ||
                settlementCoordinator.getRuntimeDefaultAsset();
              const budgetCheck = budgetTracker.evaluateBudget(total, {
                asset: quoteAsset,
                network: quoteNetwork,
              });
              if (!budgetCheck.allowed) {
                budgetTracker.emitBudgetExceeded(budgetCheck, {
                  operation: 'quote:accept',
                  referenceType: 'quote',
                  referenceId: quote.id,
                  quoteId: quote.id,
                });
                continue;
              }

              // Pre-flight on-chain balance check
              if (settlementCoordinator.settlementServices.size > 0 && !quoteSettlement) {
                emitter.emit('settlement:failed', {
                  quoteId: quote.id,
                  phase: 'selection',
                  error: `No settlement service configured for network ${quoteNetwork}`,
                });
                logger(
                  `[${name}] Missing settlement service for quote ${quote.id} on ${quoteNetwork}`,
                );
                continue;
              }

              if (quoteSettlement) {
                try {
                  const fundCheck = await quoteSettlement.hasSufficientFunds(total, quoteAsset);
                  if (!fundCheck.sufficient) {
                    emitter.emit('settlement:insufficient_funds', {
                      quoteId: quote.id,
                      required: total,
                      available: fundCheck.balance,
                      symbol: fundCheck.symbol,
                      chainId: quoteSettlement.chainId,
                    });
                    logger(
                      `[${name}] Insufficient on-chain funds: need ${total}, have ${fundCheck.balance} ${fundCheck.symbol}`,
                    );
                    continue;
                  }
                } catch (prefErr) {
                  if (governedOperations) throw prefErr;
                  emitter.emit('settlement:failed', {
                    quoteId: quote.id,
                    phase: 'preflight',
                    error: prefErr.message,
                  });
                  logger(`[${name}] Settlement pre-flight failed: ${prefErr.message}`);
                  continue;
                }
              }

              const result = await settlementAwareA2A.acceptQuote(quote.id);
              if (circuitBreakerSvc) circuitBreakerSvc.recordSuccess(name, total);
              if (result.success === false) {
                emitter.emit('payment:failed', { quote, payment: result.payment });
              } else if (result.paymentPending) {
                emitter.emit('payment:pending', { quote, payment: result.payment });
              } else {
                emitter.emit('quote:accepted', { quote, payment: result.payment });
                emitter.emit('payment:sent', { payment: result.payment });
              }

              processed++;
            } else if (decision.action === 'counter') {
              await a2a.counterQuote(quote.id, {
                total: decision.total,
                message: decision.message || '',
              });
              emitter.emit('quote:countered', {
                quote,
                counterAmount: decision.total,
              });
              processed++;
            } else if (decision.action === 'decline') {
              await a2a.declineQuote(quote.id, decision.reason);
              emitter.emit('quote:declined', { quote, reason: decision.reason });
              processed++;
            }
          } catch (err) {
            if (governedOperations) throw err;
            if (circuitBreakerSvc) circuitBreakerSvc.recordFailure(name, 0, err.message);
            logger(`[${name}] Error evaluating quote ${quote.id}: ${err.message}`);
            emitter.emit('loop:error', { error: err, context: 'evaluateQuote', quoteId: quote.id });
          }
        }

        // 4. Seller: auto-fulfill accepted quotes
        const acceptedQuotes = commerce.a2a().listQuotes({
          seller_address: walletAddress,
          status: 'accepted',
        });

        for (const quote of acceptedQuotes) {
          if (processedQuoteIds.has(quote.id + ':accepted')) continue;
          markProcessedQuote(quote.id + ':accepted');

          try {
            const shouldFulfill = strategy.shouldFulfill
              ? strategy.shouldFulfill(quote, ctx())
              : true;

            if (shouldFulfill) {
              await a2a.fulfillQuote(quote.id);
              emitter.emit('service:fulfilled', { quoteId: quote.id });

              if (strategy.postFulfillmentRating) {
                try {
                  const rating = strategy.postFulfillmentRating(quote, ctx());
                  if (rating && rating.score > 0) {
                    await (governedOperations?.rateCounterparty ?? rateCounterparty)({
                      ratedAddress: quote.buyer_address,
                      score: rating.score,
                      transactionId: quote.id,
                      comment: rating.comment || 'Auto-rated after fulfillment',
                    });
                  }
                } catch (ratingErr) {
                  if (governedOperations) throw ratingErr;
                  logger(`[${name}] Auto-rating failed: ${ratingErr.message}`);
                }
              }
              processed++;
            }
          } catch (err) {
            if (governedOperations) throw err;
            logger(`[${name}] Error fulfilling quote ${quote.id}: ${err.message}`);
            emitter.emit('loop:error', { error: err, context: 'fulfill', quoteId: quote.id });
          }
        }

        // 5. Escrow: auto-settle fulfilled escrows where we are the buyer
        try {
          const activeEscrows = commerce.a2a().listEscrows({
            buyer_address: walletAddress,
            status: 'active',
          });
          for (const escrow of activeEscrows) {
            if (processedQuoteIds.has(escrow.id + ':escrow-settle')) continue;
            try {
              const conditions = await a2a.checkPaymentConditions(escrow.id);
              if (conditions.allMet) {
                markProcessedQuote(escrow.id + ':escrow-settle');
                await a2a.settleConditionalPayment(escrow.id);
                emitter.emit('escrow:settled', { escrowId: escrow.id });
                processed++;
              }
            } catch (escrowErr) {
              if (governedOperations) throw escrowErr;
              logger(`[${name}] Escrow settle error ${escrow.id}: ${escrowErr.message}`);
            }
          }
        } catch (escrowListErr) {
          if (governedOperations) throw escrowListErr;
          if (!escrowListErr.message?.includes('not a function')) {
            logger(`[${name}] Escrow check error: ${escrowListErr.message}`);
          }
        }

        // 6. Subscriptions: process billing for subscriptions where we are the subscriber
        try {
          const billing = await (
            governedOperations?.processSubscriptionBilling ?? processSubscriptionBilling
          )();
          if (billing.processed > 0) {
            processed += billing.processed;
          }
        } catch (billingErr) {
          if (governedOperations) throw billingErr;
          if (!billingErr.message?.includes('not a function')) {
            logger(`[${name}] Billing error: ${billingErr.message}`);
          }
        }

        // 7. SLA & RFQ maintenance
        try {
          for (const svcId of registeredServiceIds) {
            const breaches = governedOperations
              ? await governedOperations.enforceSLA(svcId)
              : getSLASvc().detectBreaches(svcId);
            if (breaches.breaches?.length > 0) {
              emitter.emit('sla:breach', { serviceId: svcId, breaches: breaches.breaches });
            }
          }
          try {
            if (governedOperations) {
              const due = (await commerce.a2a().listRFQs({ status: 'open' })).filter(
                (r) => r.deadline && Date.parse(r.deadline) <= Date.now(),
              );
              if (due.length) await governedOperations.maintainMarketplace();
            } else {
              getMarketplaceSvc().expireRFQs();
            }
          } catch (expireErr) {
            if (governedOperations) throw expireErr;
            if (!expireErr.message?.includes('not a function')) {
              console.debug('marketplace expireRFQs failed:', expireErr.message || expireErr);
            }
          }
        } catch (slaErr) {
          if (governedOperations) throw slaErr;
          if (!slaErr.message?.includes('not a function')) {
            logger(`[${name}] SLA check error: ${slaErr.message}`);
          }
        }
      } catch (err) {
        if (governedOperations) throw err;
        logger(`[${name}] Service loop error: ${err.message}`);
        emitter.emit('loop:error', { error: err, context: 'tick' });
      }

      emitter.emit('loop:tick', { processed });
      return processed;
    } finally {
      tickInProgress = false;
    }
  }

  function start() {
    if (running) return;
    running = true;
    loopTimer = setInterval(() => {
      tick().catch((err) => {
        emitter.emit('loop:error', { error: err, context: 'interval' });
      });
    }, pollIntervalMs);
    if (loopTimer.unref) loopTimer.unref();
    logger(`[${name}] Service loop started (${pollIntervalMs}ms interval)`);
  }

  function stop() {
    if (!running) return;
    running = false;
    if (loopTimer) {
      clearInterval(loopTimer);
      loopTimer = null;
    }
    logger(`[${name}] Service loop stopped`);
  }

  function isRunning() {
    return running;
  }

  function destroy() {
    stop();
    emitter.removeAllListeners();
    processedQuoteIds.clear();
  }

  return {
    tick,
    start,
    stop,
    isRunning,
    destroy,
  };
}
