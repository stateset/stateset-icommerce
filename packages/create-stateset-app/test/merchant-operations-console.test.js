import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { createRequire } from 'node:module';
import {
  auditOverview,
  budgetCommitments,
  budgetsOverview,
  engineOverview,
  exportAuditBundle,
  operateInventory,
  operateOrder,
  operationsSnapshot,
  provisionBudget,
  verifyAuditBundleOffline,
} from '../templates/storefront/lib/merchant-operations-console.js';

const require = createRequire(import.meta.url);
const { Commerce, KernelAudit } = require('../../../bindings/node/index.js');

describe('merchant operations control plane', () => {
  it('exposes engine telemetry, exact-decimal orders, inventory ops, GL trial balance, offline audit verification, and durable agent budgets', async () => {
    const commerce = new Commerce(':memory:');

    // Seed product + inventory + customer + order + GL accounts
    const product = await commerce.products.create({
      name: 'Precision Sensor',
      variants: [{ sku: 'SENS-001', name: 'Default', price: 49.95 }],
    });
    assert.ok(product.id);
    await commerce.products.activate(product.id);
    await commerce.inventory.createItem({
      sku: 'SENS-001',
      name: 'Precision Sensor',
      initialQuantity: 20,
    });
    const customer = await commerce.customers.create({
      email: 'ops-buyer@example.com',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });
    const order1 = await commerce.orders.create({
      customerId: customer.id,
      items: [
        {
          productId: product.id,
          sku: 'SENS-001',
          name: 'Precision Sensor',
          quantity: 2,
          unitPrice: 49.95,
        },
      ],
      currency: 'USD',
    });
    const order2 = await commerce.orders.create({
      customerId: customer.id,
      items: [
        {
          productId: product.id,
          sku: 'SENS-001',
          name: 'Precision Sensor',
          quantity: 1,
          unitPrice: 49.95,
        },
      ],
      currency: 'USD',
    });
    await commerce.generalLedger.initializeChartOfAccounts();

    // 1. Engine overview
    const overview = await engineOverview(commerce);
    assert.equal(overview.backend, 'sqlite');
    assert.equal(overview.health.healthy, true);
    assert.equal(overview.health.databaseReachable, true);
    assert.equal(overview.orderCount, 2);
    assert.equal(overview.inventoryLevels.length, 1);
    assert.equal(overview.inventoryLevels[0].sku, 'SENS-001');
    assert.equal(overview.inventoryLevels[0].onHand, '20');
    assert.ok(overview.ledger.accountCount > 0);
    assert.equal(overview.ledger.isBalanced, true);
    assert.equal(
      overview.recentOrders.find((o) => o.id === order1.id)?.totalAmount,
      '99.90',
    );

    // 2. Preview-by-default order operations (ship + cancel)
    const shipPreview = await operateOrder(
      commerce,
      order1.id,
      'ship',
      { trackingNumber: 'TRK-777' },
      false,
    );
    assert.equal(shipPreview.mode, 'preview');
    assert.equal(shipPreview.targetStatus, 'shipped');
    assert.equal((await commerce.orders.get(order1.id)).status, 'pending');

    const shipped = await operateOrder(
      commerce,
      order1.id,
      'ship',
      { trackingNumber: 'TRK-777' },
      true,
    );
    assert.equal(shipped.mode, 'applied');
    assert.equal(shipped.order.status, 'shipped');
    assert.equal(shipped.order.trackingNumber, 'TRK-777');

    const cancelPreview = await operateOrder(commerce, order2.id, 'cancel', {}, false);
    assert.equal(cancelPreview.mode, 'preview');
    const cancelled = await operateOrder(commerce, order2.id, 'cancel', {}, true);
    assert.equal(cancelled.mode, 'applied');
    assert.equal(cancelled.order.status, 'cancelled');

    // 3. Preview-by-default inventory adjustment
    // order1 (qty 2) shipped above and atomically deducted physical stock (20 -> 18).
    const invPreview = await operateInventory(commerce, 'SENS-001', 5, 'Restock', false);
    assert.equal(invPreview.mode, 'preview');
    assert.equal(invPreview.currentOnHand, '18');
    assert.equal((await commerce.inventory.getStock('SENS-001')).totalOnHand, '18');

    const invApplied = await operateInventory(commerce, 'SENS-001', 5, 'Restock', true);
    assert.equal(invApplied.mode, 'applied');
    assert.equal(invApplied.stock.onHand, '23');

    await assert.rejects(
      () => operateInventory(commerce, 'SENS-001', 0, 'Zero invalid', true),
      /non-zero whole integer/,
    );
    await assert.rejects(
      () => operateInventory(commerce, 'SENS-001', 2, '   ', true),
      /audit reason/,
    );

    // 4. Durable Economic Budget provisioning (preview vs apply + decimal validation)
    await assert.rejects(
      () =>
        provisionBudget(
          commerce,
          { budgetId: 'budget:bad', principalId: 'agent:1', amount: '-50.00', currency: 'USD' },
          true,
        ),
      /positive base-10 decimal/,
    );

    const budgetPreview = await provisionBudget(
      commerce,
      {
        budgetId: 'budget:ops:storefront',
        principalId: 'agent:storefront-ops',
        amount: '300.00',
        currency: 'USD',
        validFrom: '2025-01-01T00:00:00Z',
        expiresAt: '2030-01-01T00:00:00Z',
      },
      false,
    );
    assert.equal(budgetPreview.mode, 'preview');
    assert.equal((await budgetsOverview(commerce)).budgets.length, 0);

    const budgetApplied = await provisionBudget(
      commerce,
      {
        budgetId: 'budget:ops:storefront',
        principalId: 'agent:storefront-ops',
        amount: '300.00',
        currency: 'USD',
        validFrom: '2025-01-01T00:00:00Z',
        expiresAt: '2030-01-01T00:00:00Z',
      },
      true,
    );
    assert.equal(budgetApplied.mode, 'applied');
    assert.equal(budgetApplied.limit, '300.00');
    assert.equal(budgetApplied.available, '300.00');

    // Execute a governed customer creation command to seal a receipt & hash-chained audit entry
    const policy = {
      version: 'ops-console-v1',
      trusted_authority_keys: {},
      commands: {
        'customers.create': {
          required_capabilities: ['customers.create'],
          requires_approval: false,
          requires_tenant: false,
          requires_store: false,
          requires_agent_delegation: false,
          requires_signed_authority: false,
        },
      },
    };
    const receipt = await commerce.executeKernelCommand(
      {
        contract_version: '1.0',
        command_id: crypto.randomUUID(),
        idempotency_key: 'ops-console-customer-1',
        command_type: 'customers.create',
        policy_version: 'ops-console-v1',
        principal: {
          id: 'agent:storefront-ops',
          kind: 'agent',
          capabilities: ['customers.create'],
        },
        mode: 'apply',
        issued_at: new Date().toISOString(),
        payload: {
          email: 'governed-console@example.com',
          first_name: 'Grace',
          last_name: 'Hopper',
        },
      },
      policy,
    );
    assert.equal(receipt.status, 'succeeded');

    // 5. Audit overview, portable bundle export & offline verification (clean + tampered)
    const audit = await auditOverview(commerce);
    assert.equal(audit.supported, true);
    assert.equal(audit.verification.valid, true);
    assert.equal(audit.verification.entries, 1);
    assert.ok(audit.checkpoint.checkpoint_hash);

    const bundle = await exportAuditBundle(commerce);
    assert.equal(bundle.entries.length, 1);

    const verifiedClean = await verifyAuditBundleOffline(bundle, (json) =>
      KernelAudit.verifyBundle(json),
    );
    assert.equal(verifiedClean.valid, true);
    assert.equal(verifiedClean.entries, 1);

    const tampered = structuredClone(bundle);
    tampered.entries[0].receipt.command_type = 'tampered.command';
    const verifiedTampered = await verifyAuditBundleOffline(JSON.stringify(tampered), (json) =>
      KernelAudit.verifyBundle(json),
    );
    assert.equal(verifiedTampered.valid, false);
    assert.equal(verifiedTampered.first_invalid_sequence, 1);

    // 6. Commitments lookup + full aggregated snapshot
    const commitments = await budgetCommitments(commerce, 'budget:ops:storefront');
    assert.equal(commitments.budgetId, 'budget:ops:storefront');
    assert.equal(commitments.available, '300.00');
    assert.deepEqual(commitments.commitments, []);

    const snap = await operationsSnapshot(commerce);
    assert.equal(snap.engine.backend, 'sqlite');
    assert.equal(snap.audit.verification.entries, 1);
    assert.equal(snap.budgets.budgets.length, 1);
  });
});
