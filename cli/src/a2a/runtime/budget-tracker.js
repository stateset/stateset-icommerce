/**
 * Exact-decimal multi-rail budget tracking with daily/monthly rollovers and bounded history.
 */

import {
  fromSmallestUnitExact,
  getDefaultAssetForNetwork,
  toSmallestUnitExact,
} from '../assets.js';
import {
  addDecimals,
  subtractDecimals,
  multiplyDecimals,
  compareDecimals,
  clampAtZero,
} from '../../utils/exact-decimal.js';

const MAX_BUDGET_HISTORY = 10_000;

function todayKey() {
  return new Date().toISOString().slice(0, 10); // YYYY-MM-DD
}

function monthKey() {
  return new Date().toISOString().slice(0, 7); // YYYY-MM
}

function budgetMoney(value) {
  if (compareDecimals(value, '0') < 0) {
    throw new RangeError('Budget amounts must be nonnegative');
  }
  return fromSmallestUnitExact(toSmallestUnitExact(value, 18), 18);
}

function budgetLimit(value) {
  return value === undefined || value === null || value === Infinity
    ? Infinity
    : budgetMoney(value);
}

function exceedsBudget(amount, limit) {
  return limit !== Infinity && compareDecimals(amount, limit) > 0;
}

function budgetRemaining(limit, spent) {
  return limit === Infinity ? Infinity : budgetMoney(clampAtZero(subtractDecimals(limit, spent)));
}

export function createBudgetTracker({
  budgetConfig = {},
  getRuntimeDefaultAsset,
  getRuntimeDefaultNetwork,
  commerce,
  emitter,
}) {
  const budgetLimits = {
    perTransaction: budgetLimit(budgetConfig.perTransaction),
    daily: budgetLimit(budgetConfig.daily),
    monthly: budgetLimit(budgetConfig.monthly),
  };
  const startingBalance =
    budgetConfig.startingBalance === undefined || budgetConfig.startingBalance === null
      ? null
      : budgetMoney(budgetConfig.startingBalance);

  const budgetState = {
    byRail: new Map(),
    lastDayReset: todayKey(),
    lastMonthReset: monthKey(),
    history: [],
  };

  function normalizeBudgetAsset(asset, network = null) {
    if (asset) {
      return String(asset).toUpperCase();
    }
    if (network) {
      return getDefaultAssetForNetwork(network) || getRuntimeDefaultAsset();
    }
    return getRuntimeDefaultAsset();
  }

  function normalizeBudgetNetwork(network = null) {
    return network || getRuntimeDefaultNetwork();
  }

  function getBudgetRailScope(options = {}) {
    const network = normalizeBudgetNetwork(options.network || null);
    const asset = normalizeBudgetAsset(options.asset || null, network);
    return { asset, network };
  }

  function getBudgetRailKey(options = {}) {
    const scope = getBudgetRailScope(options);
    return `${scope.asset}:${scope.network}`;
  }

  function createBudgetRailState(options = {}) {
    const scope = getBudgetRailScope(options);
    return {
      asset: scope.asset,
      network: scope.network,
      spentToday: '0',
      spentThisMonth: '0',
      balance: startingBalance,
    };
  }

  function getBudgetRailState(options = {}, { createIfMissing = true } = {}) {
    const key = getBudgetRailKey(options);
    let railState = budgetState.byRail.get(key) || null;
    if (!railState && createIfMissing) {
      railState = createBudgetRailState(options);
      budgetState.byRail.set(key, railState);
    }
    return railState;
  }

  function rolloverBudget() {
    const today = todayKey();
    const month = monthKey();
    if (budgetState.lastDayReset !== today) {
      for (const railState of budgetState.byRail.values()) {
        railState.spentToday = '0';
      }
      budgetState.lastDayReset = today;
    }
    if (budgetState.lastMonthReset !== month) {
      for (const railState of budgetState.byRail.values()) {
        railState.spentThisMonth = '0';
      }
      budgetState.lastMonthReset = month;
    }
  }

  function evaluateBudget(amount, options = {}) {
    amount = budgetMoney(amount);
    rolloverBudget();
    const scope = getBudgetRailScope(options);
    const railState =
      getBudgetRailState(scope, { createIfMissing: false }) || createBudgetRailState(scope);

    const evaluation = {
      allowed: true,
      asset: scope.asset,
      network: scope.network,
      attempted: amount,
      spentToday: railState.spentToday,
      spentThisMonth: railState.spentThisMonth,
      balance: railState.balance,
      remainingDaily: budgetRemaining(budgetLimits.daily, railState.spentToday),
      remainingMonthly: budgetRemaining(budgetLimits.monthly, railState.spentThisMonth),
      remainingBalance: railState.balance,
      limit: null,
      remaining: null,
      type: null,
    };

    if (exceedsBudget(amount, budgetLimits.perTransaction)) {
      return {
        ...evaluation,
        allowed: false,
        type: 'perTransaction',
        limit: budgetLimits.perTransaction,
        remaining: budgetLimits.perTransaction,
      };
    }

    if (exceedsBudget(addDecimals(railState.spentToday, amount), budgetLimits.daily)) {
      return {
        ...evaluation,
        allowed: false,
        type: 'daily',
        limit: budgetLimits.daily,
        remaining: budgetRemaining(budgetLimits.daily, railState.spentToday),
      };
    }

    if (exceedsBudget(addDecimals(railState.spentThisMonth, amount), budgetLimits.monthly)) {
      return {
        ...evaluation,
        allowed: false,
        type: 'monthly',
        limit: budgetLimits.monthly,
        remaining: budgetRemaining(budgetLimits.monthly, railState.spentThisMonth),
      };
    }

    if (railState.balance !== null && compareDecimals(amount, railState.balance) > 0) {
      return {
        ...evaluation,
        allowed: false,
        type: 'balance',
        limit: railState.balance,
        remaining: railState.balance,
      };
    }

    return evaluation;
  }

  function emitBudgetExceeded(evaluation, metadata = {}) {
    if (!evaluation || evaluation.allowed) {
      return evaluation;
    }
    emitter.emit('budget:exceeded', {
      type: evaluation.type,
      asset: evaluation.asset,
      network: evaluation.network,
      limit: evaluation.limit,
      attempted: evaluation.attempted,
      spentToday: evaluation.spentToday,
      spentThisMonth: evaluation.spentThisMonth,
      balance: evaluation.balance,
      remaining: evaluation.remaining,
      ...metadata,
    });
    return evaluation;
  }

  function toBudgetLeaf(railState) {
    return {
      asset: railState.asset,
      network: railState.network,
      spentToday: railState.spentToday,
      spentThisMonth: railState.spentThisMonth,
      balance: railState.balance,
      remainingDaily: budgetRemaining(budgetLimits.daily, railState.spentToday),
      remainingMonthly: budgetRemaining(budgetLimits.monthly, railState.spentThisMonth),
    };
  }

  function buildBudgetBreakdown(railStates) {
    const breakdownByAsset = {};

    for (const railState of railStates) {
      const assetBucket = breakdownByAsset[railState.asset] || {
        spentToday: null,
        spentThisMonth: null,
        balance: null,
        remainingDaily: null,
        remainingMonthly: null,
        aggregateTotalsMeaningful: false,
        trackedNetworks: [],
        networks: {},
      };
      assetBucket.networks[railState.network] = toBudgetLeaf(railState);
      breakdownByAsset[railState.asset] = assetBucket;
    }

    const assets = Object.keys(breakdownByAsset).sort();
    for (const asset of assets) {
      const assetBucket = breakdownByAsset[asset];
      const trackedNetworks = Object.keys(assetBucket.networks).sort();
      const orderedNetworks = {};
      for (const network of trackedNetworks) {
        orderedNetworks[network] = assetBucket.networks[network];
      }
      assetBucket.networks = orderedNetworks;
      assetBucket.trackedNetworks = trackedNetworks;
      assetBucket.aggregateTotalsMeaningful = trackedNetworks.length <= 1;
      if (trackedNetworks.length === 1) {
        const [network] = trackedNetworks;
        const leaf = assetBucket.networks[network];
        assetBucket.spentToday = leaf.spentToday;
        assetBucket.spentThisMonth = leaf.spentThisMonth;
        assetBucket.balance = leaf.balance;
        assetBucket.remainingDaily = leaf.remainingDaily;
        assetBucket.remainingMonthly = leaf.remainingMonthly;
      }
    }

    return { assets, breakdownByAsset };
  }

  function canAfford(amount, options = {}) {
    return evaluateBudget(amount, options).allowed;
  }

  function recordSpend(amount, metadata = {}) {
    amount = budgetMoney(amount);
    rolloverBudget();
    const railState = getBudgetRailState(metadata);
    railState.spentToday = budgetMoney(addDecimals(railState.spentToday, amount));
    railState.spentThisMonth = budgetMoney(addDecimals(railState.spentThisMonth, amount));
    if (railState.balance !== null) {
      railState.balance = fromSmallestUnitExact(
        toSmallestUnitExact(subtractDecimals(railState.balance, amount), 18),
        18,
      );
    }
    const scope = getBudgetRailScope(metadata);
    if (budgetState.history.length >= MAX_BUDGET_HISTORY) {
      budgetState.history.shift();
    }
    budgetState.history.push({
      amount,
      asset: scope.asset,
      network: scope.network,
      timestamp: new Date().toISOString(),
      ...metadata,
    });

    // Budget warning at 80%
    if (
      budgetLimits.daily !== Infinity &&
      compareDecimals(railState.spentToday, multiplyDecimals(budgetLimits.daily, '0.8')) > 0
    ) {
      emitter.emit('budget:warning', {
        type: 'daily',
        asset: scope.asset,
        network: scope.network,
        spent: railState.spentToday,
        limit: budgetLimits.daily,
      });
    }
  }

  function getBudget(filter = {}) {
    rolloverBudget();
    const matchingRails = [...budgetState.byRail.values()].filter((railState) => {
      if (filter.asset && railState.asset !== normalizeBudgetAsset(filter.asset)) {
        return false;
      }
      if (filter.network && railState.network !== normalizeBudgetNetwork(filter.network)) {
        return false;
      }
      return true;
    });
    const effectiveRails =
      matchingRails.length > 0 ? matchingRails : [createBudgetRailState(filter)];
    const breakdown = buildBudgetBreakdown(effectiveRails);
    const singleRail = effectiveRails.length === 1 ? toBudgetLeaf(effectiveRails[0]) : null;
    const durable = commerce.a2a().getPaymentBudgetStatus?.();
    return {
      ...(durable ? { durable } : {}),
      ...budgetLimits,
      asset: singleRail?.asset || null,
      network: singleRail?.network || null,
      spentToday: singleRail?.spentToday ?? null,
      spentThisMonth: singleRail?.spentThisMonth ?? null,
      balance: singleRail?.balance ?? null,
      remainingDaily: singleRail?.remainingDaily ?? null,
      remainingMonthly: singleRail?.remainingMonthly ?? null,
      assets: breakdown.assets,
      aggregateAsset: filter.asset
        ? normalizeBudgetAsset(filter.asset)
        : breakdown.assets.length === 1
          ? breakdown.assets[0]
          : null,
      aggregateTotalsMeaningful: effectiveRails.length <= 1,
      breakdownByAsset: breakdown.breakdownByAsset,
    };
  }

  return {
    evaluateBudget,
    emitBudgetExceeded,
    canAfford,
    recordSpend,
    getBudget,
  };
}
