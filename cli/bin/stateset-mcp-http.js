#!/usr/bin/env node
/**
 * StateSet Commerce MCP Server — Streamable HTTP, protocol revision 2026-07-28
 *
 * The hosted-agent entrypoint. It is STATELESS by construction: `createMcpHandler`
 * serves the 2026-07-28 revision from a per-request server factory, so every
 * exchange gets a freshly built MCP server, no `Mcp-Session-Id` is issued, and
 * nothing is retained between requests. Any request can land on any replica.
 *
 *   stateset-mcp-http --host 0.0.0.0 --port 8090
 *   →  POST http://host:8090/mcp     (MCP Streamable HTTP)
 *   →  GET  http://host:8090/health  (JSON status)
 *
 * 2025-era clients (those that predate the `_meta` envelope) are still served,
 * on the SDK's stateless legacy leg, from the SAME tool factory — the two eras
 * cannot drift apart. Pass `--strict-protocol` for a modern-only endpoint that
 * rejects them. Because serving is per-request in both eras, the 2025 session
 * operations `GET` and `DELETE` answer `405`.
 *
 * The protocol layer holds no state, so the commerce store is the only state,
 * and it is shared by every request: `--db` (default `:memory:`, a private
 * temp-file-backed store seeded with demo data once at boot). Point `--db` at a
 * real file to serve a durable store; writes are then disabled unless you pass
 * `--apply`.
 *
 * Three request guards run in front of the SDK handler, which is deliberately
 * validation-free, in the order Host → Origin → Auth:
 *   - Host (DNS rebinding): a loopback bind accepts only localhost Host values;
 *     any other bind REQUIRES `--allowed-host` (repeatable) and refuses to start
 *     without it, unless `--insecure-allow-any-host` is passed explicitly.
 *   - Origin (browser cross-origin): a request that carries an `Origin` header is
 *     rejected with 403 unless its origin is allowed. A loopback bind allows
 *     localhost origins; anything else must be listed via `--allowed-origin`
 *     (repeatable). Requests with no `Origin` — every non-browser MCP client —
 *     always pass.
 *   - Auth (API key): when any key is configured (`--api-key`, repeatable;
 *     `STATESET_MCP_API_KEYS`, comma-separated; `--api-key-file`), every `/mcp`
 *     request must present `Authorization: Bearer <key>` or `X-API-Key: <key>`
 *     or it gets 401 with a JSON-RPC error body and a `WWW-Authenticate`
 *     challenge. Keys are compared in constant time and never logged (only a
 *     6-char sha256 fingerprint). A non-loopback bind REQUIRES a key and
 *     refuses to start without one, unless `--insecure-no-auth` is passed
 *     explicitly. On a loopback bind auth is optional (off by default).
 *     `/health` stays open but reports only `status`/`version`/`protocol`
 *     to unauthenticated callers once auth is on.
 *
 * Contrast with the siblings:
 *   - `stateset-mcp`         stdio, one shared database, writes need --apply
 *   - `stateset-mcp-events`  stdio + HTTP event-stream sidecar
 */
import { createServer } from 'node:http';
import { createServer as createHttpsServer } from 'node:https';
import { Readable } from 'node:stream';
import { parseArgs } from 'node:util';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { runMain } from '../src/graceful-shutdown.js';
import { CLI_VERSION } from '../src/config.js';
import { createRexBlockLifecycle } from '../src/rex/index.js';
import { loadKernelConfig } from '../src/kernel-config.js';
import {
  API_KEYS_ENV,
  collectApiKeys,
  createApiKeyGuard,
  extractPresentedKey,
  keyFingerprint,
} from '../src/mcp/http-api-keys.js';
import { DEFAULT_MCP_TOOL_PROFILE } from '../src/mcp/default-tool-profile.js';
import { listenUrl, parseListenPort, requestPath } from '../src/mcp/http-listen.js';
import { createOriginGuard } from '../src/mcp/http-origins.js';
import {
  DEFAULT_MAX_BODY_BYTES,
  DEFAULT_RATE_LIMIT_RPM,
  HTTP_SECURITY_HEADERS,
  createContentLengthGuard,
  createRateLimiter,
  oauthTokenAllowsWrite,
  parseNonNegativeIntOption,
} from '../src/mcp/http-security.js';
import {
  createConcurrencyGate,
  createMcpHttpMetrics,
  extractTraceContext,
  formatStructuredAccessLog,
  resolveClientIp,
  verifyExternalJwtBearer,
} from '../src/mcp/http-production.js';
import {
  buildOAuthProtectedResourceMetadata,
  buildPoppyManifest,
  verifyDpopProof,
} from '../src/connectors/poppy.js';
import { createOAuthBroker, renderOAuthConsentHtml } from '../src/connectors/oauth-broker.js';

const HELP = `
StateSet Commerce MCP Server — Streamable HTTP (protocol 2026-07-28)  v${CLI_VERSION}

USAGE:
  stateset-mcp-http [options]

OPTIONS:
  --host <host>          Bind host (default: 127.0.0.1; use 0.0.0.0 to expose)
  --port <port>          Bind port (default: 8090; 0 chooses an available port)
  --db <path>            Shared store path (default: :memory:, seeded at boot)
  --profile <name>       Tool profile: core, operations, finance, agents, all
                         (default: core -- the stable tier; all = every tier)
  --domains <a,b,...>    Add specific tool domains to the selected profile
  --apply                Enable write tools against a durable --db
  --read-only            Disable write tools (default for a durable --db)
  --no-seed              Start with an EMPTY store (default: seeded demo data)
  --strict-protocol      Serve ONLY 2026-07-28; reject 2025-era clients
  --cnsa2-strict         Enforce CNSA 2.0 strict mode (ML-DSA-87 / ML-KEM-1024 / SHA-384;
                         env STATESET_CNSA2_STRICT=1)
  --kernel-policy <path> Trusted kernel policy JSON (env STATESET_KERNEL_POLICY)
  --actor <id>            Trusted operator/service identity for ERP audit and approvals
  --kernel-principal <path>
                         Trusted principal JSON (env STATESET_KERNEL_PRINCIPAL)
  --kernel-store-id <id> Logical store scope (env STATESET_KERNEL_STORE_ID)
  --kernel-host-effects <path>  Operator-owned provider and file bindings (env STATESET_KERNEL_HOST_EFFECTS)
  --kernel-approver <path>
                         Trusted NSR approver JSON for approval-gated commands
                         (env STATESET_KERNEL_APPROVER)
  --kernel-allow-legacy-writes
                         Expose writes without typed commands (unsafe migration only)
  --allowed-host <host>  Allowed Host header hostname (repeatable); DNS-rebinding
                         protection. Default: localhost-only on a loopback bind.
                         REQUIRED for any non-loopback --host.
  --insecure-allow-any-host
                         Skip Host validation on a non-loopback bind. Only for
                         a server that sits behind a proxy which already pins
                         the Host header. Never expose such a server directly.
  --allowed-origin <origin>
                         Allowed browser Origin (repeatable; a full origin such
                         as https://agent.example.com:8443, matched by scheme,
                         hostname and port). A bare hostname explicitly allows
                         HTTP(S) on any port for compatibility. Requests carrying
                         any other Origin get 403. Default: localhost origins
                         on a loopback bind, none otherwise. Requests with no
                         Origin header (non-browser clients) always pass.
  --api-key <key>        API key clients must present (repeatable). Also read
                         from STATESET_MCP_API_KEYS (comma-separated). Clients
                         send "Authorization: Bearer <key>" or "X-API-Key".
                         REQUIRED for any non-loopback --host; optional on
                         loopback. Keys must be at least 16 characters.
  --api-key-file <path>  File of API keys, one per line (# comments allowed).
  --public-url <origin>  Public HTTPS origin advertised in /.well-known/poppy.json
  --store-name <name>    Store name advertised in /.well-known/poppy.json
  --oauth-issuer <origin>
                         Optional OAuth 2.0 issuer for /.well-known/oauth-protected-resource
  --enable-oauth         Enable embedded OAuth 2.0 PKCE + DPoP broker (/oauth/authorize, /oauth/token, JWKS)
  --oauth-client-id <id> Registered OAuth client ID (default: instinct-agent)
  --oauth-redirect-uri <u>
                         Allowed OAuth redirect URI (repeatable)
  --require-dpop         Require RFC 9449 DPoP proof JWT on /mcp requests
  --max-body-bytes <n>   Maximum /mcp request body size in bytes (default: 1048576; 0 = unlimited)
  --rate-limit-rpm <n>   Per-client /mcp rate limit in requests/minute (default: 600; 0 = off)
  --max-concurrency <n>  Maximum in-flight HTTP requests before 503 backpressure (default: 128; 0 = unlimited)
  --trusted-proxy <ip>   Trusted reverse-proxy IP for X-Forwarded-For extraction (repeatable)
  --jwt-secret <secret>  External OAuth 2.1 HS256 JWT verification secret (min 16 chars)
  --jwt-public-key <p>   Path to PEM public key for external RS256/EdDSA JWT verification
  --jwt-issuer <iss>     Expected JWT issuer claim (iss)
  --jwt-audience <aud>   Expected JWT audience claim (aud)
  --access-log <mode>    Access logging mode: off (default) or json
  --tls-cert <path>      TLS certificate PEM path (requires --tls-key)
  --tls-key <path>       TLS private key PEM path (requires --tls-cert)
  --insecure-no-auth     Serve a non-loopback bind with NO authentication. Only
                         behind a proxy that authenticates every request itself.
  -h, --help             Show this help

CONNECT (Claude Desktop / any Streamable-HTTP MCP client):
  { "mcpServers": { "stateset": { "url": "http://localhost:8090/mcp" } } }
  With a key:
  { "mcpServers": { "stateset": { "url": "https://mcp.example.com/mcp",
      "headers": { "Authorization": "Bearer <key>" } } } }
`;

async function main() {
  const { values } = parseArgs({
    options: {
      host: { type: 'string' },
      port: { type: 'string' },
      db: { type: 'string' },
      actor: { type: 'string' },
      profile: { type: 'string', default: DEFAULT_MCP_TOOL_PROFILE },
      domains: { type: 'string' },
      apply: { type: 'boolean', default: false },
      'read-only': { type: 'boolean', default: false },
      'no-seed': { type: 'boolean', default: false },
      'strict-protocol': { type: 'boolean', default: false },
      'cnsa2-strict': { type: 'boolean', default: false },
      'kernel-policy': { type: 'string' },
      'kernel-principal': { type: 'string' },
      'kernel-store-id': { type: 'string' },
      'kernel-host-effects': { type: 'string' },
      'kernel-approver': { type: 'string' },
      'kernel-allow-legacy-writes': { type: 'boolean', default: false },
      'allowed-host': { type: 'string', multiple: true },
      'allowed-origin': { type: 'string', multiple: true },
      'insecure-allow-any-host': { type: 'boolean', default: false },
      'api-key': { type: 'string', multiple: true },
      'api-key-file': { type: 'string' },
      'public-url': { type: 'string' },
      'store-name': { type: 'string', default: 'StateSet iCommerce Store' },
      'oauth-issuer': { type: 'string' },
      'enable-oauth': { type: 'boolean', default: false },
      'oauth-client-id': { type: 'string', default: 'instinct-agent' },
      'oauth-redirect-uri': { type: 'string', multiple: true },
      'require-dpop': { type: 'boolean', default: false },
      'max-body-bytes': { type: 'string' },
      'rate-limit-rpm': { type: 'string' },
      'max-concurrency': { type: 'string' },
      'trusted-proxy': { type: 'string', multiple: true },
      'jwt-secret': { type: 'string' },
      'jwt-public-key': { type: 'string' },
      'jwt-issuer': { type: 'string' },
      'jwt-audience': { type: 'string' },
      'access-log': { type: 'string', default: 'off' },
      'tls-cert': { type: 'string' },
      'tls-key': { type: 'string' },
      'insecure-no-auth': { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });

  if (values.help) {
    console.error(HELP);
    process.exit(0);
  }

  const cnsa2Strict = Boolean(values['cnsa2-strict'] || process.env.STATESET_CNSA2_STRICT === '1');
  if (cnsa2Strict) {
    process.env.STATESET_CNSA2_STRICT = '1';
  }

  // Validate the entire argument before loading the native engine or opening
  // a store. parseInt would silently accept values such as "8090garbage".
  const port = parseListenPort(values.port);
  const maxBodyBytes = parseNonNegativeIntOption(
    values['max-body-bytes'],
    DEFAULT_MAX_BODY_BYTES,
    '--max-body-bytes',
  );
  const rateLimitRpm = parseNonNegativeIntOption(
    values['rate-limit-rpm'],
    DEFAULT_RATE_LIMIT_RPM,
    '--rate-limit-rpm',
  );
  const maxConcurrency = parseNonNegativeIntOption(
    values['max-concurrency'],
    128,
    '--max-concurrency',
  );
  const trustedProxies = values['trusted-proxy'] ?? [];
  const jwtSecret = values['jwt-secret'] || process.env.STATESET_MCP_JWT_SECRET || null;
  const jwtPublicKey = values['jwt-public-key']
    ? readFileSync(values['jwt-public-key'], 'utf8')
    : null;
  const externalJwtEnabled = Boolean(jwtSecret || jwtPublicKey);
  const accessLogMode = values['access-log'] || 'off';
  if (!['off', 'json'].includes(accessLogMode)) {
    throw new Error(`Invalid --access-log value "${accessLogMode}". Expected "off" or "json".`);
  }
  const tlsCertPath = values['tls-cert'] || null;
  const tlsKeyPath = values['tls-key'] || null;
  if (Boolean(tlsCertPath) !== Boolean(tlsKeyPath)) {
    throw new Error('--tls-cert and --tls-key must be provided together.');
  }
  const tlsOptions =
    tlsCertPath && tlsKeyPath
      ? { cert: readFileSync(tlsCertPath), key: readFileSync(tlsKeyPath) }
      : null;
  const concurrencyGate = createConcurrencyGate(maxConcurrency);
  const metrics = createMcpHttpMetrics();
  let draining = false;
  const checkContentLength = createContentLengthGuard(maxBodyBytes);
  const rateLimiter = createRateLimiter({ maxRequestsPerMinute: rateLimitRpm });
  const host = values.host || '127.0.0.1';
  const loopback = host === '127.0.0.1' || host === 'localhost' || host === '::1';
  const allowedOrigins = values['allowed-origin'] ?? [];
  const validateOrigin = createOriginGuard(allowedOrigins, { allowLocalhost: loopback });

  const [
    { Commerce },
    { createMcpHandler },
    { toNodeHandler, hostHeaderValidation, localhostHostValidation },
    { createStatesetMcpServer },
    { createStatesetV2McpServer },
    { seedDemoData },
  ] = await Promise.all([
    import('@stateset/embedded'),
    import('@modelcontextprotocol/server'),
    import('@modelcontextprotocol/node'),
    import('../src/mcp-server.js'),
    import('../src/mcp/v2-server.js'),
    import('../src/seeds/demo.js'),
  ]);

  const dbPath = values.db || ':memory:';
  const ephemeralDb = dbPath === ':memory:';
  // Native Commerce and the JS A2A runtime use independent SQLite
  // connections. A private temp file preserves ephemeral semantics while
  // giving both layers one transactional database; two literal `:memory:`
  // connections would silently create unrelated stores.
  const ephemeralDir = ephemeralDb ? mkdtempSync(join(tmpdir(), 'stateset-mcp-http-')) : null;
  const storageDbPath = ephemeralDir ? join(ephemeralDir, 'store.db') : dbPath;
  if (ephemeralDir) {
    process.once('exit', () => rmSync(ephemeralDir, { recursive: true, force: true }));
  }
  const seed = !values['no-seed'];
  const kernel = loadKernelConfig({
    policyPath: values['kernel-policy'],
    principalPath: values['kernel-principal'],
    storeId: values['kernel-store-id'],
    approverPath: values['kernel-approver'],
    hostEffectsPath: values['kernel-host-effects'],
    allowLegacyWrites: values['kernel-allow-legacy-writes'],
    requireForApply: values.apply,
  });

  // Writes are safe by default only when the store is ephemeral. A durable --db
  // needs explicit --apply regardless of auth: a key proves who the caller is,
  // not that the operator wants this replica mutating a real store.
  const allowApply = values['read-only'] ? false : ephemeralDb || values.apply;

  // DNS-rebinding protection: a browser on a victim's machine must not reach a
  // loopback MCP server by resolving an attacker domain to 127.0.0.1. A loopback
  // bind gets the localhost allowlist for free. An exposed bind usually sits
  // behind a proxy whose Host header we cannot guess, so it needs an explicit
  // --allowed-host — and FAILS CLOSED without one rather than silently serving
  // any Host. `--insecure-allow-any-host` is the deliberate escape hatch.
  const explicitHosts = values['allowed-host'] ?? [];
  let validateHost;
  if (explicitHosts.length > 0) {
    validateHost = hostHeaderValidation(explicitHosts);
  } else if (loopback) {
    validateHost = localhostHostValidation();
  } else if (values['insecure-allow-any-host']) {
    validateHost = null;
    console.error(
      `[stateset-mcp-http] WARNING: --insecure-allow-any-host on ${host}: Host header is not ` +
        'validated; DNS-rebinding protection is OFF. Only run this behind a proxy that pins Host.',
    );
  } else {
    throw new Error(
      `refusing to bind ${host}:${port} without a Host allowlist. A non-loopback bind must pass ` +
        '--allowed-host <hostname> (repeatable) with every hostname clients will use, e.g. ' +
        '--allowed-host mcp.example.com. To skip Host validation entirely (behind a proxy that ' +
        'already pins the Host header) pass --insecure-allow-any-host.',
    );
  }

  // Authentication: an exposed bind is reachable by anyone who can route to
  // it, so it FAILS CLOSED without a key. `--insecure-no-auth` is the
  // deliberate escape hatch for a proxy that authenticates upstream. Loopback
  // is local-only by construction; keys there are honoured but optional.
  const apiKeys = collectApiKeys({
    flags: values['api-key'],
    env: process.env[API_KEYS_ENV],
    file: values['api-key-file'],
  });
  const validateAuth = createApiKeyGuard(apiKeys);
  const anyAuthEnabled = Boolean(validateAuth || externalJwtEnabled || values['enable-oauth']);
  if (!anyAuthEnabled && !loopback) {
    if (values['insecure-no-auth']) {
      console.error(
        `[stateset-mcp-http] WARNING: --insecure-no-auth on ${host}: /mcp accepts requests from ` +
          'ANYONE who can reach this port. Only run this behind a proxy that authenticates every request.',
      );
    } else {
      throw new Error(
        `refusing to bind ${host}:${port} without authentication. A non-loopback bind must ` +
          `configure at least one API key via --api-key <key>, ${API_KEYS_ENV}=<key,...> or ` +
          '--api-key-file <path>. To serve without auth (behind a proxy that authenticates ' +
          'every request) pass --insecure-no-auth.',
      );
    }
  }

  // The store is the only state, shared by every request.
  const commerce = new Commerce(storageDbPath);
  if (seed && ephemeralDb) {
    await seedDemoData(commerce, { quiet: true });
  }

  const parsedDomains = values.domains
    ? values.domains
        .split(',')
        .map((value) => value.trim())
        .filter(Boolean)
    : [];
  const actorId = values.actor || process.env.STATESET_ERP_ACTOR || null;

  const makeMcpNodeHandler = (enableWrites) =>
    toNodeHandler(
      createMcpHandler(
        () =>
          createStatesetV2McpServer({
            commerce,
            dbPath: storageDbPath,
            allowApply: enableWrites,
            kernel,
            toolProfile: values.profile,
            toolDomains: parsedDomains,
            createServer: createStatesetMcpServer,
            actorId,
          }),
        {
          legacy: values['strict-protocol'] ? 'reject' : 'stateless',
          onerror: (error) => console.error(`[stateset-mcp-http] ${error.message}`),
        },
      ),
    );

  // Per-request server factory: this is what makes the endpoint stateless. The
  // same factory backs both the 2026-07-28 path and the legacy stateless leg.
  // When writes are enabled, we also keep a read-only handler so read-scoped
  // OAuth tokens (`poppy:read`) can never escalate to write mutations.
  const mcpHandler = makeMcpNodeHandler(allowApply);
  const readOnlyMcpHandler = allowApply ? makeMcpNodeHandler(false) : mcpHandler;

  // Build one server at boot so the first real request does not pay for the
  // ~940 one-time schema conversions cached inside the factory.
  const warmupServer = createStatesetV2McpServer({
    commerce,
    dbPath: storageDbPath,
    allowApply,
    kernel,
    toolProfile: values.profile,
    toolDomains: parsedDomains,
    createServer: createStatesetMcpServer,
    actorId,
  });
  await warmupServer.close();

  const startedAt = Date.now();

  function sendJson(res, status, body, extraHeaders = {}) {
    res.writeHead(status, {
      'Content-Type': 'application/json',
      ...HTTP_SECURITY_HEADERS,
      ...extraHeaders,
    });
    res.end(JSON.stringify(body));
  }

  /** Throwaway response so the auth guard can be consulted without writing a 401. */
  const nullRes = () => ({ writeHead() {}, end() {}, setHeader() {} });

  let oauthBroker = null;
  let resolvedOrigin = values['public-url'] || null;

  function ensureOAuthBroker(originUrl) {
    if (!values['enable-oauth']) return null;
    if (!oauthBroker) {
      oauthBroker = createOAuthBroker({
        issuer: values['oauth-issuer'] || originUrl,
        audience: originUrl,
        allowApply,
        cnsa2Strict,
        requirePqDpop: cnsa2Strict,
        clients: [
          {
            clientId: values['oauth-client-id'],
            redirectUris:
              values['oauth-redirect-uri']?.length > 0
                ? values['oauth-redirect-uri']
                : ['https://app.instinct.com/oauth/callback', 'https://muse.ai/oauth/callback'],
          },
        ],
      });
    }
    return oauthBroker;
  }

  const oauthRateLimiter = createRateLimiter({ maxRequestsPerMinute: 30 });

  function createBoundedReplayRequest(req, buf) {
    const stream = Readable.from(buf.length > 0 ? [buf] : []);
    const headers = { ...req.headers, 'content-length': String(buf.length) };
    delete headers['transfer-encoding'];
    return new Proxy(stream, {
      get(target, prop) {
        if (prop === 'headers') return headers;
        if (
          prop === 'method' ||
          prop === 'url' ||
          prop === 'socket' ||
          prop === 'httpVersion' ||
          prop === 'rawHeaders' ||
          prop === 'aborted'
        ) {
          return req[prop];
        }
        const val = Reflect.get(target, prop, target);
        return typeof val === 'function' ? val.bind(target) : val;
      },
    });
  }

  async function enforceStreamingBodyLimit(req, res, limitBytes) {
    if (!limitBytes || limitBytes <= 0) return req;
    if (req.headers['content-length'] !== undefined) return req;
    if (req.method === 'GET' || req.method === 'HEAD' || req.method === 'OPTIONS') return req;
    let total = 0;
    const chunks = [];
    for await (const chunk of req) {
      total += chunk.length;
      if (total > limitBytes) {
        res.writeHead(413, { 'Content-Type': 'application/json', ...HTTP_SECURITY_HEADERS });
        res.end(
          JSON.stringify({
            jsonrpc: '2.0',
            id: null,
            error: {
              code: -32013,
              message: `Request body too large (exceeds limit of ${limitBytes} bytes)`,
            },
          }),
        );
        req.destroy();
        return null;
      }
      chunks.push(chunk);
    }
    return createBoundedReplayRequest(req, Buffer.concat(chunks));
  }

  async function readBoundedBody(req, maxBytes = 65536) {
    let size = 0;
    const chunks = [];
    for await (const chunk of req) {
      size += chunk.length;
      if (size > maxBytes) throw new Error('Request too large');
      chunks.push(chunk);
    }
    return Buffer.concat(chunks).toString('utf8');
  }

  const requestHandler = (req, res) => {
    const startNs = process.hrtime.bigint();
    const trace = extractTraceContext(req);
    let loggedPrincipal = 'anonymous';
    let routeForMetrics = requestPath(req.url) ?? '__invalid__';

    res.setHeader('X-Request-Id', trace.requestId);
    res.setHeader('traceparent', trace.traceparent);

    if (!concurrencyGate.acquire()) {
      metrics.recordBackpressureRejected();
      metrics.recordRequest({
        method: req.method,
        route: routeForMetrics,
        status: 503,
        durationSec: 0,
      });
      sendJson(
        res,
        503,
        { error: 'server overloaded', retryAfterSeconds: 1 },
        { 'Retry-After': '1' },
      );
      return;
    }

    metrics.incInflight();
    let released = false;
    const finishTelemetry = () => {
      if (released) return;
      released = true;
      concurrencyGate.release();
      metrics.decInflight();
      const durationSec = Number(process.hrtime.bigint() - startNs) / 1e9;
      metrics.recordRequest({
        method: req.method,
        route: routeForMetrics,
        status: res.statusCode || 200,
        durationSec,
      });
      if (accessLogMode === 'json') {
        console.error(
          formatStructuredAccessLog({
            requestId: trace.requestId,
            traceId: trace.traceId,
            spanId: trace.spanId,
            method: req.method,
            path: routeForMetrics,
            status: res.statusCode || 200,
            durationMs: durationSec * 1000,
            principal: loggedPrincipal,
          }),
        );
      }
    };
    res.once('finish', finishTelemetry);
    res.once('close', finishTelemetry);

    void (async () => {
      const pathname = requestPath(req.url);
      if (pathname === null) {
        sendJson(res, 400, { error: 'invalid request target' });
        return;
      }
      routeForMetrics = pathname;

      if (pathname === '/live') {
        sendJson(res, 200, { status: 'alive', version: CLI_VERSION });
        return;
      }

      if (pathname === '/ready') {
        if (draining) {
          sendJson(res, 503, { status: 'draining', version: CLI_VERSION });
          return;
        }
        try {
          if (typeof commerce.healthCheck === 'function') {
            await commerce.healthCheck();
          }
          sendJson(res, 200, {
            status: 'ready',
            version: CLI_VERSION,
            inflight: concurrencyGate.inflight,
          });
        } catch {
          sendJson(res, 503, { status: 'not_ready', version: CLI_VERSION });
        }
        return;
      }

      if (pathname === '/metrics') {
        if (validateHost && !validateHost(req, res)) return;
        const authedForMetrics =
          !anyAuthEnabled ||
          (validateAuth && validateAuth(req, nullRes())) ||
          (externalJwtEnabled &&
            typeof req.headers.authorization === 'string' &&
            /^Bearer\s+(.+)$/i.test(req.headers.authorization.trim()) &&
            verifyExternalJwtBearer(req.headers.authorization.trim().slice(7), {
              jwtSecret,
              jwtPublicKey,
              issuer: values['jwt-issuer'] || values['oauth-issuer'] || null,
              audience: values['jwt-audience'] || null,
            }).valid);
        if (!authedForMetrics) {
          metrics.recordAuthFailure('metrics_unauthorized');
          sendJson(
            res,
            401,
            { error: 'Authentication required for /metrics' },
            { 'WWW-Authenticate': 'Bearer realm="stateset-mcp"' },
          );
          return;
        }
        res.writeHead(200, {
          'Content-Type': 'text/plain; version=0.0.4; charset=utf-8',
          ...HTTP_SECURITY_HEADERS,
        });
        res.end(metrics.renderPrometheus());
        return;
      }

      if (pathname === '/health') {
        // Open for deploy probes, but once auth is on the operational details
        // (store path, write mode) are only for authenticated callers.
        const authed = !validateAuth || validateAuth(req, nullRes());
        if (!authed) {
          sendJson(res, 200, {
            status: 'ok',
            version: CLI_VERSION,
            protocol: '2026-07-28',
            auth: 'required',
          });
          return;
        }
        sendJson(res, 200, {
          status: 'ok',
          version: CLI_VERSION,
          protocol: '2026-07-28',
          auth: validateAuth ? 'required' : 'off',
          legacy: values['strict-protocol'] ? 'reject' : 'stateless',
          stateless: true,
          db: dbPath,
          seeded: seed && ephemeralDb,
          writes: allowApply ? 'shared-store' : 'read-only',
          kernel: kernel ? (kernel.strict ? 'strict' : 'legacy-writes') : 'not-configured',
          cnsa2Strict,
          uptimeSeconds: Math.floor((Date.now() - startedAt) / 1000),
        });
        return;
      }

      const origin = resolvedOrigin || listenUrl(host, server.address()?.port ?? port);
      const activeOAuthBroker = ensureOAuthBroker(origin);
      const effectiveOauthIssuer = values['oauth-issuer'] || activeOAuthBroker?.issuer || null;

      if (pathname === '/.well-known/poppy.json') {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        const manifest = buildPoppyManifest({
          publicUrl: origin,
          organizationName: values['store-name'],
          mcpPath: '/mcp',
          oauthIssuer: effectiveOauthIssuer,
          allowApply,
        });
        sendJson(res, 200, manifest);
        return;
      }

      if (pathname === '/.well-known/oauth-protected-resource' && effectiveOauthIssuer) {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        sendJson(
          res,
          200,
          buildOAuthProtectedResourceMetadata({
            publicUrl: origin,
            oauthIssuer: effectiveOauthIssuer,
            allowApply,
            resourcePath: '/mcp',
          }),
        );
        return;
      }

      if (activeOAuthBroker && pathname === '/.well-known/oauth-authorization-server') {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        sendJson(res, 200, activeOAuthBroker.getServerMetadata());
        return;
      }

      if (activeOAuthBroker && pathname === '/.well-known/jwks.json') {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        sendJson(res, 200, activeOAuthBroker.getJwks());
        return;
      }

      if (activeOAuthBroker && pathname === '/oauth/authorize') {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        const oauthKey = `oauth-authz:${req.socket?.remoteAddress || 'unknown'}`;
        if (!oauthRateLimiter.guard(oauthKey, res)) return;
        const fullUrl = new URL(req.url, origin);
        if (req.method === 'GET') {
          const checked = activeOAuthBroker.validateAuthorizeRequest({
            responseType: fullUrl.searchParams.get('response_type'),
            clientId: fullUrl.searchParams.get('client_id'),
            redirectUri: fullUrl.searchParams.get('redirect_uri'),
            codeChallenge: fullUrl.searchParams.get('code_challenge'),
            codeChallengeMethod: fullUrl.searchParams.get('code_challenge_method'),
            scope: fullUrl.searchParams.get('scope') || 'poppy:read',
            state: fullUrl.searchParams.get('state') || '',
          });
          if (!checked.ok) {
            sendJson(res, 400, { error: checked.error, error_description: checked.description });
            return;
          }
          const csrfToken = activeOAuthBroker.createConsentChallenge(checked);
          res.writeHead(200, {
            'Content-Type': 'text/html; charset=utf-8',
            'Cache-Control': 'no-store',
            'X-Content-Type-Options': 'nosniff',
            'X-Frame-Options': 'DENY',
            'Content-Security-Policy':
              "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'",
          });
          res.end(
            renderOAuthConsentHtml({
              storeName: values['store-name'],
              clientId: checked.clientId,
              scopes: checked.scopes,
              redirectUri: checked.redirectUri,
              csrfToken,
              allowApply,
            }),
          );
          return;
        }
        if (req.method === 'POST') {
          const raw = await readBoundedBody(req);
          const params = new URLSearchParams(raw);
          const pending = activeOAuthBroker.consumeConsentChallenge(params.get('csrf_token') || '');
          if (!pending) {
            sendJson(res, 400, {
              error: 'invalid_request',
              error_description: 'Invalid or expired consent token',
            });
            return;
          }
          const redirectTarget = new URL(pending.redirectUri);
          if (params.get('decision') !== 'approve') {
            redirectTarget.searchParams.set('error', 'access_denied');
            if (pending.state) redirectTarget.searchParams.set('state', pending.state);
            res.writeHead(302, {
              Location: redirectTarget.toString(),
              'Cache-Control': 'no-store',
            });
            res.end();
            return;
          }
          if (validateAuth) {
            const operatorKey = params.get('operator_key') || '';
            const ok = validateAuth(
              { headers: { authorization: `Bearer ${operatorKey}` } },
              nullRes(),
            );
            if (!ok) {
              sendJson(res, 401, {
                error: 'access_denied',
                error_description: 'Invalid operator credential',
              });
              return;
            }
          }
          const issued = activeOAuthBroker.issueAuthorizationCode({
            clientId: pending.clientId,
            redirectUri: pending.redirectUri,
            codeChallenge: pending.codeChallenge,
            scope: pending.scopes.join(' '),
            subject: 'mcp-operator',
          });
          redirectTarget.searchParams.set('code', issued.code);
          if (pending.state) redirectTarget.searchParams.set('state', pending.state);
          res.writeHead(302, { Location: redirectTarget.toString(), 'Cache-Control': 'no-store' });
          res.end();
          return;
        }
      }

      if (
        activeOAuthBroker &&
        req.method === 'POST' &&
        (pathname === '/oauth/token' || pathname === '/oauth/revoke')
      ) {
        if (validateHost && !validateHost(req, res)) return;
        if (!validateOrigin(req, res)) return;
        const oauthKey = `oauth-tok:${req.socket?.remoteAddress || 'unknown'}`;
        if (!oauthRateLimiter.guard(oauthKey, res)) return;
        const raw = await readBoundedBody(req);
        const ctype = (req.headers['content-type'] || '').split(';')[0].trim().toLowerCase();
        let bodyParams;
        if (ctype === 'application/x-www-form-urlencoded') {
          bodyParams = Object.fromEntries(new URLSearchParams(raw).entries());
        } else if (ctype === 'application/json') {
          try {
            bodyParams = JSON.parse(raw);
          } catch {
            sendJson(res, 400, { error: 'invalid_request' });
            return;
          }
        } else {
          sendJson(res, 415, {
            error: 'Expected application/x-www-form-urlencoded or application/json',
          });
          return;
        }
        if (pathname === '/oauth/revoke') {
          activeOAuthBroker.revokeToken(bodyParams.token);
          sendJson(res, 200, { revoked: true });
          return;
        }
        if (bodyParams.grant_type !== 'authorization_code') {
          sendJson(res, 400, { error: 'unsupported_grant_type' });
          return;
        }
        const exchanged = activeOAuthBroker.exchangeAuthorizationCode({
          code: bodyParams.code,
          clientId: bodyParams.client_id,
          redirectUri: bodyParams.redirect_uri,
          codeVerifier: bodyParams.code_verifier,
          dpopHeader: req.headers.dpop || null,
          tokenUrl: `${origin}/oauth/token`,
        });
        if (!exchanged.ok) {
          sendJson(res, 400, { error: exchanged.error, error_description: exchanged.description });
          return;
        }
        sendJson(res, 200, exchanged.tokenResponse);
        return;
      }

      if (pathname !== '/mcp') {
        sendJson(res, 404, {
          error: 'not found',
          hint: 'MCP endpoint is /mcp; status is /health; Poppy discovery is /.well-known/poppy.json',
        });
        return;
      }

      // Guards run in front of the handler: the SDK entry is deliberately
      // validation-free. A guard that rejects has already written the response.
      if (validateHost && !validateHost(req, res)) return;
      if (!validateOrigin(req, res)) return;
      if (!checkContentLength(req, res)) return;

      let dpopVerified = null;
      if (req.headers.dpop) {
        dpopVerified = verifyDpopProof(req.headers.dpop, {
          method: req.method,
          url: `${origin}/mcp`,
        });
        if (!dpopVerified.valid) {
          sendJson(res, 401, { error: `Invalid DPoP proof (${dpopVerified.reason})` });
          return;
        }
      }

      let oauthAuthed = false;
      let oauthScopes = null;
      const clientIp = resolveClientIp(req, trustedProxies);
      let clientRateKey = `ip:${clientIp}`;
      if (activeOAuthBroker && typeof req.headers.authorization === 'string') {
        const m = /^(Bearer|DPoP)\s+([A-Za-z0-9_.-]+)$/i.exec(req.headers.authorization.trim());
        if (m) {
          const scheme = m[1].toLowerCase();
          const token = m[2];
          if (scheme === 'dpop' && !dpopVerified) {
            metrics.recordAuthFailure('dpop_required');
            sendJson(res, 401, { error: 'DPoP proof header required for DPoP access token' });
            return;
          }
          const check = activeOAuthBroker.verifyAccessToken(token, {
            dpopThumbprint: dpopVerified?.jkt || null,
          });
          if (check.valid) {
            oauthAuthed = true;
            oauthScopes = check.scopes;
            loggedPrincipal = `oauth:${check.clientId}:${check.subject}`;
            clientRateKey = loggedPrincipal;
          }
        }
      }

      if (!oauthAuthed && externalJwtEnabled && typeof req.headers.authorization === 'string') {
        const m = /^Bearer\s+([A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+)$/i.exec(
          req.headers.authorization.trim(),
        );
        if (m) {
          const jwtCheck = verifyExternalJwtBearer(m[1], {
            jwtSecret,
            jwtPublicKey,
            issuer: values['jwt-issuer'] || values['oauth-issuer'] || null,
            audience: values['jwt-audience'] || null,
          });
          if (jwtCheck.valid) {
            oauthAuthed = true;
            oauthScopes = jwtCheck.scopes;
            loggedPrincipal = jwtCheck.tenantId
              ? `jwt:${jwtCheck.tenantId}:${jwtCheck.subject}`
              : `jwt:${jwtCheck.subject}`;
            clientRateKey = loggedPrincipal;
          } else {
            metrics.recordAuthFailure(`jwt_${jwtCheck.reason}`);
          }
        }
      }

      if (!oauthAuthed) {
        if (validateAuth) {
          if (activeOAuthBroker || externalJwtEnabled) {
            const keyOk = validateAuth(req, nullRes());
            if (!keyOk) {
              metrics.recordAuthFailure('invalid_credential');
              sendJson(
                res,
                401,
                { error: 'Authentication required' },
                {
                  'WWW-Authenticate': `Bearer resource_metadata="${origin}/.well-known/oauth-protected-resource"`,
                },
              );
              return;
            }
          } else if (!validateAuth(req, res)) {
            metrics.recordAuthFailure('invalid_api_key');
            return;
          }
          const presented = extractPresentedKey(req);
          if (presented) {
            loggedPrincipal = `key:${keyFingerprint(presented)}`;
            clientRateKey = loggedPrincipal;
          }
        } else if (activeOAuthBroker || externalJwtEnabled) {
          metrics.recordAuthFailure('missing_bearer_token');
          sendJson(
            res,
            401,
            { error: 'OAuth access token required' },
            {
              'WWW-Authenticate': `Bearer resource_metadata="${origin}/.well-known/oauth-protected-resource"`,
            },
          );
          return;
        }
      }

      if (values['require-dpop'] && !dpopVerified) {
        metrics.recordAuthFailure('missing_dpop_header');
        sendJson(res, 401, { error: 'Invalid DPoP proof (missing_dpop_header)' });
        return;
      }

      if (rateLimiter && !rateLimiter.guard(clientRateKey, res)) {
        metrics.recordRateLimited();
        return;
      }

      for (const [hdr, val] of Object.entries(HTTP_SECURITY_HEADERS)) {
        res.setHeader(hdr, val);
      }

      // Attenuate OAuth callers whose granted scopes do not include write
      // authority (`poppy:write`) to the read-only handler so read-only tokens
      // can never execute mutations on an `--apply` server.
      const boundedReq = await enforceStreamingBodyLimit(req, res, maxBodyBytes);
      if (!boundedReq) return;
      const effectiveHandler =
        oauthAuthed && !oauthTokenAllowsWrite(oauthScopes) ? readOnlyMcpHandler : mcpHandler;
      await effectiveHandler(boundedReq, res);
    })().catch((error) => {
      console.error(`[stateset-mcp-http] request error: ${error.message}`);
      if (!res.headersSent) {
        sendJson(res, 500, { error: 'internal error' });
      } else {
        res.end();
      }
    });
  };

  const server = tlsOptions
    ? createHttpsServer(tlsOptions, requestHandler)
    : createServer(requestHandler);

  // DoS hardening timeouts (slowloris / stalled body protection)
  server.headersTimeout = 15_000;
  server.requestTimeout = 30_000;
  server.keepAliveTimeout = 5_000;

  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, () => resolve());
  });

  const address = server.address();
  const boundPort = typeof address === 'object' && address ? address.port : port;
  const scheme = tlsOptions ? 'https' : 'http';
  const baseUrl = listenUrl(host, boundPort).replace(/^http:/, `${scheme}:`);
  resolvedOrigin = values['public-url'] || baseUrl;
  ensureOAuthBroker(resolvedOrigin);

  const mcpResumeArgv = ['stateset-mcp-http'];
  if (!ephemeralDb) mcpResumeArgv.push('--db', resolve(dbPath));
  mcpResumeArgv.push('--host', host, '--port', String(boundPort), '--profile', values.profile);
  if (values.domains) mcpResumeArgv.push('--domains', values.domains);
  if (values.apply) mcpResumeArgv.push('--apply');
  if (values['read-only']) mcpResumeArgv.push('--read-only');
  if (values['no-seed']) mcpResumeArgv.push('--no-seed');
  if (values['strict-protocol']) mcpResumeArgv.push('--strict-protocol');
  const rexLifecycle = createRexBlockLifecycle({
    app: 'stateset-mcp-http',
    resumeArgv: mcpResumeArgv,
    cwd: process.cwd(),
  });
  rexLifecycle.status.idle(`MCP HTTP ${baseUrl}/mcp`, allowApply ? 'writes enabled' : 'read-only');

  // Register coordinated graceful drain hook (executed before process.exit).
  activeCleanup = async (signal) => {
    draining = true;
    rexLifecycle.shutdown(signal);
    server.closeIdleConnections?.();
    await new Promise((resolve) => {
      const timer = setTimeout(resolve, 5_000);
      timer.unref?.();
      server.close(() => {
        clearTimeout(timer);
        resolve();
      });
    });
    try {
      commerce.close?.();
    } catch {
      // Ignore close errors during shutdown.
    }
    if (ephemeralDir) {
      rmSync(ephemeralDir, { recursive: true, force: true });
    }
  };

  console.error(
    `[stateset-mcp-http] stateless MCP (protocol 2026-07-28) on ${baseUrl}/mcp ` +
      `(db: ${dbPath}, seed: ${seed && ephemeralDb ? 'demo data' : 'none'}, ` +
      `writes: ${allowApply ? 'enabled' : 'read-only'}, ` +
      `legacy 2025 clients: ${values['strict-protocol'] ? 'rejected' : 'served statelessly'}, ` +
      `hosts: ${explicitHosts.length > 0 ? explicitHosts.join(',') : loopback ? 'localhost' : 'ANY (insecure)'}, ` +
      `auth: ${validateAuth ? `required (${apiKeys.length} key${apiKeys.length === 1 ? '' : 's'}: ${apiKeys.map(keyFingerprint).join(',')})` : anyAuthEnabled ? 'required (oauth/jwt)' : loopback ? 'off' : 'OFF (insecure)'}, ` +
      `origins: ${allowedOrigins.length > 0 ? allowedOrigins.join(',') : loopback ? 'localhost (HTTP(S), any port)' : 'none (Origin-bearing requests rejected)'})`,
  );
}

let activeCleanup = null;
runMain('stateset-mcp-http', main, {
  cleanup: async (signal) => {
    if (activeCleanup) {
      await activeCleanup(signal);
    }
  },
});
