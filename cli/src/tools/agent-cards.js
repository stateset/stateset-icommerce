/**
 * Agent Card Tools Module
 *
 * MCP tool definitions for A2A (Agent-to-Agent) commerce agent card operations.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { resolveCommerceApi } from '../commerce.js';

function parseJsonObject(value) {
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

/**
 * The fields of an engine agent card that these tools report.
 *
 * The engine binding returns camelCase (`walletAddress`, `a2ASkills`); the
 * snake_case spellings are read too, for a card that comes from a store that
 * uses them. The engine has no payment-address field, so the addresses a card
 * was registered with travel in its `metadata` (see `register_agent_card`).
 *
 * @param {any} card
 */
function agentCardView(card) {
  const read = (camel, snake) => card?.[camel] ?? card?.[snake];
  return {
    id: card?.id,
    name: card?.name,
    description: card?.description,
    walletAddress: read('walletAddress', 'wallet_address'),
    publicKey: read('publicKey', 'public_key'),
    trustLevel: read('trustLevel', 'trust_level'),
    active: card?.active,
    supportedNetworks: read('supportedNetworks', 'supported_networks'),
    supportedAssets: read('supportedAssets', 'supported_assets'),
    paymentAddresses:
      parseJsonObject(read('paymentAddresses', 'payment_addresses')) ??
      parseJsonObject(parseJsonObject(card?.metadata)?.paymentAddresses),
    skills: card?.a2ASkills ?? card?.a2aSkills ?? card?.a2a_skills,
    endpointUrl: read('endpointUrl', 'endpoint_url'),
    suspendedAt: read('suspendedAt', 'suspended_at'),
    suspensionReason: read('suspensionReason', 'suspension_reason'),
    createdAt: read('createdAt', 'created_at'),
  };
}

/** @param {Record<string, unknown>} view @param {string[]} keys */
function pick(view, keys) {
  return Object.fromEntries(keys.map((key) => [key, view[key]]));
}

/**
 * Agent card tool definitions
 */
export const agentCardTools = [
  {
    name: 'register_agent_card',
    description:
      'Register an AI agent card for A2A commerce. Advertises capabilities, supported networks, and payment assets.',
    inputSchema: {
      name: z.string().min(1).describe('Agent name'),
      walletAddress: z.string().min(1).describe('Agent wallet address for receiving payments'),
      publicKey: z.string().min(1).describe('Ed25519 public key for verifying signatures'),
      supportedNetworks: z
        .array(z.string())
        .optional()
        .describe('Networks: set_chain, base, ethereum, arbitrum, bitcoin, zcash'),
      supportedAssets: z
        .array(z.string())
        .optional()
        .describe('Assets: usdc, ssusd, usdt, btc, zec'),
      paymentAddresses: z
        .record(z.string(), z.string())
        .optional()
        .describe(
          'Network-specific receive addresses (e.g., { bitcoin: "bc1...", zcash: "u1..." })',
        ),
      skills: z
        .array(z.string())
        .optional()
        .describe('A2A skills: sell, buy, quote, fulfill, deliver'),
      endpointUrl: z.string().url().optional().describe('A2A endpoint URL (must be https)'),
      description: z.string().optional().describe('Agent description'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Registering agent card requires --apply flag.',
          wouldRegister: { name: params.name, walletAddress: params.walletAddress },
        };
      }

      if (params.endpointUrl) {
        try {
          const parsed = new URL(params.endpointUrl);
          if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
            return { success: false, error: 'endpointUrl must use http or https protocol.' };
          }
        } catch (err) {
          console.debug('[agent-cards] Endpoint URL validation failed:', err.message || err);
          return { success: false, error: 'endpointUrl is not a valid URL.' };
        }
      }

      const x402 = resolveCommerceApi(commerce, 'x402');

      const card = await x402.registerAgent({
        name: params.name,
        description: params.description,
        walletAddress: params.walletAddress,
        publicKey: params.publicKey,
        supportedNetworks: params.supportedNetworks,
        supportedAssets: params.supportedAssets,
        a2ASkills: params.skills,
        endpointUrl: params.endpointUrl,
        metadata: params.paymentAddresses
          ? JSON.stringify({ paymentAddresses: params.paymentAddresses })
          : undefined,
      });
      return {
        success: true,
        message: 'Agent card registered.',
        agent: pick(agentCardView(card), [
          'id',
          'name',
          'walletAddress',
          'trustLevel',
          'active',
          'supportedNetworks',
          'supportedAssets',
          'paymentAddresses',
          'skills',
        ]),
      };
    },
  },

  {
    name: 'discover_agents',
    description:
      'Discover AI agents with specific commerce capabilities. Find sellers, buyers, or agents supporting specific networks/assets.',
    inputSchema: {
      network: z
        .string()
        .optional()
        .describe('Filter by network: set_chain, base, ethereum, bitcoin, zcash'),
      asset: z.string().optional().describe('Filter by asset: usdc, ssusd, usdt, btc, zec'),
      skill: z.string().optional().describe('Filter by skill: sell, buy, quote, fulfill'),
      trustLevel: z
        .string()
        .optional()
        .describe('Minimum trust level: sandbox, standard, verified, enterprise'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const x402 = resolveCommerceApi(commerce, 'x402');
      const agents = await x402.discoverAgents(
        params.network,
        params.asset,
        params.skill,
        params.trustLevel,
      );
      return {
        success: true,
        count: agents.length,
        agents: agents.map((agent) =>
          pick(agentCardView(agent), [
            'id',
            'name',
            'walletAddress',
            'trustLevel',
            'supportedNetworks',
            'supportedAssets',
            'paymentAddresses',
            'skills',
            'endpointUrl',
          ]),
        ),
      };
    },
  },

  {
    name: 'get_agent_card',
    description: 'Get details of a registered AI agent card.',
    inputSchema: {
      agentId: z.string().optional().describe('Agent ID (UUID)'),
      walletAddress: z.string().optional().describe('Agent wallet address'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const x402 = resolveCommerceApi(commerce, 'x402');
      const { agentId, walletAddress } = params;
      let agent;
      if (agentId) {
        agent = await x402.getAgent(agentId);
      } else if (walletAddress) {
        agent = await x402.getAgentByWallet(walletAddress);
      } else {
        return { success: false, error: 'Must provide agentId or walletAddress' };
      }
      if (!agent) {
        return { success: false, error: 'Agent not found' };
      }
      return {
        success: true,
        agent: agentCardView(agent),
      };
    },
  },

  {
    name: 'verify_agent',
    description: 'Verify an AI agent card (admin operation). Upgrades trust level to Verified.',
    inputSchema: {
      agentId: z.string().min(1).describe('Agent ID to verify'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { agentId } = params;
      if (!allowApply) {
        return {
          success: false,
          error: 'Verifying agent requires --apply flag.',
          wouldVerify: { agentId },
        };
      }

      const x402 = resolveCommerceApi(commerce, 'x402');
      const verified = await x402.verifyAgent(agentId);
      return {
        success: true,
        message: 'Agent verified.',
        agent: pick(agentCardView(verified), ['id', 'name', 'trustLevel']),
      };
    },
  },

  {
    name: 'list_agent_cards',
    description: 'List all registered AI agent cards.',
    inputSchema: {
      active: z.boolean().optional().describe('Filter by active status'),
      trustLevel: z.string().optional().describe('Filter by trust level'),
      limit: z.number().optional().describe('Maximum results (default: 50)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const x402 = resolveCommerceApi(commerce, 'x402');
      const agents = await x402.listAgents({
        active: params.active,
        trustLevel: params.trustLevel,
        limit: params.limit || 50,
      });
      return {
        success: true,
        count: agents.length,
        agents: agents.map((agent) =>
          pick(agentCardView(agent), [
            'id',
            'name',
            'walletAddress',
            'trustLevel',
            'active',
            'paymentAddresses',
          ]),
        ),
      };
    },
  },

  {
    name: 'update_agent_card',
    description: 'Update an existing AI agent card (capabilities, limits, endpoint, or metadata).',
    inputSchema: {
      agentId: z.string().uuid().describe('Agent card ID'),
      name: z.string().min(1).optional().describe('Updated agent name'),
      description: z.string().optional().describe('Updated description'),
      supportedNetworks: z
        .array(z.string())
        .optional()
        .describe('Supported networks: set_chain, base, ethereum, arbitrum, optimism'),
      supportedAssets: z
        .array(z.string())
        .optional()
        .describe('Supported assets: usdc, ssusd, wssusd, usdt, dai, eth'),
      skills: z
        .array(z.string())
        .optional()
        .describe('A2A skills (pass empty array to clear skills)'),
      trustLevel: z
        .string()
        .optional()
        .describe('Trust level: sandbox, standard, verified, enterprise'),
      endpointUrl: z.string().url().optional().describe('A2A endpoint URL (http or https)'),
      endpointProtocol: z
        .string()
        .optional()
        .describe('Endpoint protocol (https, grpc, websocket)'),
      merchantId: z.string().optional().describe('Associated merchant ID'),
      merchantName: z.string().optional().describe('Merchant/business name'),
      businessCategory: z.string().optional().describe('Business category'),
      maxTransactionAmount: z
        .number()
        .int()
        .nonnegative()
        .optional()
        .describe('Maximum single transaction amount (in smallest unit)'),
      dailyVolumeLimit: z
        .number()
        .int()
        .nonnegative()
        .optional()
        .describe('Daily volume limit (in smallest unit)'),
      requiresKyc: z.boolean().optional().describe('Whether KYC is required for transactions'),
      active: z.boolean().optional().describe('Whether the agent card is active'),
      metadata: z.string().optional().describe('Additional metadata (JSON string)'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Updating agent card requires --apply flag.',
          wouldUpdate: { agentId: params.agentId, name: params.name },
        };
      }

      if (params.endpointUrl) {
        try {
          const parsed = new URL(params.endpointUrl);
          if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
            return { success: false, error: 'endpointUrl must use http or https protocol.' };
          }
        } catch (err) {
          console.debug('[agent-cards] Endpoint URL validation failed:', err.message || err);
          return { success: false, error: 'endpointUrl is not a valid URL.' };
        }
      }

      const x402 = resolveCommerceApi(commerce, 'x402');
      const updated = await x402.updateAgent(params.agentId, {
        name: params.name,
        description: params.description,
        supportedNetworks: params.supportedNetworks,
        supportedAssets: params.supportedAssets,
        a2ASkills: params.skills,
        trustLevel: params.trustLevel,
        endpointUrl: params.endpointUrl,
        endpointProtocol: params.endpointProtocol,
        merchantId: params.merchantId,
        merchantName: params.merchantName,
        businessCategory: params.businessCategory,
        maxTransactionAmount: params.maxTransactionAmount,
        dailyVolumeLimit: params.dailyVolumeLimit,
        requiresKyc: params.requiresKyc,
        active: params.active,
        metadata: params.metadata,
      });
      return {
        success: true,
        message: 'Agent card updated.',
        agent: agentCardView(updated),
      };
    },
  },

  {
    name: 'suspend_agent_card',
    description: 'Suspend an active AI agent card with a recorded reason.',
    inputSchema: {
      agentId: z.string().uuid().describe('Agent card ID'),
      reason: z.string().min(1).describe('Reason for suspension'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Suspending agent card requires --apply flag.',
          wouldSuspend: { agentId: params.agentId, reason: params.reason },
        };
      }

      const x402 = resolveCommerceApi(commerce, 'x402');
      const suspended = await x402.suspendAgent(params.agentId, params.reason);
      return {
        success: true,
        message: 'Agent card suspended.',
        agent: agentCardView(suspended),
      };
    },
  },

  {
    name: 'reactivate_agent_card',
    description: 'Reactivate a suspended AI agent card.',
    inputSchema: {
      agentId: z.string().uuid().describe('Agent card ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Reactivating agent card requires --apply flag.',
          wouldReactivate: { agentId: params.agentId },
        };
      }

      const x402 = resolveCommerceApi(commerce, 'x402');
      const reactivated = await x402.reactivateAgent(params.agentId);
      return {
        success: true,
        message: 'Agent card reactivated.',
        agent: agentCardView(reactivated),
      };
    },
  },
];

export default agentCardTools;
