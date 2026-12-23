/**
 * A2A Escrow Service
 *
 * Manages conditional fund holding between buyer and seller agents.
 * Supports multi-condition release, time-based expiry, and dispute escalation.
 *
 * State Machine:
 *   created -> funded -> active -> released (to seller)
 *                              -> refunded (to buyer)
 *                              -> disputed -> (resolved via dispute system)
 *                        -> expired (auto-refund)
 *
 * @example
 * ```javascript
 * const escrow = createEscrowService(store);
 *
 * // Create escrow for a quote
 * const result = await escrow.createEscrow({
 *   buyerAddress: '0xBuyer',
 *   sellerAddress: '0xSeller',
 *   amount: 100,
 *   conditions: [
 *     { type: 'seller_fulfilled', quoteId: 'quote-123' },
 *     { type: 'buyer_confirmed' },
 *   ],
 * });
 *
 * // Fund the escrow
 * await escrow.fundEscrow(result.escrow.id);
 *
 * // Confirm a condition
 * await escrow.confirmCondition(result.escrow.id, 1);
 *
 * // Release when all conditions met
 * await escrow.releaseEscrow(result.escrow.id);
 * ```
 */

import { randomUUID } from 'node:crypto';
import {
  DEFAULT_NETWORK,
  fromSmallestUnitExact,
  getAssetDecimals,
  getDefaultAssetForNetwork,
  toSmallestUnitExact,
} from './assets.js';

// Valid escrow statuses
const _ESCROW_STATUSES = [
  'created',
  'funded',
  'active',
  'released',
  'refunded',
  'disputed',
  'expired',
];

// Default configuration
const DEFAULT_EXPIRES_HOURS = 72;
/**
 * Valid transitions in the escrow state machine
 * @type {Record<string, string[]>}
 */
const VALID_TRANSITIONS = {
  created: ['funded', 'refunded'],
  funded: ['active', 'released', 'refunded', 'disputed', 'expired'],
  active: ['released', 'refunded', 'disputed', 'expired'],
  released: [],
  refunded: [],
  disputed: [],
  expired: [],
};

/**
 * Format an escrow record for external consumption
 *
 * @param {Object} escrow - Raw escrow record from the store
 * @returns {Object} Formatted escrow object with camelCase keys
 */
function formatEscrow(escrow) {
  if (!escrow) return null;

  let releaseConditions = [];
  if (escrow.release_conditions) {
    try {
      releaseConditions =
        typeof escrow.release_conditions === 'string'
          ? JSON.parse(escrow.release_conditions)
          : escrow.release_conditions;
    } catch (err) {
      console.warn(
        '[a2a/escrow] Failed to parse release_conditions for escrow',
        escrow.id,
        ':',
        err.message || err,
      );
      releaseConditions = [];
    }
  }

  return {
    id: escrow.id,
    status: escrow.status,
    quoteId: escrow.quote_id || null,
    buyerAddress: escrow.buyer_address,
    sellerAddress: escrow.seller_address,
    amount: escrow.amount_decimal ?? escrow.amount,
    amountDecimal:
      escrow.amount_decimal !== undefined && escrow.amount_decimal !== null
        ? String(escrow.amount_decimal)
        : escrow.amount !== undefined && escrow.amount !== null
          ? String(escrow.amount)
          : null,
    amountBaseUnits:
      escrow.amount !== undefined && escrow.amount !== null ? String(escrow.amount) : null,
    asset: escrow.asset,
    assetDecimals: escrow.asset_decimals ?? null,
    moneyStatus: escrow.money_status ?? 'exact',
    network: escrow.network,
    releaseConditions,
    fundedAt: escrow.funded_at || null,
    releasedAt: escrow.released_at || null,
    disputedAt: escrow.disputed_at || null,
    expiresAt: escrow.expires_at || null,
    createdAt: escrow.created_at,
    updatedAt: escrow.updated_at,
  };
}

/**
 * Create an A2A Escrow Service instance
 *
 * @param {Object} store - A2A store with escrow and quote methods
 * @param {Function} store.createEscrow - Persist a new escrow record
 * @param {Function} store.getEscrow - Retrieve escrow by ID
 * @param {Function} store.updateEscrow - Update escrow fields by ID
 * @param {Function} store.listEscrows - List escrows with optional filter
 * @param {Function} store.getQuote - Retrieve a quote by ID (for condition checks)
 * @returns {Object} Escrow service API
 */
export function createEscrowService(store) {
  /**
   * Validate that a status transition is allowed
   *
   * @param {string} currentStatus - Current escrow status
   * @param {string} targetStatus - Desired status
   * @throws {Error} If the transition is not allowed
   */
  function validateTransition(currentStatus, targetStatus) {
    const allowed = VALID_TRANSITIONS[currentStatus];
    if (!allowed || !allowed.includes(targetStatus)) {
      throw new Error(
        `Invalid escrow transition: ${currentStatus} -> ${targetStatus}. ` +
          `Allowed: ${(allowed || []).join(', ') || 'none'}`,
      );
    }
  }

  /**
   * Parse release conditions from a stored escrow record
   *
   * @param {Object} escrow - Escrow record
   * @returns {Array} Parsed conditions array
   */
  function parseConditions(escrow) {
    if (!escrow.release_conditions) return [];
    try {
      return typeof escrow.release_conditions === 'string'
        ? JSON.parse(escrow.release_conditions)
        : escrow.release_conditions;
    } catch (err) {
      console.warn(
        '[a2a/escrow] Failed to parse release_conditions for escrow',
        escrow.id,
        ':',
        err.message || err,
      );
      return [];
    }
  }

  /**
   * Release an escrow using the store's atomic helper when available.
   * Falls back to a regular update for in-memory/mock stores used in tests.
   *
   * @param {string} escrowId
   * @returns {Promise<Object|null>}
   */
  async function releaseEscrowRecord(escrowId) {
    if (typeof store.releaseEscrowAtomic === 'function') {
      return await Promise.resolve(store.releaseEscrowAtomic(escrowId));
    }

    const now = new Date().toISOString();
    await store.updateEscrow(escrowId, {
      status: 'released',
      released_at: now,
      updated_at: now,
    });
    return await store.getEscrow(escrowId);
  }

  /**
   * Refund an escrow using the store's atomic helper when available.
   * Falls back to a regular update for in-memory/mock stores used in tests.
   *
   * @param {string} escrowId
   * @returns {Promise<Object|null>}
   */
  async function refundEscrowRecord(escrowId) {
    if (typeof store.refundEscrowAtomic === 'function') {
      return await Promise.resolve(store.refundEscrowAtomic(escrowId));
    }

    const now = new Date().toISOString();
    await store.updateEscrow(escrowId, {
      status: 'refunded',
      updated_at: now,
    });
    return await store.getEscrow(escrowId);
  }

  /**
   * Create a new escrow between buyer and seller agents
   *
   * @param {Object} params - Escrow parameters
   * @param {string} [params.quoteId] - Associated quote ID
   * @param {string} params.buyerAddress - Buyer wallet address
   * @param {string} params.sellerAddress - Seller wallet address
   * @param {number} params.amount - Amount in smallest unit
   * @param {number} [params.amountDecimal] - Human-readable amount
   * @param {string} [params.asset] - Asset type (default: USDC)
   * @param {string} [params.network] - Settlement network (default: set_chain)
   * @param {Array} [params.conditions] - Release condition objects
   * @param {number} [params.expiresInHours] - Hours until expiry (default: 72)
   * @param {number} [params.autoReleaseAfterHours] - Auto-release delay in hours
   * @param {Object} [params.metadata] - Additional metadata
   * @returns {Promise<Object>} Created escrow result
   */
  async function createEscrow(params) {
    const {
      quoteId,
      buyerAddress,
      sellerAddress,
      amount,
      amountDecimal,
      network = DEFAULT_NETWORK,
      asset: requestedAsset = null,
      conditions = [],
      expiresInHours = DEFAULT_EXPIRES_HOURS,
      autoReleaseAfterHours,
      metadata,
    } = params;

    const asset = requestedAsset || getDefaultAssetForNetwork(network);

    // Validate required fields
    if (!buyerAddress) {
      throw new Error('buyerAddress is required');
    }
    if (!sellerAddress) {
      throw new Error('sellerAddress is required');
    }
    if (amount === undefined || amount === null) {
      throw new Error('amount is required');
    }
    const decimals = getAssetDecimals(asset);
    let storedAmount = amount;
    let storedAmountDecimal = amountDecimal ?? amount;
    if (typeof amount === 'string' || typeof amountDecimal === 'string') {
      const units =
        amountDecimal !== undefined && amountDecimal !== null
          ? toSmallestUnitExact(amountDecimal, decimals)
          : String(amount).includes('.')
            ? toSmallestUnitExact(amount, decimals)
            : toSmallestUnitExact(amount, 0);
      if (units <= 0n) {
        throw new Error('amount must be positive');
      }
      storedAmount = units.toString();
      storedAmountDecimal = fromSmallestUnitExact(units, decimals);
    } else if (typeof amount !== 'number' || !Number.isFinite(amount) || amount <= 0) {
      throw new Error('amount must be positive');
    }

    const now = new Date();
    const expiresAt = new Date(now.getTime() + expiresInHours * 60 * 60 * 1000);

    // Build release conditions with defaults
    const releaseConditions = conditions.map((c) => {
      switch (c.type) {
        case 'seller_fulfilled':
          return { type: 'seller_fulfilled', quoteId: c.quoteId || quoteId || null };
        case 'buyer_confirmed':
          return { type: 'buyer_confirmed', completed: false };
        case 'time_lock':
          return {
            type: 'time_lock',
            releaseAfter: c.releaseAfter || null,
          };
        case 'milestone':
          return {
            type: 'milestone',
            description: c.description || '',
            completed: false,
          };
        default:
          return { ...c, completed: false };
      }
    });

    // If autoReleaseAfterHours is set, add a time_lock condition
    if (autoReleaseAfterHours && !releaseConditions.some((c) => c.type === 'time_lock')) {
      const releaseAfter = new Date(now.getTime() + autoReleaseAfterHours * 60 * 60 * 1000);
      releaseConditions.push({
        type: 'time_lock',
        releaseAfter: releaseAfter.toISOString(),
      });
    }

    const escrowId = randomUUID();
    const escrowRecord = {
      id: escrowId,
      status: 'created',
      quote_id: quoteId || null,
      buyer_address: buyerAddress,
      seller_address: sellerAddress,
      amount: storedAmount,
      amount_decimal: storedAmountDecimal,
      asset: asset.toUpperCase(),
      network,
      asset_decimals: decimals,
      money_status: 'exact',
      release_conditions: JSON.stringify(releaseConditions),
      funded_at: null,
      released_at: null,
      disputed_at: null,
      expires_at: expiresAt.toISOString(),
      metadata: metadata ? JSON.stringify(metadata) : null,
      created_at: now.toISOString(),
      updated_at: now.toISOString(),
    };

    await store.createEscrow(escrowRecord);
    const created = await store.getEscrow(escrowId);

    return {
      success: true,
      escrow: formatEscrow(created || escrowRecord),
    };
  }

  /**
   * Fund an escrow (marks it as funded then active)
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object>} Updated escrow result
   */
  async function fundEscrow(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }
    if (escrow.money_status && escrow.money_status !== 'exact') {
      throw new Error('Escrow money requires reconciliation');
    }

    validateTransition(escrow.status, 'funded');

    const now = new Date().toISOString();

    // Move to funded, then immediately to active
    await store.updateEscrow(escrowId, {
      status: 'active',
      funded_at: now,
    });

    const updated = await store.getEscrow(escrowId);

    return {
      success: true,
      escrow: formatEscrow(updated),
    };
  }

  /**
   * Release escrow funds to the seller
   *
   * All release conditions must be met before funds can be released.
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object>} Release result
   */
  async function releaseEscrow(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    if (escrow.status !== 'active' && escrow.status !== 'funded') {
      throw new Error(`Cannot release escrow in status: ${escrow.status}`);
    }

    // Check conditions
    const conditionResult = await checkConditions(escrowId);

    if (!conditionResult.allMet) {
      const unmet = conditionResult.conditions
        .filter((c) => !c.met)
        .map((c) => `${c.type}${c.description ? ': ' + c.description : ''}`);

      return {
        success: false,
        error: 'Not all release conditions are met',
        unmetConditions: unmet,
        conditions: conditionResult.conditions,
      };
    }

    validateTransition(escrow.status, 'released');

    // Atomic conditional update prevents double-release race conditions
    const released = await releaseEscrowRecord(escrowId);

    return {
      success: true,
      escrow: formatEscrow(released),
    };
  }

  /**
   * Refund escrow funds to the buyer
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object>} Refund result
   */
  async function refundEscrow(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    if (escrow.status !== 'active' && escrow.status !== 'funded' && escrow.status !== 'created') {
      throw new Error(`Cannot refund escrow in status: ${escrow.status}`);
    }

    validateTransition(escrow.status, 'refunded');

    // Atomic conditional update prevents double-refund race conditions
    const refunded = await refundEscrowRecord(escrowId);

    return {
      success: true,
      escrow: formatEscrow(refunded),
    };
  }

  /**
   * Dispute an escrow (escalate to dispute resolution)
   *
   * @param {string} escrowId - Escrow ID
   * @param {Object} params - Dispute details
   * @param {string} params.reason - Reason for the dispute
   * @param {string} [params.category] - Dispute category
   * @returns {Promise<Object>} Dispute result (caller creates the actual dispute record)
   */
  async function disputeEscrow(escrowId, { reason, category } = {}) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    if (escrow.status !== 'active' && escrow.status !== 'funded') {
      throw new Error(`Cannot dispute escrow in status: ${escrow.status}`);
    }

    validateTransition(escrow.status, 'disputed');

    const now = new Date().toISOString();

    // Store dispute metadata on the escrow
    const existingMetadata = escrow.metadata ? JSON.parse(escrow.metadata) : {};
    const updatedMetadata = {
      ...existingMetadata,
      dispute: {
        reason: reason || null,
        category: category || null,
        disputedAt: now,
      },
    };

    await store.updateEscrow(escrowId, {
      status: 'disputed',
      disputed_at: now,
      metadata: JSON.stringify(updatedMetadata),
    });

    const updated = await store.getEscrow(escrowId);

    return {
      success: true,
      escrow: formatEscrow(updated),
      disputeNeeded: true,
    };
  }

  /**
   * Settle a disputed escrow according to a dispute resolution decision.
   *
   * Regular releaseEscrow() and refundEscrow() intentionally reject disputed
   * escrows so neither party can bypass arbitration. This method is the
   * dedicated arbitration settlement transition for `disputed` escrows.
   *
   * @param {string} escrowId - Disputed escrow ID
   * @param {Object} params - Resolution parameters
   * @param {'full_refund'|'partial_refund'|'split'|'release_to_seller'} params.resolutionType
   * @param {string|number|null} [params.buyerAmount]
   * @param {string|number|null} [params.sellerAmount]
   * @param {string|null} [params.note]
   * @param {string|null} [params.resolvedBy]
   * @returns {Promise<Object>} Settled escrow result
   */
  async function resolveDisputedEscrow(
    escrowId,
    {
      resolutionType,
      buyerAmount = null,
      sellerAmount = null,
      note = null,
      resolvedBy = null,
    } = {},
  ) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }
    if (escrow.status !== 'disputed') {
      throw new Error(`Cannot settle dispute for escrow in status: ${escrow.status}`);
    }

    const allowedResolutions = ['full_refund', 'partial_refund', 'split', 'release_to_seller'];
    if (!allowedResolutions.includes(resolutionType)) {
      throw new Error(
        `Unsupported dispute resolution type for escrow settlement: ${resolutionType}`,
      );
    }

    const targetStatus = resolutionType === 'release_to_seller' ? 'released' : 'refunded';
    const now = new Date().toISOString();
    let existingMetadata = {};
    if (escrow.metadata) {
      try {
        existingMetadata =
          typeof escrow.metadata === 'string' ? JSON.parse(escrow.metadata) : escrow.metadata;
      } catch {
        existingMetadata = {};
      }
    }
    const updatedMetadata = {
      ...existingMetadata,
      disputeResolution: {
        resolutionType,
        buyerAmount: buyerAmount !== null && buyerAmount !== undefined ? String(buyerAmount) : null,
        sellerAmount:
          sellerAmount !== null && sellerAmount !== undefined ? String(sellerAmount) : null,
        note,
        resolvedBy,
        resolvedAt: now,
      },
    };

    const updates = {
      status: targetStatus,
      metadata: JSON.stringify(updatedMetadata),
      updated_at: now,
    };
    if (targetStatus === 'released') {
      updates.released_at = now;
    }

    await store.updateEscrow(escrowId, updates);
    const updated = await store.getEscrow(escrowId);

    return {
      success: true,
      resolutionType,
      escrow: formatEscrow(updated),
    };
  }

  /**
   * Check whether all release conditions are met for an escrow
   *
   * Evaluates each condition:
   *   - seller_fulfilled: linked quote status is 'fulfilled'
   *   - buyer_confirmed: condition has completed === true
   *   - time_lock: current time >= releaseAfter
   *   - milestone: condition has completed === true
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object>} Condition evaluation result
   */
  async function checkConditions(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    const conditions = parseConditions(escrow);

    // No conditions means all are met (unconditional release)
    if (conditions.length === 0) {
      return { allMet: true, conditions: [] };
    }

    const now = new Date();
    const evaluated = [];

    for (const condition of conditions) {
      let met = false;

      switch (condition.type) {
        case 'seller_fulfilled': {
          const quoteId = condition.quoteId || escrow.quote_id;
          if (quoteId && store.getQuote) {
            try {
              const quote = await store.getQuote(quoteId);
              met = quote?.status === 'fulfilled';
            } catch (err) {
              console.warn(
                '[a2a/escrow] Failed to check quote status for condition',
                quoteId,
                ':',
                err.message || err,
              );
              met = false;
            }
          }
          break;
        }

        case 'buyer_confirmed': {
          met = condition.completed === true;
          break;
        }

        case 'time_lock': {
          if (condition.releaseAfter) {
            met = now >= new Date(condition.releaseAfter);
          }
          break;
        }

        case 'milestone': {
          met = condition.completed === true;
          break;
        }

        default: {
          // Unknown condition type: treat as not met unless explicitly completed
          met = condition.completed === true;
          break;
        }
      }

      evaluated.push({ ...condition, met });
    }

    const allMet = evaluated.every((c) => c.met);

    return { allMet, conditions: evaluated };
  }

  /**
   * Confirm (mark as completed) a specific release condition by index
   *
   * If all conditions become met after confirmation, the escrow can optionally
   * be auto-released.
   *
   * @param {string} escrowId - Escrow ID
   * @param {number} conditionIndex - Zero-based index of the condition to confirm
   * @returns {Promise<Object>} Updated escrow and condition status
   */
  async function confirmCondition(escrowId, conditionIndex) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    const conditions = parseConditions(escrow);

    if (conditionIndex < 0 || conditionIndex >= conditions.length) {
      throw new Error(
        `Invalid condition index: ${conditionIndex}. Escrow has ${conditions.length} conditions.`,
      );
    }

    // Mark the condition as completed
    conditions[conditionIndex].completed = true;

    await store.updateEscrow(escrowId, {
      release_conditions: JSON.stringify(conditions),
    });

    // Check if all conditions are now met
    const conditionResult = await checkConditions(escrowId);

    // Auto-release if all met and escrow is in active/funded status
    if (conditionResult.allMet && (escrow.status === 'active' || escrow.status === 'funded')) {
      const releaseResult = await releaseEscrow(escrowId);
      return {
        success: true,
        escrow: releaseResult.escrow,
        allConditionsMet: true,
      };
    }

    const updated = await store.getEscrow(escrowId);

    return {
      success: true,
      escrow: formatEscrow(updated),
      allConditionsMet: conditionResult.allMet,
    };
  }

  /**
   * Check if an escrow has expired and auto-refund if so
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object>} Expiry check result
   */
  async function checkExpired(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      throw new Error('Escrow not found');
    }

    // Only active/funded escrows can expire
    if (escrow.status !== 'active' && escrow.status !== 'funded') {
      return {
        expired: false,
        escrow: formatEscrow(escrow),
      };
    }

    const now = new Date();
    const expiresAt = escrow.expires_at ? new Date(escrow.expires_at) : null;

    if (expiresAt && now >= expiresAt) {
      // Auto-refund on expiry
      await store.updateEscrow(escrowId, {
        status: 'expired',
      });

      const updated = await store.getEscrow(escrowId);

      return {
        expired: true,
        escrow: formatEscrow(updated),
      };
    }

    return {
      expired: false,
      escrow: formatEscrow(escrow),
    };
  }

  /**
   * Get a single escrow by ID
   *
   * @param {string} escrowId - Escrow ID
   * @returns {Promise<Object|null>} Formatted escrow or null
   */
  async function getEscrow(escrowId) {
    const escrow = await store.getEscrow(escrowId);
    if (!escrow) {
      return null;
    }
    return formatEscrow(escrow);
  }

  /**
   * List escrows with optional filtering
   *
   * @param {Object} [filter] - Filter options
   * @param {string} [filter.buyer_address] - Filter by buyer
   * @param {string} [filter.seller_address] - Filter by seller
   * @param {string} [filter.status] - Filter by status
   * @param {string} [filter.quote_id] - Filter by quote
   * @param {number} [filter.limit] - Max results
   * @param {number} [filter.offset] - Pagination offset
   * @returns {Promise<Array>} Formatted escrow list
   */
  async function listEscrows(filter = {}) {
    const escrows = await store.listEscrows(filter);
    return escrows.map(formatEscrow);
  }

  /**
   * Process all active/funded escrows: auto-release time-locked, auto-expire past deadline.
   *
   * This is the escrow "tick" — should be called periodically (e.g., every 60s).
   *
   * For each active/funded escrow:
   *   1. If expired → mark expired (auto-refund)
   *   2. If all conditions met (including time_lock) → auto-release
   *
   * @returns {Promise<Object>} Processing summary
   */
  async function processEscrows() {
    const activeEscrows = await store.listEscrows({ status: 'active' });
    const fundedEscrows = await store.listEscrows({ status: 'funded' });
    const allEscrows = [...activeEscrows, ...fundedEscrows];

    let released = 0;
    let expired = 0;
    let checked = 0;
    const actions = [];

    for (const escrow of allEscrows) {
      checked++;

      // 1. Check expiry first
      const expiresAt = escrow.expires_at ? new Date(escrow.expires_at) : null;
      if (expiresAt && new Date() >= expiresAt) {
        try {
          await store.updateEscrow(escrow.id, { status: 'expired' });
          expired++;
          actions.push({ escrowId: escrow.id, action: 'expired' });
        } catch (err) {
          console.warn(`[escrow] Failed to expire ${escrow.id}:`, err.message);
        }
        continue;
      }

      // 2. Check if all conditions are met (including time_lock)
      try {
        const result = await checkConditions(escrow.id);
        if (result.allMet) {
          const releaseResult = await releaseEscrow(escrow.id);
          if (releaseResult.success !== false) {
            released++;
            actions.push({
              escrowId: escrow.id,
              action: 'auto_released',
              reason: 'all_conditions_met',
            });
          }
        }
      } catch (err) {
        // Don't fail the whole batch on one escrow error
        console.warn(`[escrow] Failed to process ${escrow.id}:`, err.message);
      }
    }

    return { checked, released, expired, actions };
  }

  return {
    // Core escrow operations
    createEscrow,
    fundEscrow,
    releaseEscrow,
    refundEscrow,
    disputeEscrow,
    resolveDisputedEscrow,

    // Condition management
    checkConditions,
    confirmCondition,

    // Expiry management
    checkExpired,

    // Autonomous processing
    processEscrows,

    // Query operations
    getEscrow,
    listEscrows,
  };
}

export default { createEscrowService };
