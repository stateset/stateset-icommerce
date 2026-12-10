/**
 * Settlement Service — Bridge between A2A payments and on-chain execution
 *
 * Wraps the chains/ infrastructure (wallet derivation, EVM/Solana transaction
 * execution) into a simple API that the agent runtime can call after accepting
 * a quote.
 *
 * Chain modules are lazy-loaded to avoid pulling in ethers/solana SDKs when
 * settlement is not in use.
 *
 * @example
 * ```javascript
 * import { createSettlementService } from './settlement.js';
 *
 * const settlement = createSettlementService({
 *   chainId: 'base',
 *   agentId: 'agent-001',
 *   simulate: false,
 * });
 *
 * const address = await settlement.getAddress();
 * const balance = await settlement.getBalance();
 * const result = await settlement.settle({
 *   toAddress: '0xSeller...',
 *   amount: '50.00',
 *   memo: 'Quote payment',
 * });
 * // result: { success: true, txHash: '0x...', blockNumber: 12345, explorerUrl: '...' }
 * ```
 */

// ---------------------------------------------------------------------------
// Lazy chain module loader
// ---------------------------------------------------------------------------

import { verifySettlementBinding } from './payment-money.js';

let _chainsModule = null;

async function loadChains() {
  if (!_chainsModule) {
    _chainsModule = await import('../chains/index.js');
  }
  return _chainsModule;
}

// ---------------------------------------------------------------------------
// Settlement Service Factory
// ---------------------------------------------------------------------------

/**
 * @typedef {Object} SettlementConfig
 * @property {string} chainId        - Target blockchain (base, solana, set_chain, etc.)
 * @property {string} agentId        - Agent UUID for wallet derivation
 * @property {boolean} [simulate]    - If true, build tx but don't broadcast (default: false)
 * @property {string} [configDir]    - Key/wallet config directory (default: '.stateset')
 * @property {string} [tokenSymbol]  - Override token (default: chain's default payment token)
 * @property {boolean} [createIfMissing] - Permit chain-specific wallet creation when resolving an address
 * @property {Function} [onProgress] - Progress callback for chain operations
 * @property {Function} [logger]     - Logging function
 */

/**
 * @typedef {Object} SettlementResult
 * @property {boolean} success
 * @property {string} [txHash]
 * @property {number} [blockNumber]
 * @property {string} [explorerUrl]
 * @property {number} [confirmations]
 * @property {boolean} [simulated]
 * @property {string} [intentId]
 * @property {string} [error]
 * @property {{asset: string, decimals: number, payer: string}|null} [assetEvidence]
 */

/**
 * Create a settlement service for an A2A agent.
 *
 * @param {SettlementConfig} config
 * @param {{loadChains?: Function}} [dependencies] - Host-owned chain module loader
 * @returns {Object} Settlement service instance
 */
export function createSettlementService(config, { loadChains: loadChainModule = loadChains } = {}) {
  const {
    chainId,
    agentId,
    simulate = false,
    configDir = '.stateset',
    tokenSymbol,
    onProgress,
    logger = () => {},
  } = config;

  if (!chainId) throw new Error('chainId is required for settlement service');
  if (!agentId) throw new Error('agentId is required for settlement service');

  // Cache for derived wallet address
  let _cachedAddress = null;

  /**
   * Get the derived on-chain wallet address for this agent.
   * Result is cached after first call.
   * @returns {Promise<string>}
   */
  async function getAddress() {
    if (_cachedAddress) return _cachedAddress;
    const chains = await loadChainModule();
    _cachedAddress = await chains.getWalletAddress(agentId, chainId, {
      configDir,
      ...(config.createIfMissing === false ? { createIfMissing: false } : {}),
    });
    return _cachedAddress;
  }

  async function getAssetIdentity(asset = tokenSymbol) {
    const chains = await loadChainModule();
    const chain = chains.getChain(chainId);
    const token = asset ? chains.getToken(chainId, asset) : chains.getDefaultPaymentToken(chainId);
    if (!chain || !token) throw new Error('Settlement asset is not configured');
    const namespace = chains.isEvmChain(chainId)
      ? `eip155:${chain.chainId}`
      : `stateset:${chainId}`;
    const reference =
      token.type === 'erc20'
        ? `erc20:${token.address.toLowerCase()}`
        : token.type === 'spl'
          ? `spl:${token.address}`
          : `native:${token.symbol.toUpperCase()}`;
    if (token.type === 'erc20' && /^0x0{40}$/i.test(token.address))
      throw new Error('Settlement token deployment is not configured');
    return {
      asset: `${namespace}/${reference}`,
      decimals: token.decimals,
      payer: await getAddress(),
    };
  }

  /**
   * Get on-chain token balance for this agent's wallet.
   * @returns {Promise<{ balance: string, balanceSmallest: bigint, symbol: string }>}
   */
  async function getBalance() {
    const chains = await loadChainModule();
    const address = await getAddress();
    const token = tokenSymbol || chains.getDefaultPaymentToken(chainId)?.symbol;
    const result = await chains.getBalance(address, chainId, token, { configDir });
    return {
      balance: result.balance,
      balanceSmallest: result.balanceSmallest,
      symbol: result.symbol || token,
    };
  }

  /**
   * Check if this agent has sufficient on-chain balance for a given amount.
   * @param {string|number} amount - Exact decimal amount; prefer strings
   * @param {string} [asset] - Token being paid, which may differ from the default
   * @returns {Promise<{ sufficient: boolean, balance: string, required: string, symbol: string }>}
   */
  async function hasSufficientFunds(amount, asset) {
    const chains = await loadChainModule();
    const address = await getAddress();
    const token = asset || tokenSymbol || chains.getDefaultPaymentToken(chainId)?.symbol;
    return chains.hasSufficientBalance(address, chainId, amount, token, { configDir });
  }

  /**
   * Execute on-chain settlement for an A2A payment.
   *
   * Calls executePayment() from chains/stablecoin.js which handles:
   * wallet derivation → tx building → signing → submission → confirmation.
   *
   * @param {Object} params
   * @param {string} params.toAddress   - Recipient wallet address
   * @param {string|number} params.amount - Exact decimal amount; prefer strings
   * @param {string} [params.asset]     - Token symbol override
   * @param {string} [params.memo]      - Payment memo for metadata
   * @param {string} [params.paymentId] - A2A payment record ID for traceability
   * @param {Object} [params.assetBinding] - Operator asset identifier, decimals, payer and network
   * @returns {Promise<SettlementResult>}
   */
  async function settle({ toAddress, amount, asset, memo, paymentId, assetBinding }) {
    try {
      const chains = await loadChainModule();
      const token = asset || tokenSymbol || chains.getDefaultPaymentToken(chainId)?.symbol;
      const assetEvidence = assetBinding ? await getAssetIdentity(token) : null;
      if (assetBinding) verifySettlementBinding(assetBinding, assetEvidence, chainId);

      logger(
        `[settlement] Settling ${amount} ${token} → ${toAddress} on ${chainId}${simulate ? ' (simulate)' : ''}`,
      );

      const result = await chains.executePayment(
        {
          agentId,
          chainId,
          toAddress,
          amount,
          tokenSymbol: token,
          metadata: {
            source: 'a2a_settlement',
            a2a_payment_id: paymentId || null,
            memo: memo || null,
          },
        },
        {
          configDir,
          simulate,
          onProgress:
            onProgress ||
            ((event) => {
              logger(`[settlement] ${event.step}: ${event.message}`);
            }),
        },
      );

      if (!result.success) {
        return {
          success: false,
          error: result.error || 'Settlement failed',
          intentId: result.intentId,
        };
      }

      return {
        success: true,
        txHash: result.txHash || null,
        blockNumber: result.blockNumber || null,
        explorerUrl: result.explorerUrl || null,
        confirmations: result.confirmations || 0,
        simulated: result.simulated || false,
        intentId: result.intentId || null,
        assetEvidence,
      };
    } catch (err) {
      logger(`[settlement] Error: ${err.message}`);
      return {
        success: false,
        error: err.message,
      };
    }
  }

  return {
    settle,
    getBalance,
    getAddress,
    getAssetIdentity,
    hasSufficientFunds,

    /** @type {string} */
    get chainId() {
      return chainId;
    },

    /** @type {boolean} */
    get isSimulation() {
      return simulate;
    },

    /** @type {string} */
    get agentId() {
      return agentId;
    },
  };
}
