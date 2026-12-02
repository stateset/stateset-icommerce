'use strict';
const { describe, it } = require('node:test');
const assert = require('node:assert/strict');
const { randomUUID } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { Commerce } = require('..');

describe('Economic Agent Runtime, Introspection & Cart Tax', () => {
  it('exposes backend, healthCheck, metricsSnapshot, and calculateCartTax', async () => {
    const commerce = new Commerce(':memory:');
    try {
      assert.equal(commerce.backend(), 'sqlite');

      const health = await commerce.healthCheck();
      assert.equal(health.healthy, true);
      assert.equal(health.databaseReachable, true);
      assert.equal(health.databaseError ?? null, null);
      assert.equal(health.backend, 'sqlite');
      assert.equal(typeof health.checkedAt, 'string');
      assert.equal(typeof health.metrics.ordersCreated, 'number');

      const snapBefore = await commerce.metricsSnapshot();
      assert.equal(typeof snapBefore.enabled, 'boolean');
      assert.equal(typeof snapBefore.redGlobal.requests, 'number');

      // Seed a US-CA tax rate so cart tax calculation produces exact decimal tax
      const cart = await commerce.carts.create({
        customerEmail: 'tax-test@example.com',
        currency: 'USD',
      });
      await commerce.carts.addItem(cart.id, {
        sku: 'TAX-SKU-1',
        name: 'Taxable Widget',
        quantity: 2,
        unitPriceExact: '25.00',
      });
      await commerce.carts.setShippingAddress(cart.id, {
        firstName: 'Ada',
        lastName: 'Lovelace',
        line1: '100 Market St',
        city: 'San Francisco',
        state: 'CA',
        postalCode: '94105',
        country: 'US',
      });

      const tax = await commerce.calculateCartTax(cart.id);
      assert.equal(tax.subtotalExact, '50.00');
      assert.equal(typeof tax.totalTaxExact, 'string');
      assert.equal(typeof tax.totalExact, 'string');
      assert.ok(Number(tax.totalExact) >= 50.0);
    } finally {
      await commerce.close();
    }
  });

  it('compiles economic authority, previews, promotes, replays idempotently, and fails closed', async () => {
    const commerce = new Commerce(':memory:');
    try {
      const agent = {
        id: 'agent:node-treasury',
        principal_id: 'operator:owner',
        role: 'payments',
        tenant_id: 'tenant:node',
        store_id: 'store:node',
        capabilities: ['payments.create'],
      };
      const authority = {
        version: 'node-authority-v1',
        commands: {
          'payments.create': {
            capability: 'payments.create',
            autonomous_up_to: { amount: '20.00', currency: 'USD' },
            approval_up_to: { amount: '100.00', currency: 'USD' },
          },
        },
      };

      const runtime = commerce.agent(agent, authority);
      assert.equal(runtime.identity.id, 'agent:node-treasury');
      assert.equal(runtime.identity.store_id, 'store:node');

      const payIntent = {
        intent_id: randomUUID(),
        idempotency_key: 'node-intent-pay-1',
        verb: 'pay',
        agent_id: agent.id,
        principal_id: agent.principal_id,
        tenant_id: agent.tenant_id,
        store_id: agent.store_id,
        commitment: {
          amount: { amount: '12.34', currency: 'USD' },
        },
        payload: {
          amount: '12.34',
          currency: 'USD',
          payment_method: 'credit_card',
        },
        created_at: new Date().toISOString(),
      };

      const preview = await runtime.previewIntent(payIntent);
      assert.equal(preview.status, 'previewed');
      assert.equal(await commerce.payments.count(), 0);

      const applied = await runtime.applyIntent(payIntent);
      assert.equal(applied.status, 'succeeded');
      assert.ok(applied.result);
      assert.equal(await commerce.payments.count(), 1);

      // Idempotent replay returns the exact same receipt without duplicating payment
      const replay = await runtime.applyIntent(payIntent);
      assert.equal(replay.receipt_id, applied.receipt_id);
      assert.equal(await commerce.payments.count(), 1);

      // Amount above autonomous_up_to requires approval
      const overAutonomous = {
        ...payIntent,
        intent_id: randomUUID(),
        idempotency_key: 'node-intent-pay-approval',
        commitment: { amount: { amount: '30.00', currency: 'USD' } },
        payload: { amount: '30.00', currency: 'USD', payment_method: 'credit_card' },
      };
      const rejected = await runtime.previewIntent(overAutonomous);
      assert.equal(rejected.status, 'rejected');
      assert.ok(rejected.policy.reason_codes.includes('policy.approval_required'));

      // Identity mismatch fails closed
      await assert.rejects(
        () => runtime.previewIntent({ ...payIntent, agent_id: 'agent:impostor' }),
        /identity does not match/i,
      );

      // Unsupported verb fails closed
      await assert.rejects(
        () =>
          runtime.previewIntent({
            ...payIntent,
            intent_id: randomUUID(),
            idempotency_key: 'node-intent-quote-1',
            verb: 'quote',
            commitment: null,
            payload: {},
          }),
        /no atomic governed execution mapping/i,
      );

      // Operator runtime factory must never be auto-exposed in model tool descriptors
      const descriptors = JSON.parse(
        fs.readFileSync(path.join(__dirname, '..', 'tool-descriptors.json'), 'utf8'),
      );
      const toolNames = new Set(descriptors.tools.map((t) => t.name));
      assert.equal(toolNames.has('agent'), false);
    } finally {
      await commerce.close();
    }
  });
});
