/**
 * Agent-to-Agent (A2A) Commerce Module
 *
 * High-level API for agent-to-agent payments, quotes, and commerce negotiations.
 * Makes it dead simple for AI agents to pay each other.
 *
 * @example
 * ```javascript
 * const a2a = createA2AService(commerce, agentConfig);
 *
 * // Direct payment
 * await a2a.pay({ to: 'agent-wallet-address', amount: 10.00, memo: 'API call' });
 *
 * // Request payment
 * const request = await a2a.requestPayment({
 *   from: 'buyer-agent-wallet',
 *   amount: 25.00,
 *   description: 'Data processing fee'
 * });
 *
 * // Quote flow
 * const quote = await a2a.requestQuote({
 *   seller: 'vendor-agent',
 *   items: [{ description: 'Widget', quantity: 2 }]
 * });
 * const payment = await a2a.acceptQuote(quote.id);
 * ```
 */

import { randomUUID } from 'node:crypto';
import { computeX402SigningHash, hashToHex, signX402Hash } from '../x402/crypto.js';
import { adaptCommerceApis, resolveCommerceApi } from '../commerce.js';
import {
  DEFAULT_NETWORK,
  getDefaultAssetForNetwork,
  getAssetDecimals,
  toSmallestUnit,
  getKnownAssetDecimals,
  toSmallestUnitExact,
  fromSmallestUnitExact,
} from './assets.js';
import { addDecimals, subtractDecimals } from '../utils/exact-decimal.js';
import { normalizePaymentMoney, verifySettlementBinding } from './payment-money.js';
import { payDocument } from './document-payments.js';

/**
 * Create an A2A commerce service instance
 *
 * @param {Object} commerce - The Commerce instance from stateset-embedded
 * @param {Object} config - Agent configuration
 * @param {string} config.agentId - This agent's ID
 * @param {string} config.walletAddress - This agent's wallet address
 * @param {Object} config.signingKey - Ed25519 signing key { privateKey, publicKey }
 * @param {Object} [config.sequencerClient] - Sequencer client for settlement
 * @param {string} [config.tenantId] - Tenant ID for sequencer
 * @param {string} [config.storeId] - Store ID for sequencer
 */
export function createA2AService(commerce, config) {
  commerce = adaptCommerceApis(commerce, ['a2a', 'x402']);

  const {
    agentId,
    walletAddress,
    signingKey,
    sequencerClient,
    tenantId,
    storeId,
    defaultNetwork = DEFAULT_NETWORK,
    defaultAsset: requestedDefaultAsset,
    receiveAddressForNetwork,
  } = config;
  const defaultAsset = requestedDefaultAsset || getDefaultAssetForNetwork(defaultNetwork);

  if (!walletAddress) {
    throw new Error('walletAddress is required for A2A service');
  }

  function getX402Api() {
    return resolveCommerceApi(commerce, 'x402');
  }

  function firstDefined(record, keys) {
    if (!record || typeof record !== 'object') return undefined;
    for (const key of keys) {
      if (record[key] !== undefined && record[key] !== null) {
        return record[key];
      }
    }
    return undefined;
  }

  function normalizeX402Intent(intent) {
    return {
      id: firstDefined(intent, ['id']),
      payerAddress: firstDefined(intent, ['payerAddress', 'payer_address']),
      payeeAddress: firstDefined(intent, ['payeeAddress', 'payee_address']),
      amount: firstDefined(intent, ['amount']),
      asset: firstDefined(intent, ['asset']),
      network: firstDefined(intent, ['network']),
      chainId: firstDefined(intent, ['chainId', 'chain_id']),
      validUntil: firstDefined(intent, ['validUntil', 'valid_until']),
      nonce: firstDefined(intent, ['nonce']),
      signingHash: firstDefined(intent, ['signingHash', 'signing_hash']),
      payerSignature: firstDefined(intent, ['payerSignature', 'payer_signature']),
      payerPublicKey: firstDefined(intent, ['payerPublicKey', 'payer_public_key']),
      idempotencyKey: firstDefined(intent, ['idempotencyKey', 'idempotency_key']),
      resourceUri: firstDefined(intent, ['resourceUri', 'resource_uri']),
      resourceMethod: firstDefined(intent, ['resourceMethod', 'resource_method']),
      description: firstDefined(intent, ['description']),
      merchantId: firstDefined(intent, ['merchantId', 'merchant_id']),
      metadata: firstDefined(intent, ['metadata']),
    };
  }

  function toBytes32(value) {
    if (Buffer.isBuffer(value)) {
      return value.length === 32 ? value : null;
    }
    if (typeof value !== 'string') return null;
    const normalized = value.startsWith('0x') ? value.slice(2) : value;
    if (!/^[a-fA-F0-9]{64}$/.test(normalized)) {
      return null;
    }
    return Buffer.from(normalized, 'hex');
  }

  function buildCreateIntentInput({
    payerAddress,
    payeeAddress,
    amount,
    asset,
    network,
    description,
    idempotencyKey,
  }) {
    return {
      payerAddress,
      payer_address: payerAddress,
      payeeAddress,
      payee_address: payeeAddress,
      amount,
      asset,
      network,
      description,
      idempotencyKey,
      idempotency_key: idempotencyKey,
    };
  }

  function buildSignIntentInput({ intentId, signature, publicKey }) {
    return {
      intentId,
      intent_id: intentId,
      signature,
      publicKey,
      public_key: publicKey,
    };
  }

  function buildSequencerPaymentIntentPayload(intent, overrides = {}) {
    const normalized = normalizeX402Intent(intent);
    const payload = {
      tenant_id: tenantId,
      store_id: storeId,
      agent_id: agentId,
      intent_id: normalized.id,
      payer_address: normalized.payerAddress,
      payee_address: normalized.payeeAddress,
      amount: normalized.amount,
      asset: normalized.asset,
      network: normalized.network,
      valid_until: normalized.validUntil,
      nonce: normalized.nonce,
      signing_hash: normalized.signingHash,
      payer_signature: normalized.payerSignature,
      payer_public_key: normalized.payerPublicKey,
      resource_uri: normalized.resourceUri,
      resource_method: normalized.resourceMethod,
      description: normalized.description,
      merchant_id: normalized.merchantId,
      idempotency_key: normalized.idempotencyKey,
      metadata: normalized.metadata ?? null,
      ...overrides,
    };
    return Object.fromEntries(Object.entries(payload).filter(([, value]) => value !== undefined));
  }

  async function signIntentForSequencer(x402, intent) {
    const normalized = normalizeX402Intent(intent);
    const privateKey = toBytes32(signingKey?.privateKey);
    const publicKey = toBytes32(signingKey?.publicKey);

    if (privateKey && publicKey) {
      const signingHash =
        normalized.signingHash ||
        hashToHex(
          computeX402SigningHash({
            payerAddress: normalized.payerAddress,
            payeeAddress: normalized.payeeAddress,
            amount: normalized.amount,
            asset: normalized.asset,
            network: normalized.network,
            chainId: normalized.chainId,
            validUntil: normalized.validUntil,
            nonce: normalized.nonce,
            resourceUri: normalized.resourceUri,
            resourceMethod: normalized.resourceMethod,
          }),
        );
      const signature = hashToHex(
        signX402Hash(Buffer.from(String(signingHash).replace(/^0x/, ''), 'hex'), privateKey),
      );
      return x402.signIntent(
        String(normalized.id),
        buildSignIntentInput({
          intentId: String(normalized.id),
          signature,
          publicKey: hashToHex(publicKey),
        }),
      );
    }

    // Compatibility path for existing test doubles and custom wrappers that
    // derive signatures inside signIntent from raw key material.
    return x402.signIntent(String(normalized.id), signingKey);
  }

  function normalizeAcceptedNetworks(value) {
    if (Array.isArray(value) && value.length > 0) {
      return value;
    }
    if (typeof value === 'string' && value.length > 0) {
      try {
        const parsed = JSON.parse(value);
        if (Array.isArray(parsed) && parsed.length > 0) {
          return parsed;
        }
      } catch (_err) {
        void _err;
      }
      return [value];
    }
    return [defaultNetwork];
  }

  function parseMetadata(value) {
    if (!value) return null;
    if (typeof value === 'object') return value;
    if (typeof value !== 'string') return null;
    try {
      const parsed = JSON.parse(value);
      return parsed && typeof parsed === 'object' ? parsed : null;
    } catch {
      return null;
    }
  }

  function mergeMetadata(value, additions) {
    const metadata = { ...(parseMetadata(value) || {}) };
    for (const [key, nextValue] of Object.entries(additions || {})) {
      if (nextValue !== undefined && nextValue !== null && nextValue !== '') {
        metadata[key] = nextValue;
      }
    }
    return Object.keys(metadata).length > 0 ? JSON.stringify(metadata) : null;
  }

  function parsePaymentAddresses(value) {
    const parsed = parseMetadata(value);
    if (!parsed || Array.isArray(parsed)) return null;
    return parsed;
  }

  function selectPaymentAddress(agentRef, network = defaultNetwork) {
    const paymentAddresses = parsePaymentAddresses(
      agentRef?.payment_addresses || agentRef?.paymentAddresses,
    );
    if (paymentAddresses?.[network]) {
      return paymentAddresses[network];
    }
    return agentRef?.wallet_address || agentRef?.walletAddress || agentRef?.address || null;
  }

  async function getOwnPaymentAddress(network = defaultNetwork) {
    if (typeof receiveAddressForNetwork === 'function') {
      try {
        const resolved = await receiveAddressForNetwork(network);
        if (resolved) return resolved;
      } catch {
        // Ignore and fall back to the identity wallet.
      }
    }
    return walletAddress;
  }

  function canAccessPayment(payment) {
    if (!payment) return false;
    if (payment.sender_address === walletAddress || payment.recipient_address === walletAddress) {
      return true;
    }
    if (
      agentId &&
      (payment.sender_agent_id === agentId || payment.recipient_agent_id === agentId)
    ) {
      return true;
    }
    return false;
  }

  async function getStoredPaymentForAgent(paymentId) {
    const payment = await commerce.a2a().getPayment(paymentId);
    if (!payment || !canAccessPayment(payment)) {
      throw new Error('Payment not found');
    }
    return payment;
  }

  function getFinalityTracker() {
    return commerce?._finalityTracker || null;
  }

  function getTrackedFinality(intentId) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId) return null;
    try {
      return tracker.getSettlementStatus(intentId);
    } catch {
      return null;
    }
  }

  function syncTrackedSettlement({
    intentId,
    txHash,
    chainId,
    blockNumber = 0,
    confirmations = 0,
  }) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId || !txHash || !chainId) {
      return null;
    }

    if (!getTrackedFinality(intentId)) {
      try {
        tracker.trackSettlement(intentId, txHash, chainId, blockNumber || 0);
      } catch {
        // Ignore duplicate/invalid tracking attempts and fall through.
      }
    }

    const safeConfirmations = Math.max(0, Number(confirmations || 0));
    const latestBlock =
      blockNumber && safeConfirmations > 0 ? blockNumber + safeConfirmations - 1 : blockNumber || 0;

    try {
      tracker.updateConfirmations(intentId, safeConfirmations, latestBlock);
    } catch {
      // Ignore tracker update failures and return best-effort status below.
    }

    return getTrackedFinality(intentId);
  }

  function markTrackedSettlementFailed(intentId, reason) {
    const tracker = getFinalityTracker();
    if (!tracker || !intentId) {
      return null;
    }

    if (!getTrackedFinality(intentId)) {
      return null;
    }

    try {
      return tracker.markFailed(intentId, reason);
    } catch {
      return getTrackedFinality(intentId);
    }
  }

  function hydrateTrackedSettlementFromPayment(payment) {
    if (!payment) return null;
    const metadata = parseMetadata(payment.metadata);

    if (!payment.tx_hash || !payment.network || metadata?.simulated === true) {
      return getTrackedFinality(payment.id);
    }

    if (payment.status === 'failed') {
      syncTrackedSettlement({
        intentId: payment.id,
        txHash: payment.tx_hash,
        chainId: payment.network,
        blockNumber: payment.block_number ?? 0,
        confirmations:
          metadata?.confirmations !== undefined && metadata?.confirmations !== null
            ? Number(metadata.confirmations)
            : 0,
      });
      return markTrackedSettlementFailed(
        payment.id,
        metadata?.settlement_error || 'payment_failed',
      );
    }

    return syncTrackedSettlement({
      intentId: payment.id,
      txHash: payment.tx_hash,
      chainId: payment.network,
      blockNumber: payment.block_number ?? 0,
      confirmations:
        metadata?.confirmations !== undefined && metadata?.confirmations !== null
          ? Number(metadata.confirmations)
          : 0,
    });
  }

  /**
   * Resolve an agent reference to a wallet address
   * Accepts: agent ID, wallet address, or agent card object
   */
  async function resolveAgentAddress(agentRef, network = defaultNetwork) {
    if (!agentRef) {
      throw new Error('Agent reference is required');
    }

    const x402 = getX402Api();

    if (typeof agentRef === 'string') {
      // Try to look up as agent ID (UUID format)
      if (agentRef.includes('-') && agentRef.length === 36) {
        const agent = await x402.getAgent(agentRef);
        if (agent) {
          return {
            address: agent.wallet_address,
            paymentAddress: selectPaymentAddress(agent, network),
            agentId: agent.id,
          };
        }
      }

      // Prefer a registered agent card over treating the value as a raw address.
      const agentByWallet = await x402.getAgentByWallet(agentRef);
      if (agentByWallet) {
        return {
          address: agentByWallet.wallet_address,
          paymentAddress: selectPaymentAddress(agentByWallet, network),
          agentId: agentByWallet.id,
        };
      }

      // Fall back to a raw chain address.
      return { address: agentRef, paymentAddress: agentRef, agentId: null };
    }

    // If it's an agent card object
    if (
      agentRef.wallet_address ||
      agentRef.walletAddress ||
      agentRef.address ||
      agentRef.paymentAddress
    ) {
      return {
        address: agentRef.wallet_address || agentRef.walletAddress || agentRef.address,
        paymentAddress: agentRef.paymentAddress || selectPaymentAddress(agentRef, network),
        agentId: agentRef.id || agentRef.agentId || null,
      };
    }

    throw new Error(`Cannot resolve agent reference: ${JSON.stringify(agentRef)}`);
  }

  /**
   * Pay another agent directly
   *
   * @param {Object} params - Payment parameters
   * @param {string} params.to - Recipient agent ID, wallet address, or agent card
   * @param {number} params.amount - Amount to pay (human-readable, e.g., 10.00)
   * @param {string} [params.asset] - Asset to pay with (default: runtime payment asset)
   * @param {string} [params.network] - Network for settlement
   * @param {string} [params.memo] - Payment memo/description
   * @param {string} [params.referenceType] - Type of reference (quote, order, etc.)
   * @param {string} [params.referenceId] - Reference ID
   * @param {string} [params.idempotencyKey] - Idempotency key for deduplication
   * @returns {Promise<Object>} Payment result
   */
  async function pay(params) {
    const {
      to,
      amount,
      asset = defaultAsset,
      network = defaultNetwork,
      memo,
      referenceType,
      referenceId,
      referenceFingerprint,
      idempotencyKey,
    } = params;

    if (!to) {
      throw new Error('Recipient (to) is required');
    }
    if (amount === undefined || amount === null) {
      throw new Error('Amount is required');
    }
    if (amount <= 0) {
      throw new Error('Amount must be positive');
    }

    if (
      (typeof idempotencyKey !== 'string' || !idempotencyKey.trim()) &&
      (await commerce.a2a().getPaymentBudgetStatus?.())
    ) {
      throw new Error('Governed payments require a stable idempotencyKey');
    }

    const recipient = await resolveAgentAddress(to, network);
    const decimals = getKnownAssetDecimals(asset);
    const amountSmallest = toSmallestUnitExact(amount, decimals).toString();
    // The current native x402 binding takes a JS number. Keep its boundary
    // explicit until it gains a wide-integer contract; direct chain adapters
    // and local payment records accept the full exact amount below.
    const intentAmount = sequencerClient && signingKey ? toSmallestUnit(amount, decimals) : null;
    const now = new Date().toISOString();
    const paymentId = randomUUID();

    // Create payment record
    const payment = {
      id: paymentId,
      status: 'pending',
      sender_agent_id: agentId,
      sender_address: walletAddress,
      recipient_agent_id: recipient.agentId,
      recipient_address: recipient.paymentAddress || recipient.address,
      amount: amountSmallest,
      amount_decimal: fromSmallestUnitExact(amountSmallest, decimals),
      asset_decimals: decimals,
      money_status: 'exact',
      asset: asset.toUpperCase(),
      network: network.trim().toLowerCase(),
      memo: memo || null,
      reference_type: referenceType || null,
      reference_id: referenceId || null,
      reference_fingerprint: referenceFingerprint || null,
      idempotency_key: idempotencyKey || `a2a-pay-${paymentId}`,
      intent_id: null,
      tx_hash: null,
      block_number: null,
      metadata: null,
      created_at: now,
      updated_at: now,
      completed_at: null,
    };

    // Store the payment record
    const persisted = await commerce.a2a().createPayment(payment);
    if (!persisted?.id) throw new Error('Payment store did not return a durable payment');
    if (persisted.id !== paymentId) {
      return {
        success: persisted.status !== 'failed',
        payment: formatPayment(persisted),
        replayed: true,
        reconciliationRequired: ['processing', 'unknown'].includes(persisted.status),
      };
    }

    // If we have a sequencer client, create and submit the x402 payment intent
    if (sequencerClient && signingKey) {
      if (typeof commerce.a2a().claimPayment !== 'function') {
        throw new Error('Payment store must support durable payment claims');
      }
      if (!(await commerce.a2a().claimPayment(paymentId))) {
        throw new Error('Payment is already claimed; reconcile its existing attempt');
      }
      let submissionStarted = false;
      try {
        const authority = await commerce.a2a().getPaymentExecutionContext?.(paymentId);
        if (authority) {
          if (typeof sequencerClient.getAssetIdentity !== 'function')
            throw new Error('Sequencer adapter must verify its asset identity');
          verifySettlementBinding(
            authority.binding,
            await sequencerClient.getAssetIdentity(asset, network),
            network,
          );
        }
        const x402 = getX402Api();
        // Create x402 payment intent
        const intent = await x402.createIntent(
          buildCreateIntentInput({
            payerAddress: walletAddress,
            payeeAddress: recipient.paymentAddress || recipient.address,
            amount: intentAmount,
            asset,
            network,
            description: memo,
            idempotencyKey: payment.idempotency_key,
          }),
        );

        // Sign the intent
        const signedIntent = await signIntentForSequencer(x402, intent);
        const submissionIntent = { ...intent, ...signedIntent };

        // Persist the effect identity before any remote commitment. A lost
        // response must leave enough evidence for an authoritative lookup.
        await commerce.a2a().updatePayment(paymentId, { intent_id: intent.id });

        // Submit to sequencer
        submissionStarted = true;
        await sequencerClient.submitPaymentIntent(
          buildSequencerPaymentIntentPayload(submissionIntent),
        );

        // Update payment with intent info
        await commerce.a2a().updatePayment(paymentId, {
          status: 'submitted',
          intent_id: intent.id,
        });

        payment.status = 'submitted';
        payment.intent_id = intent.id;

        // Optionally wait for settlement
        // For now, we return after submission

        return {
          success: true,
          payment: formatPayment(payment),
          intent: {
            id: intent.id,
            signingHash: normalizeX402Intent(submissionIntent).signingHash,
          },
        };
      } catch (error) {
        // Update payment as failed
        await commerce.a2a().updatePayment(paymentId, {
          status: submissionStarted ? 'unknown' : 'failed',
          metadata: JSON.stringify({ error: error.message }),
        });

        throw new Error(
          `Payment ${submissionStarted ? 'outcome unknown; reconciliation required' : 'failed'}: ${error.message}`,
        );
      }
    }

    // Without sequencer, just record the intent locally
    // The payment will be settled out-of-band
    return {
      success: true,
      payment: formatPayment(payment),
      note: 'Payment recorded locally. Connect sequencer for on-chain settlement.',
    };
  }

  /**
   * Request payment from another agent
   *
   * @param {Object} params - Request parameters
   * @param {string} [params.from] - Payer agent (optional - open request if not specified)
   * @param {number} params.amount - Amount to request
   * @param {string} params.description - What the payment is for
   * @param {string} [params.asset] - Asset to request
   * @param {string} [params.network] - Preferred settlement network
   * @param {Array} [params.lineItems] - Itemized breakdown
   * @param {number} [params.expiresInHours] - Hours until expiry (default: 24)
   * @param {boolean} [params.allowPartial] - Allow partial payments
   * @param {string} [params.callbackUrl] - Webhook URL for payment notifications
   * @returns {Promise<Object>} Payment request
   */
  async function requestPayment(params) {
    const {
      from,
      amount,
      description,
      asset = defaultAsset,
      network = defaultNetwork,
      lineItems,
      expiresInHours = 24,
      allowPartial = false,
      minimumAmount,
      callbackUrl,
      metadata,
    } = params;

    if (!description) {
      throw new Error('Description is required');
    }
    if (amount === undefined || amount === null) {
      throw new Error('Amount is required');
    }

    let payer = null;
    if (from) {
      payer = await resolveAgentAddress(from, network);
    }

    const requesterPaymentAddress = await getOwnPaymentAddress(network);

    const decimals = getKnownAssetDecimals(asset);
    const amountSmallest = toSmallestUnitExact(amount, decimals).toString();
    const now = new Date();
    const expiresAt = new Date(now.getTime() + expiresInHours * 60 * 60 * 1000);

    const request = {
      id: randomUUID(),
      status: 'pending',
      requester_agent_id: agentId,
      requester_address: walletAddress,
      payer_agent_id: payer?.agentId || null,
      payer_address: payer?.address || null,
      amount: amountSmallest,
      amount_decimal: fromSmallestUnitExact(amountSmallest, decimals),
      asset_decimals: decimals,
      money_status: 'exact',
      asset: asset.toUpperCase(),
      accepted_networks: [network],
      description,
      line_items: lineItems ? JSON.stringify(lineItems) : null,
      reference_type: null,
      reference_id: null,
      expires_at: expiresAt.toISOString(),
      allow_partial: allowPartial,
      minimum_amount:
        minimumAmount !== undefined && minimumAmount !== null
          ? toSmallestUnitExact(minimumAmount, decimals).toString()
          : null,
      amount_paid: '0',
      payment_ids: [],
      callback_url: callbackUrl || null,
      metadata: mergeMetadata(metadata, {
        requester_payment_address: requesterPaymentAddress,
      }),
      created_at: now.toISOString(),
      updated_at: now.toISOString(),
      paid_at: null,
    };

    await commerce.a2a().createPaymentRequest(request);

    return {
      success: true,
      request: formatPaymentRequest(request),
      paymentUrl: `a2a://pay/${request.id}`,
    };
  }

  /**
   * Pay a payment request
   *
   * @param {string} requestId - Payment request ID
   * @param {Object} [options] - Payment options
   * @param {number} [options.amount] - Amount to pay (for partial payments)
   * @returns {Promise<Object>} Payment result
   */
  async function payRequest(requestId, options = {}) {
    return payDocument({
      commerce,
      walletAddress,
      pay,
      type: 'payment_request',
      id: requestId,
      options,
    });
  }

  /**
   * Request a quote from another agent
   *
   * @param {Object} params - Quote request parameters
   * @param {string} params.seller - Seller agent ID or wallet
   * @param {Array} params.items - Items to quote
   * @param {string} [params.asset] - Preferred asset
   * @param {string} [params.network] - Preferred settlement network
   * @param {string} [params.message] - Message to seller
   * @returns {Promise<Object>} Quote request
   */
  async function requestQuote(params) {
    const {
      seller,
      items,
      asset = defaultAsset,
      network = defaultNetwork,
      message,
      metadata,
    } = params;

    if (!seller) {
      throw new Error('Seller is required');
    }
    if (!items || items.length === 0) {
      throw new Error('At least one item is required');
    }

    const sellerAgent = await resolveAgentAddress(seller, network);
    const now = new Date();
    const expiresAt = new Date(now.getTime() + 24 * 60 * 60 * 1000); // 24 hours

    // Convert items to quote format
    const quoteItems = items.map((item) => ({
      description: item.description || item.name,
      sku: item.sku || null,
      quantity: item.quantity ?? 1,
      unit_price: toSmallestUnitExact(
        item.unitPrice ?? '0',
        getKnownAssetDecimals(asset),
      ).toString(),
      metadata: item.metadata ? JSON.stringify(item.metadata) : null,
    }));

    for (const item of quoteItems) {
      if (!Number.isSafeInteger(item.quantity) || item.quantity <= 0)
        throw new Error('Quote quantity must be a positive safe integer');
    }
    const subtotal = quoteItems
      .reduce((sum, item) => sum + BigInt(item.unit_price) * BigInt(item.quantity), 0n)
      .toString();

    const quote = {
      id: randomUUID(),
      status: 'requested',
      buyer_agent_id: agentId,
      buyer_address: walletAddress,
      seller_agent_id: sellerAgent.agentId,
      seller_address: sellerAgent.address,
      items: quoteItems,
      subtotal,
      fees: '0',
      tax: '0',
      total: subtotal,
      total_decimal: fromSmallestUnitExact(subtotal, getKnownAssetDecimals(asset)),
      asset: asset.toUpperCase(),
      accepted_networks: [network],
      expires_at: expiresAt.toISOString(),
      terms: null,
      estimated_delivery: null,
      delivery_method: null,
      fulfillment_instructions: null,
      payment_id: null,
      payment_request_id: null,
      max_rounds: params.maxRounds ?? 5,
      request_message: message || null,
      response_message: null,
      metadata: mergeMetadata(metadata, {
        seller_payment_address: sellerAgent.paymentAddress || sellerAgent.address,
      }),
      created_at: now.toISOString(),
      quoted_at: null,
      accepted_at: null,
      fulfilled_at: null,
      updated_at: now.toISOString(),
    };

    await commerce.a2a().createQuote(quote);

    // Notification: seller is notified via webhook in the MCP tool layer
    // (see tools/a2a.js a2a_request_quote handler)

    return {
      success: true,
      quote: formatQuote(quote),
    };
  }

  /**
   * Provide a quote (seller responding to quote request)
   *
   * @param {string} quoteId - Quote ID to respond to
   * @param {Object} params - Quote parameters
   * @param {number} params.total - Total amount
   * @param {number} [params.fees] - Fees
   * @param {number} [params.tax] - Tax
   * @param {number} [params.expiresInHours] - Hours until quote expires
   * @param {string} [params.terms] - Terms and conditions
   * @param {string} [params.estimatedDelivery] - Estimated delivery time
   * @param {string} [params.message] - Message to buyer
   * @returns {Promise<Object>} Updated quote
   */
  async function provideQuote(quoteId, params) {
    const quote = await commerce.a2a().getQuote(quoteId);
    if (!quote) {
      throw new Error('Quote not found');
    }

    if (quote.status !== 'requested') {
      throw new Error(`Cannot provide quote in status: ${quote.status}`);
    }

    // Verify this agent is the seller
    if (quote.seller_address !== walletAddress) {
      throw new Error('Only the seller can provide a quote');
    }

    const {
      total,
      fees = 0,
      tax = 0,
      expiresInHours = 48,
      terms,
      estimatedDelivery,
      message,
    } = params;

    const decimals = getKnownAssetDecimals(quote.asset);
    const totalSmallest = toSmallestUnitExact(total, decimals).toString();
    const feesSmallest = toSmallestUnitExact(fees, decimals).toString();
    const taxSmallest = toSmallestUnitExact(tax, decimals).toString();
    const now = new Date();
    const expiresAt = new Date(now.getTime() + expiresInHours * 60 * 60 * 1000);

    await commerce.a2a().updateQuote(quoteId, {
      status: 'quoted',
      total: totalSmallest,
      total_decimal: fromSmallestUnitExact(totalSmallest, decimals),
      subtotal: (BigInt(totalSmallest) - BigInt(feesSmallest) - BigInt(taxSmallest)).toString(),
      fees: feesSmallest,
      tax: taxSmallest,
      expires_at: expiresAt.toISOString(),
      terms: terms || null,
      estimated_delivery: estimatedDelivery || null,
      response_message: message || null,
      quoted_at: now.toISOString(),
      updated_at: now.toISOString(),
    });

    const updatedQuote = await commerce.a2a().getQuote(quoteId);

    return {
      success: true,
      quote: formatQuote(updatedQuote),
    };
  }

  /**
   * Accept a quote and pay
   *
   * @param {string} quoteId - Quote ID to accept
   * @returns {Promise<Object>} Payment result
   */
  async function acceptQuote(quoteId) {
    return payDocument({ commerce, walletAddress, pay, type: 'quote', id: quoteId });
  }

  /**
   * Counter-offer a quote (buyer proposes a different price)
   *
   * @param {string} quoteId - Quote ID to counter
   * @param {Object} params - Counter-offer parameters
   * @param {number} params.total - Proposed total amount
   * @param {string} [params.message] - Message to seller
   * @returns {Promise<Object>} Updated quote with negotiation round
   */
  async function counterQuote(quoteId, params) {
    const { total, message } = params;

    const quote = await commerce.a2a().getQuote(quoteId);
    if (!quote) {
      throw new Error('Quote not found');
    }

    if (quote.status !== 'quoted') {
      throw new Error(`Cannot counter a quote in status: ${quote.status}. Must be 'quoted'.`);
    }

    // Verify this agent is the buyer
    if (quote.buyer_address !== walletAddress) {
      throw new Error('Only the buyer can counter a quote');
    }

    const maxRounds = quote.max_rounds || 5;
    const counterCount = quote.counter_count || 0;

    if (counterCount >= maxRounds) {
      throw new Error(
        `Maximum negotiation rounds reached (${maxRounds}). Accept, decline, or start a new quote.`,
      );
    }

    if (new Date(quote.expires_at) < new Date()) {
      throw new Error('Quote has expired');
    }

    const decimals = getKnownAssetDecimals(quote.asset);
    const totalSmallest = toSmallestUnitExact(total, decimals).toString();
    const now = new Date().toISOString();
    const newRound = counterCount + 1;

    // Build negotiation history
    const history = Array.isArray(quote.negotiation_history) ? quote.negotiation_history : [];
    history.push({
      round: newRound,
      type: 'counter',
      from: 'buyer',
      amount: fromSmallestUnitExact(totalSmallest, decimals),
      message: message || null,
      timestamp: now,
    });

    await commerce.a2a().updateQuote(quoteId, {
      status: 'counter_offered',
      subtotal: (
        BigInt(totalSmallest) -
        BigInt(quote.fees || '0') -
        BigInt(quote.tax || '0')
      ).toString(),
      total: totalSmallest,
      total_decimal: fromSmallestUnitExact(totalSmallest, decimals),
      counter_count: newRound,
      negotiation_history: history,
      updated_at: now,
    });

    const updated = await commerce.a2a().getQuote(quoteId);

    return {
      success: true,
      quote: formatQuote(updated),
      round: newRound,
    };
  }

  /**
   * Revise a quote after a counter-offer (seller adjusts price)
   *
   * @param {string} quoteId - Quote ID to revise
   * @param {Object} params - Revision parameters
   * @param {number} params.total - Revised total amount
   * @param {number} [params.fees] - Revised fees
   * @param {number} [params.tax] - Revised tax
   * @param {string} [params.message] - Message to buyer
   * @returns {Promise<Object>} Updated quote with negotiation round
   */
  async function reviseQuote(quoteId, params) {
    const { total, fees = 0, tax = 0, message } = params;

    const quote = await commerce.a2a().getQuote(quoteId);
    if (!quote) {
      throw new Error('Quote not found');
    }

    if (quote.status !== 'counter_offered') {
      throw new Error(
        `Cannot revise a quote in status: ${quote.status}. Must be 'counter_offered'.`,
      );
    }

    // Verify this agent is the seller
    if (quote.seller_address !== walletAddress) {
      throw new Error('Only the seller can revise a quote');
    }

    if (new Date(quote.expires_at) < new Date()) {
      throw new Error('Quote has expired');
    }

    const decimals = getKnownAssetDecimals(quote.asset);
    const totalSmallest = toSmallestUnitExact(total, decimals).toString();
    const feesSmallest = toSmallestUnitExact(fees, decimals).toString();
    const taxSmallest = toSmallestUnitExact(tax, decimals).toString();
    const now = new Date().toISOString();
    const counterCount = quote.counter_count || 0;
    const newRound = counterCount + 1;

    // Build negotiation history
    const history = Array.isArray(quote.negotiation_history) ? quote.negotiation_history : [];
    history.push({
      round: newRound,
      type: 'revision',
      from: 'seller',
      amount: fromSmallestUnitExact(totalSmallest, decimals),
      fees: fromSmallestUnitExact(feesSmallest, decimals),
      tax: fromSmallestUnitExact(taxSmallest, decimals),
      message: message || null,
      timestamp: now,
    });

    await commerce.a2a().updateQuote(quoteId, {
      status: 'quoted',
      total: totalSmallest,
      total_decimal: fromSmallestUnitExact(totalSmallest, decimals),
      subtotal: (BigInt(totalSmallest) - BigInt(feesSmallest) - BigInt(taxSmallest)).toString(),
      fees: feesSmallest,
      tax: taxSmallest,
      counter_count: newRound,
      negotiation_history: history,
      quoted_at: now,
      updated_at: now,
    });

    const updated = await commerce.a2a().getQuote(quoteId);

    return {
      success: true,
      quote: formatQuote(updated),
      round: newRound,
    };
  }

  /**
   * Decline a quote
   *
   * @param {string} quoteId - Quote ID to decline
   * @param {string} [reason] - Reason for declining
   * @returns {Promise<Object>} Result
   */
  async function declineQuote(quoteId, reason) {
    const quote = await commerce.a2a().getQuote(quoteId);
    if (!quote) {
      throw new Error('Quote not found');
    }

    if (quote.buyer_address !== walletAddress) {
      throw new Error('Only the buyer can decline a quote');
    }

    await commerce.a2a().updateQuote(quoteId, {
      status: 'declined',
      metadata: reason ? JSON.stringify({ declineReason: reason }) : null,
      updated_at: new Date().toISOString(),
    });

    return {
      success: true,
      quote: {
        id: quoteId,
        status: 'declined',
      },
    };
  }

  /**
   * Mark a quote as fulfilled
   *
   * @param {string} quoteId - Quote ID
   * @returns {Promise<Object>} Result
   */
  async function fulfillQuote(quoteId) {
    const quote = await commerce.a2a().getQuote(quoteId);
    if (!quote) {
      throw new Error('Quote not found');
    }

    if (quote.status !== 'accepted') {
      throw new Error(`Cannot fulfill quote in status: ${quote.status}`);
    }

    if (quote.seller_address !== walletAddress) {
      throw new Error('Only the seller can mark a quote as fulfilled');
    }

    await commerce.a2a().updateQuote(quoteId, {
      status: 'fulfilled',
      fulfilled_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    });

    return {
      success: true,
      quote: {
        id: quoteId,
        status: 'fulfilled',
      },
    };
  }

  /**
   * Get payment history
   *
   * @param {Object} [filter] - Filter options
   * @returns {Promise<Array>} Payments
   */
  async function getPayments(filter = {}) {
    const payments = await commerce.a2a().listPayments({
      ...filter,
      sender_address: filter.sent ? walletAddress : filter.sender_address,
      recipient_address: filter.received ? walletAddress : filter.recipient_address,
    });

    if (!filter.refreshOnChain) {
      return payments.map(formatPayment);
    }

    return Promise.all(
      payments.map(async (payment) => {
        const metadata = parseMetadata(payment.metadata);
        const shouldRefresh =
          payment.tx_hash &&
          payment.network &&
          payment.status === 'submitted' &&
          metadata?.simulated !== true;

        if (!shouldRefresh) {
          return formatPayment(payment);
        }

        const result = await refreshPayment(payment.id);
        if (result.success) {
          return result.payment;
        }

        return {
          ...result.payment,
          refreshError: result.error || null,
          finality: result.finality || result.payment?.finality || null,
        };
      }),
    );
  }

  /**
   * Get a single payment by ID.
   *
   * @param {string} paymentId - Payment ID
   * @returns {Promise<Object>} Payment
   */
  async function getPayment(paymentId) {
    if (!paymentId) {
      throw new Error('paymentId is required');
    }
    const payment = await getStoredPaymentForAgent(paymentId);
    return formatPayment(payment);
  }

  /**
   * Refresh a payment's on-chain status from the underlying network.
   *
   * @param {string} paymentId - Payment ID
   * @returns {Promise<Object>} Refreshed payment result
   */
  async function refreshPayment(paymentId) {
    if (!paymentId) {
      throw new Error('paymentId is required');
    }

    const payment = await getStoredPaymentForAgent(paymentId);
    const metadata = parseMetadata(payment.metadata);

    if (!payment.tx_hash || !payment.network) {
      return {
        success: true,
        refreshed: false,
        reason: 'payment_not_submitted',
        payment: formatPayment(payment),
        onChain: null,
        finality: getTrackedFinality(payment.id),
      };
    }

    if (metadata?.simulated === true) {
      return {
        success: true,
        refreshed: false,
        reason: 'simulated_payment',
        payment: formatPayment(payment),
        onChain: {
          txHash: payment.tx_hash,
          chainId: payment.network,
          confirmed: payment.status === 'completed',
          final: payment.status === 'completed',
          confirmations:
            metadata?.confirmations !== undefined && metadata?.confirmations !== null
              ? Number(metadata.confirmations)
              : null,
          requiredConfirmations: null,
          blockNumber: payment.block_number ?? null,
        },
        finality: getTrackedFinality(payment.id),
      };
    }

    const { getChain, getExplorerTxUrl, getTransactionStatus } = await import('../chains/index.js');
    const chain = getChain(payment.network);
    const requiredConfirmations = chain?.confirmations || chain?.executionConfirmations || 1;
    let status = null;
    try {
      status = await getTransactionStatus(payment.tx_hash, payment.network);
    } catch (error) {
      if (/status lookup requires a wallet-enabled JSON-RPC endpoint/i.test(error.message || '')) {
        return {
          success: true,
          refreshed: false,
          reason: 'status_unavailable',
          error: error.message,
          payment: formatPayment(payment),
          onChain: null,
          finality: hydrateTrackedSettlementFromPayment(payment),
        };
      }

      const updatedAt = new Date().toISOString();
      await commerce.a2a().updatePayment(paymentId, {
        metadata: mergeMetadata(payment.metadata, {
          status_lookup_error: error.message,
          chain_id: payment.network,
          simulated: metadata?.simulated ?? false,
        }),
        updated_at: updatedAt,
      });
      const finality = hydrateTrackedSettlementFromPayment(payment);
      const storedPayment = await getStoredPaymentForAgent(paymentId);
      return {
        success: false,
        refreshed: false,
        reason: 'status_unavailable',
        error: error.message,
        payment: formatPayment(storedPayment),
        onChain: null,
        finality,
      };
    }
    const confirmations = Number(status?.confirmations || 0);
    const final = Boolean(status?.confirmed && confirmations >= requiredConfirmations);
    const nextStatus =
      final || payment.status === 'completed'
        ? 'completed'
        : payment.tx_hash
          ? 'submitted'
          : payment.status;
    const updatedAt = new Date().toISOString();

    await commerce.a2a().updatePayment(paymentId, {
      status: nextStatus,
      block_number:
        status?.blockNumber !== undefined && status?.blockNumber !== null
          ? status.blockNumber
          : payment.block_number,
      completed_at: final
        ? payment.completed_at || status?.confirmedAt || updatedAt
        : payment.completed_at,
      metadata: mergeMetadata(payment.metadata, {
        status_lookup_error: null,
        explorer_url: metadata?.explorer_url || getExplorerTxUrl(payment.network, payment.tx_hash),
        confirmations,
        chain_id: payment.network,
        simulated: metadata?.simulated ?? false,
      }),
      updated_at: updatedAt,
    });

    const refreshedPayment = await getStoredPaymentForAgent(paymentId);
    const finality = syncTrackedSettlement({
      intentId: payment.id,
      txHash: payment.tx_hash,
      chainId: payment.network,
      blockNumber:
        status?.blockNumber !== undefined && status?.blockNumber !== null
          ? status.blockNumber
          : (payment.block_number ?? 0),
      confirmations,
    });

    return {
      success: true,
      refreshed: true,
      payment: formatPayment(refreshedPayment),
      onChain: {
        txHash: payment.tx_hash,
        chainId: payment.network,
        confirmed: Boolean(status?.confirmed),
        final,
        confirmations,
        requiredConfirmations,
        blockNumber:
          status?.blockNumber !== undefined && status?.blockNumber !== null
            ? status.blockNumber
            : (payment.block_number ?? null),
      },
      finality,
    };
  }

  /**
   * Get payment requests
   *
   * @param {Object} [filter] - Filter options
   * @returns {Promise<Array>} Payment requests
   */
  async function getPaymentRequests(filter = {}) {
    const requests = await commerce.a2a().listPaymentRequests({
      ...filter,
      requester_address: filter.created ? walletAddress : filter.requester_address,
      payer_address: filter.received ? walletAddress : filter.payer_address,
    });

    return requests.map(formatPaymentRequest);
  }

  /**
   * Get quotes
   *
   * @param {Object} [filter] - Filter options
   * @returns {Promise<Array>} Quotes
   */
  async function getQuotes(filter = {}) {
    const quotes = await commerce.a2a().listQuotes({
      ...filter,
      buyer_address: filter.asBuyer ? walletAddress : filter.buyer_address,
      seller_address: filter.asSeller ? walletAddress : filter.seller_address,
    });

    return quotes.map(formatQuote);
  }

  function createBalanceBucket() {
    return {
      totalSent: '0',
      totalReceived: '0',
      netFlow: '0',
      paymentCountSent: 0,
      paymentCountReceived: 0,
      paymentCount: 0,
    };
  }

  const addMoney = (a, b) => fromSmallestUnitExact(toSmallestUnitExact(addDecimals(a, b), 18), 18);
  const subtractMoney = (a, b) =>
    fromSmallestUnitExact(toSmallestUnitExact(subtractDecimals(a, b), 18), 18);

  function normalizeSummaryRows(rows = []) {
    return rows
      .map((row) => ({
        asset: row?.asset || null,
        network: row?.network || null,
        paymentCount: Number(row?.payment_count ?? row?.paymentCount ?? 0),
        totalAmount: addMoney('0', row?.total_amount ?? row?.totalAmount ?? row?.total ?? '0'),
      }))
      .filter((row) => row.asset && row.network);
  }

  function matchesPaymentSummaryFilter(payment, filter = {}) {
    return [
      'sender_address',
      'recipient_address',
      'sender_agent_id',
      'recipient_agent_id',
      'status',
      'asset',
      'network',
    ].every((field) => !filter[field] || payment[field] === filter[field]);
  }

  async function summarizePaymentsForFlow(filter = {}) {
    const store = commerce.a2a();
    if (typeof store.summarizePayments === 'function') {
      return normalizeSummaryRows(await store.summarizePayments(filter));
    }
    const grouped = new Map();
    const seen = new Set();
    // Page through custom stores instead of silently reporting a truncated total.
    const limit = 500;
    for (let offset = 0; ; offset += limit) {
      const payments = await store.listPayments({ ...filter, limit, offset });
      for (const payment of payments || []) {
        if (seen.has(payment.id)) throw new Error('Payment store did not honor summary pagination');
        seen.add(payment.id);
        if (!matchesPaymentSummaryFilter(payment, filter)) continue;
        normalizePaymentMoney(payment);
        const { asset, network } = payment;
        if (!asset || !network) throw new Error('Payment is missing its asset or network');
        const key = JSON.stringify([asset, network]);
        const group = grouped.get(key) || { asset, network, paymentCount: 0, totalAmount: '0' };
        group.paymentCount++;
        group.totalAmount = addMoney(group.totalAmount, payment.amount_decimal);
        grouped.set(key, group);
      }
      if (!payments || payments.length < limit) break;
    }
    return [...grouped.values()];
  }

  function buildBalanceBreakdown(sentRows, receivedRows) {
    const breakdownByAsset = Object.create(null);
    for (const [rows, direction] of [
      [sentRows, 'Sent'],
      [receivedRows, 'Received'],
    ]) {
      for (const row of rows) {
        const assetBucket = (breakdownByAsset[row.asset] ||= {
          ...createBalanceBucket(),
          networks: Object.create(null),
        });
        const networkBucket = (assetBucket.networks[row.network] ||= createBalanceBucket());
        networkBucket[`total${direction}`] = addMoney(
          networkBucket[`total${direction}`],
          row.totalAmount,
        );
        networkBucket[`paymentCount${direction}`] += row.paymentCount;
      }
    }
    const rails = [];
    for (const bucket of Object.values(breakdownByAsset)) {
      const networks = Object.values(bucket.networks);
      for (const network of networks) {
        network.netFlow = subtractMoney(network.totalReceived, network.totalSent);
        network.paymentCount = network.paymentCountSent + network.paymentCountReceived;
        rails.push(network);
      }
      bucket.aggregateTotalsMeaningful = networks.length <= 1;
      for (const field of ['totalSent', 'totalReceived', 'netFlow']) {
        bucket[field] = networks.length === 1 ? networks[0][field] : null;
      }
      for (const field of ['paymentCountSent', 'paymentCountReceived', 'paymentCount']) {
        bucket[field] = networks.reduce((sum, row) => sum + row[field], 0);
      }
    }
    const totals = createBalanceBucket();
    for (const field of ['totalSent', 'totalReceived', 'netFlow']) {
      totals[field] = rails.length > 1 ? null : rails[0]?.[field] || '0';
    }
    for (const field of ['paymentCountSent', 'paymentCountReceived', 'paymentCount']) {
      totals[field] = rails.reduce((sum, row) => sum + row[field], 0);
    }
    return {
      ...totals,
      breakdownByAsset,
      aggregateTotalsMeaningful: rails.length <= 1,
      assets: Object.keys(breakdownByAsset).sort(),
    };
  }

  /** Exact totals exist only for one asset/network; mixed rails have separate buckets. */
  async function getBalance(filter = {}) {
    const baseFilter = {
      status: 'completed',
      asset: filter.asset?.toUpperCase(),
      network: filter.network?.toLowerCase(),
    };
    const [sentRows, receivedRows] = await Promise.all([
      summarizePaymentsForFlow({ ...baseFilter, sender_address: walletAddress }),
      summarizePaymentsForFlow({ ...baseFilter, recipient_address: walletAddress }),
    ]);
    const summary = buildBalanceBreakdown(sentRows, receivedRows);
    return {
      walletAddress,
      agentId,
      ...summary,
      aggregateAsset: summary.aggregateTotalsMeaningful
        ? filter.asset || summary.assets[0] || null
        : null,
      asset: filter.asset || null,
      network: filter.network || null,
      summarySource:
        typeof commerce.a2a().summarizePayments === 'function'
          ? 'store_aggregate'
          : 'list_payments_fallback',
      breakdownByAsset: filter.includeBreakdown === false ? null : summary.breakdownByAsset,
    };
  }

  // Format functions for consistent output
  function formatPayment(p) {
    const decimals =
      p.asset_decimals ??
      (p.money_status === 'reconciliation_required' ? null : getKnownAssetDecimals(p.asset));
    const metadata = parseMetadata(p.metadata);
    const finality = hydrateTrackedSettlementFromPayment(p);
    return {
      id: p.id,
      status: p.status,
      from: p.sender_address,
      to: p.recipient_address,
      amount:
        p.amount_decimal !== null && p.amount_decimal !== undefined
          ? String(p.amount_decimal)
          : fromSmallestUnitExact(p.amount, decimals),
      amountSmallest: String(p.amount),
      assetDecimals: decimals,
      moneyStatus: p.money_status || 'legacy',
      reconciliationRequired:
        p.money_status === 'reconciliation_required' ||
        ['processing', 'unknown'].includes(p.status),
      intentId: p.intent_id || null,
      asset: p.asset,
      network: p.network,
      memo: p.memo,
      txHash: p.tx_hash,
      blockNumber: p.block_number ?? null,
      explorerUrl: metadata?.explorer_url || null,
      confirmations:
        metadata?.confirmations !== undefined && metadata?.confirmations !== null
          ? Number(metadata.confirmations)
          : null,
      chainId: metadata?.chain_id || p.network || null,
      simulated: metadata?.simulated ?? null,
      settlementError: metadata?.settlement_error || metadata?.error || null,
      statusLookupError: metadata?.status_lookup_error || null,
      finality,
      createdAt: p.created_at,
      completedAt: p.completed_at,
    };
  }

  function formatPaymentRequest(r) {
    const reconciliationRequired = r.money_status === 'reconciliation_required';
    const decimals = reconciliationRequired
      ? (r.asset_decimals ?? null)
      : getKnownAssetDecimals(r.asset);
    const acceptedNetworks = normalizeAcceptedNetworks(r.accepted_networks);
    const metadata = parseMetadata(r.metadata);
    return {
      id: r.id,
      status: r.status,
      from: r.requester_address,
      payer: r.payer_address,
      requesterPaymentAddress: metadata?.requester_payment_address || r.requester_address,
      amount: String(r.amount_decimal),
      assetDecimals: r.asset_decimals ?? decimals,
      moneyStatus: r.money_status || 'exact',
      reconciliationRequired,
      amountUnits: String(r.amount),
      amountPaidUnits: String(r.amount_paid),
      amountPaid: reconciliationRequired ? null : fromSmallestUnitExact(r.amount_paid, decimals),
      asset: r.asset,
      network: acceptedNetworks[0],
      acceptedNetworks,
      description: r.description,
      expiresAt: r.expires_at,
      allowPartial: r.allow_partial,
      createdAt: r.created_at,
      paidAt: r.paid_at,
    };
  }

  function formatQuote(q) {
    const reconciliationRequired = q.money_status === 'reconciliation_required';
    const decimals = reconciliationRequired
      ? (q.asset_decimals ?? null)
      : getKnownAssetDecimals(q.asset);
    const acceptedNetworks = normalizeAcceptedNetworks(q.accepted_networks);
    const metadata = parseMetadata(q.metadata);
    return {
      id: q.id,
      status: q.status,
      buyer: q.buyer_address,
      seller: q.seller_address,
      sellerPaymentAddress: metadata?.seller_payment_address || q.seller_address,
      items: q.items,
      subtotal: reconciliationRequired ? null : fromSmallestUnitExact(q.subtotal, decimals),
      fees: reconciliationRequired ? null : fromSmallestUnitExact(q.fees, decimals),
      tax: reconciliationRequired ? null : fromSmallestUnitExact(q.tax, decimals),
      total: String(q.total_decimal),
      totalUnits: String(q.total),
      reconciliationRequired,
      assetDecimals: q.asset_decimals ?? decimals,
      moneyStatus: q.money_status || 'exact',
      asset: q.asset,
      network: acceptedNetworks[0],
      acceptedNetworks,
      expiresAt: q.expires_at,
      terms: q.terms,
      estimatedDelivery: q.estimated_delivery,
      createdAt: q.created_at,
      quotedAt: q.quoted_at,
      acceptedAt: q.accepted_at,
      fulfilledAt: q.fulfilled_at,
    };
  }

  // ===========================================================================
  // Conditional Payments (escrow + x402 intent linking)
  // ===========================================================================

  /**
   * Create a conditional payment backed by escrow with optional x402 intent.
   * Combines escrow creation, funding, and x402 intent in one step.
   *
   * @param {Object} params
   * @param {string} params.sellerAddress - Seller wallet address
   * @param {number} params.amount - Payment amount (human-readable)
   * @param {string} [params.asset] - Asset (default: USDC)
   * @param {string} [params.network] - Network (default: set_chain)
   * @param {Array} [params.conditions] - Release conditions
   * @param {number} [params.expiresInHours] - Escrow expiry (default: 72)
   * @param {string} [params.quoteId] - Optional linked quote
   * @param {string} [params.memo] - Payment memo
   * @returns {Promise<Object>} Created escrow with intent details
   */
  async function createConditionalPayment(params) {
    const {
      sellerAddress,
      amount,
      asset = defaultAsset,
      network = defaultNetwork,
      conditions = [],
      expiresInHours = 72,
      quoteId,
      memo,
    } = params;

    if (!sellerAddress) throw new Error('sellerAddress is required');
    if (!amount || amount <= 0) throw new Error('amount must be positive');

    const decimals = getAssetDecimals(asset);
    const amountSmallest = toSmallestUnit(amount, decimals);
    const now = new Date();
    const expiresAt = new Date(now.getTime() + expiresInHours * 60 * 60 * 1000);

    // Build release conditions with defaults
    const releaseConditions = [...conditions];
    if (quoteId && !releaseConditions.some((c) => c.type === 'seller_fulfilled')) {
      releaseConditions.push({ type: 'seller_fulfilled', quoteId });
    }

    // Create escrow
    const escrow = await commerce.a2a().createEscrow({
      buyer_address: walletAddress,
      seller_address: sellerAddress,
      amount: amountSmallest,
      amount_decimal: amount,
      asset: asset.toUpperCase(),
      network,
      release_conditions: releaseConditions,
      expires_at: expiresAt.toISOString(),
      quote_id: quoteId || null,
      metadata: memo ? JSON.stringify({ memo }) : null,
    });

    // Create x402 payment intent if sequencer available
    let intentId = null;
    if (sequencerClient && signingKey) {
      try {
        const x402 = getX402Api();
        const intent = await x402.createIntent(
          buildCreateIntentInput({
            payerAddress: walletAddress,
            payeeAddress: sellerAddress,
            amount: amountSmallest,
            asset: asset.toUpperCase(),
            network,
            description: memo || `Conditional payment (escrow ${escrow.id})`,
          }),
        );
        intentId = intent.id;

        // Link intent to escrow
        await commerce.a2a().updateEscrow(escrow.id, { intent_id: intentId });
      } catch (err) {
        console.warn('x402 intent creation failed (escrow still created):', err.message);
      }
    }

    // Fund the escrow (transition to funded/active)
    await commerce.a2a().updateEscrow(escrow.id, {
      status: 'funded',
      funded_at: now.toISOString(),
    });

    const funded = await commerce.a2a().getEscrow(escrow.id);

    return {
      success: true,
      escrow: {
        id: funded.id,
        status: funded.status,
        buyerAddress: funded.buyer_address,
        sellerAddress: funded.seller_address,
        amount,
        asset: funded.asset,
        network: funded.network,
        conditions: funded.release_conditions,
        expiresAt: funded.expires_at,
        intentId,
        createdAt: funded.created_at,
      },
    };
  }

  /**
   * Check if all conditions for a conditional payment are met.
   *
   * @param {string} escrowId - Escrow ID to check
   * @returns {Promise<Object>} Condition status
   */
  async function checkPaymentConditions(escrowId) {
    if (!escrowId) throw new Error('escrowId is required');

    const escrow = await commerce.a2a().getEscrow(escrowId);
    if (!escrow) throw new Error('Escrow not found');

    const conditions = Array.isArray(escrow.release_conditions)
      ? escrow.release_conditions
      : JSON.parse(escrow.release_conditions || '[]');

    const evaluated = [];
    let allMet = true;

    for (const condition of conditions) {
      let met = false;

      switch (condition.type) {
        case 'seller_fulfilled': {
          if (condition.quoteId) {
            const quote = await commerce.a2a().getQuote(condition.quoteId);
            met = quote?.status === 'fulfilled';
          }
          break;
        }
        case 'buyer_confirmed':
          met = condition.completed === true;
          break;
        case 'time_lock':
          met = condition.releaseAfter ? new Date() >= new Date(condition.releaseAfter) : false;
          break;
        case 'milestone':
          met = condition.completed === true;
          break;
        default:
          met = false;
      }

      evaluated.push({ ...condition, met });
      if (!met) allMet = false;
    }

    return {
      escrowId,
      status: escrow.status,
      allMet,
      conditions: evaluated,
      intentId: escrow.intent_id || null,
    };
  }

  /**
   * Settle a conditional payment by releasing escrow when conditions are met.
   *
   * @param {string} escrowId - Escrow ID to settle
   * @returns {Promise<Object>} Settlement result
   */
  async function settleConditionalPayment(escrowId) {
    if (!escrowId) throw new Error('escrowId is required');

    const conditionStatus = await checkPaymentConditions(escrowId);

    if (!conditionStatus.allMet) {
      const unmet = conditionStatus.conditions.filter((c) => !c.met);
      throw new Error(
        `Cannot settle: ${unmet.length} condition(s) not met — ${unmet.map((c) => c.type).join(', ')}`,
      );
    }

    const escrow = await commerce.a2a().getEscrow(escrowId);

    if (!['funded', 'active'].includes(escrow.status)) {
      throw new Error(`Cannot settle escrow in status: ${escrow.status}`);
    }

    // Release the escrow
    await commerce.a2a().updateEscrow(escrowId, {
      status: 'released',
      released_at: new Date().toISOString(),
    });

    // If linked to x402 intent, mark it settled
    let intentSettled = false;
    if (escrow.intent_id && sequencerClient) {
      try {
        const x402 = getX402Api();
        let receipt = null;

        if (typeof sequencerClient.getPaymentReceipt === 'function') {
          const response = await sequencerClient.getPaymentReceipt(escrow.intent_id, {
            maxRetries: 0,
          });
          receipt = response?.receipt || response;
        } else if (typeof sequencerClient.waitForReceipt === 'function') {
          receipt = await sequencerClient.waitForReceipt(escrow.intent_id);
        }

        const txHash = firstDefined(receipt, ['txHash', 'tx_hash']);
        const blockNumber = firstDefined(receipt, ['blockNumber', 'block_number']);
        if (txHash && blockNumber !== undefined && typeof x402.markSettled === 'function') {
          await x402.markSettled(escrow.intent_id, String(txHash), Number(blockNumber));
          intentSettled = true;
        } else if (typeof x402.updateIntent === 'function') {
          await x402.updateIntent(escrow.intent_id, { status: 'settled' });
          intentSettled = true;
        }
      } catch (err) {
        console.warn('x402 intent settlement update failed:', err.message);
      }
    }

    return {
      success: true,
      escrowId,
      status: 'released',
      amount: escrow.amount_decimal,
      asset: escrow.asset,
      sellerAddress: escrow.seller_address,
      intentId: escrow.intent_id || null,
      intentSettled,
    };
  }

  return {
    // Core payment operations
    pay,
    requestPayment,
    payRequest,

    // Quote operations
    requestQuote,
    provideQuote,
    acceptQuote,
    declineQuote,
    fulfillQuote,

    // Negotiation operations
    counterQuote,
    reviseQuote,

    // Conditional payment operations
    createConditionalPayment,
    checkPaymentConditions,
    settleConditionalPayment,

    // Query operations
    getPayment,
    refreshPayment,
    getPayments,
    getPaymentRequests,
    getQuotes,
    getBalance,

    // Utilities
    resolveAgentAddress,

    // Config
    walletAddress,
    agentId,
  };
}

export default { createA2AService };
