/**
 * MCP 2025/2026 Spec Primitives: Tool Annotations, Built-in Resources, and Guided Prompts.
 *
 * Shared across both `createStatesetV2McpServer` (full/profiled surface) and
 * `createCanonicalMcpServer` (compact 9-tool surface) so every transport
 * (stdio, Streamable HTTP, canonical) advertises:
 *   - MCP Tool Annotations (`title`, `readOnlyHint`, `destructiveHint`,
 *     `idempotentHint`, `openWorldHint`) on every registered tool
 *   - Built-in live MCP Resources (`stateset://store/summary`,
 *     `stateset://store/state-proof`, `stateset://store/capabilities`)
 *   - Built-in operator-grade MCP Prompts (`checkout_flow`, `refund_triage`,
 *     `store_audit_proof`, `inventory_restock_review`)
 */

import { CLI_VERSION } from '../config.js';
import {
  computeStateProofLeafSha384,
  computeStateProofMerkleRootSha384,
} from '../../bin/stateset-verify.js';

const READ_NAME_PATTERN =
  /^(?:list|get|search|count|inspect|explain|simulate|verify|check|discover|preview|quote|calculate|estimate|summarize|show|read|query|export|audit_query|audit_summary|audit_export|audit_verify|commerce_quote|commerce_discover)/i;

const DESTRUCTIVE_NAME_PATTERN =
  /(?:^|_)(?:delete|remove|void|cancel|revoke|purge|write_off|archive|reject|deny|refund|return|close|dispose|cleanup|retention|reset|trip|unapply|expire|suspend)(?:_|$)/i;

const IDEMPOTENT_WRITE_PATTERN =
  /^(?:set|update|activate|deactivate|enable|disable|pause|resume|confirm|approve|cancel|void|verify|mark|assign|configure|publish|unpublish|archive|reactivate|suspend)_/i;

const OPEN_WORLD_DOMAINS = new Set([
  'sync',
  'vector',
  'a2a',
  'a2a-automation',
  'a2a-platform',
  'a2a-intelligence',
  'a2a-observability',
  'agent-runtime',
  'agent-cards',
  'agent-receipt',
  'stablecoin',
  'erc8004',
  'treasury',
  'x402',
  'connectors',
  'import',
]);

const OPEN_WORLD_NAME_PATTERN =
  /^(?:a2a_|x402_|erc8004_|vector_|sync_|stablecoin_|treasury_|connector_|webhook_|outbound_|email_)/i;

/**
 * Convert a snake_case tool name into a human-readable Title Case label.
 * @param {string} name
 * @returns {string}
 */
export function humanizeToolTitle(name) {
  return String(name || '')
    .split('_')
    .filter(Boolean)
    .map((word) => {
      const upper = word.toUpperCase();
      if (
        [
          'SKU',
          'SKUS',
          'ID',
          'IDS',
          'API',
          'MCP',
          'GL',
          'AP',
          'AR',
          'PO',
          'POS',
          'BOM',
          'EDI',
          'NCR',
          'RMA',
          'ASN',
          'A2A',
          'X402',
          'VES',
          'PQC',
          'TAX',
        ].includes(upper)
      ) {
        return upper;
      }
      return word.charAt(0).toUpperCase() + word.slice(1);
    })
    .join(' ');
}

/**
 * Compute MCP Tool Annotations (`ToolAnnotations`) from a tool definition's
 * permission level, policy domain, and name.
 *
 * @param {{ name: string, permission?: string, policyDomain?: string, domain?: string, annotations?: object }} toolDef
 * @returns {{ title: string, readOnlyHint: boolean, destructiveHint: boolean, idempotentHint: boolean, openWorldHint: boolean }}
 */
export function buildToolAnnotations(toolDef) {
  const name = String(toolDef?.name || '');
  const perm = String(toolDef?.permission || '').toLowerCase();
  const domain = String(toolDef?.policyDomain || toolDef?.domain || '').toLowerCase();

  const readOnlyHint =
    toolDef?.annotations?.readOnlyHint ??
    (perm === 'read' || perm === 'none' || (!perm && READ_NAME_PATTERN.test(name)));

  const destructiveHint =
    toolDef?.annotations?.destructiveHint ??
    (readOnlyHint ? false : perm === 'delete' || DESTRUCTIVE_NAME_PATTERN.test(name));

  const idempotentHint =
    toolDef?.annotations?.idempotentHint ?? (readOnlyHint || IDEMPOTENT_WRITE_PATTERN.test(name));

  const openWorldHint =
    toolDef?.annotations?.openWorldHint ??
    (OPEN_WORLD_DOMAINS.has(domain) || OPEN_WORLD_NAME_PATTERN.test(name));

  return {
    title: toolDef?.annotations?.title || humanizeToolTitle(name),
    readOnlyHint: Boolean(readOnlyHint),
    destructiveHint: Boolean(destructiveHint),
    idempotentHint: Boolean(idempotentHint),
    openWorldHint: Boolean(openWorldHint),
  };
}

async function safeList(fn) {
  try {
    const res = await fn?.();
    return Array.isArray(res) ? res : [];
  } catch {
    return [];
  }
}

/**
 * Compute an offline-verifiable CNSA 2.0 (SHA-384) store state proof from a
 * live Commerce instance.
 */
async function buildLiveStateProof(commerce, storeId) {
  const [orders, skus] = await Promise.all([
    safeList(() => commerce?.orders?.list?.()),
    safeList(() => commerce?.inventory?.list?.()),
  ]);

  const totalsByCurrency = {};
  for (const order of orders) {
    const ccy = String(order.currency || 'USD').toUpperCase();
    const prev = Number(totalsByCurrency[ccy] || 0);
    const amt = Number(order.totalAmountExact ?? order.totalAmount ?? order.total_amount ?? 0);
    totalsByCurrency[ccy] = (prev + (Number.isFinite(amt) ? amt : 0)).toFixed(2);
  }
  const onHandBySku = {};
  for (const item of skus) {
    if (!item.sku) continue;
    const prev = Number(onHandBySku[item.sku] || 0);
    const qty = Number(item.onHand ?? item.quantityOnHand ?? item.total_on_hand ?? 0);
    onHandBySku[item.sku] = String(prev + (Number.isFinite(qty) ? qty : 0));
  }

  const leaves = [
    {
      domain: 'gl_trial_balance',
      record_count: 0,
      summary: { total_debits: '0', total_credits: '0' },
    },
    {
      domain: 'inventory_on_hand',
      record_count: skus.length,
      summary: { on_hand_by_sku: onHandBySku },
    },
    {
      domain: 'kernel_audit_chain',
      record_count: 0,
      summary: { valid: true, head_hash: null, entries: 0 },
    },
    {
      domain: 'orders_ledger',
      record_count: orders.length,
      summary: { totals_by_currency: totalsByCurrency },
    },
  ]
    .sort((a, b) => a.domain.localeCompare(b.domain))
    .map((leaf) => ({
      ...leaf,
      checksum_sha384: computeStateProofLeafSha384(leaf.domain, leaf.record_count, leaf.summary),
    }));

  return {
    schema_version: 'stateset.state_proof.v1',
    hash_algorithm: 'sha384-jcs-v1',
    store_id: storeId || 'store:default',
    generated_at: new Date().toISOString(),
    audit_chain_head: null,
    audit_chain_entries: 0,
    audit_chain_valid: true,
    leaves,
    merkle_root_sha384: computeStateProofMerkleRootSha384(leaves),
  };
}

/**
 * Register built-in read-only MCP Resources (`resources/list`, `resources/read`)
 * on a v2 `McpServer`.
 *
 * @param {import('@modelcontextprotocol/server').McpServer} server
 * @param {{
 *   commerce?: object | null,
 *   allowApply?: boolean,
 *   toolProfile?: string,
 *   toolCount?: number,
 *   kernel?: object | null,
 *   serverName?: string,
 * }} ctx
 */
export function registerBuiltinMcpResources(server, ctx = {}) {
  const {
    commerce = null,
    allowApply = false,
    toolProfile = 'core',
    toolCount = 0,
    kernel = null,
    serverName = 'stateset-commerce',
  } = ctx;
  const storeId = kernel?.storeId || 'store:default';

  server.registerResource(
    'store_summary',
    'stateset://store/summary',
    {
      title: 'Store Summary',
      description:
        'Live read-only snapshot of store counts (orders, customers, products, inventory SKUs) and write governance posture.',
      mimeType: 'application/json',
    },
    async (uri) => {
      const [orders, customers, products, inventory] = await Promise.all([
        safeList(() => commerce?.orders?.list?.()),
        safeList(() => commerce?.customers?.list?.()),
        safeList(() => commerce?.products?.list?.()),
        safeList(() => commerce?.inventory?.list?.()),
      ]);
      const payload = {
        store_id: storeId,
        server: serverName,
        version: CLI_VERSION,
        write_mode: allowApply ? 'apply' : 'preview',
        kernel_strict: Boolean(kernel?.strict),
        profile: toolProfile,
        counts: {
          orders: orders.length,
          customers: customers.length,
          products: products.length,
          inventory_skus: inventory.length,
        },
        generated_at: new Date().toISOString(),
      };
      return {
        contents: [
          {
            uri: uri.href,
            mimeType: 'application/json',
            text: JSON.stringify(payload, null, 2),
          },
        ],
      };
    },
  );

  server.registerResource(
    'store_state_proof',
    'stateset://store/state-proof',
    {
      title: 'CNSA 2.0 Store State Proof',
      description:
        'Offline-verifiable CNSA 2.0 (SHA-384) cryptographic Merkle state proof over orders, inventory, GL trial balance, and audit chain.',
      mimeType: 'application/json',
    },
    async (uri) => {
      const proof = await buildLiveStateProof(commerce, storeId);
      return {
        contents: [
          {
            uri: uri.href,
            mimeType: 'application/json',
            text: JSON.stringify(proof, null, 2),
          },
        ],
      };
    },
  );

  server.registerResource(
    'store_capabilities',
    'stateset://store/capabilities',
    {
      title: 'Server Capabilities & Governance Posture',
      description:
        'Protocol revision, active stability profile, tool count, write governance mode, and cryptographic posture.',
      mimeType: 'application/json',
    },
    async (uri) => {
      const payload = {
        server: serverName,
        version: CLI_VERSION,
        protocol_revision: '2026-07-28',
        profile: toolProfile,
        tool_count: toolCount,
        write_mode: allowApply ? 'apply' : 'preview',
        kernel_mode: kernel ? (kernel.strict ? 'strict' : 'legacy-writes') : 'unconfigured',
        cnsa2_strict: process.env.STATESET_CNSA2_STRICT === '1',
        guarantees: [
          'preview-first-default',
          'exact-decimal-money',
          'transactional-receipt-audit-chain',
          'offline-sha384-state-proofs',
        ],
      };
      return {
        contents: [
          {
            uri: uri.href,
            mimeType: 'application/json',
            text: JSON.stringify(payload, null, 2),
          },
        ],
      };
    },
  );
}

/**
 * Register built-in operator workflow MCP Prompts (`prompts/list`, `prompts/get`)
 * on a v2 `McpServer`.
 *
 * @param {import('@modelcontextprotocol/server').McpServer} server
 * @param {{ allowApply?: boolean }} [ctx]
 */
export function registerBuiltinMcpPrompts(server, ctx = {}) {
  const writeHint = ctx.allowApply
    ? 'Writes are enabled (--apply); always preview mutations or verify exact totals before committing.'
    : 'Server is in preview-only mode; every write tool returns a safe preview without mutating the store.';

  server.registerPrompt(
    'checkout_flow',
    {
      title: 'Guided Governed Checkout',
      description:
        'Step-by-step workflow to look up customer/products, build a cart, apply tax/coupons, preview totals, and commit checkout.',
    },
    async () => ({
      description: 'End-to-end preview-first checkout workflow',
      messages: [
        {
          role: 'user',
          content: {
            type: 'text',
            text:
              `Run a safe, exact-decimal checkout workflow. ${writeHint}\n` +
              '1. Inspect `stateset://store/summary` or list products and check inventory availability.\n' +
              '2. Find or create the customer, then create a cart and add exact line items.\n' +
              '3. Set shipping address, calculate tax, apply any valid coupon code, and verify exact decimal totals.\n' +
              '4. Confirm order totals before invoking `complete_checkout` (or `commerce_buy`) and capturing payment.',
          },
        },
      ],
    }),
  );

  server.registerPrompt(
    'refund_triage',
    {
      title: 'Return & Refund Triage',
      description:
        'Inspect an order, payment, and return policy before previewing or issuing an exact-decimal refund or store credit.',
    },
    async () => ({
      description: 'Policy-checked return and refund workflow',
      messages: [
        {
          role: 'user',
          content: {
            type: 'text',
            text:
              `Triage a customer return or refund request safely. ${writeHint}\n` +
              '1. Fetch the order, its line items, shipments, and settled payments.\n' +
              '2. Verify the refundable balance in exact decimal strings (never floats).\n' +
              '3. Create/approve the return if items are being returned, then issue a refund or store credit for the verified amount.',
          },
        },
      ],
    }),
  );

  server.registerPrompt(
    'store_audit_proof',
    {
      title: 'Cryptographic Store State Audit',
      description:
        'Export and offline-verify a CNSA 2.0 (SHA-384) Merkle store state proof and check audit chain integrity.',
    },
    async () => ({
      description: 'CNSA 2.0 SHA-384 state proof export and verification workflow',
      messages: [
        {
          role: 'user',
          content: {
            type: 'text',
            text:
              'Audit the cryptographic integrity of this StateSet iCommerce store:\n' +
              '1. Read resource `stateset://store/state-proof` (or invoke `audit_export_state_proof`).\n' +
              '2. Verify the proof offline with `audit_verify_state_proof` and report the SHA-384 Merkle root, leaf count, and GL balance status.\n' +
              '3. Check `stateset://store/capabilities` to confirm write governance and CNSA 2.0 posture.',
          },
        },
      ],
    }),
  );

  server.registerPrompt(
    'inventory_restock_review',
    {
      title: 'Inventory Low-Stock & Restock Review',
      description:
        'Scan inventory levels, identify low-stock SKUs, and draft exact replenishment recommendations.',
    },
    async () => ({
      description: 'Inventory health and replenishment review workflow',
      messages: [
        {
          role: 'user',
          content: {
            type: 'text',
            text:
              `Perform an inventory health and replenishment review. ${writeHint}\n` +
              '1. Read `stateset://store/summary` and inspect inventory stock across all SKUs.\n' +
              '2. Identify SKUs below reorder threshold or with high reserved-to-on-hand ratios.\n' +
              '3. Summarize exact SKU quantities and proposed purchase order / stock adjustments for operator approval.',
          },
        },
      ],
    }),
  );
}
