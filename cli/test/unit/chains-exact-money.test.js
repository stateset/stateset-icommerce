import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  createPaymentIntent,
  formatAmount,
  getToken,
  validateAmount,
  validateExactAmount,
  ValidationError,
  ValidationErrorCodes,
} from '../../src/chains/index.js';
import {
  fromSmallestUnitExact,
  getKnownAssetDecimals,
  toSmallestUnitExact,
} from '../../src/a2a/assets.js';
import { getKeyManager } from '../../src/sync/keys.js';

describe('Chain adapter exact-money precision boundaries', () => {
  it('formats large and high-precision decimal strings without IEEE-754 float drift', () => {
    assert.equal(
      formatAmount('9007199254740993.123456', 'USDC', 6),
      '9007199254740993.123456 USDC',
    );
    assert.equal(formatAmount('0.000000000000000001', 'ETH', 18), '0.000000000000000001 ETH');
    assert.equal(formatAmount('9.999', 'USDC', 2), '10.00 USDC');
    assert.equal(formatAmount('-1.235', 'USDC', 2), '-1.24 USDC');
    assert.equal(formatAmount(10.123456, 'ETH', 4), '10.1235 ETH');
  });

  it('rejects malformed suffixes, >18 decimals, and fractional overflow above maxAmount', () => {
    assert.throws(
      () => validateAmount('100abc'),
      (err) => err instanceof ValidationError && err.code === ValidationErrorCodes.INVALID_AMOUNT,
    );
    assert.throws(
      () => validateAmount('1.0000000000000000001'),
      (err) => err instanceof ValidationError && err.code === ValidationErrorCodes.INVALID_AMOUNT,
    );
    assert.throws(
      () => validateAmount('1000000000.000000000000000001'),
      (err) => err instanceof ValidationError && err.code === ValidationErrorCodes.AMOUNT_TOO_LARGE,
    );
    assert.equal(
      validateExactAmount('0.000000000000000001', {
        minAmount: '0.000000000000000001',
        maxAmount: null,
        maxDecimals: 18,
      }),
      '0.000000000000000001',
    );
  });

  it('creates lossless PaymentIntents for 18-decimal wei and >2^53 exact USDC amounts', async () => {
    const configDir = await fs.mkdtemp(path.join(os.tmpdir(), 'stateset-chain-exact-'));
    try {
      await getKeyManager(configDir).ensureKeys('agent-exact');
      const recipient = '0x000000000000000000000000000000000000dEaD';

      const largeUsdc = await createPaymentIntent(
        {
          agentId: 'agent-exact',
          chainId: 'base',
          toAddress: recipient,
          amount: '9007199254740993.000001',
          tokenSymbol: 'USDC',
        },
        { configDir },
      );
      assert.equal(largeUsdc.amount, '9007199254740993.000001');
      assert.equal(largeUsdc.amountSmallest, 9007199254740993000001n);

      const oneWei = await createPaymentIntent(
        {
          agentId: 'agent-exact',
          chainId: 'ethereum',
          toAddress: recipient,
          amount: '0.000000000000000001',
          tokenSymbol: 'ETH',
        },
        { configDir },
      );
      assert.equal(oneWei.amount, '0.000000000000000001');
      assert.equal(oneWei.amountSmallest, 1n);

      await assert.rejects(
        () =>
          createPaymentIntent(
            {
              agentId: 'agent-exact',
              chainId: 'base',
              toAddress: recipient,
              amount: '0.0000001',
              tokenSymbol: 'USDC',
            },
            { configDir },
          ),
        (err) => err instanceof ValidationError,
      );
    } finally {
      await fs.rm(configDir, { recursive: true, force: true });
    }
  });

  it('aligns ssUSD and wssUSD to 18 decimals across A2A assets and SET Chain config', () => {
    const ssusdToken = getToken('set_chain', 'ssUSD');
    const wssusdToken = getToken('set_chain', 'wssUSD');
    assert.equal(ssusdToken.decimals, 18);
    assert.equal(wssusdToken.decimals, 18);
    assert.equal(getKnownAssetDecimals('ssUSD'), 18);
    assert.equal(getKnownAssetDecimals('wssUSD'), 18);

    const exact = '9007199254740993.000000000000000001';
    const units = toSmallestUnitExact(exact, getKnownAssetDecimals('ssUSD'));
    assert.equal(units, 9007199254740993000000000000000001n);
    assert.equal(fromSmallestUnitExact(units, getKnownAssetDecimals('ssUSD')), exact);
  });
});
