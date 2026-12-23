import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { randomUUID } from 'node:crypto';

import { createKernelToolExecutor } from '../../src/kernel-tool-execution.js';
import { ALL_DOMAIN_TOOLS } from '../../src/tools/domain-registry.js';

const TOOL_BY_NAME = new Map(ALL_DOMAIN_TOOLS.map((t) => [t.name, t]));

describe('Core-domain MCP coverage E2E (exact tax, orders, payments, returns, shipments, GL, receiving)', () => {
  it('enforces preview-by-default and Trust Kernel host-effect governance across all newly wired core tools', async () => {
    const req = createRequire(import.meta.url);
    const { Commerce } = req('@stateset/embedded');
    const commerce = new Commerce(':memory:');
    const tenantId = 'tenant:core';
    const storeId = 'store:core';
    try {
      const capabilities = [
        'host.add_order_item',
        'host.remove_order_item',
        'host.add_shipment_event',
        'host.update_gl_account',
        'host.update_receipt',
        'host.mark_payment_processing',
        'host.update_payment',
        'host.update_return',
        'host.set_return_item_disposition',
      ];
      const commands = Object.fromEntries(
        capabilities.map((cap) => [
          cap,
          {
            required_capabilities: [cap],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: [tenantId],
            allowed_store_ids: [storeId],
            requires_agent_delegation: false,
            requires_signed_authority: false,
          },
        ]),
      );
      const policy = {
        version: 'core-coverage-e2e-v1',
        commands,
        trusted_authority_keys: {},
      };
      const principal = {
        id: 'operator:core-ops',
        kind: 'human',
        tenantId,
        capabilities,
      };
      const getToolDefinition = (name) => TOOL_BY_NAME.get(name);
      const getToolContext = () => ({ commerce });

      const execPreview = createKernelToolExecutor({
        commerce,
        kernel: { strict: true, principal, policy, storeId, hostEffects: {} },
        allowApply: false,
        getToolContext,
        getToolDefinition,
      });
      const execApply = createKernelToolExecutor({
        commerce,
        kernel: { strict: true, principal, policy, storeId, hostEffects: {} },
        allowApply: true,
        getToolContext,
        getToolDefinition,
      });

      // 1. Exact-decimal calculate_item_tax (read-only)
      const taxTool = TOOL_BY_NAME.get('calculate_item_tax');
      const taxRes = await taxTool.handler({
        commerce,
        params: {
          unitPrice: '49.99',
          quantity: 2,
          shippingAddress: { country: 'US', state: 'CA' },
        },
        allowApply: false,
      });
      assert.equal(taxRes.success, true);
      assert.equal(typeof taxRes.taxAmountExact, 'string');

      // 2. Preview-by-default blocks direct write without --apply and kernel returns preview receipt
      const addOrderItemTool = TOOL_BY_NAME.get('add_order_item');
      const directPreview = await addOrderItemTool.handler({
        commerce,
        params: {
          orderId: randomUUID(),
          sku: 'WIDGET-2',
          name: 'Widget Two',
          quantity: 1,
          unitPrice: '19.99',
        },
        allowApply: false,
      });
      assert.equal(directPreview.success, false);
      assert.match(directPreview.error, /--apply/i);

      const kernelPreview = await execPreview('add_order_item', {
        orderId: randomUUID(),
        sku: 'WIDGET-2',
        name: 'Widget Two',
        quantity: 1,
        unitPrice: '19.99',
      });
      assert.equal(kernelPreview.success, true);
      assert.equal(kernelPreview.preview, true);
      assert.equal(kernelPreview.receipt.command_type, 'host.add_order_item');

      // Seed entities for real end-to-end governed execution
      const customer = await commerce.customers.create({
        email: 'core-e2e@example.com',
        firstName: 'Ada',
        lastName: 'Lovelace',
      });
      const order = await commerce.orders.create({
        customerId: customer.id,
        currency: 'USD',
        items: [{ sku: 'WIDGET-1', name: 'Widget One', quantity: 1, unitPriceExact: '25.00' }],
      });

      // 3. Orders: add_order_item + remove_order_item via Trust Kernel
      const addItemRes = await execApply(
        'add_order_item',
        {
          orderId: order.id,
          sku: 'WIDGET-2',
          name: 'Widget Two',
          quantity: 2,
          unitPrice: '12.50',
        },
        { idempotencyKey: `add-order-item-${randomUUID()}` },
      );
      assert.equal(addItemRes.success, true);
      assert.equal(addItemRes.receipt.status, 'succeeded');
      const addedItemId = addItemRes.receipt.result.evidence.summary.item_id;
      assert.ok(addedItemId);

      const removeItemRes = await execApply(
        'remove_order_item',
        {
          orderId: order.id,
          itemId: addedItemId,
          allowOverpayment: false,
        },
        { idempotencyKey: `remove-order-item-${randomUUID()}` },
      );
      assert.equal(removeItemRes.success, true);
      assert.equal(removeItemRes.receipt.status, 'succeeded');
      assert.equal(removeItemRes.receipt.result.evidence.summary.removed, true);

      // 4. Payments: mark_payment_processing + update_payment via Trust Kernel
      const payment = await commerce.payments.create({
        orderId: order.id,
        amountExact: '25.00',
        currency: 'USD',
        paymentMethod: 'credit_card',
      });
      const procRes = await execApply(
        'mark_payment_processing',
        { paymentId: payment.id },
        { idempotencyKey: `mark-proc-${randomUUID()}` },
      );
      assert.equal(procRes.success, true);
      assert.equal(procRes.receipt.status, 'succeeded');
      assert.equal(procRes.receipt.result.evidence.summary.status, 'processing');

      const updPayRes = await execApply(
        'update_payment',
        { paymentId: payment.id, externalId: 'pi_core_e2e_123' },
        { idempotencyKey: `upd-pay-${randomUUID()}` },
      );
      assert.equal(updPayRes.success, true);
      assert.equal(updPayRes.receipt.status, 'succeeded');
      assert.equal(updPayRes.receipt.result.evidence.summary.payment_id, payment.id);

      // 5. Shipments: add_shipment_event via Trust Kernel
      const shipment = await commerce.shipments.create({
        orderId: order.id,
        recipientName: 'Ada Lovelace',
        shippingAddress: '123 Main St, San Francisco, CA 94105',
        carrier: 'ups',
      });
      const eventRes = await execApply(
        'add_shipment_event',
        {
          shipmentId: shipment.id,
          eventType: 'in_transit',
          location: 'Oakland, CA',
          description: 'Departed regional hub',
        },
        { idempotencyKey: `ship-event-${randomUUID()}` },
      );
      assert.equal(eventRes.success, true);
      assert.equal(eventRes.receipt.status, 'succeeded');
      assert.equal(eventRes.receipt.result.evidence.summary.event_type, 'in_transit');

      // 6. General Ledger: update_gl_account via Trust Kernel
      const glAccount = await commerce.generalLedger.createAccount({
        accountNumber: '1010',
        name: 'Operating Cash',
        accountType: 'asset',
        currency: 'USD',
      });
      const glRes = await execApply(
        'update_gl_account',
        {
          accountId: glAccount.id,
          name: 'Primary Operating Cash',
          description: 'Updated via governed MCP',
        },
        { idempotencyKey: `upd-gl-${randomUUID()}` },
      );
      assert.equal(glRes.success, true);
      assert.equal(glRes.receipt.status, 'succeeded');
      assert.equal(glRes.receipt.result.evidence.summary.account_id, glAccount.id);

      // 7. Receiving: update_receipt via Trust Kernel
      const wh = await commerce.warehouse.createWarehouse({
        code: 'WH-CORE',
        name: 'Core Warehouse',
        warehouseType: 'distribution',
      });
      const receiptRec = await commerce.receiving.createReceipt({
        warehouseId: wh.id,
        receiptType: 'purchase_order',
        items: [{ sku: 'WIDGET-1', expectedQuantity: '5' }],
      });
      const updRecRes = await execApply(
        'update_receipt',
        {
          receiptId: receiptRec.id,
          carrier: 'FedEx Freight',
          trackingNumber: 'FX-999888',
          notes: 'Dock 4 arrival',
        },
        { idempotencyKey: `upd-receipt-${randomUUID()}` },
      );
      assert.equal(updRecRes.success, true);
      assert.equal(updRecRes.receipt.status, 'succeeded');
      assert.equal(updRecRes.receipt.result.evidence.summary.receipt_id, receiptRec.id);

      // 8. Returns: update_return + set_return_item_disposition via Trust Kernel
      await commerce.inventory.createItem({
        sku: 'WIDGET-1',
        name: 'Widget One',
        initialQuantity: 10,
      });
      await commerce.orders.updateStatus(order.id, 'confirmed');
      await commerce.orders.ship(order.id, 'TRK-CORE-1');
      const orderWithItems = await commerce.orders.get(order.id);
      const ret = await commerce.returns.create({
        orderId: order.id,
        reason: 'damaged',
        items: [{ orderItemId: orderWithItems.items[0].id, quantity: 1 }],
      });
      await commerce.returns.approve(ret.id);
      await commerce.returns.addTracking(ret.id, 'RET-IN-TRANSIT-1');
      await commerce.returns.markReceived(ret.id);
      const updRetRes = await execApply(
        'update_return',
        {
          returnId: ret.id,
          trackingNumber: 'RET-TRACK-1',
          notes: 'Prepaid label issued',
        },
        { idempotencyKey: `upd-ret-${randomUUID()}` },
      );
      assert.equal(updRetRes.success, true);
      assert.equal(updRetRes.receipt.status, 'succeeded');
      assert.equal(updRetRes.receipt.result.evidence.summary.return_id, ret.id);

      const retFull = await commerce.returns.get(ret.id);
      const dispRes = await execApply(
        'set_return_item_disposition',
        {
          returnId: ret.id,
          itemId: retFull.items[0].id,
          disposition: 'quarantine',
          dispositionBy: 'operator:core-ops',
        },
        { idempotencyKey: `disp-ret-${randomUUID()}` },
      );
      assert.equal(dispRes.success, true);
      assert.equal(dispRes.receipt.status, 'succeeded');
      assert.equal(dispRes.receipt.result.evidence.summary.disposition, 'quarantine');
    } finally {
      commerce.close();
    }
  });
});
