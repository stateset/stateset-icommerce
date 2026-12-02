/**
 * Unit tests for Settlement Service — on-chain settlement bridge
 *
 * Tests cli/src/a2a/settlement.js:
 *   - createSettlementService() construction and validation
 *   - settle() — params forwarding, success/failure/simulate
 *   - getBalance() — address derivation + balance query
 *   - getAddress() — caching behavior
 *   - hasSufficientFunds() — sufficient/insufficient paths
 *   - Error handling — chain errors wrapped, never throws
 *   - Getters — chainId, isSimulation, agentId
 */

import { describe, it, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { createSettlementService } from '../../src/a2a/settlement.js';

// Exercise the production settlement service with an operator-owned chain transport.

// Helper: create a mock chains module
function createMockChains(overrides = {}) {
  return {
    executePayment: async (params, opts) => ({
      success: true,
      txHash: '0x' + 'a'.repeat(64),
      blockNumber: 12345,
      explorerUrl: `https://basescan.org/tx/0x${'a'.repeat(64)}`,
      confirmations: 10,
      simulated: false,
      intentId: 'intent-001',
      ...overrides.executePayment,
    }),
    getWalletAddress: async (agentId, chainId) => overrides.walletAddress || '0xMockWallet123',
    getBalance: async (address, chainId, token) => ({
      balanceSmallest: 1000000000n,
      balance: '1000.00',
      symbol: token || 'USDC',
      decimals: 6,
      ...overrides.getBalance,
    }),
    hasSufficientBalance: async (address, chainId, amount, token) => ({
      sufficient: true,
      balance: '1000.00',
      required: String(amount),
      symbol: token || 'USDC',
      ...overrides.hasSufficientBalance,
    }),
    getDefaultPaymentToken: (chainId) =>
      overrides.defaultPaymentToken ||
      overrides.defaultStablecoin || { symbol: 'USDC', decimals: 6 },
    fromSmallestUnit: (smallest, decimals) => '1000.00',
  };
}

describe('Settlement Service', () => {
  function createTestSettlement(config, mockChains) {
    return createSettlementService(config, { loadChains: async () => mockChains });
  }

  describe('operator asset binding', () => {
    const payer = `0x${'2'.repeat(40)}`;
    const token = { symbol: 'USDC', type: 'erc20', address: `0x${'A'.repeat(40)}`, decimals: 6 };
    const binding = {
      asset: `eip155:8453/erc20:${token.address.toLowerCase()}`,
      decimals: 6,
      payer,
      network: 'base',
    };
    function boundService() {
      const calls = [];
      const chains = {
        ...createMockChains({ walletAddress: payer }),
        getChain: () => ({ chainId: 8453 }),
        isEvmChain: () => true,
        getToken: () => token,
        executePayment: async (params) => {
          calls.push(params);
          return { success: true, txHash: '0xabc' };
        },
      };
      return {
        chains,
        calls,
        service: createTestSettlement({ chainId: 'base', agentId: 'a' }, chains),
      };
    }

    it('pins chain, token, precision and payer before external execution', async () => {
      const { service, calls } = boundService();
      assert.deepEqual(await service.getAssetIdentity('USDC'), {
        asset: binding.asset,
        decimals: 6,
        payer,
      });
      const amount = '9007199254740993.000001';
      const result = await service.settle({
        toAddress: 'seller',
        amount,
        asset: 'USDC',
        assetBinding: binding,
      });
      assert.equal(result.success, true);
      assert.equal(calls.length, 1);
      assert.equal(calls[0].amount, amount);
      assert.deepEqual(result.assetEvidence, { asset: binding.asset, decimals: 6, payer });
    });

    for (const wrong of [
      { asset: 'other-token' },
      { decimals: 18 },
      { payer: 'other-payer' },
      { network: 'ethereum' },
    ]) {
      it(`refuses a mismatched ${Object.keys(wrong)[0]} before sending`, async () => {
        const { service, calls } = boundService();
        const result = await service.settle({
          toAddress: 'seller',
          amount: '1',
          asset: 'USDC',
          assetBinding: { ...binding, ...wrong },
        });
        assert.equal(result.success, false);
        assert.match(result.error, /does not match operator binding/);
        assert.equal(calls.length, 0);
      });
    }

    it('refuses an unconfigured zero-address deployment', async () => {
      const { chains, service, calls } = boundService();
      chains.getToken = () => ({ ...token, address: `0x${'0'.repeat(40)}` });
      const result = await service.settle({
        toAddress: 'seller',
        amount: '1',
        asset: 'USDC',
        assetBinding: binding,
      });
      assert.equal(result.success, false);
      assert.match(result.error, /deployment is not configured/);
      assert.equal(calls.length, 0);
    });

    it('checks funds for the selected token instead of the default token', async () => {
      const { chains, service } = boundService();
      let checked;
      chains.hasSufficientBalance = async (_payer, _network, amount, asset) => {
        checked = { amount, asset };
        return { sufficient: true };
      };
      await service.hasSufficientFunds('1.000000000000000001', 'DAI');
      assert.deepEqual(checked, { amount: '1.000000000000000001', asset: 'DAI' });
    });
  });

  // =========================================================================
  // Construction & Validation
  // =========================================================================

  describe('createSettlementService()', () => {
    it('throws if chainId is missing', () => {
      assert.throws(
        () => createTestSettlement({ agentId: 'agent-1' }, createMockChains()),
        /chainId is required/,
      );
    });

    it('throws if agentId is missing', () => {
      assert.throws(
        () => createTestSettlement({ chainId: 'base' }, createMockChains()),
        /agentId is required/,
      );
    });

    it('creates service with valid config', () => {
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, createMockChains());
      assert.ok(svc);
      assert.equal(svc.chainId, 'base');
      assert.equal(svc.agentId, 'agent-1');
      assert.equal(svc.isSimulation, false);
    });

    it('respects simulate flag', () => {
      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', simulate: true },
        createMockChains(),
      );
      assert.equal(svc.isSimulation, true);
    });

    it('defaults simulate to false', () => {
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, createMockChains());
      assert.equal(svc.isSimulation, false);
    });

    it('exposes chainId getter', () => {
      const svc = createTestSettlement(
        { chainId: 'solana', agentId: 'agent-2' },
        createMockChains(),
      );
      assert.equal(svc.chainId, 'solana');
    });

    it('exposes agentId getter', () => {
      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-xyz' },
        createMockChains(),
      );
      assert.equal(svc.agentId, 'agent-xyz');
    });
  });

  // =========================================================================
  // getAddress()
  // =========================================================================

  describe('getAddress()', () => {
    it('returns derived wallet address', async () => {
      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1' },
        createMockChains({ walletAddress: '0xDerivedWallet' }),
      );
      const addr = await svc.getAddress();
      assert.equal(addr, '0xDerivedWallet');
    });

    it('caches address after first call', async () => {
      let callCount = 0;
      const chains = createMockChains();
      const origGetWallet = chains.getWalletAddress;
      chains.getWalletAddress = async (...args) => {
        callCount++;
        return origGetWallet(...args);
      };

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      await svc.getAddress();
      await svc.getAddress();
      await svc.getAddress();
      assert.equal(callCount, 1);
    });

    it('passes agentId and chainId to chains', async () => {
      let capturedArgs;
      const chains = createMockChains();
      chains.getWalletAddress = async (...args) => {
        capturedArgs = args;
        return '0xTest';
      };

      const svc = createTestSettlement(
        { chainId: 'solana', agentId: 'agent-777', configDir: '/custom' },
        chains,
      );
      await svc.getAddress();
      assert.equal(capturedArgs[0], 'agent-777');
      assert.equal(capturedArgs[1], 'solana');
      assert.deepEqual(capturedArgs[2], { configDir: '/custom' });
    });
  });

  // =========================================================================
  // getBalance()
  // =========================================================================

  describe('getBalance()', () => {
    it('returns balance with symbol', async () => {
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, createMockChains());
      const bal = await svc.getBalance();
      assert.equal(bal.balance, '1000.00');
      assert.equal(bal.symbol, 'USDC');
      assert.equal(bal.balanceSmallest, 1000000000n);
    });

    it('uses tokenSymbol override when specified', async () => {
      let capturedToken;
      const chains = createMockChains();
      chains.getBalance = async (addr, chain, token) => {
        capturedToken = token;
        return { balanceSmallest: 500n, balance: '500.00', symbol: token, decimals: 6 };
      };

      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', tokenSymbol: 'ssUSD' },
        chains,
      );
      const bal = await svc.getBalance();
      assert.equal(capturedToken, 'ssUSD');
      assert.equal(bal.symbol, 'ssUSD');
    });

    it('falls back to chain default payment token', async () => {
      let capturedToken;
      const chains = createMockChains({ defaultPaymentToken: { symbol: 'DAI', decimals: 18 } });
      chains.getBalance = async (addr, chain, token) => {
        capturedToken = token;
        return { balanceSmallest: 100n, balance: '100.00', symbol: token, decimals: 18 };
      };

      const svc = createTestSettlement({ chainId: 'ethereum', agentId: 'agent-1' }, chains);
      await svc.getBalance();
      assert.equal(capturedToken, 'DAI');
    });

    it('preserves an exact large balance from the chain adapter', async () => {
      const chains = createMockChains();
      chains.getBalance = async () => ({
        balanceSmallest: 9007199254740993000001n,
        balance: '9007199254740993.000001',
        symbol: 'USDC',
        decimals: 6,
      });
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);
      const bal = await svc.getBalance();
      assert.equal(bal.balance, '9007199254740993.000001');
      assert.equal(bal.balanceSmallest, 9007199254740993000001n);
    });
  });

  // =========================================================================
  // hasSufficientFunds()
  // =========================================================================

  describe('hasSufficientFunds()', () => {
    it('returns sufficient: true when balance covers amount', async () => {
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, createMockChains());
      const result = await svc.hasSufficientFunds(50);
      assert.equal(result.sufficient, true);
      assert.equal(result.balance, '1000.00');
      assert.equal(result.required, '50');
    });

    it('returns sufficient: false when balance is too low', async () => {
      const chains = createMockChains({
        hasSufficientBalance: {
          sufficient: false,
          balance: '10.00',
          required: '100',
          symbol: 'USDC',
        },
      });
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);
      const result = await svc.hasSufficientFunds(100);
      assert.equal(result.sufficient, false);
      assert.equal(result.balance, '10.00');
    });

    it('passes correct token to chain', async () => {
      let capturedToken;
      const chains = createMockChains();
      chains.hasSufficientBalance = async (addr, chain, amount, token) => {
        capturedToken = token;
        return { sufficient: true, balance: '100', required: String(amount), symbol: token };
      };

      const svc = createTestSettlement(
        { chainId: 'set_chain', agentId: 'agent-1', tokenSymbol: 'ssUSD' },
        chains,
      );
      await svc.hasSufficientFunds(50);
      assert.equal(capturedToken, 'ssUSD');
    });
  });

  // =========================================================================
  // settle()
  // =========================================================================

  describe('settle()', () => {
    it('calls executePayment with correct params', async () => {
      let capturedParams;
      let capturedOpts;
      const chains = createMockChains();
      chains.executePayment = async (params, opts) => {
        capturedParams = params;
        capturedOpts = opts;
        return {
          success: true,
          txHash: '0xabc',
          blockNumber: 100,
          explorerUrl: 'https://basescan.org/tx/0xabc',
          confirmations: 5,
        };
      };

      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', configDir: '/keys' },
        chains,
      );

      await svc.settle({
        toAddress: '0xSeller',
        amount: 50,
        memo: 'test payment',
        paymentId: 'pay-001',
      });

      assert.equal(capturedParams.agentId, 'agent-1');
      assert.equal(capturedParams.chainId, 'base');
      assert.equal(capturedParams.toAddress, '0xSeller');
      assert.equal(capturedParams.amount, 50);
      assert.equal(capturedParams.tokenSymbol, 'USDC');
      assert.equal(capturedParams.metadata.source, 'a2a_settlement');
      assert.equal(capturedParams.metadata.a2a_payment_id, 'pay-001');
      assert.equal(capturedParams.metadata.memo, 'test payment');
      assert.equal(capturedOpts.configDir, '/keys');
      assert.equal(capturedOpts.simulate, false);
    });

    it('returns success result with txHash and blockNumber', async () => {
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, createMockChains());

      const result = await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(result.success, true);
      assert.equal(result.txHash, '0x' + 'a'.repeat(64));
      assert.equal(result.blockNumber, 12345);
      assert.ok(result.explorerUrl);
      assert.equal(result.confirmations, 10);
      assert.equal(result.simulated, false);
      assert.equal(result.intentId, 'intent-001');
    });

    it('returns failure when executePayment fails', async () => {
      const chains = createMockChains();
      chains.executePayment = async () => ({
        success: false,
        error: 'Insufficient gas',
        intentId: 'intent-002',
      });

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      const result = await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(result.success, false);
      assert.equal(result.error, 'Insufficient gas');
      assert.equal(result.intentId, 'intent-002');
    });

    it('catches thrown errors and returns failure', async () => {
      const chains = createMockChains();
      chains.executePayment = async () => {
        throw new Error('RPC timeout');
      };

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      const result = await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(result.success, false);
      assert.equal(result.error, 'RPC timeout');
    });

    it('uses asset override in settle params', async () => {
      let capturedToken;
      const chains = createMockChains();
      chains.executePayment = async (params) => {
        capturedToken = params.tokenSymbol;
        return { success: true, txHash: '0x1', blockNumber: 1 };
      };

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      await svc.settle({ toAddress: '0xSeller', amount: 50, asset: 'WETH' });
      assert.equal(capturedToken, 'WETH');
    });

    it('uses config tokenSymbol when settle asset is not provided', async () => {
      let capturedToken;
      const chains = createMockChains();
      chains.executePayment = async (params) => {
        capturedToken = params.tokenSymbol;
        return { success: true, txHash: '0x1', blockNumber: 1 };
      };

      const svc = createTestSettlement(
        { chainId: 'set_chain', agentId: 'agent-1', tokenSymbol: 'ssUSD' },
        chains,
      );

      await svc.settle({ toAddress: '0xSeller', amount: 100 });
      assert.equal(capturedToken, 'ssUSD');
    });

    it('passes simulate flag to executePayment', async () => {
      let capturedOpts;
      const chains = createMockChains();
      chains.executePayment = async (params, opts) => {
        capturedOpts = opts;
        return { success: true, txHash: null, simulated: true };
      };

      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', simulate: true },
        chains,
      );

      const result = await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(capturedOpts.simulate, true);
      assert.equal(result.simulated, true);
    });

    it('logs settlement attempt', async () => {
      const logs = [];
      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', logger: (msg) => logs.push(msg) },
        createMockChains(),
      );

      await svc.settle({ toAddress: '0xSeller', amount: 75 });
      assert.ok(logs.some((l) => l.includes('[settlement]') && l.includes('75')));
    });

    it('logs error on failure', async () => {
      const logs = [];
      const chains = createMockChains();
      chains.executePayment = async () => {
        throw new Error('network error');
      };

      const svc = createTestSettlement(
        { chainId: 'base', agentId: 'agent-1', logger: (msg) => logs.push(msg) },
        chains,
      );

      await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.ok(logs.some((l) => l.includes('Error') && l.includes('network error')));
    });

    it('handles null paymentId and memo gracefully', async () => {
      let capturedParams;
      const chains = createMockChains();
      chains.executePayment = async (params) => {
        capturedParams = params;
        return { success: true, txHash: '0x1', blockNumber: 1 };
      };

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(capturedParams.metadata.a2a_payment_id, null);
      assert.equal(capturedParams.metadata.memo, null);
    });

    it('uses onProgress callback when provided', async () => {
      const progressEvents = [];
      let capturedOpts;
      const chains = createMockChains();
      chains.executePayment = async (params, opts) => {
        capturedOpts = opts;
        return { success: true, txHash: '0x1', blockNumber: 1 };
      };

      const onProgress = (event) => progressEvents.push(event);
      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1', onProgress }, chains);

      await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(capturedOpts.onProgress, onProgress);
    });

    it('returns null fields when not present in chain result', async () => {
      const chains = createMockChains();
      chains.executePayment = async () => ({
        success: true,
        // No txHash, blockNumber, explorerUrl
      });

      const svc = createTestSettlement({ chainId: 'base', agentId: 'agent-1' }, chains);

      const result = await svc.settle({ toAddress: '0xSeller', amount: 50 });
      assert.equal(result.success, true);
      assert.equal(result.txHash, null);
      assert.equal(result.blockNumber, null);
      assert.equal(result.explorerUrl, null);
      assert.equal(result.confirmations, 0);
    });
  });

  // =========================================================================
  // Module export shape
  // =========================================================================

  describe('module exports', () => {
    it('exports createSettlementService function', async () => {
      const mod = await import('../../src/a2a/settlement.js');
      assert.equal(typeof mod.createSettlementService, 'function');
    });
  });
});
