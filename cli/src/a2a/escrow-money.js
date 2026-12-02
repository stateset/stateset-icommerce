import { createHash } from 'node:crypto';
import { canonicalJson } from '@stateset/embedded/canonical-json';
import { fromSmallestUnitExact, getKnownAssetDecimals, toSmallestUnitExact } from './assets.js';

const present = (value) => value !== null && value !== undefined;

/**
 * Normalize and validate an A2A escrow's exact monetary fields.
 * Never infers precision for an unknown asset; stores exact base units and
 * canonical decimal string as TEXT with pinned asset_decimals and money_status.
 *
 * @param {object} escrow
 * @returns {object}
 */
export function normalizeEscrowMoney(escrow) {
  if (escrow.money_status && escrow.money_status !== 'exact') {
    throw new Error('Escrow money requires reconciliation');
  }
  const asset = String(escrow.asset || 'USDC')
    .trim()
    .toUpperCase();
  const network = String(escrow.network || 'set_chain')
    .trim()
    .toLowerCase();
  if (!network) throw new Error('Escrow network is required');
  for (const field of ['buyer_address', 'seller_address']) {
    if (typeof escrow[field] !== 'string' || !escrow[field].trim()) {
      throw new Error(`Escrow ${field} is required`);
    }
  }
  const asset_decimals = getKnownAssetDecimals(asset);
  if (present(escrow.asset_decimals) && Number(escrow.asset_decimals) !== asset_decimals) {
    throw new Error('Escrow asset precision mismatch');
  }

  let units;
  if (present(escrow.amount_decimal) && present(escrow.amount)) {
    const decimalUnits = toSmallestUnitExact(escrow.amount_decimal, asset_decimals);
    if (decimalUnits <= 0n) throw new Error('Escrow amount must be positive');
    let baseUnits = null;
    try {
      baseUnits = toSmallestUnitExact(escrow.amount, 0);
    } catch {
      baseUnits = null;
    }
    if (baseUnits !== null && baseUnits === decimalUnits) {
      units = baseUnits;
    } else if (toSmallestUnitExact(escrow.amount, asset_decimals) === decimalUnits) {
      // Caller passed human-readable decimal for both amount and amount_decimal
      units = decimalUnits;
    } else {
      throw new Error('Escrow amount disagrees with stored base units');
    }
  } else if (present(escrow.amount_decimal)) {
    units = toSmallestUnitExact(escrow.amount_decimal, asset_decimals);
  } else if (present(escrow.amount)) {
    // Integer base units if string/number has no decimal point and explicit base-unit flag,
    // otherwise interpret human-readable decimal cleanly.
    const raw = escrow.amount;
    if (escrow._amountIsBaseUnits) {
      units = toSmallestUnitExact(raw, 0);
    } else if (typeof raw === 'string' && raw.includes('.')) {
      units = toSmallestUnitExact(raw, asset_decimals);
    } else {
      units = toSmallestUnitExact(raw, 0);
    }
  } else {
    throw new Error('Escrow amount is required');
  }

  if (units <= 0n) throw new Error('Escrow amount must be positive');

  return {
    ...escrow,
    amount: units.toString(),
    amount_decimal: fromSmallestUnitExact(units, asset_decimals),
    asset,
    network,
    asset_decimals,
    money_status: 'exact',
  };
}

/**
 * Deterministic SHA-256 fingerprint over an escrow's immutable economic terms.
 * @param {object} escrow
 * @returns {string}
 */
export function escrowEconomicFingerprint(escrow) {
  const e = normalizeEscrowMoney(escrow);
  return createHash('sha256')
    .update(
      canonicalJson([
        'a2a-escrow-v1',
        e.id || null,
        e.quote_id || null,
        e.buyer_address,
        e.seller_address,
        e.amount,
        e.amount_decimal,
        e.asset,
        e.asset_decimals,
        e.network,
        e.expires_at || null,
      ]),
    )
    .digest('hex');
}
