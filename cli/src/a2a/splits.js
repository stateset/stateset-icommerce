/**
 * A2A Split Payment Service
 *
 * Manages multi-party payment splitting for agent-to-agent commerce.
 * Supports percentage-based and fixed-amount splits with optional platform fees.
 *
 * Split Types:
 *   - percentage: Recipients receive a percentage of the total (after platform fee)
 *   - fixed: Recipients receive fixed amounts (must sum to total minus platform fee)
 *
 * State Machine:
 *   pending -> processing -> completed | partial | failed
 *
 * @example
 * ```javascript
 * const splits = createSplitPaymentService(store);
 *
 * // Create a 3-way percentage split with 2.5% platform fee
 * const result = await splits.createSplitPayment({
 *   senderAddress: '0xSender',
 *   totalAmount: 100,
 *   asset: 'USDC',
 *   network: 'set_chain',
 *   splitType: 'percentage',
 *   platformFeePercent: 2.5,
 *   platformFeeAddress: '0xPlatform',
 *   recipients: [
 *     { address: '0xAlice', percent: 50 },
 *     { address: '0xBob', percent: 30 },
 *     { address: '0xCharlie', percent: 20 },
 *   ],
 * });
 *
 * // Execute the split (sends actual payments)
 * await splits.executeSplitPayment(result.splitPayment.id, async (to, amount, asset, network, memo) => {
 *   return paymentService.send(to, amount, asset, network, memo);
 * });
 * ```
 */

import { randomUUID } from 'node:crypto';
import {
  DEFAULT_NETWORK,
  fromSmallestUnitExact,
  getKnownAssetDecimals,
  getDefaultAssetForNetwork,
  toSmallestUnitExact,
} from './assets.js';
import {
  allocatePercentage,
  percentage,
  percentageFee,
  validateSplitAmounts,
} from './split-money.js';
import { compareDecimals } from '../utils/exact-decimal.js';

// Default configuration
const VALID_SPLIT_TYPES = ['percentage', 'fixed'];

/**
 * Format a split recipient record from snake_case to camelCase
 *
 * @param {Object} row - Raw recipient record from the store
 * @returns {Object} Formatted recipient with camelCase keys
 */
function formatRecipient(row) {
  if (!row) return null;

  return {
    id: row.id,
    splitPaymentId: row.split_payment_id,
    recipientAddress: row.recipient_address,
    sharePercent: row.share_percent,
    shareAmount: row.share_amount,
    shareAmountDecimal: row.share_amount_decimal,
    paymentId: row.payment_id,
    status: row.status,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}

/**
 * Format a split payment record from snake_case to camelCase
 *
 * @param {Object} row - Raw split payment record from the store (with recipients array)
 * @returns {Object} Formatted split payment with camelCase keys
 */
function formatSplitPayment(row) {
  if (!row) return null;

  return {
    id: row.id,
    status: row.status,
    senderAddress: row.sender_address,
    totalAmount: row.total_amount,
    totalAmountDecimal: row.total_amount_decimal,
    asset: row.asset,
    network: row.network,
    splitType: row.split_type,
    platformFeePercent: row.platform_fee_percent,
    platformFeeAmount: row.platform_fee_amount,
    platformFeeAddress: row.platform_fee_address,
    assetDecimals: row.asset_decimals,
    moneyStatus: row.money_status || 'exact',
    memo: row.memo,
    referenceType: row.reference_type,
    referenceId: row.reference_id,
    metadata: row.metadata,
    completedAt: row.completed_at,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
    recipients: Array.isArray(row.recipients) ? row.recipients.map(formatRecipient) : [],
  };
}

/**
 * Create an A2A Split Payment Service instance
 *
 * @param {Object} store - A2A store with split payment and recipient methods
 * @param {Function} store.createSplitPayment - Persist a new split payment record
 * @param {Function} store.getSplitPayment - Retrieve split payment by ID (includes recipients)
 * @param {Function} store.updateSplitPayment - Update split payment fields by ID
 * @param {Function} store.listSplitPayments - List split payments with optional filter
 * @param {Function} store.createSplitRecipient - Persist a new split recipient record
 * @param {Function} store.getSplitRecipient - Retrieve split recipient by ID
 * @param {Function} store.updateSplitRecipient - Update split recipient fields by ID
 * @param {Function} store.listSplitRecipients - List recipients for a split payment
 * @returns {Object} Split payment service API
 */
export function createSplitPaymentService(store) {
  /**
   * Create a new multi-party split payment
   *
   * @param {Object} params - Split payment parameters
   * @param {string} params.senderAddress - Sender wallet address
   * @param {string|number} params.totalAmount - Total amount in decimal (e.g. 100.50)
   * @param {string} [params.asset] - Asset type (default: USDC)
   * @param {string} [params.network] - Settlement network (default: set_chain)
   * @param {string} [params.splitType] - 'percentage' or 'fixed' (default: percentage)
   * @param {Array<Object>} params.recipients - Recipient list (min 2)
   * @param {string} params.recipients[].address - Recipient wallet address
   * @param {string|number} [params.recipients[].percent] - Share percentage (for percentage splits)
   * @param {string|number} [params.recipients[].amount] - Share amount (for fixed splits)
   * @param {string|number} [params.platformFeePercent] - Platform fee percentage (0-100)
   * @param {string} [params.platformFeeAddress] - Platform fee recipient address
   * @param {string} [params.memo] - Payment memo
   * @param {string} [params.referenceType] - Reference entity type (e.g. 'order')
   * @param {string} [params.referenceId] - Reference entity ID
   * @param {Object} [params.metadata] - Additional metadata
   * @returns {Promise<Object>} Created split payment result
   */
  async function createSplitPayment(params) {
    const {
      senderAddress,
      totalAmount,
      network = DEFAULT_NETWORK,
      asset: requestedAsset = null,
      splitType = 'percentage',
      recipients,
      platformFeePercent = 0,
      platformFeeAddress,
      memo,
      referenceType,
      referenceId,
      metadata,
    } = params;

    const asset = requestedAsset || getDefaultAssetForNetwork(network);
    const assetDecimals = getKnownAssetDecimals(asset);

    // --- Validate required fields ---
    if (!senderAddress) {
      throw new Error('senderAddress is required');
    }
    if (totalAmount === undefined || totalAmount === null) {
      throw new Error('totalAmount is required');
    }
    if (compareDecimals(totalAmount, '0') <= 0) {
      throw new Error('totalAmount must be greater than 0');
    }
    if (!Array.isArray(recipients) || recipients.length < 2 || recipients.length > 1000) {
      throw new Error('recipients must be an array with at least 2 entries');
    }
    if (!VALID_SPLIT_TYPES.includes(splitType)) {
      throw new Error(`splitType must be one of: ${VALID_SPLIT_TYPES.join(', ')}`);
    }

    // --- Validate each recipient ---
    for (let i = 0; i < recipients.length; i++) {
      const r = recipients[i];
      if (!r.address) {
        throw new Error(`recipients[${i}].address is required`);
      }
      if (splitType === 'percentage' && (r.percent === undefined || r.percent === null)) {
        throw new Error(`recipients[${i}].percent is required for percentage splits`);
      }
      if (splitType === 'fixed' && (r.amount === undefined || r.amount === null)) {
        throw new Error(`recipients[${i}].amount is required for fixed splits`);
      }
    }

    // --- Convert total to smallest unit ---
    const totalAmountSmallest = toSmallestUnitExact(totalAmount, assetDecimals);

    // --- Platform fee calculation ---
    percentage(platformFeePercent);
    let platformFeeAmountSmallest = 0n;
    if (compareDecimals(platformFeePercent, '0') > 0) {
      if (!platformFeeAddress) throw new Error('platformFeeAddress is required for a platform fee');
      platformFeeAmountSmallest = percentageFee(totalAmountSmallest, platformFeePercent);
    }
    const remainingSmallest = totalAmountSmallest - platformFeeAmountSmallest;

    // --- Compute recipient shares ---
    /** @type {Array<{ address: string, percent: string|null, amountSmallest: bigint }>} */
    const computedRecipients = [];

    if (splitType === 'percentage') {
      const shares = allocatePercentage(
        remainingSmallest,
        recipients.map((r) => r.percent),
      );
      for (let i = 0; i < recipients.length; i++) {
        const r = recipients[i];
        computedRecipients.push({
          address: r.address,
          percent: String(r.percent),
          amountSmallest: shares[i],
        });
      }
    } else {
      // Fixed splits — validate amounts sum to remaining
      const fixedSumSmallest = recipients.reduce((sum, r) => {
        if (compareDecimals(r.amount, '0') <= 0)
          throw new Error('Fixed recipient amounts must be positive');
        return sum + toSmallestUnitExact(r.amount, assetDecimals);
      }, 0n);

      if (fixedSumSmallest !== remainingSmallest) {
        const expectedDecimal = fromSmallestUnitExact(remainingSmallest, assetDecimals);
        const actualDecimal = fromSmallestUnitExact(fixedSumSmallest, assetDecimals);
        throw new Error(
          `Fixed recipient amounts must sum to ${expectedDecimal} ` +
            `(total minus platform fee), got ${actualDecimal}`,
        );
      }

      for (const r of recipients) {
        computedRecipients.push({
          address: r.address,
          percent: null,
          amountSmallest: toSmallestUnitExact(r.amount, assetDecimals),
        });
      }
    }

    // --- Persist parent split payment record ---
    const splitId = randomUUID();
    const now = new Date().toISOString();

    const splitRecord = {
      id: splitId,
      status: 'pending',
      sender_address: senderAddress,
      total_amount: totalAmountSmallest.toString(),
      total_amount_decimal: fromSmallestUnitExact(totalAmountSmallest, assetDecimals),
      asset: asset.toUpperCase(),
      network,
      split_type: splitType,
      platform_fee_percent: String(platformFeePercent),
      platform_fee_amount: platformFeeAmountSmallest.toString(),
      platform_fee_address: platformFeeAddress || null,
      asset_decimals: assetDecimals,
      memo: memo || null,
      reference_type: referenceType || null,
      reference_id: referenceId || null,
      metadata: metadata ? JSON.stringify(metadata) : null,
      created_at: now,
      updated_at: now,
    };

    // --- Persist recipient records ---
    const recipientRecords = computedRecipients.map((cr) => ({
      id: randomUUID(),
      split_payment_id: splitId,
      recipient_address: cr.address,
      share_percent: cr.percent,
      share_amount: cr.amountSmallest.toString(),
      share_amount_decimal: fromSmallestUnitExact(cr.amountSmallest, assetDecimals),
      status: 'pending',
    }));

    // --- Platform fee recipient ---
    if (platformFeeAmountSmallest > 0n && platformFeeAddress) {
      recipientRecords.push({
        id: randomUUID(),
        split_payment_id: splitId,
        recipient_address: platformFeeAddress,
        share_percent: String(platformFeePercent),
        share_amount: platformFeeAmountSmallest.toString(),
        share_amount_decimal: fromSmallestUnitExact(platformFeeAmountSmallest, assetDecimals),
        status: 'pending',
      });
    }

    // --- Return formatted result ---
    if (typeof store.createSplitPaymentWithRecipients !== 'function') {
      throw new Error(
        'Split creation requires an atomic createSplitPaymentWithRecipients store method',
      );
    }
    const stored = await store.createSplitPaymentWithRecipients(splitRecord, recipientRecords);

    return {
      success: true,
      splitPayment: formatSplitPayment(stored),
    };
  }

  /**
   * Execute actual payments for a split payment
   *
   * Iterates over each recipient and calls the provided payFn to send funds.
   * Updates each recipient's status and the parent's overall status based on results.
   *
   * @param {string} splitPaymentId - Split payment ID
   * @param {Function} payFn - Async payment function: (to, amount, asset, network, memo, { idempotencyKey }) => paymentResult
   * @returns {Promise<Object>} Updated split payment with execution results
   */
  async function executeSplitPayment(splitPaymentId, payFn) {
    if (typeof store.claimSplitPayment !== 'function') {
      throw new Error('Split payment execution requires an atomic claimSplitPayment store method');
    }
    const split = await store.claimSplitPayment(splitPaymentId);
    validateSplitAmounts(split);

    let completedCount = 0;
    let failedCount = 0;
    let unresolvedCount = 0;

    // Process each recipient
    for (const recipient of split.recipients) {
      try {
        if (toSmallestUnitExact(recipient.share_amount, 0) === 0n) {
          await store.updateSplitRecipient(recipient.id, { status: 'completed' });
          completedCount++;
          continue;
        }
        const result = await payFn(
          recipient.recipient_address,
          recipient.share_amount_decimal,
          split.asset,
          split.network,
          split.memo,
          { idempotencyKey: `a2a-split:${splitPaymentId}:${recipient.id}` },
        );

        const payment = result?.payment || result;
        const paymentId = payment?.id || payment?.paymentId || null;
        const status =
          result?.success !== false && paymentId && payment?.status === 'completed'
            ? 'completed'
            : payment?.status === 'failed'
              ? 'failed'
              : paymentId && ['pending', 'submitted', 'processing'].includes(payment?.status)
                ? 'processing'
                : 'unknown';

        await store.updateSplitRecipient(recipient.id, {
          status,
          payment_id: paymentId,
        });

        if (status === 'completed') completedCount++;
        else if (status === 'failed') failedCount++;
        else unresolvedCount++;
      } catch (err) {
        console.warn(
          `Split payment ${splitPaymentId}: failed to pay recipient ${recipient.recipient_address}:`,
          err.message || err,
        );

        await store.updateSplitRecipient(recipient.id, {
          status: 'unknown',
        });

        unresolvedCount++;
      }
    }

    // Determine final parent status
    let finalStatus;
    if (unresolvedCount > 0) {
      finalStatus = 'processing';
    } else if (failedCount === 0) {
      finalStatus = 'completed';
    } else if (completedCount === 0) {
      finalStatus = 'failed';
    } else {
      finalStatus = 'partial';
    }

    const updateFields = { status: finalStatus };
    if (finalStatus === 'completed') {
      updateFields.completed_at = new Date().toISOString();
    }

    await store.updateSplitPayment(splitPaymentId, updateFields);

    const updated = await store.getSplitPayment(splitPaymentId);
    return {
      success: finalStatus === 'completed',
      reconciliationRequired: unresolvedCount > 0,
      splitPayment: formatSplitPayment(updated),
    };
  }

  /**
   * Get a single split payment by ID
   *
   * @param {string} splitPaymentId - Split payment ID
   * @returns {Promise<Object|null>} Formatted split payment or null
   */
  async function getSplitPayment(splitPaymentId) {
    const split = await store.getSplitPayment(splitPaymentId);
    if (!split) {
      return null;
    }
    return formatSplitPayment(split);
  }

  /**
   * List split payments with optional filtering
   *
   * @param {Object} [filter] - Filter options
   * @param {string} [filter.senderAddress] - Filter by sender
   * @param {string} [filter.status] - Filter by status
   * @param {number} [filter.limit] - Max results
   * @param {number} [filter.offset] - Pagination offset
   * @returns {Promise<Array>} Formatted split payment list
   */
  async function listSplitPayments(filter = {}) {
    // Convert camelCase filter keys to snake_case for the store
    const storeFilter = {};
    if (filter.senderAddress) {
      storeFilter.sender_address = filter.senderAddress;
    }
    if (filter.status) {
      storeFilter.status = filter.status;
    }
    if (filter.limit) {
      storeFilter.limit = filter.limit;
    }
    if (filter.offset) {
      storeFilter.offset = filter.offset;
    }

    const splits = await store.listSplitPayments(storeFilter);
    return splits.map(formatSplitPayment);
  }

  return {
    createSplitPayment,
    executeSplitPayment,
    getSplitPayment,
    listSplitPayments,
  };
}

export default { createSplitPaymentService };
