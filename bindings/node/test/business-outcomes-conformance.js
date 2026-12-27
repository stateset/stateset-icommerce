'use strict';

/**
 * Cross-interface business-outcome conformance runner (Node.js @stateset/embedded).
 *
 * Consumes `bindings/test-vectors/business-outcomes-v1.json` — the exact same
 * specification verified by Rust, Python, and Governed MCP.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { Commerce, KernelAudit } = require('../index.js');

const CORPUS_PATH = path.resolve(
  __dirname,
  '..',
  '..',
  'test-vectors',
  'business-outcomes-v1.json',
);
const corpus = JSON.parse(fs.readFileSync(CORPUS_PATH, 'utf8'));

assert.equal(corpus.version, 1);

test('conformance: partial fulfillment split lines', async () => {
  const sc = corpus.scenarios.partial_fulfillment_split_lines;
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'conf-split-node@example.com',
    firstName: 'Ada',
    lastName: 'Conformance',
  });

  const orderItems = [];
  for (const line of sc.lines) {
    const product = await commerce.products.create({ name: line.name });
    await commerce.inventory.createItem({
      sku: line.sku,
      name: line.name,
      initialQuantity: sc.initial_stock,
    });
    orderItems.push({
      productId: product.id,
      sku: line.sku,
      name: line.name,
      quantity: line.quantity,
      unitPriceExact: line.unit_price,
    });
  }

  const order = await commerce.orders.create({
    customerId: customer.id,
    currency: sc.currency,
    items: orderItems,
  });
  const [lineA, lineB] = sc.lines;
  const itemA = order.items.find((i) => i.sku === lineA.sku);
  const itemB = order.items.find((i) => i.sku === lineB.sku);

  const first = sc.first_shipment;
  const afterFirst = await commerce.orders.shipLines(order.id, first.tracking_number, [
    { orderItemId: itemA.id, quantity: first.quantity },
  ]);
  assert.equal(afterFirst.status, first.expected_order_status);
  assert.equal(
    afterFirst.items.find((i) => i.id === itemA.id).shippedQuantity,
    first.expected_shipped_a,
  );
  assert.equal(
    afterFirst.items.find((i) => i.id === itemB.id).shippedQuantity,
    first.expected_shipped_b,
  );

  const stockA1 = await commerce.inventory.getStock(lineA.sku);
  const stockB1 = await commerce.inventory.getStock(lineB.sku);
  assert.equal(Number(stockA1.totalOnHand), Number(first.expected_on_hand_a));
  assert.equal(Number(stockB1.totalOnHand), Number(first.expected_on_hand_b));
  assert.equal(Number(stockB1.totalAllocated), Number(first.expected_allocated_b));

  const second = sc.second_shipment;
  const afterSecond = await commerce.orders.shipLines(order.id, second.tracking_number, [
    { orderItemId: itemB.id, quantity: second.quantity },
  ]);
  assert.equal(afterSecond.status, second.expected_order_status);
  assert.equal(
    afterSecond.items.find((i) => i.id === itemA.id).shippedQuantity,
    second.expected_shipped_a,
  );
  assert.equal(
    afterSecond.items.find((i) => i.id === itemB.id).shippedQuantity,
    second.expected_shipped_b,
  );

  const stockA2 = await commerce.inventory.getStock(lineA.sku);
  const stockB2 = await commerce.inventory.getStock(lineB.sku);
  assert.equal(Number(stockA2.totalOnHand), Number(second.expected_on_hand_a));
  assert.equal(Number(stockB2.totalOnHand), Number(second.expected_on_hand_b));
  assert.equal(Number(stockA2.totalAllocated), Number(second.expected_allocated_a));
  assert.equal(Number(stockB2.totalAllocated), Number(second.expected_allocated_b));
});

test('conformance: atomic overship rejection zero drift', async () => {
  const sc = corpus.scenarios.atomic_overship_rejection_zero_drift;
  const commerce = new Commerce(':memory:');
  const customer = await commerce.customers.create({
    email: 'conf-atom-node@example.com',
    firstName: 'Grace',
    lastName: 'Conformance',
  });
  const product = await commerce.products.create({ name: sc.line.name });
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
        productId: product.id,
        sku: sc.line.sku,
        name: sc.line.name,
        quantity: sc.line.quantity,
        unitPriceExact: sc.line.unit_price,
      },
    ],
  });

  await assert.rejects(
    () =>
      commerce.orders.shipLines(order.id, 'CONF-OVERSHIP', [
        { orderItemId: order.items[0].id, quantity: sc.attempt_ship_quantity },
      ]),
    /exceeds|remaining|ship/i,
  );

  const after = await commerce.orders.get(order.id);
  const stock = await commerce.inventory.getStock(sc.line.sku);
  assert.equal(after.status, sc.expected_status_after_rejection);
  assert.equal(after.version, sc.expected_version_after_rejection);
  assert.equal(after.items[0].shippedQuantity, sc.expected_shipped_after_rejection);
  assert.equal(Number(stock.totalOnHand), Number(sc.expected_on_hand_after_rejection));
  assert.equal(Number(stock.totalAllocated), Number(sc.expected_allocated_after_rejection));
});

test('conformance: omitted-amount refund replay and conflict', async () => {
  const sc = corpus.scenarios.omitted_amount_refund_replay_and_conflict;
  const commerce = new Commerce(':memory:');

  const payment = await commerce.payments.createExact({
    amount: sc.payment_amount,
    currency: sc.currency,
    paymentMethod: 'credit_card',
  });
  await commerce.payments.markCompleted(payment.id);

  const refund = await commerce.payments.createRefundExact({
    paymentId: payment.id,
    amount: sc.initial_refund_amount,
    reason: sc.reason,
    idempotencyKey: sc.idempotency_key,
  });
  const settled = await commerce.payments.completeRefund(refund.id);
  assert.equal(settled.status, 'completed');

  // Retry with omitted amount + same key must replay cleanly
  const replayedOmitted = await commerce.payments.createRefundExact({
    paymentId: payment.id,
    reason: sc.reason,
    idempotencyKey: sc.idempotency_key,
  });
  assert.equal(replayedOmitted.id, refund.id);
  assert.equal(replayedOmitted.status, 'completed');

  // Retry with explicit matching amount + same key must replay cleanly
  const replayedExplicit = await commerce.payments.createRefundExact({
    paymentId: payment.id,
    amount: sc.initial_refund_amount,
    reason: sc.reason,
    idempotencyKey: sc.idempotency_key,
  });
  assert.equal(replayedExplicit.id, refund.id);

  // Conflicting explicit amount + same key must reject
  await assert.rejects(
    () =>
      commerce.payments.createRefundExact({
        paymentId: payment.id,
        amount: sc.conflicting_refund_amount,
        reason: sc.reason,
        idempotencyKey: sc.idempotency_key,
      }),
    /conflict|idempotency/i,
  );

  const reloaded = await commerce.payments.get(payment.id);
  const refunds = await commerce.payments.getRefunds(payment.id);
  assert.equal(refunds.length, sc.expected_refund_count);
  assert.equal(reloaded.amountRefundedExact, sc.expected_amount_refunded);
  assert.equal(reloaded.status, sc.expected_payment_status);
});

test('conformance: verifiable order-to-cash with GL and offline audit', async () => {
  const sc = corpus.scenarios.verifiable_order_to_cash_with_gl_and_offline_audit;
  const commerce = new Commerce(':memory:');

  const caps = [
    'customers.create',
    'payments.create',
    'payments.complete',
    'payments.create_refund',
    'payments.complete_refund',
  ];
  const policy = {
    version: sc.policy_version,
    trusted_authority_keys: {},
    commands: Object.fromEntries(
      caps.map((cap) => [
        cap,
        {
          required_capabilities: [cap],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: [sc.tenant_id],
          allowed_store_ids: [sc.store_id],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      ]),
    ),
  };

  const nowMs = Date.now();
  await commerce.provisionEconomicBudget({
    budget_id: 'budget:conformance-node',
    principal_id: 'agent:conformance',
    tenant_id: sc.tenant_id,
    store_id: sc.store_id,
    limit: { amount: sc.budget_limit, currency: sc.currency },
    valid_from: new Date(nowMs - 60_000).toISOString(),
    expires_at: new Date(nowMs + 7 * 86_400_000).toISOString(),
  });

  const run = async (commandType, payload, commitment) => {
    const res = await commerce.executeKernelCommand(
      {
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: randomUUID(),
        command_type: commandType,
        store_id: sc.store_id,
        policy_version: sc.policy_version,
        principal: {
          id: 'agent:conformance',
          kind: 'agent',
          tenant_id: sc.tenant_id,
          delegated_by: 'operator:conformance',
          capabilities: caps,
        },
        payload,
        ...(commitment ? { commitment } : {}),
        mode: 'apply',
        issued_at: new Date().toISOString(),
      },
      policy,
    );
    assert.equal(res.status, 'succeeded', JSON.stringify(res));
    return res;
  };

  const cust = await run('customers.create', {
    email: 'otc-node@example.com',
    first_name: 'Ada',
    last_name: 'OTC',
  });
  const pay = await run(
    'payments.create',
    {
      customer_id: cust.result.id,
      amount: sc.payment_amount,
      currency: sc.currency,
      payment_method: 'credit_card',
    },
    {
      budget_id: 'budget:conformance-node',
      amount: { amount: sc.payment_amount, currency: sc.currency },
    },
  );
  await run('payments.complete', { payment_id: pay.result.id });
  const refCreate = await run(
    'payments.create_refund',
    {
      payment_id: pay.result.id,
      amount: sc.refund_amount,
      reason: 'Partial return',
    },
    {
      budget_id: 'budget:conformance-node',
      amount: { amount: sc.refund_amount, currency: sc.currency },
    },
  );
  await run('payments.complete_refund', { refund_id: refCreate.result.id });

  const paymentAfter = await commerce.payments.get(pay.result.id);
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
  const je = await commerce.generalLedger.createJournalEntry({
    entryDate: '2026-12-15',
    description: 'Net settled revenue (order-to-cash conformance)',
    lines: [
      { accountId: cashAcc.id, debitAmount: sc.net_revenue, description: 'Cash settled' },
      { accountId: revAcc.id, creditAmount: sc.net_revenue, description: 'Net sales' },
    ],
    autoPost: true,
  });
  assert.equal(je.totalDebits, sc.net_revenue);
  assert.equal(je.totalCredits, sc.net_revenue);

  const tb = await commerce.generalLedger.getTrialBalance('2026-12-31');
  assert.equal(tb.isBalanced, sc.expected_trial_balance_balanced);
  assert.equal(tb.totalDebitsExact, sc.net_revenue);
  assert.equal(tb.totalCreditsExact, sc.net_revenue);

  // Export audit bundle, close DB, verify offline, and prove 1-cent tamper detection
  const bundleJson = await commerce.kernelAudit.exportBundle();
  await commerce.close();
  const bundle = JSON.parse(bundleJson);
  assert.ok(bundle.entries.length >= sc.expected_minimum_audit_entries);
  const verified = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
  assert.equal(verified.valid, true);

  const payEntry = bundle.entries.find((e) => e.receipt.command_type === 'payments.create');
  payEntry.receipt.result.amount = sc.tampered_amount;
  const tamperedVerified = JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(bundle)));
  assert.equal(tamperedVerified.valid, false);
});
