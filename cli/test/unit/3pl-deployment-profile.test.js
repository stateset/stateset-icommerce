/**
 * Production 3PL Deployment Profile Certification Suite (DCL / Capacity profile).
 *
 * Loads the shipped least-privilege policy and principal artifacts at
 * `kernel/examples/3pl-fulfillment-policy.json` and
 * `kernel/examples/3pl-fulfillment-principal.json` into a strict Trust Kernel
 * MCP server and certifies five operational invariants:
 *   1. Least-privilege strict exposure: fulfillment/warehouse writes are
 *      exposed; financial settlement and destructive writes are withheld.
 *   2. Split-box partial fulfillment produces governed receipts and exact
 *      per-line physical stock deduction (only shipped SKU deducted).
 *   3. Over-shipment rejection leaves status, version, stock, and outbox
 *      completely untouched (atomic rollback).
 *   4. Out-of-scope privilege escalation (e.g. refund settlement or payment
 *      creation) is refused with a durable denial receipt in the audit chain.
 *   5. Return RMA intake + receipt works inside 3PL scope, and the exported
 *      `KernelAudit` bundle verifies offline without the database (catching
 *      any 1-character tamper).
 */

import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';

import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { verifyAuditBundle } from '../../bin/stateset-verify.js';

const require = createRequire(import.meta.url);
const { Commerce, KernelAudit } = require('@stateset/embedded');

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, '..', '..', '..');
const policyTemplate = JSON.parse(
  readFileSync(join(repoRoot, 'kernel', 'examples', '3pl-fulfillment-policy.json'), 'utf8'),
);
const principalTemplate = JSON.parse(
  readFileSync(join(repoRoot, 'kernel', 'examples', '3pl-fulfillment-principal.json'), 'utf8'),
);

function instantiate3plProfile({
  tenantId = 'tenant:3pl-dcl',
  storeId = 'store:warehouse-west',
} = {}) {
  const policy = {
    ...policyTemplate,
    commands: Object.fromEntries(
      Object.entries(policyTemplate.commands).map(([cmd, rule]) => [
        cmd,
        {
          ...rule,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
        },
      ]),
    ),
  };
  const principal = {
    id: principalTemplate.id,
    kind: principalTemplate.kind,
    tenantId,
    delegatedBy: principalTemplate.delegated_by,
    capabilities: [...principalTemplate.capabilities],
  };
  return { policy, principal, tenantId, storeId };
}

describe('Certified Production 3PL Deployment Profile (kernel/examples/3pl-fulfillment-*)', () => {
  it('certifies least-privilege scoping, split-box fulfillment, atomic rollback, denial receipts, and offline audit', async (t) => {
    const dir = mkdtempSync(join(tmpdir(), 'stateset-3pl-cert-'));
    const dbPath = join(dir, 'warehouse.db');
    const commerce = new Commerce(dbPath);
    const { policy, principal, tenantId, storeId } = instantiate3plProfile();

    const toolkit = createEmbeddedAgentToolkit({
      commerce,
      dbPath,
      policyStorePath: join(dir, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      kernel: {
        strict: true,
        storeId,
        principal,
        policy,
      },
    });

    let closed = false;
    const shutdown = async () => {
      if (!closed) {
        closed = true;
        await toolkit.server.close();
        await commerce.close();
      }
    };
    t.after(async () => {
      await shutdown();
      rmSync(dir, { recursive: true, force: true });
    });

    // 1. Verify policy/principal alignment and strict least-privilege separation
    assert.equal(policy.version, '3pl-fulfillment-v1');
    for (const forbidden of [
      'payments.create',
      'payments.complete',
      'payments.create_refund',
      'payments.complete_refund',
      'checkout.commit',
    ]) {
      assert.equal(
        policy.commands[forbidden],
        undefined,
        `3PL policy must NOT grant financial capability ${forbidden}`,
      );
      assert.equal(
        principal.capabilities.includes(forbidden),
        false,
        `3PL principal must NOT carry financial capability ${forbidden}`,
      );
    }

    // Seed upstream order (created by storefront/merchant, handed off to 3PL)
    const customer = await commerce.customers.create({
      email: 'merchant-buyer@dcl-cert.example',
      firstName: 'Ada',
      lastName: 'Merchant',
    });
    const prodA = await commerce.products.create({ name: 'Warehouse Unit A' });
    const prodB = await commerce.products.create({ name: 'Warehouse Unit B' });
    await commerce.inventory.createItem({
      sku: '3PL-SKU-A',
      name: 'Warehouse Unit A',
      initialQuantity: 10,
    });
    await commerce.inventory.createItem({
      sku: '3PL-SKU-B',
      name: 'Warehouse Unit B',
      initialQuantity: 10,
    });
    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [
        {
          productId: prodA.id,
          sku: '3PL-SKU-A',
          name: 'Warehouse Unit A',
          quantity: 1,
          unitPriceExact: '40.00',
        },
        {
          productId: prodB.id,
          sku: '3PL-SKU-B',
          name: 'Warehouse Unit B',
          quantity: 1,
          unitPriceExact: '60.00',
        },
      ],
    });
    const merchantPayment = await commerce.payments.createExact({
      orderId: order.id,
      customerId: customer.id,
      amount: '100.00',
      currency: 'USD',
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(merchantPayment.id);
    const itemA = order.items.find((i) => i.sku === '3PL-SKU-A');
    const itemB = order.items.find((i) => i.sku === '3PL-SKU-B');

    // 3PL transitions order to confirmed -> processing via governed MCP
    const conf = await toolkit.executeTool(
      'update_order_status',
      { orderId: order.id, status: 'confirmed' },
      { idempotencyKey: '3pl-confirm-1' },
    );
    assert.equal(conf.success, true, JSON.stringify(conf));
    const proc = await toolkit.executeTool(
      'update_order_status',
      { orderId: order.id, status: 'processing' },
      { idempotencyKey: '3pl-process-1' },
    );
    assert.equal(proc.success, true, JSON.stringify(proc));

    // 2. Split-box partial fulfillment via `orders.ship_reserved`: Box 1 ships ONLY Product A
    // and atomically deducts physical stock ONLY for 3PL-SKU-A
    const shipReserved = async (trackingNumber, lines) => {
      const current = await commerce.orders.get(order.id);
      return commerce.executeKernelCommand(
        {
          contract_version: '1.0',
          command_id: randomUUID(),
          idempotency_key: randomUUID(),
          command_type: 'orders.ship_reserved',
          store_id: storeId,
          policy_version: policy.version,
          expected_version: current.version,
          principal: {
            id: principal.id,
            kind: principal.kind,
            tenant_id: tenantId,
            delegated_by: principal.delegatedBy,
            capabilities: principal.capabilities,
          },
          payload: { order_id: order.id, tracking_number: trackingNumber, lines },
          mode: 'apply',
          issued_at: new Date().toISOString(),
        },
        policy,
      );
    };

    const box1 = await shipReserved('1Z-DCL-BOX-1', [{ order_item_id: itemA.id, quantity: 1 }]);
    assert.equal(box1.status, 'succeeded', JSON.stringify(box1));
    assert.equal(box1.command_type, 'orders.ship_reserved');
    assert.ok(box1.audit_hash);

    const midOrder = await commerce.orders.get(order.id);
    assert.equal(midOrder.status, 'partially_shipped');
    assert.equal(midOrder.items.find((i) => i.id === itemA.id).shippedQuantity, 1);
    assert.equal(midOrder.items.find((i) => i.id === itemB.id).shippedQuantity, 0);
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-A')).totalOnHand), 9);
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-B')).totalOnHand), 10);
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-B')).totalAllocated), 1);

    // 3. Over-shipment attempt on Box 2 (request qty 2 when 1 remains) must reject with ZERO drift
    const versionBeforeFail = midOrder.version;
    const overship = await toolkit.executeTool(
      'ship_order',
      {
        orderId: order.id,
        trackingNumber: '1Z-DCL-BAD',
        lines: [{ orderItemId: itemB.id, quantity: 2 }],
      },
      { idempotencyKey: '3pl-box-2-bad' },
    );
    assert.equal(overship.success, false, 'over-shipment must fail');
    const afterOvership = await commerce.orders.get(order.id);
    assert.equal(afterOvership.status, 'partially_shipped');
    assert.equal(afterOvership.version, versionBeforeFail);
    assert.equal(afterOvership.items.find((i) => i.id === itemB.id).shippedQuantity, 0);
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-B')).totalOnHand), 10);

    // Box 2 ships remaining Product B cleanly via `orders.ship_reserved`
    const box2 = await shipReserved('1Z-DCL-BOX-2', [{ order_item_id: itemB.id, quantity: 1 }]);
    assert.equal(box2.status, 'succeeded', JSON.stringify(box2));
    const shippedOrder = await commerce.orders.get(order.id);
    assert.equal(shippedOrder.status, 'shipped');
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-B')).totalOnHand), 9);
    assert.equal(Number((await commerce.inventory.getStock('3PL-SKU-B')).totalAllocated), 0);

    // 4. Out-of-scope privilege escalation: 3PL agent attempts to issue a refund directly
    const deniedRefund = await commerce.executeKernelCommand(
      {
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: randomUUID(),
        command_type: 'payments.create_refund',
        store_id: storeId,
        policy_version: policy.version,
        principal: {
          id: principal.id,
          kind: principal.kind,
          tenant_id: tenantId,
          delegated_by: principal.delegatedBy,
          capabilities: principal.capabilities,
        },
        payload: {
          payment_id: randomUUID(),
          amount: '40.00',
          reason: 'Unauthorized 3PL refund attempt',
        },
        mode: 'apply',
        issued_at: new Date().toISOString(),
      },
      policy,
    );
    assert.equal(deniedRefund.status, 'rejected', '3PL principal must be denied financial refund');
    assert.ok(deniedRefund.receipt_id, 'denial must still produce a durable receipt');

    // 5. Return RMA intake + receipt works inside 3PL scope
    const rma = await toolkit.executeTool(
      'create_return',
      {
        orderId: order.id,
        reason: 'damaged',
        items: [{ orderItemId: itemA.id, quantity: 1 }],
      },
      { idempotencyKey: '3pl-rma-1' },
    );
    assert.equal(rma.success, true, JSON.stringify(rma));
    const returnId = rma.result.return?.id ?? rma.result.result.id;

    const rmaApprove = await toolkit.executeTool(
      'approve_return',
      { returnId },
      { idempotencyKey: '3pl-rma-approve-1' },
    );
    assert.equal(rmaApprove.success, true, JSON.stringify(rmaApprove));

    const rmaTrack = await toolkit.executeTool(
      'add_return_tracking',
      { returnId, trackingNumber: '1Z-RMA-BACK-1' },
      { idempotencyKey: '3pl-rma-track-1' },
    );
    assert.equal(rmaTrack.success, true, JSON.stringify(rmaTrack));

    const rmaReceived = await toolkit.executeTool(
      'mark_return_received',
      { returnId },
      { idempotencyKey: '3pl-rma-received-1' },
    );
    assert.equal(rmaReceived.success, true, JSON.stringify(rmaReceived));

    // Export audit bundle, close DB, verify offline with BOTH Rust and JS verifiers
    const bundleJson = await commerce.kernelAudit.exportBundle();
    await shutdown();

    const bundle = JSON.parse(bundleJson);
    assert.ok(bundle.entries.length >= 7, `expected >= 7 receipts, got ${bundle.entries.length}`);
    assert.ok(
      bundle.entries.some(
        (e) =>
          e.receipt.command_type === 'payments.create_refund' && e.receipt.status === 'rejected',
      ),
      'durable denial receipt for unauthorized refund must be sealed in audit chain',
    );
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(bundleJson)).valid, true);
    assert.equal(verifyAuditBundle(bundle).valid, true);

    // 1-character tamper on a shipped tracking number must break the offline proof
    const tampered = JSON.parse(bundleJson);
    const shipEntry = tampered.entries.find(
      (e) => e.receipt.command_type === 'orders.ship_reserved' && e.receipt.status === 'succeeded',
    );
    assert.ok(shipEntry);
    shipEntry.receipt.result.tracking_number = '1Z-TAMPERED';
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(tampered))).valid, false);
    assert.equal(verifyAuditBundle(tampered).valid, false);
  });
});
