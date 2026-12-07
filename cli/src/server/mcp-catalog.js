/**
 * Dynamic MCP Server Catalog builder for StateSet iCommerce Server.
 *
 * Groups the real tool registry domains and stability tiers into the
 * `McpServerSummary[]` structure consumed by `stateset-console-mobile`
 * (`GET /api/ai/mcp-config` and `PUT /api/ai/mcp-config`).
 */

import { DOMAIN_TOOL_ENTRIES } from '../tools/domain-registry.js';
import { DOMAIN_TIERS } from '../tools/tool-tiers.js';

const DESTRUCTIVE_VERBS =
  /^(create|update|delete|remove|cancel|refund|void|adjust|ship|capture|fulfill|approve|reject|settle|transfer|pay|issue|write|post|close|archive)_/i;

const GROUP_DEFINITIONS = [
  {
    id: 'stateset-commerce',
    label: 'StateSet iCommerce Core',
    category: 'commerce',
    service: 'stateset-commerce',
    description:
      'Orders, customers, catalog, carts, checkout, payments, refunds, returns, shipments, and inventory.',
    match: (domain, tier) => tier === 'core',
  },
  {
    id: 'stateset-finance',
    label: 'StateSet Finance & ERP',
    category: 'finance',
    service: 'stateset-finance',
    description:
      'General ledger, AP/AR, invoices, fixed assets, revenue recognition, cost accounting, and credit.',
    match: (domain) =>
      [
        'general-ledger',
        'accounts-payable',
        'accounts-receivable',
        'cost-accounting',
        'credit',
        'currency',
        'fixed-assets',
        'invoices',
        'prepayments',
        'revenue-recognition',
        'vendor-credits',
        'vendor-returns',
      ].includes(domain),
  },
  {
    id: 'stateset-operations',
    label: 'StateSet Operations & WMS',
    category: 'operations',
    service: 'stateset-operations',
    description:
      'Warehouse management, receiving, fulfillment, manufacturing, BOM, work orders, lots, serials, and QA.',
    match: (domain) =>
      [
        'warehouse',
        'receiving',
        'fulfillment',
        'manufacturing',
        'bom',
        'work-orders',
        'lots',
        'serials',
        'quality',
        'backorders',
        'suppliers',
        'purchase-orders',
        'transfer-orders',
        'inbound-shipments',
        'shipping-zones',
        'print-stations',
      ].includes(domain),
  },
  {
    id: 'stateset-engagement',
    label: 'StateSet Engagement & Policies',
    category: 'engagement',
    service: 'stateset-engagement',
    description:
      'Subscriptions, loyalty, reviews, wishlists, segments, warranties, policies, and custom objects.',
    match: (domain, tier) =>
      tier === 'extended' &&
      ![
        'general-ledger',
        'accounts-payable',
        'accounts-receivable',
        'cost-accounting',
        'credit',
        'currency',
        'fixed-assets',
        'invoices',
        'prepayments',
        'revenue-recognition',
        'vendor-credits',
        'vendor-returns',
        'warehouse',
        'receiving',
        'fulfillment',
        'manufacturing',
        'bom',
        'work-orders',
        'lots',
        'serials',
        'quality',
        'backorders',
        'suppliers',
        'purchase-orders',
        'transfer-orders',
        'inbound-shipments',
        'shipping-zones',
        'print-stations',
        'x402',
      ].includes(domain),
  },
  {
    id: 'stateset-a2a',
    label: 'StateSet A2A & x402 Rails',
    category: 'agents',
    service: 'stateset-a2a',
    description: 'Agent-to-agent commerce, x402 payment intents, escrow, discovery, and treasury.',
    match: (domain, tier) => tier === 'experimental' || domain === 'x402',
  },
];

let cachedCatalog = null;

/**
 * Build the server-side MCP server catalog from the live tool registry.
 */
export function buildMcpServerCatalog({ allowApply = false } = {}) {
  if (!cachedCatalog) {
    const groups = GROUP_DEFINITIONS.map((def) => ({
      def,
      domains: [],
      toolCount: 0,
      destructiveToolCount: 0,
    }));

    for (const [domain, tools] of DOMAIN_TOOL_ENTRIES) {
      const tier = DOMAIN_TIERS[domain] || 'extended';
      const toolList = Array.isArray(tools) ? tools : [];
      const destructiveCount = toolList.filter((tool) => {
        const name = typeof tool === 'string' ? tool : tool?.name || '';
        return DESTRUCTIVE_VERBS.test(name);
      }).length;

      const bucket =
        groups.find((entry) => entry.def.match(domain, tier)) || groups[groups.length - 1];
      bucket.domains.push(domain);
      bucket.toolCount += toolList.length;
      bucket.destructiveToolCount += destructiveCount;
    }

    cachedCatalog = groups
      .filter((entry) => entry.toolCount > 0)
      .map((entry) => ({
        id: entry.def.id,
        label: entry.def.label,
        category: entry.def.category,
        description: entry.def.description,
        service: entry.def.service,
        toolCount: entry.toolCount,
        destructiveToolCount: entry.destructiveToolCount,
        domains: entry.domains.sort(),
        configurationStatus: 'configured',
      }));
  }

  return cachedCatalog.map((item) => ({
    ...item,
    toolsRestricted: !allowApply && item.destructiveToolCount > 0,
  }));
}
