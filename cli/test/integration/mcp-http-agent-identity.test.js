/**
 * stateset-mcp-http verified agent identity — end to end.
 *
 * Boots the real server with `--agent-issuers` pointing at a local JWKS, then
 * proves the property the feature exists for: two callers of ONE endpoint act
 * as two different kernel principals.
 *   1. An agent with a valid identity token can do what the issuer file
 *      grants, and is refused by the kernel for anything else — even though
 *      the operator principal is allowed to do it.
 *   2. The agent needs no API key; a bad token is a 401 even WITH a good key.
 *   3. Receipts name the agent's own principal, not the operator's.
 */

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { SignJWT, exportJWK, generateKeyPair } from 'jose';
import { Commerce } from '@stateset/embedded';
import { startupBudgetMs } from '../helpers/startup-budget.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BIN = path.resolve(__dirname, '../../bin/stateset-mcp-http.js');
const STRICT_POLICY = path.resolve(__dirname, '../../../kernel/examples/strict-policy.json');
const STRICT_PRINCIPAL = path.resolve(__dirname, '../../../kernel/examples/strict-principal.json');
const API_KEY = 'stateset-test-key-0123456789abcdef'; // gitleaks:allow
const PORT = 19560 + (process.pid % 400);
const SELLER_ID = 'seller-agent-under-test';
const AGENT_ID = 'f24a431d-108c-46e6-9357-b428c528210e';

const ENVELOPE = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'agent-identity-e2e', version: '1.0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

function parseBody(text) {
  if (text.includes('data:')) {
    const datas = text.split('\n').filter((l) => l.startsWith('data:'));
    return datas.length > 0 ? JSON.parse(datas[datas.length - 1].slice(5).trim()) : {};
  }
  return text.trim() ? JSON.parse(text) : {};
}

async function waitForHealth(base, child, getStderr, timeoutMs = startupBudgetMs(30_000)) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`stateset-mcp-http exited early (${child.exitCode}): ${getStderr()}`);
    }
    try {
      const res = await fetch(`${base}/health`);
      if (res.ok) return res.json();
    } catch {
      // booting
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`stateset-mcp-http not healthy within ${timeoutMs}ms; stderr=${getStderr()}`);
}

async function callTool(base, name, args, headers, id = 1) {
  const res = await fetch(`${base}/mcp`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/json, text/event-stream',
      'Mcp-Method': 'tools/call',
      'Mcp-Name': name,
      'MCP-Protocol-Version': '2026-07-28',
      ...headers,
    },
    body: JSON.stringify({
      jsonrpc: '2.0',
      id,
      method: 'tools/call',
      params: { name, arguments: args, _meta: ENVELOPE },
    }),
  });
  const json = parseBody(await res.text());
  const text = json.result?.content?.[0]?.text;
  let payload = null;
  try {
    payload = text ? JSON.parse(text) : null;
  } catch {
    payload = { raw: text };
  }
  return { status: res.status, json, payload, isError: json.result?.isError === true };
}

describe('stateset-mcp-http verified agent identity E2E', () => {
  let tmpDir;
  let dbPath;
  let child;
  let jwksServer;
  let issuerUrl;
  let signingKey;
  let strangerKey;
  const base = `http://127.0.0.1:${PORT}`;

  const token = (overrides = {}, key = signingKey) => {
    const now = Math.floor(Date.now() / 1000);
    return new SignJWT({
      iss: issuerUrl,
      aud: SELLER_ID,
      sub: AGENT_ID,
      env: 'sandbox',
      iat: now - 5,
      exp: now + 300,
      hid: { email: 'buyer@example.com' },
      aid: { id: AGENT_ID, name: 'Shopping agent' },
      ...overrides,
    })
      .setProtectedHeader({ alg: 'ES256', typ: 'kya+jwt', kid: 'e2e-key' })
      .sign(key);
  };

  before(async () => {
    const pair = await generateKeyPair('ES256');
    signingKey = pair.privateKey;
    strangerKey = (await generateKeyPair('ES256')).privateKey;
    const jwks = { keys: [{ ...(await exportJWK(pair.publicKey)), kid: 'e2e-key', alg: 'ES256' }] };
    jwksServer = http.createServer((req, res) => {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(jwks));
    });
    await new Promise((resolve) => jwksServer.listen(0, '127.0.0.1', resolve));
    issuerUrl = `http://127.0.0.1:${jwksServer.address().port}`;

    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcp-agent-id-'));
    dbPath = path.join(tmpDir, 'store.db');
    const issuersPath = path.join(tmpDir, 'agent-issuers.json');
    fs.writeFileSync(
      issuersPath,
      JSON.stringify({
        issuers: [
          {
            name: 'testissuer',
            issuer: issuerUrl,
            jwks_uri: `${issuerUrl}/.well-known/jwks.json`,
            env: 'sandbox',
            algorithms: ['ES256'],
            token_types: ['kya+jwt', 'kya-pay+jwt'],
            headers: ['kyapay-token'],
            audience: SELLER_ID,
            principal: {
              tenant_id: 'tenant:replace-me',
              // Deliberately narrower than the operator principal, which also
              // holds products.create.
              capabilities: ['customers.create'],
              // Naming a write tool here makes it visible, never authorised:
              // the kernel still requires the capability. Used below to prove
              // the kernel layer refuses independently of tool scoping.
              read_tools: ['list_products', 'create_product'],
            },
          },
        ],
      }),
    );

    child = spawn(
      process.execPath,
      [
        BIN,
        ...['--host', '127.0.0.1', '--port', String(PORT), '--db', dbPath, '--no-seed', '--apply'],
        ...['--kernel-policy', STRICT_POLICY, '--kernel-principal', STRICT_PRINCIPAL],
        ...['--kernel-store-id', 'store:replace-me', '--strict-protocol'],
        ...['--api-key', API_KEY, '--agent-issuers', issuersPath],
      ],
      { stdio: ['ignore', 'pipe', 'pipe'] },
    );
    let stderr = '';
    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString();
    });
    await waitForHealth(base, child, () => stderr);
  });

  after(async () => {
    if (child && !child.killed) {
      child.kill('SIGTERM');
      await new Promise((resolve) => {
        child.once('exit', resolve);
        setTimeout(resolve, 3000);
      });
    }
    await new Promise((resolve) => jwksServer.close(resolve));
    if (tmpDir && fs.existsSync(tmpDir)) fs.rmSync(tmpDir, { recursive: true, force: true });
  });

  const PRODUCT = { name: 'Agent Widget', sku: 'AGENT-WIDGET-1', price: '19.99' };

  it('runs an agent as its own principal, narrower than the operator', async () => {
    const agent = { 'kyapay-token': await token() };

    // Granted by the issuer file; note: no API key at all.
    const customer = await callTool(
      base,
      'create_customer',
      { email: 'agent-made@example.com', firstName: 'Grace', lastName: 'Hopper' },
      agent,
    );
    assert.equal(customer.status, 200);
    assert.equal(customer.payload?.success, true, JSON.stringify(customer.json));

    // Not granted to the agent: the kernel must refuse it...
    const agentProduct = await callTool(base, 'create_product', PRODUCT, agent, 2);
    assert.equal(agentProduct.status, 200);
    assert.notEqual(agentProduct.payload?.success, true, JSON.stringify(agentProduct.json));
    assert.match(JSON.stringify(agentProduct.json), /capabilit/i);

    // ...while the operator, on the same endpoint, is allowed.
    const operatorProduct = await callTool(
      base,
      'create_product',
      PRODUCT,
      { Authorization: `Bearer ${API_KEY}` },
      3,
    );
    assert.equal(operatorProduct.payload?.success, true, JSON.stringify(operatorProduct.json));
  });

  it('offers an agent only its granted writes and listed reads', async () => {
    const agent = { 'kyapay-token': await token() };
    const operator = { Authorization: `Bearer ${API_KEY}` };
    const listTools = async (headers) => {
      const res = await fetch(`${base}/mcp`, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Accept: 'application/json, text/event-stream',
          'Mcp-Method': 'tools/list',
          'MCP-Protocol-Version': '2026-07-28',
          ...headers,
        },
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 9,
          method: 'tools/list',
          params: { _meta: ENVELOPE },
        }),
      });
      return parseBody(await res.text()).result.tools.map((tool) => tool.name);
    };

    const agentTools = await listTools(agent);
    const operatorTools = await listTools(operator);
    assert.ok(agentTools.includes('create_customer'), 'granted write is offered');
    assert.ok(agentTools.includes('list_products'), 'listed read is offered');
    for (const hidden of ['list_customers', 'get_customer', 'list_orders', 'create_refund']) {
      assert.ok(!agentTools.includes(hidden), `${hidden} must not be offered to the agent`);
      assert.ok(operatorTools.includes(hidden), `${hidden} stays available to the operator`);
    }

    // Hidden is not enough: calling an unlisted read directly must fail too,
    // and must not leak the customer the agent itself created earlier.
    const read = await callTool(base, 'list_customers', {}, agent, 11);
    assert.ok(!JSON.stringify(read.json).includes('agent-made@example.com'), 'no customer data');
    assert.ok(read.json.error || read.isError, JSON.stringify(read.json));

    const allowedRead = await callTool(base, 'list_products', {}, agent, 12);
    assert.ok(!allowedRead.json.error && !allowedRead.isError, JSON.stringify(allowedRead.json));

    const operatorRead = await callTool(base, 'list_customers', {}, operator, 13);
    assert.ok(JSON.stringify(operatorRead.json).includes('agent-made@example.com'));
  });

  it('never falls back to the operator when a presented token is bad', async () => {
    const cases = [
      ['signed by a stranger', await token({}, strangerKey), 'bad_signature'],
      ['minted for another seller', await token({ aud: 'someone-else' }), 'claim_aud'],
      ['expired', await token({ iat: 1_700_000_000, exp: 1_700_000_300 }), 'expired'],
      ['garbage', 'not-a-token', 'malformed_token'],
    ];
    for (const [label, bad, reason] of cases) {
      const res = await callTool(
        base,
        'create_customer',
        { email: `nope-${reason}@example.com`, firstName: 'No', lastName: 'Way' },
        // A valid operator key rides along; it must not rescue the request.
        { 'kyapay-token': bad, Authorization: `Bearer ${API_KEY}` },
      );
      assert.equal(res.status, 401, label);
      assert.match(res.json.error.message, new RegExp(reason), label);
    }
  });

  it('still requires a credential when no agent token is presented', async () => {
    const res = await callTool(base, 'list_customers', {}, {});
    assert.equal(res.status, 401);
  });

  it('records the agent principal, not the operator, on its receipts', async () => {
    const store = new Commerce(dbPath);
    let bundle;
    try {
      const verified = JSON.parse(await store.kernelAudit.verifyChain());
      assert.equal(verified.valid, true);
      bundle = await store.kernelAudit.exportBundle();
    } finally {
      await store.close?.();
    }
    assert.ok(bundle.includes(`agent:testissuer:${AGENT_ID}`), 'agent principal on a receipt');
    assert.ok(bundle.includes('agent:replace-me'), 'operator principal on a receipt');
    assert.ok(!bundle.includes('buyer@example.com'), 'the delegating human email is not stored');
  });
});
