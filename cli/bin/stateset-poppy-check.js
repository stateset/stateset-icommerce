#!/usr/bin/env node
/**
 * stateset-poppy-check — Personal Agent Readiness Auditor (Meta Muse & Instinct).
 *
 * Audits any store origin for Personal Agent Protocol (Poppy v1.0) compliance,
 * OpenAPI 3.1 / Streamable HTTP MCP discovery, RFC 9728 / RFC 8414 OAuth + DPoP
 * metadata, schema.org/Product JSON-LD, and Trust Kernel safety declarations.
 *
 * Usage:
 *   stateset-poppy-check https://store.example.com
 *   stateset poppy-check https://store.example.com --share
 *   stateset-poppy-check https://store.example.com --json
 *   stateset-poppy-check --self-test
 */

import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createServer } from 'node:http';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';

const HELP = `
stateset-poppy-check v${CLI_VERSION} — Meta Muse & Instinct Readiness Auditor (Poppy v1.0)

Usage:
  stateset-poppy-check <origin-url> [origin-url-2 ...] [options]
  stateset poppy-check <origin-url> [origin-url-2 ...] [options]

Options:
  --timeout <ms>     Per-request HTTP timeout in milliseconds (default: 5000)
  --json             Emit structured JSON audit report
  --share            Print a concise, shareable readiness scorecard
  --markdown         Print a sorted Markdown comparison leaderboard table
  --badge <path>     Write a shields-style SVG readiness badge to <path>
  --fix <dir>        Generate a tailored drop-in 100/100 Poppy readiness kit in <dir>
  --store-name <str> Optional store name used when generating --fix kit files
  --min-score <0-100> Fail with exit code 1 if score is below threshold (for CI gates)
  --self-test        Boot a local StateSet Muse + OAuth + Poppy server and verify 100/100
  -v, --version      Show version
  -h, --help         Show this help
`;

function gradeForScore(score) {
  if (score >= 95) return 'A+';
  if (score >= 90) return 'A';
  if (score >= 80) return 'B';
  if (score >= 70) return 'C';
  if (score >= 50) return 'D';
  return 'F';
}

async function fetchJson(url, timeoutMs) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const res = await fetch(url, {
      headers: { accept: 'application/json', 'user-agent': `stateset-poppy-check/${CLI_VERSION}` },
      signal: controller.signal,
    });
    const text = await res.text();
    let json = null;
    try {
      json = JSON.parse(text);
    } catch {
      // non-JSON response
    }
    return { ok: res.ok, status: res.status, json, text };
  } catch (err) {
    return {
      ok: false,
      status: 0,
      json: null,
      text: '',
      error: err instanceof Error ? err.message : String(err),
    };
  } finally {
    clearTimeout(timer);
  }
}

export async function auditPoppyOrigin(rawOrigin, { timeoutMs = 5000 } = {}) {
  const base = new URL(rawOrigin);
  const origin = base.origin;
  const checks = [];

  // 1. /.well-known/poppy.json (25 pts)
  const poppyRes = await fetchJson(`${origin}/.well-known/poppy.json`, timeoutMs);
  const poppy =
    poppyRes.ok && poppyRes.json && typeof poppyRes.json === 'object' ? poppyRes.json : null;
  const hasValidPoppy = Boolean(
    poppy && typeof poppy.protocol_version === 'string' && poppy.organization?.name,
  );
  checks.push({
    id: 'poppy_manifest',
    label: 'GET /.well-known/poppy.json (Poppy v1.0 manifest)',
    points: hasValidPoppy ? 25 : 0,
    maxPoints: 25,
    pass: hasValidPoppy,
    detail: hasValidPoppy
      ? `protocol_version=${poppy.protocol_version}, org="${poppy.organization.name}"`
      : `HTTP ${poppyRes.status || 'ERR'} (${poppyRes.error || 'missing or invalid poppy.json'})`,
  });

  // 2. Auth & DPoP posture (15 pts)
  const hasAuth = Boolean(
    poppy?.auth && Array.isArray(poppy.auth.scopes) && poppy.auth.scopes.length > 0,
  );
  const dpopSupported = Boolean(poppy?.auth?.dpop_supported);
  const authPoints = hasAuth ? (dpopSupported ? 15 : 10) : 0;
  checks.push({
    id: 'auth_posture',
    label: 'Scoped auth & RFC 9449 DPoP declaration',
    points: authPoints,
    maxPoints: 15,
    pass: authPoints === 15,
    detail: hasAuth
      ? `scopes=[${poppy.auth.scopes.join(', ')}], dpop=${dpopSupported}`
      : 'No auth/scopes block declared in poppy.json',
  });

  // 3. Structured API channels: OpenAPI / Streamable HTTP MCP (20 pts)
  const apis = Array.isArray(poppy?.apis) ? poppy.apis : [];
  const openApiEntry = apis.find((a) => a?.type === 'openapi' && a?.url);
  const mcpEntry = apis.find((a) => a?.type === 'mcp' && a?.url);
  const channelPoints = openApiEntry && mcpEntry ? 20 : openApiEntry || mcpEntry ? 15 : 0;
  checks.push({
    id: 'api_channels',
    label: 'Machine-readable API channels (OpenAPI 3.1 / Streamable HTTP MCP)',
    points: channelPoints,
    maxPoints: 20,
    pass: channelPoints >= 15,
    detail:
      apis.length > 0
        ? apis.map((a) => `${a.type}:${a.url}`).join(', ')
        : 'No OpenAPI or MCP channels declared in poppy.json',
  });

  // 4. OpenAPI reachability (15 pts)
  let openApiOk = false;
  let openApiDetail = 'No OpenAPI endpoint advertised';
  if (openApiEntry?.url) {
    const oaRes = await fetchJson(openApiEntry.url, timeoutMs);
    openApiOk = Boolean(oaRes.ok && oaRes.json?.openapi && oaRes.json?.paths);
    openApiDetail = openApiOk
      ? `OpenAPI ${oaRes.json.openapi} (${Object.keys(oaRes.json.paths).length} paths)`
      : `HTTP ${oaRes.status || 'ERR'} fetching ${openApiEntry.url}`;
  } else if (mcpEntry?.url) {
    // Check sibling /health or OPTIONS reachability if MCP-only
    const healthRes = await fetchJson(`${origin}/health`, timeoutMs);
    openApiOk = healthRes.ok;
    openApiDetail = openApiOk ? `MCP server healthy (${mcpEntry.url})` : `MCP health check failed`;
  }
  checks.push({
    id: 'endpoint_reachable',
    label: 'Advertised OpenAPI / MCP endpoint reachable',
    points: openApiOk ? 15 : 0,
    maxPoints: 15,
    pass: openApiOk,
    detail: openApiDetail,
  });

  // 5. OAuth RFC 9728 / RFC 8414 discovery (10 pts)
  const prRes = await fetchJson(`${origin}/.well-known/oauth-protected-resource`, timeoutMs);
  const asRes = await fetchJson(`${origin}/.well-known/oauth-authorization-server`, timeoutMs);
  const hasPr = Boolean(prRes.ok && Array.isArray(prRes.json?.authorization_servers));
  const hasAs = Boolean(asRes.ok && asRes.json?.token_endpoint);
  const oauthPts = hasPr && hasAs ? 10 : hasPr || hasAs ? 6 : 0;
  checks.push({
    id: 'oauth_discovery',
    label: 'OAuth 2.0 discovery (RFC 9728 / RFC 8414)',
    points: oauthPts,
    maxPoints: 10,
    pass: oauthPts >= 6,
    detail:
      hasPr || hasAs
        ? `protected-resource=${hasPr}, auth-server=${hasAs}`
        : 'No /.well-known/oauth-* metadata found (API-key-only or unconfigured)',
  });

  // 6. Storefront structured metadata or JSON-LD (10 pts)
  let structuredOk = Boolean(poppy?.web?.structured_data);
  let structuredDetail = structuredOk
    ? `Declared in poppy.json (${poppy.web.structured_data})`
    : 'Checking root HTML for schema.org JSON-LD';
  if (!structuredOk) {
    const htmlRes = await fetchJson(origin, timeoutMs);
    if (htmlRes.text && htmlRes.text.includes('application/ld+json')) {
      structuredOk = true;
      structuredDetail = 'Detected <script type="application/ld+json"> on storefront root';
    } else if (hasValidPoppy) {
      // Pure headless API store with valid Poppy & OpenAPI still gets partial credit
      structuredDetail = 'No storefront HTML JSON-LD (API-only endpoint)';
    }
  }
  checks.push({
    id: 'structured_web',
    label: 'Structured storefront discovery (web / schema.org JSON-LD)',
    points: structuredOk ? 10 : hasValidPoppy && (openApiOk || mcpEntry) ? 5 : 0,
    maxPoints: 10,
    pass: structuredOk,
    detail: structuredDetail,
  });

  // 7. Trust Kernel / exact-money / offline audit contract (5 pts)
  const tk = poppy?.extensions?.stateset_trust_kernel;
  const hasTk = Boolean(tk && tk.money_precision && tk.audit_contract);
  checks.push({
    id: 'trust_kernel',
    label: 'Trust Kernel guarantees (preview-by-default, exact decimal, SHA-256 audit)',
    points: hasTk ? 5 : 0,
    maxPoints: 5,
    pass: hasTk,
    detail: hasTk
      ? `precision=${tk.money_precision}, audit=${tk.audit_contract}, previewDefault=${tk.writes_preview_by_default}`
      : 'No stateset_trust_kernel extension declared',
  });

  const score = checks.reduce((sum, c) => sum + c.points, 0);
  const maxScore = checks.reduce((sum, c) => sum + c.maxPoints, 0);
  const grade = gradeForScore(score);

  return {
    ok: true,
    origin,
    score,
    maxScore,
    grade,
    museReady: hasValidPoppy && Boolean(openApiEntry || mcpEntry),
    instinctReady: hasValidPoppy && Boolean(mcpEntry || structuredOk),
    checks,
  };
}

function escapeXml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function badgeColorForScore(score) {
  if (score >= 90) return '#10b981';
  if (score >= 80) return '#0ea5e9';
  if (score >= 60) return '#f59e0b';
  return '#e11d48';
}

/**
 * Render a zero-dependency shields-style SVG readiness badge suitable for
 * embedding in merchant READMEs and CI artifacts.
 */
export function renderPoppyBadgeSvg(report) {
  const leftLabel = 'Poppy v1.0';
  const rightLabel = `${report.score}/${report.maxScore} ${report.grade}`;
  const leftWidth = 76;
  const rightWidth = Math.max(78, rightLabel.length * 7 + 18);
  const totalWidth = leftWidth + rightWidth;
  const color = badgeColorForScore(Number(report.score) || 0);
  const safeLeft = escapeXml(leftLabel);
  const safeRight = escapeXml(rightLabel);
  const aria = escapeXml(`${leftLabel}: ${rightLabel}`);

  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${totalWidth}" height="20" role="img" aria-label="${aria}">`,
    `  <title>${aria}</title>`,
    `  <linearGradient id="s" x2="0" y2="100%">`,
    `    <stop offset="0" stop-color="#bbb" stop-opacity=".1"/>`,
    `    <stop offset="1" stop-opacity=".1"/>`,
    `  </linearGradient>`,
    `  <clipPath id="r"><rect width="${totalWidth}" height="20" rx="3" fill="#fff"/></clipPath>`,
    `  <g clip-path="url(#r)">`,
    `    <rect width="${leftWidth}" height="20" fill="#1e293b"/>`,
    `    <rect x="${leftWidth}" width="${rightWidth}" height="20" fill="${color}"/>`,
    `    <rect width="${totalWidth}" height="20" fill="url(#s)"/>`,
    `  </g>`,
    `  <g fill="#fff" text-anchor="middle" font-family="Verdana,Geneva,DejaVu Sans,sans-serif" text-rendering="geometricPrecision" font-size="11">`,
    `    <text aria-hidden="true" x="${leftWidth / 2}" y="15" fill="#010101" fill-opacity=".3">${safeLeft}</text>`,
    `    <text x="${leftWidth / 2}" y="14" fill="#fff">${safeLeft}</text>`,
    `    <text aria-hidden="true" x="${leftWidth + rightWidth / 2}" y="15" fill="#010101" fill-opacity=".3">${safeRight}</text>`,
    `    <text x="${leftWidth + rightWidth / 2}" y="14" fill="#fff">${safeRight}</text>`,
    `  </g>`,
    `</svg>`,
    '',
  ].join('\n');
}

export function formatShareScorecard(report) {
  return [
    `Personal Agent Readiness Audit for ${report.origin}: ${report.score}/${report.maxScore} (${report.grade})`,
    `• Meta Muse ready: ${report.museReady ? 'YES' : 'NO'}`,
    `• Instinct ready:  ${report.instinctReady ? 'YES' : 'NO'}`,
    ...report.checks.map(
      (c) => `• [${c.pass ? 'PASS' : 'MISS'}] ${c.label} (${c.points}/${c.maxPoints})`,
    ),
    ``,
    `Generate README badge: npx -y -p @stateset/cli stateset-poppy-check ${report.origin} --badge ./poppy-badge.svg`,
    `README Markdown:      [![Poppy v1.0 ${report.score}/${report.maxScore} ${report.grade}](./poppy-badge.svg)](https://github.com/stateset/stateset-icommerce)`,
    `Powered by StateSet iCommerce: https://github.com/stateset/stateset-icommerce`,
  ].join('\n');
}

/**
 * Format one or more audit reports into a sorted Markdown leaderboard table
 * suitable for blog posts, GitHub READMEs, and social threads.
 */
export function formatMarkdownLeaderboard(reports) {
  const sorted = [...reports].sort((a, b) =>
    b.score !== a.score ? b.score - a.score : String(a.origin).localeCompare(String(b.origin)),
  );
  const checkMark = (report, id) => {
    const c = (report.checks || []).find((entry) => entry.id === id);
    if (!c) return '—';
    return c.pass ? 'PASS' : c.points > 0 ? 'PART' : 'MISS';
  };
  const lines = [
    '| Rank | Origin | Score | Grade | Meta Muse | Instinct | Poppy v1.0 | OAuth / DPoP | JSON-LD |',
    '| ---: | --- | ---: | :---: | :---: | :---: | :---: | :---: | :---: |',
    ...sorted.map((r, idx) =>
      [
        `| #${idx + 1}`,
        `\`${r.origin}\``,
        `**${r.score}/${r.maxScore}**`,
        `**${r.grade}**`,
        r.museReady ? 'READY' : 'NO',
        r.instinctReady ? 'READY' : 'NO',
        checkMark(r, 'poppy_manifest'),
        checkMark(r, 'oauth_discovery'),
        `${checkMark(r, 'structured_web')} |`,
      ].join(' | '),
    ),
    '',
    '_Audited with `npx -y -p @stateset/cli stateset-poppy-check <url1> <url2> --markdown` — [StateSet iCommerce](https://github.com/stateset/stateset-icommerce)_',
  ];
  return lines.join('\n');
}

/**
 * Generate a tailored drop-in Personal Agent Readiness Kit (`--fix <dir>`)
 * that upgrades any store origin to 100/100 (Grade A+) for Meta Muse & Instinct.
 */
export function generatePoppyFixKit(report, outDir, { storeName = null } = {}) {
  const parsed = new URL(report.origin);
  const origin = parsed.origin;
  const host = parsed.hostname;
  const displayName = storeName || `${host} Store`;
  const targetDir = path.resolve(outDir);
  const wellKnownDir = path.join(targetDir, '.well-known');
  fs.mkdirSync(wellKnownDir, { recursive: true });

  const poppyManifest = {
    protocol_version: '1.0',
    organization: {
      name: displayName,
      domain: host,
    },
    auth: {
      signed_out_supported: true,
      dpop_supported: true,
      methods: ['oauth2', 'bearer'],
      issuer: origin,
      scopes: ['poppy:read'],
      scope_hints: {
        'poppy:read':
          'Browse products, check live inventory stock, view orders, and preview write operations.',
      },
    },
    web: {
      storefront_url: origin,
      catalog_api: `${origin}/api/products`,
      checkout_url: `${origin}/checkout`,
      structured_data: 'schema.org/Product',
    },
    apis: [
      {
        id: 'stateset-openapi',
        type: 'openapi',
        url: `${origin}/openapi.json`,
        auth: 'oauth2',
        read_only: true,
      },
      {
        id: 'stateset-mcp',
        type: 'mcp',
        transport: 'streamable-http',
        protocol_revision: '2026-07-28',
        url: `${origin}/mcp`,
        auth: 'oauth2',
        read_only: true,
      },
    ],
    extensions: {
      stateset_trust_kernel: {
        writes_preview_by_default: true,
        writes_enabled: false,
        money_precision: 'decimal-128',
        audit_contract: 'sha256-jcs-v1',
        idempotency_required_for_writes: true,
        payment_rails: ['stripe_card', 'stripe_link', 'x402'],
      },
    },
  };

  const oauthProtectedResource = {
    resource: origin,
    authorization_servers: [origin],
    scopes_supported: ['poppy:read'],
    bearer_methods_supported: ['header'],
    dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
  };

  const nextRouteTs = [
    `// Drop into app/.well-known/poppy.json/route.ts in any Next.js App Router storefront`,
    `import { NextResponse } from 'next/server';`,
    ``,
    `const POPPY_MANIFEST = ${JSON.stringify(poppyManifest, null, 2)};`,
    ``,
    `export function GET() {`,
    `  return NextResponse.json(POPPY_MANIFEST, {`,
    `    headers: { 'Cache-Control': 'public, max-age=300' },`,
    `  });`,
    `}`,
    '',
  ].join('\n');

  const jsonLdSnippet = [
    `<!-- Drop into your product page <head> for Instinct & Meta Muse cloud browser discovery -->`,
    `<script type="application/ld+json">`,
    JSON.stringify(
      {
        '@context': 'https://schema.org',
        '@type': 'Product',
        name: 'Example Product',
        sku: 'SKU-001',
        url: `${origin}/products/example-product`,
        offers: {
          '@type': 'Offer',
          priceCurrency: 'USD',
          price: '49.99',
          availability: 'https://schema.org/InStock',
        },
      },
      null,
      2,
    ),
    `</script>`,
    '',
  ].join('\n');

  const caddySnippet = [
    `# Add to your Caddyfile for ${host} to serve Meta Muse + Instinct + Poppy v1.0 (100/100 A+)`,
    `${host} {`,
    `  handle /mcp* {`,
    `    reverse_proxy 127.0.0.1:8090 {`,
    `      header_up Host {host}`,
    `    }`,
    `  }`,
    `  handle /.well-known/* /openapi.json /oauth/* /v1/tools/* /health {`,
    `    reverse_proxy 127.0.0.1:8092 {`,
    `      header_up Host {host}`,
    `    }`,
    `  }`,
    `}`,
    '',
  ].join('\n');

  const missingChecks = (report.checks || []).filter((c) => !c.pass);
  const readme = [
    `# Personal Agent Readiness Upgrade Kit — ${origin}`,
    ``,
    `Current audit score: **${report.score}/${report.maxScore} (${report.grade})**`,
    ``,
    missingChecks.length > 0
      ? `## Gaps Fixed by This Kit\n${missingChecks.map((c) => `- [ ] ${c.label} (${c.points}/${c.maxPoints}) — ${c.detail}`).join('\n')}`
      : `## Status\nThis origin already passes all checks (${report.score}/${report.maxScore} ${report.grade}).`,
    ``,
    `## 3-Step Path to 100/100 (Grade A+)`,
    ``,
    `1. **Boot StateSet Personal Agent Connectors** (preview-only by default, zero external IdP):`,
    `   \`\`\`bash`,
    `   npx -y -p @stateset/cli stateset-muse --db ./store.db --public-url ${origin} --mcp-url ${origin}/mcp --enable-oauth --require-dpop --api-key-file ./muse-keys.txt`,
    `   npx -y -p @stateset/cli stateset-mcp-http --db ./store.db --public-url ${origin} --allowed-host ${host} --enable-oauth --require-dpop --api-key-file ./mcp-keys.txt`,
    `   \`\`\``,
    `2. **Publish discovery & structured data:**`,
    `   - Serve \`.well-known/poppy.json\` and \`.well-known/oauth-protected-resource\` (or drop \`next-poppy-route.ts\` into Next.js / \`Caddyfile.snippet\` into Caddy).`,
    `   - Embed \`product-jsonld.snippet.html\` on product pages.`,
    `3. **Re-verify & mint your 100/100 badge:**`,
    `   \`\`\`bash`,
    `   npx -y -p @stateset/cli stateset-poppy-check ${origin} --min-score 95 --badge ./poppy-badge.svg --share`,
    `   \`\`\``,
    ``,
    `Generated by StateSet iCommerce: https://github.com/stateset/stateset-icommerce`,
    '',
  ].join('\n');

  const written = [
    ['.well-known/poppy.json', `${JSON.stringify(poppyManifest, null, 2)}\n`],
    [
      '.well-known/oauth-protected-resource',
      `${JSON.stringify(oauthProtectedResource, null, 2)}\n`,
    ],
    ['next-poppy-route.ts', nextRouteTs],
    ['product-jsonld.snippet.html', jsonLdSnippet],
    ['Caddyfile.snippet', caddySnippet],
    ['poppy-badge.svg', renderPoppyBadgeSvg(report)],
    ['README.md', readme],
  ];

  const files = [];
  for (const [rel, content] of written) {
    const abs = path.join(targetDir, rel);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, content, 'utf8');
    files.push(rel);
  }

  return { dir: targetDir, files };
}

async function runSelfTest() {
  const [{ createEmbeddedAgentToolkit }, { createMuseConnector }, { createOAuthBroker }] =
    await Promise.all([
      import('../src/agent-toolkit.js'),
      import('../src/connectors/muse.js'),
      import('../src/connectors/oauth-broker.js'),
    ]);

  const toolkit = createEmbeddedAgentToolkit({ dbPath: ':memory:' });
  const srv = createServer();
  await new Promise((resolve) => srv.listen(0, '127.0.0.1', resolve));
  const { port } = srv.address();
  const origin = `http://127.0.0.1:${port}`;

  const oauthBroker = createOAuthBroker({
    issuer: origin,
    audience: origin,
    allowApply: false,
    clients: [{ clientId: 'meta-muse', redirectUris: ['https://muse.ai/oauth/callback'] }],
  });

  const connector = createMuseConnector({
    toolkit,
    apiKeys: ['poppy_self_test_key_0123456789'],
    publicUrl: origin,
    storeName: 'StateSet Self-Test Store',
    mcpUrl: `${origin}/mcp`,
    oauthBroker,
  });

  srv.on('request', (req, res) => {
    if (req.method === 'GET' && req.url === '/') {
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end(
        '<html><head><script type="application/ld+json">{"@type":"Product"}</script></head></html>',
      );
      return;
    }
    connector.handler(req, res);
  });

  try {
    const report = await auditPoppyOrigin(origin, { timeoutMs: 3000 });
    assert.equal(report.score, 100, `Expected 100/100 on self-test, got ${report.score}`);
    assert.equal(report.grade, 'A+');
    assert.equal(report.museReady, true);
    assert.equal(report.instinctReady, true);
    return report;
  } finally {
    await new Promise((resolve) => srv.close(resolve));
    connector.close();
    toolkit.close();
  }
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);

if (isMain) {
  const { values, positionals } = parseArgs({
    options: {
      timeout: { type: 'string', default: '5000' },
      json: { type: 'boolean', default: false },
      share: { type: 'boolean', default: false },
      markdown: { type: 'boolean', default: false },
      badge: { type: 'string' },
      fix: { type: 'string' },
      'store-name': { type: 'string' },
      'min-score': { type: 'string' },
      'self-test': { type: 'boolean', default: false },
      version: { type: 'boolean', short: 'v', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
    allowPositionals: true,
    strict: true,
  });

  if (values.version) {
    console.log(`stateset-poppy-check v${CLI_VERSION}`);
    process.exit(0);
  }
  if (values.help || (!values['self-test'] && positionals.length === 0)) {
    console.log(HELP);
    process.exit(values.help ? 0 : 2);
  }

  let minScore = null;
  if (values['min-score'] !== undefined) {
    minScore = Number.parseInt(values['min-score'], 10);
    if (!Number.isInteger(minScore) || minScore < 0 || minScore > 100) {
      console.error(`Invalid --min-score "${values['min-score']}" (expected integer 0..100)`);
      process.exit(2);
    }
  }

  const timeoutMs = Number.parseInt(values.timeout, 10);
  const resolvedTimeout = Number.isFinite(timeoutMs) ? timeoutMs : 5000;

  if (!values['self-test'] && positionals.length > 1) {
    const reports = await Promise.all(
      positionals.map((originUrl) => auditPoppyOrigin(originUrl, { timeoutMs: resolvedTimeout })),
    );
    const sorted = [...reports].sort((a, b) =>
      b.score !== a.score ? b.score - a.score : String(a.origin).localeCompare(String(b.origin)),
    );
    const passedMinScore = minScore === null ? true : sorted.every((r) => r.score >= minScore);
    if (values.json) {
      console.log(
        JSON.stringify(
          {
            ok: true,
            count: sorted.length,
            ...(minScore !== null ? { minScore, passedMinScore } : {}),
            results: sorted,
          },
          null,
          2,
        ),
      );
    } else {
      console.log(formatMarkdownLeaderboard(sorted));
    }
    if (!passedMinScore) {
      if (!values.json) {
        console.error(`FAIL: One or more origins scored below --min-score ${minScore}.`);
      }
      process.exit(1);
    }
    process.exit(0);
  }

  const report = values['self-test']
    ? await runSelfTest()
    : await auditPoppyOrigin(positionals[0], { timeoutMs: resolvedTimeout });

  if (values.badge) {
    const badgePath = path.resolve(values.badge);
    fs.mkdirSync(path.dirname(badgePath), { recursive: true });
    fs.writeFileSync(badgePath, renderPoppyBadgeSvg(report), 'utf8');
  }

  let fixKit = null;
  if (values.fix) {
    fixKit = generatePoppyFixKit(report, values.fix, {
      storeName: values['store-name'] || null,
    });
  }

  const passedMinScore = minScore === null ? true : report.score >= minScore;
  const outputReport = {
    ...report,
    ...(minScore !== null ? { minScore, passedMinScore } : {}),
    ...(fixKit ? { fixKit } : {}),
  };

  if (values.json) {
    console.log(JSON.stringify(outputReport, null, 2));
  } else if (values.markdown) {
    console.log(formatMarkdownLeaderboard([report]));
  } else if (values.share) {
    console.log(formatShareScorecard(report));
  } else {
    console.log(`\nStateSet Poppy v1.0 Readiness Audit — ${report.origin}`);
    console.log(
      `Score: ${report.score}/${report.maxScore} (${report.grade})  ·  Meta Muse: ${report.museReady ? 'READY' : 'NOT READY'}  ·  Instinct: ${report.instinctReady ? 'READY' : 'NOT READY'}\n`,
    );
    for (const c of report.checks) {
      console.log(
        `  [${c.pass ? 'PASS' : 'MISS'}] (${String(c.points).padStart(2, ' ')}/${String(c.maxPoints).padStart(2, ' ')}) ${c.label}`,
      );
      console.log(`         ${c.detail}`);
    }
    if (values.badge) {
      console.log(`\n  Badge written to: ${path.resolve(values.badge)}`);
    }
    if (fixKit) {
      console.log(
        `\n  Generated 100/100 Poppy upgrade kit (${fixKit.files.length} files) in: ${fixKit.dir}`,
      );
    } else if (report.score < 100) {
      console.log(
        `\n  Want 100/100 (A+) in 10 seconds? Run:\n    npx -y -p @stateset/cli stateset-poppy-check ${report.origin} --fix ./poppy-kit`,
      );
    }
    console.log('');
  }

  if (!passedMinScore) {
    if (!values.json) {
      console.error(
        `FAIL: Poppy readiness score ${report.score}/100 is below --min-score ${minScore}.`,
      );
    }
    process.exit(1);
  }
}
