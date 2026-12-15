/**
 * Ultra-Compact 9-Tool Canonical MCP Server
 *
 * Exposes the 8 canonical economic verbs (`commerce_quote`, `commerce_buy`,
 * `commerce_sell`, `commerce_pay`, `commerce_fulfill`, `commerce_return_order`,
 * `commerce_refund`, `commerce_subscribe`) plus progressive discovery
 * (`commerce_discover_tools`) over `@modelcontextprotocol/server` v2.
 *
 * Designed for context-constrained AI agents that perform poorly when handed
 * 210–1,007 granular CRUD schemas up front.
 */

import http from 'node:http';
import { timingSafeEqual } from 'node:crypto';
import { McpServer, createMcpHandler, fromJsonSchema } from '@modelcontextprotocol/server';
import { toNodeHandler } from '@modelcontextprotocol/node';
import { CLI_VERSION } from '../config.js';
import { decimal } from '../tools/providers/money.js';
import { buildCanonicalToolDescriptors } from './canonical-workflows.js';
import { ALL_DOMAIN_TOOLS } from '../tools/domain-registry.js';
import {
  buildToolAnnotations,
  registerBuiltinMcpPrompts,
  registerBuiltinMcpResources,
} from './spec-primitives.js';

const LOOPBACK_HOSTS = new Set(['127.0.0.1', '::1', 'localhost']);

/**
 * Search the full domain tool catalog by keyword/intent without loading all
 * tool schemas into the model context window.
 *
 * @param {string} query
 * @param {number} [limit=8]
 */
export function searchFullCatalog(query, limit = 8) {
  const terms = String(query || '')
    .toLowerCase()
    .split(/[^a-z0-9_]+/)
    .filter((t) => t.length > 1);
  if (terms.length === 0) return [];

  const scored = [];
  for (const tool of ALL_DOMAIN_TOOLS) {
    const hay = `${tool.name} ${tool.description || ''}`.toLowerCase();
    let score = 0;
    for (const term of terms) {
      if (tool.name.toLowerCase().includes(term)) score += 3;
      else if (hay.includes(term)) score += 1;
    }
    if (score > 0) {
      scored.push({
        name: tool.name,
        permission: tool.permission || 'read',
        description: tool.description || '',
        score,
      });
    }
  }
  scored.sort((a, b) => b.score - a.score || a.name.localeCompare(b.name));
  return scored.slice(0, Math.min(Math.max(1, limit), 25));
}

const SPEND_GOVERNED_VERBS = new Set(['buy', 'pay', 'refund', 'subscribe']);

/**
 * Build an exact-decimal spend-policy authorizer from optional autonomous / hard caps.
 * Applies to money-committing verbs (`buy`, `pay`, `refund`, `subscribe`).
 */
export function buildSpendGuard({ autonomousMax = null, hardMax = null } = {}) {
  if (autonomousMax === null && hardMax === null) return null;
  const autoCap = autonomousMax !== null ? decimal(autonomousMax) : null;
  const maxCap = hardMax !== null ? decimal(hardMax) : null;

  return async (verb, ctx) => {
    if (!SPEND_GOVERNED_VERBS.has(verb) || !ctx.amount) return { allowed: true };
    const amt = decimal(ctx.amount);
    if (maxCap && amt.gt(maxCap)) {
      return {
        allowed: false,
        reason: `Amount ${amt.toFixed(2)} ${ctx.currency} exceeds hard spend cap ${maxCap.toFixed(2)}`,
      };
    }
    if (autoCap && amt.gt(autoCap)) {
      return {
        allowed: false,
        requiresApproval: true,
        reason: `Amount ${amt.toFixed(2)} ${ctx.currency} exceeds autonomous threshold ${autoCap.toFixed(2)}`,
      };
    }
    return { allowed: true };
  };
}

/**
 * Create a protocol-2026-07-28 `McpServer` exposing ONLY the 8 canonical verbs
 * plus `commerce_discover_tools` (9 tools total).
 *
 * @param {{
 *   commerce: Object,
 *   allowApply?: boolean,
 *   agentId?: string,
 *   principalId?: string,
 *   autonomousMax?: string | number | null,
 *   hardMax?: string | number | null,
 *   authorize?: Function | null,
 *   onApprovalRequired?: Function | null,
 * }} config
 */
export function createCanonicalMcpServer({
  commerce,
  allowApply = false,
  agentId = 'agent:mcp-canonical',
  principalId = 'operator:local',
  autonomousMax = null,
  hardMax = null,
  authorize = null,
  onApprovalRequired = null,
}) {
  if (!commerce) throw new Error('createCanonicalMcpServer requires a Commerce instance');

  const effectiveAuthorize = authorize || buildSpendGuard({ autonomousMax, hardMax });
  const descriptors = buildCanonicalToolDescriptors({
    commerce,
    allowApply,
    agentId,
    principalId,
    authorize: effectiveAuthorize,
    onApprovalRequired,
  });

  const server = new McpServer({
    name: 'stateset-commerce-canonical',
    version: CLI_VERSION,
  });

  for (const tool of descriptors) {
    const annotations = buildToolAnnotations({
      name: tool.name,
      permission: tool.name === 'commerce_quote' ? 'read' : 'write',
    });
    server.registerTool(
      tool.name,
      {
        title: annotations.title,
        description: tool.description,
        inputSchema: fromJsonSchema(tool.inputSchema),
        annotations,
      },
      async (args) => {
        try {
          const result = await tool.execute(args || {});
          return {
            content: [{ type: 'text', text: JSON.stringify(result, null, 2) }],
          };
        } catch (error) {
          return {
            isError: true,
            content: [{ type: 'text', text: JSON.stringify({ error: error.message }) }],
          };
        }
      },
    );
  }

  const discoverAnnotations = buildToolAnnotations({
    name: 'commerce_discover_tools',
    permission: 'read',
  });
  server.registerTool(
    'commerce_discover_tools',
    {
      title: discoverAnnotations.title,
      description:
        'Search the full 1,000+ StateSet commerce/ERP/finance tool catalog by keyword to discover specialized domain tools.',
      inputSchema: fromJsonSchema({
        type: 'object',
        required: ['query'],
        properties: {
          query: {
            type: 'string',
            description: 'Natural-language task or keyword (e.g. "general ledger", "loyalty")',
          },
          limit: { type: 'integer', minimum: 1, maximum: 25, default: 8 },
        },
      }),
      annotations: discoverAnnotations,
    },
    async (args) => {
      const matches = searchFullCatalog(args?.query || '', args?.limit || 8);
      return {
        content: [
          {
            type: 'text',
            text: JSON.stringify(
              {
                query: args?.query || '',
                count: matches.length,
                totalCatalogSize: ALL_DOMAIN_TOOLS.length,
                matches,
              },
              null,
              2,
            ),
          },
        ],
      };
    },
  );

  registerBuiltinMcpResources(server, {
    commerce,
    allowApply,
    toolProfile: 'canonical',
    toolCount: descriptors.length + 1,
    serverName: 'stateset-commerce-canonical',
  });
  registerBuiltinMcpPrompts(server, { allowApply });

  return server;
}

function verifyAuthToken(req, expectedToken) {
  if (!expectedToken) return true;
  const auth = String(req.headers.authorization || '');
  const apiKey = String(req.headers['x-api-key'] || '');
  const candidate = auth.startsWith('Bearer ') ? auth.slice(7) : apiKey;
  if (!candidate) return false;
  const a = Buffer.from(candidate, 'utf8');
  const b = Buffer.from(expectedToken, 'utf8');
  return a.length === b.length && timingSafeEqual(a, b);
}

/**
 * Create a stateless Streamable HTTP MCP server (protocol 2026-07-28 + 2025
 * legacy stateless leg) serving the 9 canonical commerce tools at `POST /mcp`
 * and health status at `GET /health`.
 *
 * Security posture: loopback-only (`127.0.0.1`) by default; non-loopback binds
 * require explicit `allowRemote: true` and `authToken`.
 */
export function createCanonicalMcpHttpServer({
  commerce,
  host = '127.0.0.1',
  port = 8091,
  allowRemote = false,
  authToken = null,
  strictProtocol = false,
  allowApply = false,
  agentId = 'agent:mcp-canonical-http',
  principalId = 'operator:local',
  autonomousMax = null,
  hardMax = null,
  authorize = null,
  onApprovalRequired = null,
}) {
  if (!commerce) throw new Error('createCanonicalMcpHttpServer requires a Commerce instance');
  if (!LOOPBACK_HOSTS.has(host) && (!allowRemote || !authToken)) {
    throw new Error(
      `Refusing non-loopback bind (${host}) without both allowRemote=true and an explicit authToken`,
    );
  }

  const handler = createMcpHandler(
    () =>
      createCanonicalMcpServer({
        commerce,
        allowApply,
        agentId,
        principalId,
        autonomousMax,
        hardMax,
        authorize,
        onApprovalRequired,
      }),
    {
      legacy: strictProtocol ? 'reject' : 'stateless',
    },
  );
  const mcpHandler = toNodeHandler(handler);

  const server = http.createServer((req, res) => {
    void (async () => {
      const url = new URL(req.url || '/', `http://${req.headers.host || '127.0.0.1'}`);
      if (url.pathname === '/health') {
        res.writeHead(200, { 'content-type': 'application/json; charset=utf-8' });
        res.end(
          JSON.stringify({
            ok: true,
            service: 'stateset-mcp-canonical',
            version: CLI_VERSION,
            protocol: '2026-07-28',
            toolCount: 9,
          }),
        );
        return;
      }

      if (url.pathname !== '/mcp') {
        res.writeHead(404, { 'content-type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ error: `Not found: ${url.pathname}` }));
        return;
      }

      if (!verifyAuthToken(req, authToken)) {
        res.writeHead(401, {
          'content-type': 'application/json; charset=utf-8',
          'www-authenticate': 'Bearer',
        });
        res.end(JSON.stringify({ error: 'Unauthorized' }));
        return;
      }

      await mcpHandler(req, res);
    })();
  });

  return {
    server,
    start: () =>
      new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, host, () => {
          const addr = server.address();
          const boundPort = typeof addr === 'object' && addr ? addr.port : port;
          resolve({
            host,
            port: boundPort,
            url: `http://${host}:${boundPort}`,
            mcpUrl: `http://${host}:${boundPort}/mcp`,
          });
        });
      }),
    stop: () =>
      new Promise((resolve, reject) => {
        server.close((err) => (err ? reject(err) : resolve()));
      }),
  };
}
