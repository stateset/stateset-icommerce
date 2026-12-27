/**
 * Cross-interface business-outcome conformance runner (Governed MCP Server).
 *
 * Consumes `bindings/test-vectors/business-outcomes-v1.json` — the exact same
 * specification verified by Rust, Node, and Python — and executes every
 * scenario through `createEmbeddedAgentToolkit` in strict Trust Kernel mode.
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
import { paymentTools } from '../../src/tools/payments.js';
import { verifyAuditBundle } from '../../bin/stateset-verify.js';

const require = createRequire(import.meta.url);
const { Commerce, KernelAudit } = require('@stateset/embedded');

const here = dirname(fileURLToPath(import.meta.url));
const corpusPath = resolve(
  here,
  '..',
  '..',
  '..',
  'bindings',
  'test-vectors',
  'business-outcomes-v1.json',
);
const corpus = JSON.parse(readFileSync(corpusPath, 'utf8'));
assert.equal(corpus.version, 1);

function makeStrictFixture(
  t,
  capabilities,
  {
    tenantId = 'tenant:conformance',
    storeId = 'store:conformance',
    policyVersion = 'conformance-v1',
  } = {},
) {
  const dir = mkdtempSync(join(tmpdir(), 'mcp-conformance-'));
  const dbPath = join(dir, 'store.db');
  const commerce = new Commerce(dbPath);
  const policy = {
    version: policyVersion,
    trusted_authority_keys: {},
    commands: Object.fromEntries(
      capabilities.map((cap) => [
        cap,
        {
          required_capabilities: [cap],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [tenantId],
          allowed_store_ids: [storeId],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      ]),
    ),
  };
  const toolkit = createEmbeddedAgentToolkit({
    commerce,
    dbPath,
    policyStorePath: join(dir, 'policy'),
    allowApply: true,
    capabilities: ['*'],
    kernel: {
      strict: true,
      storeId,
      principal: {
        id: 'agent:conformance-mcp',
        kind: 'agent',
        tenantId,
        delegatedBy: 'operator:conformance',
        capabilities,
      },
      policy,
    },
  });

  let closed = false;
  const closeCommerce = async () => {
    if (!closed) {
      closed = true;
      await toolkit.server.close();
      await commerce.close();
    }
  };
  t.after(async () => {
    await closeCommerce();
    rmSync(dir, { recursive: true, force: true });
  });

  return { commerce, toolkit, policy, tenantId, storeId, policyVersion, closeCommerce };
}

describe('Governed MCP business-outcomes conformance (business-outcomes-v1.json)', () => {
  it('conformance: partial fulfillment split lines via strict MCP ship_order and orders.ship_reserved', async (t) => {
    const sc = corpus.scenarios.partial_fulfillment_split_lines;
    const { commerce, toolkit, policy, tenantId, storeId, policyVersion } = makeStrictFixture(t, [
      'orders.ship',
      'orders.ship_reserved',
    ]);

    const customer = await commerce.customers.create({
      email: 'conf-split-mcp@example.com',
      firstName: 'Ada',
      lastName: 'Conformance',
    });
    const orderItems = [];
    for (const line of sc.lines) {
      const prod = await commerce.products.create({ name: line.name });
      await commerce.inventory.createItem({
        sku: line.sku,
        name: line.name,
        initialQuantity: sc.initial_stock,
      });
      orderItems.push({
        productId: prod.id,
        sku: line.sku,
        name: line.name,
        quantity: line.quantity,
        unitPriceExact: line.unit_price,
      });
    }

    // 1. Strict MCP `ship_order` preserves per-line partial selection without shipping Product B
    const mcpOrder = await commerce.orders.create({
      customerId: customer.id,
      currency: sc.currency,
      items: orderItems,
    });
    await commerce.orders.updateStatus(mcpOrder.id, 'confirmed');
    await commerce.orders.updateStatus(mcpOrder.id, 'processing');

    const [lineA, lineB] = sc.lines;
    const mcpItemA = mcpOrder.items.find((i) => i.sku === lineA.sku);
    const mcpItemB = mcpOrder.items.find((i) => i.sku === lineB.sku);

    const first = sc.first_shipment;
    const second = sc.second_shipment;

    const mcpRes1 = await toolkit.executeTool(
      'ship_order',
      {
        orderId: mcpOrder.id,
        trackingNumber: first.tracking_number,
        lines: [{ orderItemId: mcpItemA.id, quantity: first.quantity }],
      },
      { idempotencyKey: 'mcp-conf-split-1' },
    );
    assert.equal(mcpRes1.success, true, JSON.stringify(mcpRes1));
    assert.equal(mcpRes1.result.receipt.command_type, 'orders.ship');

    const mcpReloaded1 = await commerce.orders.get(mcpOrder.id);
    assert.equal(mcpReloaded1.status, first.expected_order_status);
    assert.equal(
      mcpReloaded1.items.find((i) => i.id === mcpItemA.id).shippedQuantity,
      first.expected_shipped_a,
    );
    assert.equal(
      mcpReloaded1.items.find((i) => i.id === mcpItemB.id).shippedQuantity,
      first.expected_shipped_b,
    );

    const mcpRes2 = await toolkit.executeTool(
      'ship_order',
      {
        orderId: mcpOrder.id,
        trackingNumber: second.tracking_number,
        lines: [{ orderItemId: mcpItemB.id, quantity: second.quantity }],
      },
      { idempotencyKey: 'mcp-conf-split-2' },
    );
    assert.equal(mcpRes2.success, true, JSON.stringify(mcpRes2));
    const mcpReloaded2 = await commerce.orders.get(mcpOrder.id);
    assert.equal(mcpReloaded2.status, second.expected_order_status);
    assert.equal(
      mcpReloaded2.items.find((i) => i.id === mcpItemA.id).shippedQuantity,
      second.expected_shipped_a,
    );
    assert.equal(
      mcpReloaded2.items.find((i) => i.id === mcpItemB.id).shippedQuantity,
      second.expected_shipped_b,
    );

    // 2. Governed `orders.ship_reserved` atomically ships AND deducts physical stock per line
    const freshSkuA = `${lineA.sku}-RSV`;
    const freshSkuB = `${lineB.sku}-RSV`;
    const pA = await commerce.products.create({ name: `${lineA.name} Reserved` });
    const pB = await commerce.products.create({ name: `${lineB.name} Reserved` });
    await commerce.inventory.createItem({
      sku: freshSkuA,
      name: lineA.name,
      initialQuantity: sc.initial_stock,
    });
    await commerce.inventory.createItem({
      sku: freshSkuB,
      name: lineB.name,
      initialQuantity: sc.initial_stock,
    });
    const paidOrder = await commerce.orders.create({
      customerId: customer.id,
      currency: sc.currency,
      items: [
        {
          productId: pA.id,
          sku: freshSkuA,
          name: lineA.name,
          quantity: lineA.quantity,
          unitPriceExact: lineA.unit_price,
        },
        {
          productId: pB.id,
          sku: freshSkuB,
          name: lineB.name,
          quantity: lineB.quantity,
          unitPriceExact: lineB.unit_price,
        },
      ],
    });
    const payment = await commerce.payments.createExact({
      orderId: paidOrder.id,
      customerId: customer.id,
      amount: '60.00',
      currency: sc.currency,
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(payment.id);
    await commerce.orders.updateStatus(paidOrder.id, 'confirmed');
    await commerce.orders.updateStatus(paidOrder.id, 'processing');

    const rsvA = paidOrder.items.find((i) => i.sku === freshSkuA);
    const rsvB = paidOrder.items.find((i) => i.sku === freshSkuB);

    const execReserved = async (trackingNumber, lines) => {
      const current = await commerce.orders.get(paidOrder.id);
      return commerce.executeKernelCommand(
        {
          contract_version: '1.0',
          command_id: randomUUID(),
          idempotency_key: randomUUID(),
          command_type: 'orders.ship_reserved',
          store_id: storeId,
          policy_version: policyVersion,
          expected_version: current.version,
          principal: {
            id: 'agent:conformance-mcp',
            kind: 'agent',
            tenant_id: tenantId,
            delegated_by: 'operator:conformance',
            capabilities: ['orders.ship_reserved'],
          },
          payload: { order_id: paidOrder.id, tracking_number: trackingNumber, lines },
          mode: 'apply',
          issued_at: new Date().toISOString(),
        },
        policy,
      );
    };

    const rsv1 = await execReserved(first.tracking_number, [
      { order_item_id: rsvA.id, quantity: first.quantity },
    ]);
    assert.equal(rsv1.status, 'succeeded', JSON.stringify(rsv1));
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuA)).totalOnHand),
      Number(first.expected_on_hand_a),
    );
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuB)).totalOnHand),
      Number(first.expected_on_hand_b),
    );
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuB)).totalAllocated),
      Number(first.expected_allocated_b),
    );

    const rsv2 = await execReserved(second.tracking_number, [
      { order_item_id: rsvB.id, quantity: second.quantity },
    ]);
    assert.equal(rsv2.status, 'succeeded', JSON.stringify(rsv2));
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuA)).totalOnHand),
      Number(second.expected_on_hand_a),
    );
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuB)).totalOnHand),
      Number(second.expected_on_hand_b),
    );
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuA)).totalAllocated),
      Number(second.expected_allocated_a),
    );
    assert.equal(
      Number((await commerce.inventory.getStock(freshSkuB)).totalAllocated),
      Number(second.expected_allocated_b),
    );
  });

  it('conformance: atomic overship rejection zero drift via strict MCP ship_order', async (t) => {
    const sc = corpus.scenarios.atomic_overship_rejection_zero_drift;
    const { commerce, toolkit } = makeStrictFixture(t, ['orders.ship']);

    const customer = await commerce.customers.create({
      email: 'conf-atom-mcp@example.com',
      firstName: 'Grace',
      lastName: 'Conformance',
    });
    const prod = await commerce.products.create({ name: sc.line.name });
    await commerce.inventory.createItem({
      sku: sc.line.sku,
      name: sc.line.name,
      initialQuantity: sc.initial_stock,
    });
    const order = await commerce.orders.create({
      customerId: customer.id,
      currency: sc.currency,
      items: [
        {
          productId: prod.id,
          sku: sc.line.sku,
          name: sc.line.name,
          quantity: sc.line.quantity,
          unitPriceExact: sc.line.unit_price,
        },
      ],
    });

    const failed = await toolkit.executeTool(
      'ship_order',
      {
        orderId: order.id,
        trackingNumber: 'CONF-OVERSHIP',
        lines: [{ orderItemId: order.items[0].id, quantity: sc.attempt_ship_quantity }],
      },
      { idempotencyKey: 'mcp-conf-overship' },
    );
    assert.equal(failed.success, false, 'over-shipment must be rejected');

    const after = await commerce.orders.get(order.id);
    const stock = await commerce.inventory.getStock(sc.line.sku);
    assert.equal(after.status, sc.expected_status_after_rejection);
    assert.equal(after.version, sc.expected_version_after_rejection);
    assert.equal(after.items[0].shippedQuantity, sc.expected_shipped_after_rejection);
    assert.equal(Number(stock.totalOnHand), Number(sc.expected_on_hand_after_rejection));
    assert.equal(Number(stock.totalAllocated), Number(sc.expected_allocated_after_rejection));
  });

  it('conformance: omitted-amount refund replay and conflict via strict MCP and tool handler', async (t) => {
    const sc = corpus.scenarios.omitted_amount_refund_replay_and_conflict;
    const { commerce, toolkit } = makeStrictFixture(t, [
      'payments.create_refund',
      'payments.complete_refund',
    ]);

    // 1. Strict MCP governed omitted-amount refund -> settle -> omitted-amount replay -> conflict
    const payment = await commerce.payments.createExact({
      amount: sc.payment_amount,
      currency: sc.currency,
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(payment.id);

    const created = await toolkit.executeTool('create_refund', {
      paymentId: payment.id,
      reason: sc.reason,
      idempotencyKey: sc.idempotency_key,
    });
    assert.equal(created.success, true, JSON.stringify(created));
    const refundId = created.result.refund?.id ?? created.result.result.id;

    const settled = await toolkit.executeTool(
      'complete_refund',
      { refundId },
      { idempotencyKey: 'mcp-conf-refund-complete-1' },
    );
    assert.equal(settled.success, true, JSON.stringify(settled));

    // Retry with omitted amount + same idempotencyKey -> exact same receipt & refund ID
    const replayedOmitted = await toolkit.executeTool('create_refund', {
      paymentId: payment.id,
      reason: sc.reason,
      idempotencyKey: sc.idempotency_key,
    });
    assert.equal(replayedOmitted.success, true, JSON.stringify(replayedOmitted));
    const replayedRefundId = replayedOmitted.result.refund?.id ?? replayedOmitted.result.result.id;
    assert.equal(replayedRefundId, refundId);
    assert.equal(replayedOmitted.result.receipt.receipt_id, created.result.receipt.receipt_id);

    // Retry with conflicting explicit amount + same idempotencyKey -> rejected
    const conflicted = await toolkit.executeTool('create_refund', {
      paymentId: payment.id,
      amount: sc.conflicting_refund_amount,
      reason: sc.reason,
      idempotencyKey: sc.idempotency_key,
    });
    assert.equal(conflicted.success, false, 'conflicting explicit amount must be rejected');

    const reloaded = await commerce.payments.get(payment.id);
    const refunds = await commerce.payments.getRefunds(payment.id);
    assert.equal(refunds.length, sc.expected_refund_count);
    assert.equal(reloaded.amountRefundedExact, sc.expected_amount_refunded);
    assert.equal(reloaded.status, sc.expected_payment_status);

    // 2. Direct MCP tool handler: explicit $120 refund -> settle -> omitted-amount replay -> conflict
    const payment2 = await commerce.payments.createExact({
      amount: sc.payment_amount,
      currency: sc.currency,
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(payment2.id);
    const createRefundTool = paymentTools.find((tool) => tool.name === 'create_refund');
    const explicitKey = `${sc.idempotency_key}-direct`;
    const r1 = await createRefundTool.handler({
      commerce,
      allowApply: true,
      params: {
        paymentId: payment2.id,
        amount: sc.initial_refund_amount,
        reason: sc.reason,
        idempotencyKey: explicitKey,
      },
    });
    assert.equal(r1.success, true);
    await commerce.payments.completeRefund(r1.refund.id);

    const r2 = await createRefundTool.handler({
      commerce,
      allowApply: true,
      params: {
        paymentId: payment2.id,
        reason: sc.reason,
        idempotencyKey: explicitKey,
      },
    });
    assert.equal(r2.success, true);
    assert.equal(r2.refund.id, r1.refund.id);
    assert.equal(r2.refund.status, 'completed');
  });

  it('conformance: verifiable order-to-cash with GL and offline audit via strict MCP', async (t) => {
    const sc = corpus.scenarios.verifiable_order_to_cash_with_gl_and_offline_audit;
    const { commerce, toolkit, closeCommerce } = makeStrictFixture(
      t,
      [
        'customers.create',
        'payments.create',
        'payments.complete',
        'payments.create_refund',
        'payments.complete_refund',
      ],
      {
        tenantId: sc.tenant_id,
        storeId: sc.store_id,
        policyVersion: sc.policy_version,
      },
    );

    const cust = await toolkit.executeTool(
      'create_customer',
      { email: 'otc-mcp@example.com', firstName: 'Ada', lastName: 'OTC' },
      { idempotencyKey: 'mcp-otc-cust' },
    );
    assert.equal(cust.success, true, JSON.stringify(cust));
    const customerId = cust.result.customer?.id ?? cust.result.result.id;

    const prod = await commerce.products.create({ name: 'OTC Conformance Item' });
    const order = await commerce.orders.create({
      customerId,
      currency: sc.currency,
      items: [
        {
          productId: prod.id,
          sku: 'OTC-CONF-1',
          name: 'OTC Conformance Item',
          quantity: 1,
          unitPriceExact: sc.payment_amount,
        },
      ],
    });

    const pay = await toolkit.executeTool(
      'create_payment',
      {
        orderId: order.id,
        amount: sc.payment_amount,
        currency: sc.currency,
        method: 'credit_card',
      },
      { idempotencyKey: 'mcp-otc-pay' },
    );
    assert.equal(pay.success, true, JSON.stringify(pay));
    const paymentId = pay.result.payment?.id ?? pay.result.result.id;

    const comp = await toolkit.executeTool(
      'complete_payment',
      { paymentId },
      { idempotencyKey: 'mcp-otc-comp' },
    );
    assert.equal(comp.success, true, JSON.stringify(comp));

    const refCreate = await toolkit.executeTool(
      'create_refund',
      { paymentId, amount: sc.refund_amount, reason: 'Partial return' },
      { idempotencyKey: 'mcp-otc-ref-create' },
    );
    assert.equal(refCreate.success, true, JSON.stringify(refCreate));
    const refundId = refCreate.result.refund?.id ?? refCreate.result.result.id;

    const refDone = await toolkit.executeTool(
      'complete_refund',
      { refundId },
      { idempotencyKey: 'mcp-otc-ref-done' },
    );
    assert.equal(refDone.success, true, JSON.stringify(refDone));

    const paymentAfter = await commerce.payments.get(paymentId);
    assert.equal(paymentAfter.amountRefundedExact, sc.expected_net_refunded);

    // Balanced double-entry GL journal entry for net settled revenue ($100.00)
    const accounts = await commerce.generalLedger.initializeChartOfAccounts();
    const cashAcc = accounts.find((a) => a.accountNumber === sc.gl_accounts.cash);
    const revAcc = accounts.find((a) => a.accountNumber === sc.gl_accounts.revenue);
    const period = await commerce.generalLedger.createPeriod({
      periodName: 'FY2026-Conformance',
      fiscalYear: 2026,
      periodNumber: 1,
      startDate: '2026-01-01',
      endDate: '2026-12-31',
    });
    await commerce.generalLedger.openPeriod(period.id);
    await commerce.generalLedger.createJournalEntry({
      entryDate: '2026-12-15',
      description: 'Net settled revenue (order-to-cash conformance)',
      lines: [
        { accountId: cashAcc.id, debitAmount: sc.net_revenue, description: 'Cash settled' },
        { accountId: revAcc.id, creditAmount: sc.net_revenue, description: 'Net sales' },
      ],
      autoPost: true,
    });
    const tb = await commerce.generalLedger.getTrialBalance('2026-12-31');
    assert.equal(tb.isBalanced, sc.expected_trial_balance_balanced);
    assert.equal(tb.totalDebitsExact, sc.net_revenue);
    assert.equal(tb.totalCreditsExact, sc.net_revenue);

    // Export audit bundle, close DB, verify with BOTH native Rust and standalone JS offline verifiers
    const bundleJson = await commerce.kernelAudit.exportBundle();
    await closeCommerce();
    const bundle = JSON.parse(bundleJson);
    assert.ok(bundle.entries.length >= sc.expected_minimum_audit_entries);
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(bundleJson)).valid, true);
    assert.equal(verifyAuditBundle(bundle).valid, true);

    // Tamper 1 cent and prove BOTH verifiers reject it
    const payEntry = bundle.entries.find((e) => e.receipt.command_type === 'payments.create');
    payEntry.receipt.result.amount = sc.tampered_amount;
    assert.equal(JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(bundle))).valid, false);
    assert.equal(verifyAuditBundle(bundle).valid, false);
  });
});
