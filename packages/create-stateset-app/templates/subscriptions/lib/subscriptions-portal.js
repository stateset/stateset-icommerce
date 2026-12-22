/**
 * Subscriptions & digital memberships portal helpers for {{STORE_NAME}}.
 * Exact-decimal plan pricing, entitlement verification, and dunning state summaries.
 */

export const STARTER_PLANS = [
  {
    code: 'starter-monthly',
    name: 'Starter Membership',
    billingInterval: 'monthly',
    price: '19.00',
    currency: 'USD',
    trialDays: 14,
    entitlements: ['catalog:read', 'member:discounts'],
  },
  {
    code: 'pro-annual',
    name: 'Pro Annual Membership',
    billingInterval: 'annual',
    price: '190.00',
    currency: 'USD',
    trialDays: 14,
    entitlements: ['catalog:read', 'member:discounts', 'priority:fulfillment', 'api:access'],
  },
];

export const ACTIVE_ENTITLEMENT_STATUSES = new Set(['active', 'trialing', 'past_due_grace']);

/**
 * Determine whether a subscriber currently holds a named entitlement.
 */
export function hasSubscriptionEntitlement(subscription, entitlement) {
  if (!subscription || !ACTIVE_ENTITLEMENT_STATUSES.has(String(subscription.status))) {
    return false;
  }
  const plan = STARTER_PLANS.find((p) => p.code === subscription.planCode);
  const entitlements = Array.isArray(subscription.entitlements)
    ? subscription.entitlements
    : plan?.entitlements || [];
  return entitlements.includes(entitlement);
}

/**
 * Summarize subscription lifecycle & dunning recovery schedule.
 */
export function summarizeDunningState(subscription, retryDays = [1, 3, 7]) {
  const attempts = Number(subscription?.failedAttempts || 0);
  const nextRetryDay = attempts < retryDays.length ? retryDays[attempts] : null;
  return {
    subscriptionId: subscription?.id || null,
    status: subscription?.status || 'unknown',
    failedAttempts: attempts,
    inGracePeriod: subscription?.status === 'past_due_grace' && nextRetryDay !== null,
    nextRetryInDays: nextRetryDay,
    actionRequired: attempts > 0,
  };
}
