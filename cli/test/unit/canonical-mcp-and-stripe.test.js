import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import Database from 'better-sqlite3';
import { Commerce } from '@stateset/embedded';
import { IdMapStore } from '../../src/adapters/id-map-store.js';
import {
  createCanonicalMcpServer,
  createCanonicalMcpHttpServer,
  searchFullCatalog,
  buildSpendGuard,
} from '../../src/mcp/canonical-mcp-server.js';
import { stripeFileSource, migrateStripe, formatStripeReport } from '../../src/migrate/stripe.js';
import { createStudioServer } from '../../src/studio/server.js';

describe('Canonical 9-tool MCP server, Stripe migration, Governance Studio & Export CLI', () => {
  it('constructs the 9-tool canonical MCP server, searches the full catalog, and enforces exact spend guards', async () => {
    const commerce = new Commerce(':memory:');
    const server = createCanonicalMcpServer({
      commerce,
      allowApply: false,
      autonomousMax: '100.00',
      hardMax: '500.00',
    });
    assert.ok(server);

    const matches = searchFullCatalog('general ledger journal', 5);
    assert.ok(matches.length > 0);
    assert.ok(matches.some((m) => /journal|ledger|account/i.test(m.name)));

    const guard = buildSpendGuard({ autonomousMax: '100.00', hardMax: '500.00' });
    assert.equal((await guard('buy', { amount: '50.00', currency: 'USD' })).allowed, true);
    assert.equal((await guard('buy', { amount: '250.00', currency: 'USD' })).requiresApproval, true);
    assert.equal((await guard('buy', { amount: '900.00', currency: 'USD' })).allowed, false);
  });

  it('migrates Stripe JSON exports idempotently with exact cent-to-decimal conversion', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-stripe-'));
    try {
      fs.writeFileSync(
        path.join(tmpDir, 'customers.json'),
        JSON.stringify({
          data: [{ id: 'cus_123', email: 'stripe@example.com', name: 'Alan Turing' }],
        }),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'payment_intents.json'),
        JSON.stringify({
          data: [
            {
              id: 'pi_123',
              customer: 'cus_123',
              amount: 4999,
              amount_received: 4999,
              currency: 'usd',
              status: 'succeeded',
              description: 'Subscription charge',
            },
          ],
        }),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'invoices.json'),
        JSON.stringify({
          data: [
            {
              id: 'in_123',
              number: 'INV-STRIPE-1',
              customer: 'cus_123',
              currency: 'usd',
              total: 4999,
              status: 'paid',
              lines: { data: [{ id: 'il_1', description: 'Pro Plan', quantity: 1, amount: 4999 }] },
            },
          ],
        }),
      );

      const commerce = new Commerce(':memory:');
      const idMapDb = new Database(':memory:');
      const idMap = new IdMapStore(idMapDb);
      const source = stripeFileSource(tmpDir);

      const first = await migrateStripe({ commerce, idMap, source });
      assert.equal(first.ok, true, JSON.stringify(first));
      assert.equal(first.customers.created, 1);
      assert.equal(first.payments.created, 1);
      assert.equal(first.invoices.created, 1);
      assert.match(formatStripeReport(first), /CLEAN/);

      // Idempotent second run
      const second = await migrateStripe({ commerce, idMap, source });
      assert.equal(second.customers.created, 0);
      assert.equal(second.payments.created, 0);
      assert.equal(second.invoices.created, 0);
      idMapDb.close();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('serves /api/governance in Studio and exports accounting packets via stateset-export CLI', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-exp-'));
    const dbPath = path.join(tmpDir, 'store.db');
    try {
      const commerce = new Commerce(dbPath);
      const cust = await commerce.customers.create({
        email: 'ops@example.com',
        firstName: 'Ops',
        lastName: 'User',
        acceptsMarketing: false,
      });
      const prod = await commerce.products.create({
        name: 'Sensor Kit',
        variants: [{ sku: 'SENS-1', name: 'Sensor Kit', price: 75.0 }],
      });
      await commerce.products.update(prod.id, { status: 'active' });
      await commerce.orders.create({
        customerId: cust.id,
        items: [{ sku: 'SENS-1', name: 'Sensor Kit', quantity: 2, unitPrice: 75.0 }],
        currency: 'USD',
      });

      const studio = createStudioServer({
        commerce,
        dbLabel: dbPath,
        host: '127.0.0.1',
        port: 0,
        governancePolicy: { autonomousMax: '250.00', hardMax: '1000.00' },
      });
      const info = await studio.start();
      try {
        const gov = await (await fetch(`${info.url}/api/governance`)).json();
        assert.equal(gov.policy.autonomousMax, '250.00');
        assert.equal(gov.policy.hardMax, '1000.00');
      } finally {
        await studio.stop();
      }

      const binPath = path.resolve(import.meta.dirname, '../../bin/stateset-export.js');
      const packetJson = execFileSync(process.execPath, [binPath, '--db', dbPath, '--format', 'packet'], {
        encoding: 'utf8',
      });
      const packet = JSON.parse(packetJson);
      assert.equal(packet.summary.orderCount, 1);
      assert.equal(packet.summary.grossSales, '150.00');
      assert.equal(packet.manifestSha256.length, 64);

      const xeroOut = execFileSync(process.execPath, [binPath, '--db', dbPath, '--format', 'xero'], {
        encoding: 'utf8',
      });
      assert.match(xeroOut, /\*InvoiceNumber/);
      assert.match(xeroOut, /75\.00/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('serves the 9 canonical tools over Streamable HTTP with bearer-auth gating and fail-closed non-loopback bind', async () => {
    const commerce = new Commerce(':memory:');
    assert.throws(
      () => createCanonicalMcpHttpServer({ commerce, host: '0.0.0.0' }),
      /Refusing non-loopback bind/,
    );

    const secret = 'canonical-http-token';
    const httpMcp = createCanonicalMcpHttpServer({
      commerce,
      host: '127.0.0.1',
      port: 0,
      authToken: secret,
    });
    const info = await httpMcp.start();
    try {
      const health = await (await fetch(`${info.url}/health`)).json();
      assert.equal(health.ok, true);
      assert.equal(health.toolCount, 9);

      // Missing auth fails closed
      const unauth = await fetch(info.mcpUrl, {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' },
        body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list', params: {} }),
      });
      assert.equal(unauth.status, 401);

      // Authenticated 2026-07-28 tools/list returns exactly 9 tools
      const listRes = await fetch(info.mcpUrl, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          authorization: `Bearer ${secret}`,
          'mcp-method': 'tools/list',
          'mcp-protocol-version': '2026-07-28',
        },
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 2,
          method: 'tools/list',
          params: {
            _meta: {
              'io.modelcontextprotocol/protocolVersion': '2026-07-28',
              'io.modelcontextprotocol/clientInfo': { name: 'http-test', version: '0' },
              'io.modelcontextprotocol/clientCapabilities': {},
            },
          },
        }),
      });
      assert.equal(listRes.status, 200);
      const rawText = await listRes.text();
      const listJson = rawText.includes('data:')
        ? JSON.parse(rawText.split('\n').filter((l) => l.startsWith('data:')).pop().slice(5).trim())
        : JSON.parse(rawText);
      assert.equal(listJson.result?.tools?.length, 9);

      // Authenticated tools/call commerce_quote works statelessly over HTTP
      const quoteRes = await fetch(info.mcpUrl, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          authorization: `Bearer ${secret}`,
          'mcp-method': 'tools/call',
          'mcp-name': 'commerce_quote',
          'mcp-protocol-version': '2026-07-28',
        },
        body: JSON.stringify({
          jsonrpc: '2.0',
          id: 3,
          method: 'tools/call',
          params: {
            name: 'commerce_quote',
            arguments: { items: [{ sku: 'HTTP-1', quantity: 3, unitPrice: '10.00' }] },
            _meta: {
              'io.modelcontextprotocol/protocolVersion': '2026-07-28',
              'io.modelcontextprotocol/clientInfo': { name: 'http-test', version: '0' },
              'io.modelcontextprotocol/clientCapabilities': {},
            },
          },
        }),
      });
      assert.equal(quoteRes.status, 200);
      const quoteRaw = await quoteRes.text();
      const quoteRpc = quoteRaw.includes('data:')
        ? JSON.parse(quoteRaw.split('\n').filter((l) => l.startsWith('data:')).pop().slice(5).trim())
        : JSON.parse(quoteRaw);
      const quotePayload = JSON.parse(quoteRpc.result?.content?.[0]?.text || '{}');
      assert.equal(quotePayload.status, 'succeeded');
      assert.equal(quotePayload.result.subtotal, '30.00');
    } finally {
      await httpMcp.stop();
    }
  });
});
