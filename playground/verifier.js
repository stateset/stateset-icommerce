/**
 * Browser & Node compatible zero-dependency SHA-256 JCS audit bundle verifier.
 *
 * Matches `cli/bin/stateset-verify.js` (`sha256-jcs-v1` contract v1.0) byte-for-byte
 * using Web Crypto (`globalThis.crypto.subtle`).
 */

export function canonicalJson(value) {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(',')}]`;
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`)
      .join(',')}}`;
  }
  const encoded = JSON.stringify(value);
  if (encoded === undefined) throw new Error('value has no canonical JSON form');
  return encoded;
}

const encoder = new TextEncoder();

export async function sha256Hex(value) {
  const bytes = encoder.encode(canonicalJson(value));
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new Error('Web Crypto SubtleCrypto is required for SHA-256 verification');
  }
  const digest = await subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, '0'))
    .join('');
}

export async function receiptAuditHash(previousHash, requestHash, receipt) {
  return sha256Hex({
    algorithm: 'sha256-jcs-v1',
    previous_audit_hash: previousHash,
    request_hash: requestHash,
    receipt,
  });
}

export async function computeCheckpointHash(checkpoint) {
  return sha256Hex({
    contract_version: checkpoint.contract_version,
    algorithm: checkpoint.algorithm,
    entries: checkpoint.entries,
    head_hash: checkpoint.head_hash,
    generated_at: checkpoint.generated_at,
  });
}

export async function buildAuditBundle(receipts, generatedAt = new Date().toISOString()) {
  const entries = [];
  let previous = null;

  for (let i = 0; i < receipts.length; i += 1) {
    const item = receipts[i];
    const sequence = i + 1;
    const requestHash = await sha256Hex(item.request);
    const auditHash = await receiptAuditHash(previous, requestHash, item.receipt);
    entries.push({
      sequence,
      previous_audit_hash: previous,
      request_hash: requestHash,
      audit_hash: auditHash,
      receipt: item.receipt,
    });
    previous = auditHash;
  }

  const checkpointBase = {
    contract_version: '1.0',
    algorithm: 'sha256-jcs-v1',
    entries: entries.length,
    head_hash: previous,
    generated_at: generatedAt,
  };
  const checkpointHash = await computeCheckpointHash(checkpointBase);

  return {
    contract_version: '1.0',
    algorithm: 'sha256-jcs-v1',
    entries,
    checkpoint: {
      ...checkpointBase,
      checkpoint_hash: checkpointHash,
    },
  };
}

export async function verifyAuditBundle(bundle) {
  if (!bundle || typeof bundle !== 'object') {
    throw new Error('Audit bundle must be a JSON object');
  }
  if (bundle.contract_version !== '1.0' || bundle.algorithm !== 'sha256-jcs-v1') {
    throw new Error(
      `Unsupported audit bundle contract ${bundle.contract_version} / algorithm ${bundle.algorithm}`,
    );
  }
  if (!Array.isArray(bundle.entries)) {
    throw new Error('Audit bundle is missing entries array');
  }

  let previous = null;
  let lastSequence = null;
  let entries = 0;
  const blockStatuses = [];

  for (const entry of bundle.entries) {
    entries += 1;
    const computed = await receiptAuditHash(previous, entry.request_hash, entry.receipt);
    const ok =
      (lastSequence === null || entry.sequence > lastSequence) &&
      entry.previous_audit_hash === previous &&
      entry.audit_hash === computed;

    blockStatuses.push({
      sequence: entry.sequence,
      commandType: entry.receipt?.command_type || 'unknown',
      status: entry.receipt?.status || 'unknown',
      auditHash: entry.audit_hash,
      computedHash: computed,
      valid: ok,
    });

    if (!ok) {
      return {
        valid: false,
        entries,
        head_hash: previous,
        first_invalid_sequence: entry.sequence,
        reason: 'hash_chain_mismatch',
        blockStatuses,
      };
    }
    lastSequence = entry.sequence;
    previous = entry.audit_hash;
  }

  const checkpoint = bundle.checkpoint;
  const expectedCheckpointHash = checkpoint ? await computeCheckpointHash(checkpoint) : null;
  if (
    !checkpoint ||
    checkpoint.contract_version !== bundle.contract_version ||
    checkpoint.algorithm !== bundle.algorithm ||
    checkpoint.checkpoint_hash !== expectedCheckpointHash ||
    checkpoint.entries !== entries ||
    checkpoint.head_hash !== previous
  ) {
    return {
      valid: false,
      entries,
      head_hash: previous,
      first_invalid_sequence: lastSequence ?? 0,
      reason: 'checkpoint_mismatch',
      blockStatuses,
    };
  }

  return {
    valid: true,
    entries,
    head_hash: previous,
    checkpoint_hash: checkpoint.checkpoint_hash,
    first_invalid_sequence: null,
    reason: null,
    blockStatuses,
  };
}

function gradeForPoppyScore(score) {
  if (score >= 95) return 'A+';
  if (score >= 90) return 'A';
  if (score >= 80) return 'B';
  if (score >= 70) return 'C';
  if (score >= 50) return 'D';
  return 'F';
}

function isSafeEndpointUrl(raw) {
  try {
    const parsed = new URL(raw);
    const loopback = ['localhost', '127.0.0.1', '[::1]'].includes(parsed.hostname);
    return parsed.protocol === 'https:' || (parsed.protocol === 'http:' && loopback);
  } catch {
    return false;
  }
}

export const POPPY_GRADER_PRESETS = {
  bare: {
    label: 'Bare Store (0/100 F)',
    manifest: {},
  },
  basic: {
    label: 'Basic Poppy (60/100 D)',
    manifest: {
      protocol_version: '1.0',
      organization: {
        name: 'Legacy Headless Store',
        domain: 'shop.legacy.example',
      },
      auth: {
        methods: ['bearer'],
        scopes: ['catalog:read'],
        dpop_supported: false,
      },
      apis: [
        {
          id: 'legacy-openapi',
          type: 'openapi',
          url: 'https://shop.legacy.example/openapi.json',
          auth: 'bearer',
        },
      ],
    },
  },
  stateset: {
    label: 'StateSet iCommerce (100/100 A+)',
    manifest: {
      protocol_version: '1.0',
      organization: {
        name: 'Acme Robotics Store',
        domain: 'commerce.example.com',
      },
      auth: {
        signed_out_supported: true,
        dpop_supported: true,
        methods: ['oauth2', 'bearer'],
        issuer: 'https://commerce.example.com',
        scopes: ['poppy:read'],
        scope_hints: {
          'poppy:read':
            'Browse products, check live inventory stock, view orders, and preview write operations.',
        },
      },
      web: {
        storefront_url: 'https://commerce.example.com',
        catalog_api: 'https://commerce.example.com/api/products',
        checkout_url: 'https://commerce.example.com/checkout',
        structured_data: 'schema.org/Product',
      },
      apis: [
        {
          id: 'stateset-openapi',
          type: 'openapi',
          url: 'https://commerce.example.com/openapi.json',
          auth: 'oauth2',
          read_only: true,
        },
        {
          id: 'stateset-mcp',
          type: 'mcp',
          transport: 'streamable-http',
          protocol_revision: '2026-07-28',
          url: 'https://commerce.example.com/mcp',
          auth: 'oauth2',
          read_only: true,
        },
      ],
      extensions: {
        stateset_trust_kernel: {
          writes_preview_by_default: true,
          money_precision: 'decimal-128',
          audit_contract: 'sha256-jcs-v1',
          idempotency_required_for_writes: true,
          payment_rails: ['stripe_card', 'stripe_link', 'x402'],
        },
      },
    },
  },
};

/**
 * Score a Poppy v1.0 `/.well-known/poppy.json` manifest (0-100) using the same
 * 7-check rubric as `stateset-poppy-check`.
 */
export function gradePoppyManifest(manifest) {
  const poppy = manifest && typeof manifest === 'object' && !Array.isArray(manifest) ? manifest : null;
  const checks = [];

  // 1. Poppy v1.0 manifest identity (25 pts)
  const hasValidPoppy = Boolean(
    poppy &&
      typeof poppy.protocol_version === 'string' &&
      poppy.protocol_version.trim().length > 0 &&
      typeof poppy.organization?.name === 'string' &&
      poppy.organization.name.trim().length > 0,
  );
  checks.push({
    id: 'poppy_manifest',
    label: 'Poppy v1.0 manifest identity (protocol_version & organization)',
    points: hasValidPoppy ? 25 : 0,
    maxPoints: 25,
    pass: hasValidPoppy,
    detail: hasValidPoppy
      ? `protocol_version=${poppy.protocol_version}, org="${poppy.organization.name}"`
      : 'Missing protocol_version or organization.name',
  });

  // 2. Scoped auth & RFC 9449 DPoP posture (15 pts)
  const hasScopes = Boolean(Array.isArray(poppy?.auth?.scopes) && poppy.auth.scopes.length > 0);
  const dpopSupported = Boolean(poppy?.auth?.dpop_supported);
  const authPoints = hasScopes ? (dpopSupported ? 15 : 10) : 0;
  checks.push({
    id: 'auth_posture',
    label: 'Scoped auth & RFC 9449 DPoP declaration',
    points: authPoints,
    maxPoints: 15,
    pass: authPoints === 15,
    detail: hasScopes
      ? `scopes=[${poppy.auth.scopes.join(', ')}], dpop_supported=${dpopSupported}`
      : 'No auth.scopes declared',
  });

  // 3. Structured API channels: OpenAPI 3.1 / Streamable HTTP MCP (20 pts)
  const apis = Array.isArray(poppy?.apis) ? poppy.apis : [];
  const openApiEntry = apis.find((a) => a?.type === 'openapi' && a?.url);
  const mcpEntry = apis.find((a) => a?.type === 'mcp' && a?.url);
  const channelPoints = openApiEntry && mcpEntry ? 20 : openApiEntry || mcpEntry ? 15 : 0;
  checks.push({
    id: 'api_channels',
    label: 'Structured API channels (OpenAPI 3.1 + Streamable HTTP MCP)',
    points: channelPoints,
    maxPoints: 20,
    pass: channelPoints === 20,
    detail:
      apis.length > 0
        ? apis.map((a) => `${a.type}:${a.url}`).join(', ')
        : 'No OpenAPI or MCP channels declared',
  });

  // 4. Transport & HTTPS endpoint hygiene (15 pts)
  const openApiUrlValid = openApiEntry ? isSafeEndpointUrl(openApiEntry.url) : false;
  const mcpUrlValid = mcpEntry ? isSafeEndpointUrl(mcpEntry.url) : false;
  const mcpRevOk = Boolean(mcpEntry && mcpEntry.protocol_revision === '2026-07-28');
  let hygienePoints = 0;
  let hygieneDetail = 'No valid HTTPS endpoint declared';
  if (mcpUrlValid && mcpRevOk && (!openApiEntry || openApiUrlValid)) {
    hygienePoints = 15;
    hygieneDetail = openApiEntry
      ? 'HTTPS OpenAPI + MCP Streamable HTTP 2026-07-28 verified'
      : 'HTTPS MCP Streamable HTTP 2026-07-28 verified';
  } else if (openApiUrlValid || mcpUrlValid) {
    hygienePoints = 10;
    hygieneDetail = openApiUrlValid
      ? 'HTTPS OpenAPI declared (add MCP 2026-07-28 for full Instinct compatibility)'
      : 'HTTPS MCP declared without protocol_revision 2026-07-28';
  }
  checks.push({
    id: 'endpoint_hygiene',
    label: 'HTTPS endpoint & MCP 2026-07-28 transport hygiene',
    points: hygienePoints,
    maxPoints: 15,
    pass: hygienePoints === 15,
    detail: hygieneDetail,
  });

  // 5. OAuth 2.0 PKCE issuer / RFC 9728 readiness (10 pts)
  const methods = Array.isArray(poppy?.auth?.methods) ? poppy.auth.methods : [];
  const hasOauthMethod = methods.includes('oauth2');
  const hasIssuer = Boolean(poppy?.auth?.issuer && isSafeEndpointUrl(poppy.auth.issuer));
  const oauthPoints = hasOauthMethod && hasIssuer ? 10 : hasOauthMethod || hasIssuer ? 5 : 0;
  checks.push({
    id: 'oauth_discovery',
    label: 'OAuth 2.0 PKCE issuer & account-linking readiness',
    points: oauthPoints,
    maxPoints: 10,
    pass: oauthPoints === 10,
    detail:
      hasOauthMethod && hasIssuer
        ? `oauth2 issuer=${poppy.auth.issuer}`
        : 'No OAuth 2.0 issuer declared (API-key-only or unconfigured)',
  });

  // 6. Storefront structured data / schema.org/Product (10 pts)
  const structuredOk = Boolean(poppy?.web?.structured_data);
  checks.push({
    id: 'structured_web',
    label: 'Structured storefront discovery (web / schema.org/Product)',
    points: structuredOk ? 10 : 0,
    maxPoints: 10,
    pass: structuredOk,
    detail: structuredOk
      ? `structured_data=${poppy.web.structured_data}`
      : 'Missing web.structured_data (schema.org/Product JSON-LD)',
  });

  // 7. Trust Kernel guarantees (5 pts)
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
  const grade = gradeForPoppyScore(score);

  return {
    score,
    maxScore,
    grade,
    museReady: hasValidPoppy && Boolean(openApiEntry || mcpEntry),
    instinctReady: hasValidPoppy && Boolean(mcpEntry || structuredOk),
    organizationName: poppy?.organization?.name || 'Unknown Store',
    domain: poppy?.organization?.domain || 'unknown',
    checks,
  };
}

function escapeBadgeXml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Render a shields-style SVG badge matching `stateset-poppy-check --badge`.
 */
export function renderPoppyBadgeSvg(report) {
  const score = Number(report?.score) || 0;
  const maxScore = Number(report?.maxScore) || 100;
  const grade = String(report?.grade || 'F');
  const leftLabel = 'Poppy v1.0';
  const rightLabel = `${score}/${maxScore} ${grade}`;
  const leftWidth = 76;
  const rightWidth = Math.max(78, rightLabel.length * 7 + 18);
  const totalWidth = leftWidth + rightWidth;
  const color = score >= 90 ? '#10b981' : score >= 80 ? '#0ea5e9' : score >= 60 ? '#f59e0b' : '#e11d48';
  const safeLeft = escapeBadgeXml(leftLabel);
  const safeRight = escapeBadgeXml(rightLabel);
  const aria = escapeBadgeXml(`${leftLabel}: ${rightLabel}`);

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
  ].join('\n');
}

const MAX_SHARE_BYTES = 16 * 1024;

/**
 * Encode a small JSON object (Poppy manifest or audit proof bundle) into a
 * URL-safe UTF-8 base64url token for `#poppy=<token>` / `#verifier=<token>` permalinks.
 */
export function encodeSharePayload(value) {
  const bytes = encoder.encode(JSON.stringify(value));
  if (bytes.length > MAX_SHARE_BYTES) {
    throw new Error(`Payload exceeds ${MAX_SHARE_BYTES} byte permalink limit`);
  }
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/**
 * Decode a URL-safe base64url permalink token back into a JSON object,
 * returning null if malformed or exceeding safety bounds.
 */
export function decodeSharePayload(token) {
  if (typeof token !== 'string' || !/^[A-Za-z0-9_-]{2,24000}$/.test(token)) {
    return null;
  }
  try {
    const pad = token.length % 4 === 0 ? '' : '='.repeat(4 - (token.length % 4));
    const bin = atob(token.replace(/-/g, '+').replace(/_/g, '/') + pad);
    if (bin.length > MAX_SHARE_BYTES) return null;
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
    const parsed = JSON.parse(new TextDecoder().decode(bytes));
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}
