/**
 * Agent Card registration, synchronization, and status checks.
 */

import { parsePaymentAddresses } from './settlement-coordinator.js';

export function createAgentCardManager({
  agentId,
  name,
  walletAddress,
  signingKey,
  agentSkills,
  agentDescription,
  commerce,
  emitter,
  settlementCoordinator,
}) {
  let cachedCard = null;

  function ensureAgentCard() {
    const x402 = commerce.x402();
    const existing = x402.getAgentByWallet(walletAddress);
    if (existing) {
      cachedCard = existing;
      emitter.emit('card:exists', { card: existing });
      return { card: existing, created: false };
    }
    const card = x402.registerAgent({
      id: agentId,
      name,
      wallet_address: walletAddress,
      public_key: signingKey?.publicKey || null,
      supported_networks: settlementCoordinator.getRuntimeSupportedNetworks(),
      supported_assets: settlementCoordinator.getRuntimeSupportedAssets(),
      a2a_skills: agentSkills,
      description: agentDescription,
      trust_level: 'sandbox',
    });
    cachedCard = card;
    emitter.emit('card:registered', { card });
    return { card, created: true };
  }

  async function syncAgentCard(options = {}) {
    const { card } = ensureAgentCard();
    const x402 = commerce.x402();
    const settlementPaymentAddresses = {};
    for (const [chainId, settlementService] of settlementCoordinator.settlementServices.entries()) {
      try {
        const address =
          options.settlementAddress !== undefined &&
          chainId === settlementCoordinator.getRuntimeDefaultNetwork()
            ? options.settlementAddress
            : await settlementService.getAddress();
        if (address) {
          settlementPaymentAddresses[chainId] = address;
        }
      } catch {
        // Ignore settlement address lookup failures during card sync.
      }
    }
    const paymentAddresses = {
      ...(parsePaymentAddresses(card?.payment_addresses) || {}),
      ...settlementPaymentAddresses,
      ...(options.paymentAddresses || {}),
    };
    const defaultNetwork = settlementCoordinator.getRuntimeDefaultNetwork();
    const settlementAddress =
      options.settlementAddress !== undefined
        ? options.settlementAddress
        : await settlementCoordinator.getOwnReceiveAddress(defaultNetwork);

    if (settlementAddress && defaultNetwork) {
      paymentAddresses[defaultNetwork] = settlementAddress;
    }

    const updated = x402.updateAgent(card.id, {
      supported_networks: settlementCoordinator.getRuntimeSupportedNetworks(),
      supported_assets: settlementCoordinator.getRuntimeSupportedAssets(),
      payment_addresses: JSON.stringify(paymentAddresses),
      updated_at: new Date().toISOString(),
    });

    cachedCard = updated;
    emitter.emit('card:synced', { card: updated, paymentAddresses });
    return updated;
  }

  function checkCardActive() {
    const x402 = commerce.x402();
    const card = x402.getAgentByWallet(walletAddress);
    if (!card) {
      emitter.emit('card:missing', { walletAddress });
      return { active: false, card: null, reason: 'card_not_found' };
    }
    if (!card.active || card.suspended_at) {
      emitter.emit('card:suspended', { card });
      return { active: false, card, reason: 'suspended' };
    }
    cachedCard = card;
    return { active: true, card };
  }

  function getAgentCard() {
    if (cachedCard) return cachedCard;
    const x402 = commerce.x402();
    cachedCard = x402.getAgentByWallet(walletAddress) || null;
    return cachedCard;
  }

  return {
    ensureAgentCard,
    syncAgentCard,
    checkCardActive,
    getAgentCard,
  };
}
