import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { z } from 'zod';

import { checkoutTools } from '../../src/tools/checkout.js';
import { promotionTools } from '../../src/tools/promotions.js';
import { taxTools } from '../../src/tools/tax.js';
import { resolveTokenPriceUsd } from '../../src/treasury/pricing.js';
import {
  loadTreasuryContext,
  recordDeposit,
  buyTokens,
  syncOnChainBalance,
} from '../../src/treasury/index.js';
import {
  WebhookSource,
  WebhookSourceTemplates,
  getCheckoutComSourceTemplate,
} from '../../src/webhooks/server.js';
import { ShopifyClient } from '../../src/adapters/shopify/client.js';
import { ShopifyAdapter } from '../../src/adapters/shopify/index.js';
import { ShopifyImporter } from '../../src/adapters/shopify/importer.js';
import { WooCommerceClient, validateUrl } from '../../src/adapters/woocommerce/client.js';
import { mapOrderToStateSet } from '../../src/adapters/woocommerce/mapper.js';
import { createWooCommerceWebhookHandlers } from '../../src/adapters/woocommerce/webhooks.js';
import { createStripeWebhookHandlers } from '../../src/adapters/stripe/webhooks.js';
import { executePreverifiedConnectorAction } from '../../src/connectors/wasm-marketplace.js';

function getTool(tools, name) {
  const tool = tools.find((t) => t.name === name);
  assert.ok(tool, `expected tool ${name}`);
  return tool;
}

describe('Wave 3D hardening', () => {
  describe('checkout tools --apply write gating', () => {
    const writeTools = [
      [
        'create_payment_link',
        { items: [{ sku: 'SKU-1', name: 'Widget', unitPrice: '9.99', quantity: 1 }] },
      ],
      ['express_checkout', { linkId: 'link-1', buyerId: 'buyer-1' }],
      ['agent_instant_checkout', { linkId: 'link-1', agentId: 'agent-1' }],
      ['revoke_payment_link', { linkId: 'link-1' }],
      ['checkout_with_crypto', { linkId: 'link-1', chain: 'base', token: 'USDC' }],
    ];

    for (const [name, params] of writeTools) {
      it(`${name} returns apply-required preview when allowApply is false`, async () => {
        const tool = getTool(checkoutTools, name);
        const res = await tool.handler({ params, allowApply: false });
        assert.equal(res.success, false);
        assert.match(res.error || '', /--apply/i);
      });
    }
  });

  describe('promotions and tax input validation', () => {
    it('rejects negative fixedAmountOff and maxDiscountAmount on create_promotion', () => {
      const tool = getTool(promotionTools, 'create_promotion');
      const schema = z.object(tool.inputSchema);
      assert.equal(
        schema.safeParse({ name: 'Promo', type: 'fixed_amount', fixedAmountOff: -5 }).success,
        false,
      );
      assert.equal(
        schema.safeParse({
          name: 'Promo',
          type: 'percentage',
          percentageOff: 10,
          maxDiscountAmount: -1,
        }).success,
        false,
      );
    });

    it('rejects unknown fields in update_promotion updates patch', () => {
      const tool = getTool(promotionTools, 'update_promotion');
      const schema = z.object(tool.inputSchema);
      assert.equal(
        schema.safeParse({
          promotionId: 'promo-1',
          updates: { name: 'Valid', maliciousField: true },
        }).success,
        false,
      );
    });

    it('rejects negative shippingAmount on calculate_tax', () => {
      const tool = getTool(taxTools, 'calculate_tax');
      const schema = z.object(tool.inputSchema);
      assert.equal(
        schema.safeParse({
          items: [{ id: '1', unitPrice: 10, quantity: 1 }],
          shippingAddress: { country: 'US', state: 'CA' },
          shippingAmount: -2,
        }).success,
        false,
      );
    });
  });

  describe('treasury exact math, bounds, and preview safety', () => {
    it('rejects zero and negative token prices', () => {
      assert.equal(resolveTokenPriceUsd({ symbol: 'ETH' }, { priceUsd: 0 }), null);
      assert.equal(resolveTokenPriceUsd({ symbol: 'ETH' }, { priceUsd: -10 }), null);
      assert.equal(resolveTokenPriceUsd({ symbol: 'ETH', priceUsd: -5 }), null);
    });

    it('validates slippagePct bounds and executes atomic exact-BigInt swaps in buyTokens', async () => {
      const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'stateset-wave3-treasury-'));
      try {
        const dbPath = path.join(tmpDir, 'treasury.db');
        const ctx = await loadTreasuryContext({ dbPath, configDir: tmpDir });
        try {
          await recordDeposit(
            {
              agentId: 'agent-1',
              chainId: 'base',
              tokenSymbol: 'USDC',
              amount: '100',
              txId: 'dep-1',
            },
            ctx,
          );

          await assert.rejects(
            () =>
              buyTokens(
                {
                  agentId: 'agent-1',
                  chainId: 'base',
                  fromSymbol: 'USDC',
                  toSymbol: 'ETH',
                  amount: '10',
                  priceUsd: 2000,
                  slippagePct: -1,
                },
                ctx,
              ),
            /slippage/i,
          );

          await assert.rejects(
            () =>
              buyTokens(
                {
                  agentId: 'agent-1',
                  chainId: 'base',
                  fromSymbol: 'USDC',
                  toSymbol: 'ETH',
                  amount: '10',
                  priceUsd: 2000,
                  slippagePct: 100,
                },
                ctx,
              ),
            /slippage/i,
          );

          const res = await buyTokens(
            {
              agentId: 'agent-1',
              chainId: 'base',
              fromSymbol: 'USDC',
              toSymbol: 'ETH',
              amount: '10',
              priceUsd: 2000,
              slippagePct: 0.5,
            },
            ctx,
          );
          // 10 / 2000 = 0.005 ETH, with 0.5% slippage => 0.004975 ETH = 4_975_000_000_000_000 wei
          assert.equal(res.from.symbol, 'USDC');
          assert.equal(res.to.symbol, 'ETH');
          assert.equal(res.to.amount, '0.004975');
          const usdcBal = ctx.store.getBalance({
            agentId: 'agent-1',
            chainId: 'base',
            tokenSymbol: 'USDC',
            tokenDecimals: 6,
          });
          const ethBal = ctx.store.getBalance({
            agentId: 'agent-1',
            chainId: 'base',
            tokenSymbol: 'ETH',
            tokenDecimals: 18,
          });
          assert.equal(usdcBal.balanceSmallest, 90_000_000n);
          assert.equal(ethBal.balanceSmallest, 4_975_000_000_000_000n);
        } finally {
          ctx.store.close();
        }
      } finally {
        await fs.rm(tmpDir, { recursive: true, force: true });
      }
    });

    it('defaults syncOnChainBalance to preview-only (apply=false)', () => {
      const src = syncOnChainBalance.toString();
      assert.match(src, /apply\s*=\s*false/);
    });
  });

  describe('webhook signature verification & adapters hardening', () => {
    it('enforces requireSignature and verifies Base64 HMAC-SHA256 for Shopify templates', () => {
      const secret = 'shopify-webhook-secret';
      const source = new WebhookSource({ ...WebhookSourceTemplates.shopify, secret });
      assert.equal(source.requireSignature, true);
      assert.equal(WebhookSourceTemplates.woocommerce.requireSignature, true);

      const payload = JSON.stringify({ id: 123, email: 'buyer@example.com' });
      const validSig = crypto.createHmac('sha256', secret).update(payload).digest('base64');
      assert.equal(source.verifySignature(payload, validSig), true);
      assert.equal(source.verifySignature(payload, 'invalid-sig'), false);

      const adapter = new ShopifyAdapter({
        shopDomain: 'demo.myshopify.com',
        accessToken: 'shpat_test',
      });
      assert.equal(adapter.verifyWebhookSignature(payload, validSig, secret).valid, true);
      assert.equal(adapter.verifyWebhookSignature(payload, 'bad', secret).valid, false);
    });

    it('forwards req.headers to Checkout.com customVerifier for authorization header checks', async () => {
      const secret = 'cko-hmac-secret';
      const authKey = 'cko-auth-key';
      const template = await getCheckoutComSourceTemplate({ authorizationHeader: authKey });
      const source = new WebhookSource({ ...template, secret });
      const payload = JSON.stringify({ id: 'evt_1', type: 'payment_captured' });
      const sig = crypto.createHmac('sha256', secret).update(payload).digest('hex');

      assert.equal(source.verifySignature(payload, sig, { authorization: authKey }), true);
      assert.equal(source.verifySignature(payload, sig, { authorization: 'wrong-key' }), false);
    });

    it('rejects path-traversal orderId in ShopifyClient write methods', async () => {
      const client = new ShopifyClient({
        shopDomain: 'demo.myshopify.com',
        accessToken: 'shpat_test',
      });
      await assert.rejects(() => client.updateOrder('../evil', { note: 'x' }), /Invalid Shopify/i);
      await assert.rejects(() => client.createFulfillment('123/../../x', {}), /Invalid Shopify/i);
      await assert.rejects(() => client.createRefund('123?foo=bar', {}), /Invalid Shopify/i);
    });

    it('overrides _getBatches in ShopifyImporter so per-entity CSV/JSON imports use file paths', () => {
      assert.equal(typeof ShopifyImporter.prototype._getBatches, 'function');
    });

    it('hardens WooCommerce validateUrl SSRF checks and enforces HTTPS in WooCommerceClient', () => {
      assert.equal(validateUrl('http://100.64.0.1').valid, false);
      assert.equal(validateUrl('http://169.254.169.254').valid, false);
      assert.equal(validateUrl('http://[::ffff:127.0.0.1]').valid, false);
      assert.equal(validateUrl('http://[fc00::1]').valid, false);
      assert.equal(validateUrl('http://mystore.example.com', { requireHttps: true }).valid, false);
      assert.throws(
        () =>
          new WooCommerceClient({
            siteUrl: 'http://mystore.example.com',
            consumerKey: 'ck_test',
            consumerSecret: 'cs_test',
          }),
        /HTTPS/i,
      );
    });

    it('computes WooCommerce order totals with exact decimals and wires updateFn in webhook upsert', async () => {
      const mapped = mapOrderToStateSet({
        id: 42,
        status: 'processing',
        currency: 'USD',
        total: '0.30',
        line_items: [
          { sku: 'A', name: 'Item A', quantity: 1, price: 0.1, total: '0.10' },
          { sku: 'B', name: 'Item B', quantity: 1, price: 0.2, total: '0.20' },
        ],
      });
      assert.equal(mapped.data.totalAmount, 0.3);
      assert.equal(mapped.data.totalAmountExact, '0.30');

      let updated = false;
      const commerce = {
        customers: {
          create: async () => ({ id: 'cust-1' }),
          update: async () => {
            updated = true;
            return { id: 'cust-1' };
          },
        },
      };
      const idMapStore = {
        lookup: () => ({ statesetId: 'cust-1' }),
        store: () => {},
      };
      const handlers = createWooCommerceWebhookHandlers(commerce, idMapStore);
      await handlers['customer.updated']({
        id: 7,
        email: 'ada@example.com',
        first_name: 'Ada',
        last_name: 'Lovelace',
      });
      assert.equal(updated, true);
    });

    it('routes Stripe charge.refunded via createRefundExact and handles payment_failed/canceled', async () => {
      const calls = [];
      const commerce = {
        payments: {
          createRefundExact: async (input) => {
            calls.push(['createRefundExact', input]);
            return { id: 'ref-1' };
          },
          markFailed: async (id, reason) => {
            calls.push(['markFailed', id, reason]);
          },
          cancel: async (id) => {
            calls.push(['cancel', id]);
          },
        },
      };
      const idMapStore = {
        lookup: (_p, entity, extId) =>
          entity === 'payments' && extId === 'pi_123' ? { statesetId: 'pay-1' } : null,
        store: () => {},
      };
      const handlers = createStripeWebhookHandlers(commerce, idMapStore);
      await handlers['charge.refunded']({
        id: 'ch_1',
        payment_intent: 'pi_123',
        amount_refunded: 1250,
        currency: 'usd',
        refunds: {
          data: [
            { id: 're_1', amount: 500, currency: 'usd', reason: 'requested_by_customer' },
            { id: 're_2', amount: 750, currency: 'usd', reason: 'duplicate' },
          ],
        },
      });
      await handlers['payment_intent.payment_failed']({
        id: 'pi_123',
        last_payment_error: { message: 'insufficient_funds' },
      });
      await handlers['payment_intent.canceled']({ id: 'pi_123' });

      assert.equal(calls.filter((c) => c[0] === 'createRefundExact').length, 2);
      assert.equal(calls[0][1].amount, '5.00');
      assert.equal(calls[1][1].amount, '7.50');
      assert.ok(calls.some((c) => c[0] === 'markFailed' && c[1] === 'pay-1'));
      assert.ok(calls.some((c) => c[0] === 'cancel' && c[1] === 'pay-1'));
    });

    it('requires a verified SHA-256 module digest in executePreverifiedConnectorAction', async () => {
      await assert.rejects(
        () =>
          executePreverifiedConnectorAction({
            connectorHome: '/tmp',
            connectorId: 'demo',
            action: 'ping',
            expectedSha256: 'not-a-sha256',
          }),
        /Verified module digest is required/i,
      );
    });
  });
});
