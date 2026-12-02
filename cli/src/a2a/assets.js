import { compareDecimals, parseDecimal } from '../utils/exact-decimal.js';

export const DEFAULT_ASSET = 'USDC';
export const DEFAULT_NETWORK = 'set_chain';
const DEFAULT_DECIMALS = 6;

const NETWORK_DEFAULT_ASSET = {
  bitcoin: 'BTC',
  bitcoin_testnet: 'BTC',
  zcash: 'ZEC',
  zcash_testnet: 'ZEC',
};

export function getDefaultAssetForNetwork(network) {
  return NETWORK_DEFAULT_ASSET[network] || DEFAULT_ASSET;
}

export function getAssetDecimals(asset) {
  const upper = String(asset).toUpperCase();
  switch (upper) {
    case 'USDC':
    case 'USDT':
      return 6;
    case 'BTC':
    case 'ZEC':
      return 8;
    case 'DAI':
    case 'ETH':
    case 'SSUSD':
    case 'WSSUSD':
      return 18;
    default:
      return DEFAULT_DECIMALS;
  }
}

function validateDecimals(decimals) {
  if (!Number.isInteger(decimals) || decimals < 0 || decimals > 18) {
    throw new RangeError('Asset decimals must be an integer between 0 and 18');
  }
}

/** Exact base units for migrated storage and payment adapters. Never serialize a BigInt directly. */
export function toSmallestUnitExact(amount, decimals = DEFAULT_DECIMALS) {
  validateDecimals(decimals);
  const parsed = parseDecimal(amount);
  if (typeof amount === 'number' && Math.abs(amount) > Number.MAX_SAFE_INTEGER) {
    throw new RangeError('Unsafe numeric amount; send an exact decimal string');
  }
  if (parsed.scale > decimals) {
    const divisor = 10n ** BigInt(parsed.scale - decimals);
    if (parsed.units % divisor !== 0n) {
      throw new RangeError(`Amount must have at most ${decimals} decimal places`);
    }
    return parsed.units / divisor;
  }
  return parsed.units * 10n ** BigInt(decimals - parsed.scale);
}

/** Decimal string from exact integer base units, with no binary numeric boundary. */
export function fromSmallestUnitExact(amount, decimals = DEFAULT_DECIMALS) {
  validateDecimals(decimals);
  const units = toSmallestUnitExact(amount, 0);
  const negative = units < 0n;
  const digits = (negative ? -units : units).toString().padStart(decimals + 1, '0');
  const fraction = decimals ? digits.slice(-decimals).replace(/0+$/, '') : '';
  return `${negative ? '-' : ''}${decimals ? digits.slice(0, -decimals) : digits}${fraction ? `.${fraction}` : ''}`;
}

/** Migrated money paths must refuse unsupported assets instead of guessing their scale. */
export function getKnownAssetDecimals(asset) {
  const symbol = String(asset).toUpperCase();
  if (!['USDC', 'USDT', 'SSUSD', 'WSSUSD', 'BTC', 'ZEC', 'DAI', 'ETH'].includes(symbol)) {
    throw new RangeError(`Unsupported asset precision: ${symbol}`);
  }
  return getAssetDecimals(symbol);
}

/**
 * Scale exactly before crossing the legacy A2A store's numeric boundary.
 * That store exposes INTEGER units as JS numbers and decimal amounts as REAL.
 * Refuse amounts either representation would round, rather than signing or
 * persisting a different amount. Sub-unit amounts must also be refused.
 */
export function toSmallestUnit(amount, decimals = DEFAULT_DECIMALS) {
  const units = toSmallestUnitExact(amount, decimals);
  const limit = BigInt(Number.MAX_SAFE_INTEGER);
  if (units > limit || units < -limit || compareDecimals(amount, Number(amount)) !== 0) {
    throw new RangeError('Amount exceeds the exact numeric range supported by the A2A store');
  }
  return Number(units);
}

export function fromSmallestUnit(amount, decimals = DEFAULT_DECIMALS) {
  validateDecimals(decimals);
  const units = BigInt(toSmallestUnit(amount, 0));
  const negative = units < 0n;
  const digits = (negative ? -units : units).toString().padStart(decimals + 1, '0');
  const text = `${negative ? '-' : ''}${
    decimals ? `${digits.slice(0, -decimals)}.${digits.slice(-decimals)}` : digits
  }`;
  const value = Number(text);
  if (compareDecimals(text, value) !== 0) {
    throw new RangeError('Amount exceeds the exact numeric range supported by the A2A store');
  }
  return value;
}
