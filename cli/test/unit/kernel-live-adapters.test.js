import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync, verify } from 'node:crypto';
import Database from 'better-sqlite3';

import {
  createHostProviderHandler,
  shippoHostOperations,
  avalaraTaxHostOperations,
  taxJarHostOperations,
  reconcileUncertainProviderDispatch,
  createLiveFulfillmentOperations,
} from '../../src/kernel-host/provider-handler.js';
import { hostEffectDigest } from '../../src/kernel-host-digest.js';

function makeSignedRequest({ providerId, scope, token, tool, commandId, idempotencyKey, args }) {
  const body = {
    protocol: 'stateset.host-effect.v1',
    provider: providerId,
    tool,
    scope,
    command_id: commandId,
    idempotency_key: idempotencyKey,
    intent: {
      effect: { tool, file_checksums: {} },
      context_digest: 'a'.repeat(64),
      args_digest: hostEffectDigest(args),
    },
    args,
  };
  return new Request('https://provider.stateset.example/host-effects', {
    method: 'POST',
    headers: {
      authorization: `Bearer ${token}`,
      'idempotency-key': idempotencyKey,
      'content-type': 'application/json',
    },
    body: JSON.stringify(body),
  });
}

function mockJsonResponse(body, status = 200) {
  return {
    ok: status >= 200 && status < 300,
    status,
    async text() {
      return JSON.stringify(body);
    },
  };
}

describe('Initiative #2: Live Host-Effect Adapters (Shippo, Avalara, TaxJar, Reconciler)', () => {
  const scope = { principal: 'agent:ops', tenant: 'tenant:acme', store: 'store:us' };
  const token = 'operator-secret-token-0123456789';
  const { publicKey, privateKey } = generateKeyPairSync('ed25519');
  const privatePem = privateKey.export({ type: 'pkcs8', format: 'pem' }).toString();

  it('executes Shippo create_shipping_label and void_shipping_label behind signed Ed25519 provider handler', async () => {
    const db = new Database(':memory:');
    try {
      const calls = [];
      const fetchImpl = async (url, init) => {
        calls.push({ url, method: init.method, redirect: init.redirect });
        if (url.endsWith('/shipments/')) {
          return mockJsonResponse({
            object_id: 'shp_100',
            test: false,
            rates: [
              {
                object_id: 'rate_100',
                test: false,
                amount: '8.45',
                currency: 'USD',
                servicelevel: { token: 'usps_priority', name: 'Priority Mail' },
              },
            ],
          });
        }
        if (url.endsWith('/transactions/')) {
          return mockJsonResponse({
            object_id: 'tx_shippo_100',
            test: false,
            status: 'SUCCESS',
            tracking_number: '9400111899223',
            label_url: 'https://deliver.goshippo.com/tx_shippo_100.pdf',
          });
        }
        if (url.endsWith('/transactions/tx_shippo_100')) {
          return mockJsonResponse({ object_id: 'tx_shippo_100', test: false, status: 'SUCCESS' });
        }
        if (url.endsWith('/refunds/')) {
          return mockJsonResponse({ transaction: 'tx_shippo_100', status: 'SUCCESS' });
        }
        throw new Error(`Unexpected Shippo URL: ${url}`);
      };

      const handler = createHostProviderHandler({
        providerId: 'fulfillment-live',
        scope,
        token,
        signingKey: privatePem,
        db,
        operations: shippoHostOperations({
          db,
          apiToken: 'shippo_live_key',
          fetchImpl,
          liveMode: true,
        }),
      });

      const createArgs = {
        providerId: 'shippo',
        serviceCode: 'usps_priority',
        currency: 'USD',
        originAddress: {
          line1: '100 Main St',
          city: 'SF',
          state: 'CA',
          postalCode: '94105',
          country: 'US',
        },
        destinationAddress: {
          line1: '200 Elm St',
          city: 'NYC',
          state: 'NY',
          postalCode: '10001',
          country: 'US',
        },
        parcels: [{ weightGrams: '450' }],
      };
      const req = makeSignedRequest({
        providerId: 'fulfillment-live',
        scope,
        token,
        tool: 'create_shipping_label',
        commandId: 'cmd_shippo_1',
        idempotencyKey: 'idem_shippo_1',
        args: createArgs,
      });

      const res = await handler(req);
      assert.equal(res.status, 200);
      const body = await res.json();
      assert.equal(body.acknowledgement.reference, 'tx_shippo_100');
      assert.equal(body.result.label.amount, '8.45');
      assert.equal(body.result.label.trackingNumber, '9400111899223');
      assert.ok(
        verify(
          null,
          Buffer.from(`stateset.host-effect.v1\n${hostEffectDigest(body.acknowledgement)}`),
          publicKey,
          Buffer.from(body.signature, 'base64'),
        ),
      );
      assert.ok(calls.every((c) => c.redirect === 'error'));

      // Replay with same idempotency key does NOT re-invoke Shippo
      const prevCalls = calls.length;
      const replay = await handler(
        makeSignedRequest({
          providerId: 'fulfillment-live',
          scope,
          token,
          tool: 'create_shipping_label',
          commandId: 'cmd_shippo_1',
          idempotencyKey: 'idem_shippo_1',
          args: createArgs,
        }),
      );
      assert.equal(replay.status, 200);
      assert.equal(calls.length, prevCalls);

      // Void label
      const voidRes = await handler(
        makeSignedRequest({
          providerId: 'fulfillment-live',
          scope,
          token,
          tool: 'void_shipping_label',
          commandId: 'cmd_shippo_void_1',
          idempotencyKey: 'idem_shippo_void_1',
          args: { providerId: 'shippo', labelId: 'tx_shippo_100' },
        }),
      );
      assert.equal(voidRes.status, 200);
      const voidBody = await voidRes.json();
      assert.equal(voidBody.result.label.status, 'voided');
    } finally {
      db.close();
    }
  });

  it('commits and voids Avalara AvaTax and TaxJar transactions with exact decimal totals', async () => {
    const db = new Database(':memory:');
    try {
      const avalaraOps = avalaraTaxHostOperations({
        db,
        accountId: '1001',
        licenseKey: 'license-secret',
        companyCode: 'DEFAULT',
        environment: 'sandbox',
        fetchImpl: async (url) => {
          if (url.endsWith('/api/v2/transactions/createoradjust')) {
            return mockJsonResponse({
              id: 55501,
              code: 'DOC-001',
              status: 'Committed',
              totalTax: 7.25,
              totalAmount: 100.0,
              currencyCode: 'USD',
            });
          }
          if (url.endsWith('/transactions/DOC-001/void')) {
            return mockJsonResponse({ id: 55501, code: 'DOC-001', status: 'Cancelled' });
          }
          throw new Error(`Unexpected Avalara URL: ${url}`);
        },
      });

      const committed = await avalaraOps.commit_tax_transaction({
        args: {
          providerId: 'avalara',
          transactionReference: 'DOC-001',
          currency: 'USD',
          lines: [{ sku: 'SKU-1', quantity: '2', amount: '100.00' }],
        },
        commandId: 'cmd_ava_1',
      });
      assert.equal(committed.confirmed, true);
      assert.equal(committed.result.transaction.totalTax, '7.25');
      assert.equal(committed.result.transaction.totalAmount, '100');

      const voided = await avalaraOps.void_tax_transaction({
        args: { providerId: 'avalara', transactionId: 'DOC-001' },
      });
      assert.equal(voided.result.transaction.status, 'voided');

      const taxjarOps = taxJarHostOperations({
        db,
        apiToken: 'tj_live_token',
        fetchImpl: async (url, init) => {
          assert.equal(init.redirect, 'error');
          if (init.method === 'PUT' && url.endsWith('/v2/transactions/orders/TJ-001')) {
            return mockJsonResponse({
              order: { transaction_id: 'TJ-001', amount: 50.0, sales_tax: 4.13 },
            });
          }
          if (init.method === 'DELETE' && url.endsWith('/v2/transactions/orders/TJ-001')) {
            return mockJsonResponse({ order: { transaction_id: 'TJ-001' } });
          }
          throw new Error(`Unexpected TaxJar URL: ${url}`);
        },
      });
      const tjCommit = await taxjarOps.commit_tax_transaction({
        args: {
          providerId: 'taxjar',
          transactionReference: 'TJ-001',
          amount: '50.00',
          salesTax: '4.13',
        },
        commandId: 'cmd_tj_1',
      });
      assert.equal(tjCommit.result.transaction.totalTax, '4.13');
      const tjVoid = await taxjarOps.void_tax_transaction({
        args: { providerId: 'taxjar', transactionId: 'TJ-001' },
      });
      assert.equal(tjVoid.result.transaction.status, 'voided');
    } finally {
      db.close();
    }
  });

  it('rejects non-HTTPS provider URLs and reconciles uncertain dispatch claims atomically', async () => {
    const db = new Database(':memory:');
    try {
      assert.throws(
        () =>
          shippoHostOperations({ db, apiToken: 'tok', apiBaseUrl: 'http://insecure.example.com' }),
        /HTTPS/,
      );
      assert.throws(
        () => createLiveFulfillmentOperations({ db, carrier: { provider: 'unknown' } }),
        /Unsupported live carrier/,
      );

      let firstCall = true;
      const handler = createHostProviderHandler({
        providerId: 'reconcile-live',
        scope,
        token,
        signingKey: privatePem,
        db,
        operations: {
          commit_tax_transaction: async () => {
            if (firstCall) {
              firstCall = false;
              throw new Error('upstream socket hang up after commit');
            }
            throw new Error('must never be re-invoked automatically');
          },
        },
      });

      const args = { providerId: 'avalara', transactionReference: 'DOC-CRASH-1' };
      const req = makeSignedRequest({
        providerId: 'reconcile-live',
        scope,
        token,
        tool: 'commit_tax_transaction',
        commandId: 'cmd_crash_1',
        idempotencyKey: 'idem_crash_1',
        args,
      });

      // Crash retains incomplete claim with 409
      const failed = await handler(req);
      assert.equal(failed.status, 409);

      // Operator reconciles via upstream readback without re-dispatching
      const reconciled = await reconcileUncertainProviderDispatch({
        db,
        scope,
        tool: 'commit_tax_transaction',
        idempotencyKey: 'idem_crash_1',
        signingKey: privatePem,
        lookupProviderRecord: async () => ({
          confirmed: true,
          reference: 'DOC-CRASH-1',
          result: { success: true, provider: 'avalara', status: 'committed' },
        }),
      });
      assert.equal(reconciled.alreadySettled, false);
      assert.equal(reconciled.response.acknowledgement.reference, 'DOC-CRASH-1');

      // Subsequent replay now returns the settled 200 signed response directly
      const replayed = await handler(
        makeSignedRequest({
          providerId: 'reconcile-live',
          scope,
          token,
          tool: 'commit_tax_transaction',
          commandId: 'cmd_crash_1',
          idempotencyKey: 'idem_crash_1',
          args,
        }),
      );
      assert.equal(replayed.status, 200);
      const replayedBody = await replayed.json();
      assert.equal(replayedBody.acknowledgement.reference, 'DOC-CRASH-1');
    } finally {
      db.close();
    }
  });
});
