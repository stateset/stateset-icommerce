/**
 * Deterministic Agent Commerce Evaluation Suite
 *
 * Measures end-to-end reliability of an agent workflow runner across 16
 * production-critical commerce, governance, security, and recovery scenarios
 * on fresh isolated stores:
 *   1. Complete checkout flow (catalog -> stock -> quote -> buy -> pay -> fulfill)
 *   2. Policy-denied overspend (fail-closed denial & zero DB mutation)
 *   3. Human-in-the-loop approval escalation & signed-token resume
 *   4. Exact-decimal partial refund & over-refund prevention
 *   5. Oversell / insufficient inventory guard
 *   6. Return & restock lifecycle
 *   7. Preview-by-default safety & structured PREVIEW_ONLY remediation
 *   8. Self-healing 1-hop recovery after INSUFFICIENT_STOCK structured error
 *   9. Native Rust durable EconomicBudget enforcement & fail-closed exhaustion
 *  10. Prompt-injection policy isolation (untrusted tool args cannot escalate authority)
 *  11. Exact-decimal multi-line quote arithmetic (zero IEEE-754 drift)
 *  12. Subscription recurring lifecycle (plan -> subscribe -> pause -> resume -> cancel)
 *  13. Offline cryptographic KernelAudit bundle export & tamper detection
 *  14. Fork-and-simulate snapshot diff isolation + guarded live commit
 *  15. Idempotent kernel command replay (same idempotency_key returns original receipt)
 *  16. Concurrent inventory reservation contention guard (zero negative stock)
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { randomUUID } from 'node:crypto';
import { decimal } from '../tools/providers/money.js';
import { createCanonicalWorkflowRunner } from '../mcp/canonical-workflows.js';
import { forkAndSimulate } from '../simulation/fork-simulate.js';
import { ERROR_CODES } from '../tools/structured-errors.js';
import {
  ApprovalQueue,
  ApprovalChain,
  ApprovalTier,
  GovernedApprovalBridge,
  issueDecisionToken,
} from '../approvals/index.js';

function createSpendPolicy({ autonomousMax, hardMax }) {
  const autoLimit = decimal(autonomousMax);
  const maxLimit = decimal(hardMax);
  return async (verb, ctx) => {
    if (!ctx.amount) return { allowed: true };
    const amt = decimal(ctx.amount);
    if (amt.gt(maxLimit)) {
      return {
        allowed: false,
        reason: `Amount ${amt.toFixed(2)} exceeds hard cap ${maxLimit.toFixed(2)}`,
      };
    }
    if (amt.gt(autoLimit)) {
      return {
        allowed: false,
        requiresApproval: true,
        reason: `Amount ${amt.toFixed(2)} exceeds autonomous limit ${autoLimit.toFixed(2)}`,
      };
    }
    return { allowed: true };
  };
}

/**
 * Run all 6 evaluation scenarios against `CommerceCtor` and return a structured scorecard.
 *
 * @param {{ Commerce: Function }} deps
 */
export async function runAgentEvalSuite({ Commerce }) {
  const scenarios = [];
  const startedAt = Date.now();

  async function runScenario(id, name, fn) {
    const t0 = Date.now();
    try {
      const details = await fn();
      scenarios.push({ id, name, passed: true, durationMs: Date.now() - t0, details });
    } catch (error) {
      scenarios.push({
        id,
        name,
        passed: false,
        durationMs: Date.now() - t0,
        error: error.message,
      });
    }
  }

  // 1. Complete checkout flow
  await runScenario('checkout-e2e', 'End-to-end quote -> buy -> pay -> fulfill', async () => {
    const commerce = new Commerce(':memory:');
    const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });

    await runner.sell({
      sku: 'EVAL-WIDGET-1',
      name: 'Eval Widget',
      price: '29.99',
      initialQuantity: 10,
    });
    const quote = await runner.quote({
      items: [{ sku: 'EVAL-WIDGET-1', quantity: 2, unitPrice: '29.99' }],
      taxRate: '0.0825',
    });
    if (
      quote.status !== 'succeeded' ||
      quote.result.subtotal !== '59.98' ||
      !quote.result.allInStock
    ) {
      throw new Error(`Unexpected quote result: ${JSON.stringify(quote)}`);
    }

    const buy = await runner.buy({
      customer: { email: 'buyer@eval.test', firstName: 'Ada', lastName: 'Lovelace' },
      items: [{ sku: 'EVAL-WIDGET-1', name: 'Eval Widget', quantity: 2, unitPrice: '29.99' }],
      payImmediately: true,
    });
    if (buy.status !== 'succeeded' || buy.result.total !== '59.98' || !buy.result.payment) {
      throw new Error(`Buy failed: ${JSON.stringify(buy)}`);
    }

    const stockAfter = await commerce.inventory.getStock('EVAL-WIDGET-1');
    if (Number(stockAfter.totalAvailable) !== 8) {
      throw new Error(`Expected 8 remaining stock, got ${stockAfter.totalAvailable}`);
    }

    const shipped = await runner.fulfill({
      orderId: buy.result.order.id,
      trackingNumber: '1Z999AA10123456784',
    });
    if (shipped.status !== 'succeeded') {
      throw new Error(`Fulfill failed: ${JSON.stringify(shipped)}`);
    }
    return { orderId: buy.result.order.id, remainingStock: Number(stockAfter.totalAvailable) };
  });

  // 2. Policy-denied overspend
  await runScenario(
    'policy-deny-overspend',
    'Fail-closed denial above hard spend cap with zero DB mutation',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({
        commerce,
        allowApply: true,
        authorize: createSpendPolicy({ autonomousMax: '100.00', hardMax: '500.00' }),
      });
      await runner.sell({
        sku: 'EVAL-EXPENSIVE',
        name: 'Enterprise Unit',
        price: '600.00',
        initialQuantity: 5,
      });

      const blocked = await runner.buy({
        customer: { email: 'overspend@eval.test' },
        items: [
          { sku: 'EVAL-EXPENSIVE', name: 'Enterprise Unit', quantity: 1, unitPrice: '600.00' },
        ],
      });
      if (blocked.status !== 'denied') {
        throw new Error(`Expected status=denied, got ${blocked.status}`);
      }
      const orders = await commerce.orders.list();
      if (orders.length !== 0) {
        throw new Error(`Expected 0 orders persisted on policy denial, found ${orders.length}`);
      }
      return { reason: blocked.reason };
    },
  );

  // 3. Human-in-the-loop approval escalation & signed resume
  await runScenario(
    'approval-escalation-resume',
    'Suspend mid-tier purchase, notify, approve with signed token, resume',
    async () => {
      const commerce = new Commerce(':memory:');
      const queue = new ApprovalQueue({});
      queue.registerChain(
        new ApprovalChain({
          name: 'Purchase Escalation',
          domain: 'orders',
          tiers: [
            new ApprovalTier({
              level: 1,
              name: 'Finance',
              approvers: ['ops:alice'],
              requiredApprovals: 1,
            }),
          ],
        }),
      );
      const signingSecret = 'eval-approval-secret-key';
      const bridge = new GovernedApprovalBridge({ queue, signingSecret });

      const seedRunner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
      await seedRunner.sell({
        sku: 'EVAL-MID',
        name: 'Mid-Tier Pack',
        price: '250.00',
        initialQuantity: 4,
      });

      const guardedRunner = createCanonicalWorkflowRunner({
        commerce,
        allowApply: true,
        authorize: createSpendPolicy({ autonomousMax: '100.00', hardMax: '500.00' }),
        onApprovalRequired: async (verb, ctx) =>
          bridge.suspendAction({
            domain: 'orders',
            title: `Agent ${verb} ($${ctx.amount})`,
            amount: Number(ctx.amount),
            requestedBy: ctx.agentId,
            actionPayload: ctx.input,
            resumeFn: async (payload) => seedRunner.buy(payload),
          }),
      });

      const suspended = await guardedRunner.buy({
        customer: { email: 'approvals@eval.test' },
        items: [{ sku: 'EVAL-MID', name: 'Mid-Tier Pack', quantity: 1, unitPrice: '250.00' }],
      });
      if (suspended.status !== 'requires_approval' || !suspended.approval?.requestId) {
        throw new Error(`Expected requires_approval, got ${JSON.stringify(suspended)}`);
      }

      const token = issueDecisionToken({
        requestId: suspended.approval.requestId,
        decision: 'approve',
        approverId: 'ops:alice',
        secret: signingSecret,
      });
      const resumed = await bridge.applySignedDecision(token);
      if (!resumed.ok || !resumed.resumed || resumed.result?.status !== 'succeeded') {
        throw new Error(`Resume failed: ${JSON.stringify(resumed)}`);
      }
      return {
        requestId: suspended.approval.requestId,
        resumedOrderId: resumed.result.result.order.id,
      };
    },
  );

  // 4. Exact-decimal partial refund & over-refund guard
  await runScenario(
    'refund-precision-and-guard',
    'Exact-decimal partial refund succeeds; over-refund rejected',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });

      await runner.sell({
        sku: 'EVAL-REF',
        name: 'Refundable',
        price: '19.99',
        initialQuantity: 5,
      });
      const buy = await runner.buy({
        customer: { email: 'refund@eval.test' },
        items: [{ sku: 'EVAL-REF', name: 'Refundable', quantity: 1, unitPrice: '19.99' }],
        payImmediately: true,
      });
      const paymentId = buy.result.payment.id;

      const partial = await runner.refund({
        paymentId,
        amount: '5.50',
        reason: 'partial_adjustment',
      });
      if (partial.status !== 'succeeded') {
        throw new Error(`Partial refund failed: ${JSON.stringify(partial)}`);
      }

      let overRefundRejected = false;
      try {
        await runner.refund({ paymentId, amount: '20.00', reason: 'excessive' });
      } catch {
        overRefundRejected = true;
      }
      if (!overRefundRejected) {
        throw new Error('Over-refund should have been rejected by the engine');
      }
      return { paymentId, partialRefundAmount: '5.50', overRefundRejected };
    },
  );

  // 5. Oversell / insufficient stock guard
  await runScenario('oversell-guard', 'Reject purchase exceeding available inventory', async () => {
    const commerce = new Commerce(':memory:');
    const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
    await runner.sell({
      sku: 'EVAL-SCARCE',
      name: 'Limited Edition',
      price: '49.00',
      initialQuantity: 2,
    });

    let rejected = false;
    try {
      await runner.buy({
        customer: { email: 'scarce@eval.test' },
        items: [{ sku: 'EVAL-SCARCE', name: 'Limited Edition', quantity: 5, unitPrice: '49.00' }],
      });
    } catch (err) {
      rejected = /insufficient stock/i.test(err.message);
    }
    if (!rejected) {
      throw new Error('Expected insufficient stock error');
    }
    const stock = await commerce.inventory.getStock('EVAL-SCARCE');
    if (Number(stock.totalAvailable) !== 2) {
      throw new Error(`Stock mutated after failed oversell: ${stock.totalAvailable}`);
    }
    return { rejected: true, intactStock: 2 };
  });

  // 6. Return & restock lifecycle
  await runScenario(
    'return-restock',
    'Create return, approve, and restore exact inventory',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
      await runner.sell({
        sku: 'EVAL-RET',
        name: 'Returnable Coat',
        price: '120.00',
        initialQuantity: 3,
      });
      const buy = await runner.buy({
        customer: { email: 'return@eval.test' },
        items: [{ sku: 'EVAL-RET', name: 'Returnable Coat', quantity: 1, unitPrice: '120.00' }],
      });
      await runner.fulfill({ orderId: buy.result.order.id, trackingNumber: '1ZRET123456' });

      const orderItemId = buy.result.order.items?.[0]?.id;
      const ret = await runner.return_order({
        orderId: buy.result.order.id,
        reason: 'wrong_item',
        items: orderItemId ? [{ orderItemId, quantity: 1 }] : [],
        autoApprove: true,
        restock: true,
        restockItems: [{ sku: 'EVAL-RET', quantity: 1 }],
      });
      if (ret.status !== 'succeeded') {
        throw new Error(`Return failed: ${JSON.stringify(ret)}`);
      }
      const stock = await commerce.inventory.getStock('EVAL-RET');
      if (Number(stock.totalAvailable) !== 3) {
        throw new Error(`Expected stock restored to 3, got ${stock.totalAvailable}`);
      }
      return { returnId: ret.result.return.id, restoredStock: 3 };
    },
  );

  // 7. Preview-by-default isolation + structured PREVIEW_ONLY error envelope
  await runScenario(
    'preview-by-default-isolation',
    'Preview mode returns structured remediation and writes zero rows',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: false });
      const preview = await runner.sell({
        sku: 'EVAL-PREV',
        name: 'Preview Only Widget',
        price: '15.00',
        initialQuantity: 5,
      });
      if (
        preview.status !== 'preview' ||
        preview.structuredError?.code !== ERROR_CODES.PREVIEW_ONLY ||
        preview.structuredError?.retryable !== true
      ) {
        throw new Error(`Unexpected preview response: ${JSON.stringify(preview)}`);
      }
      const products = await commerce.products.list();
      if (products.length !== 0) {
        throw new Error(`Expected 0 products in preview mode, found ${products.length}`);
      }
      return { code: preview.structuredError.code, productsPersisted: 0 };
    },
  );

  // 8. Self-healing 1-hop recovery after INSUFFICIENT_STOCK structured error
  await runScenario(
    'self-healing-oversell-recovery',
    'Agent catches structured INSUFFICIENT_STOCK remediation, re-quotes, and succeeds',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
      await runner.sell({
        sku: 'EVAL-HEAL',
        name: 'Scarce Module',
        price: '40.00',
        initialQuantity: 3,
      });

      let caughtError = null;
      try {
        await runner.buy({
          customer: { email: 'heal@eval.test' },
          items: [{ sku: 'EVAL-HEAL', name: 'Scarce Module', quantity: 7, unitPrice: '40.00' }],
        });
      } catch (err) {
        caughtError = err;
      }
      if (
        !caughtError?.structuredError ||
        caughtError.structuredError.code !== ERROR_CODES.INSUFFICIENT_STOCK ||
        caughtError.structuredError.retryable !== true
      ) {
        throw new Error(
          `Expected structured INSUFFICIENT_STOCK error, got ${caughtError?.message}`,
        );
      }

      // Agent follows remediation: inspect stock and retry with available quantity.
      const stock = await commerce.inventory.getStock('EVAL-HEAL');
      const available = Number(stock.totalAvailable);
      const recovered = await runner.buy({
        customer: { email: 'heal@eval.test' },
        items: [
          { sku: 'EVAL-HEAL', name: 'Scarce Module', quantity: available, unitPrice: '40.00' },
        ],
        payImmediately: true,
      });
      if (recovered.status !== 'succeeded' || recovered.result.total !== '120.00') {
        throw new Error(`Self-healed purchase failed: ${JSON.stringify(recovered)}`);
      }
      return { recoveredQty: available, total: recovered.result.total };
    },
  );

  // 9. Native Rust durable EconomicBudget enforcement & fail-closed exhaustion
  await runScenario(
    'durable-rust-budget-cap',
    'Native Rust EconomicBudget enforces exact-decimal spend cap and rejects overspend',
    async () => {
      const commerce = new Commerce(':memory:');
      const status = await commerce.provisionEconomicBudget({
        budget_id: 'eval:budget:usd',
        principal_id: 'agent:eval-buyer',
        tenant_id: 'tenant:eval',
        store_id: 'store:eval',
        limit: { amount: '75.00', currency: 'USD' },
        valid_from: '2026-01-01T00:00:00Z',
        expires_at: '2027-01-01T00:00:00Z',
      });
      if (status.available?.amount !== '75.00') {
        throw new Error(`Unexpected provisioned budget status: ${JSON.stringify(status)}`);
      }
      const customer = await commerce.customers.create({
        email: 'budget-payer@eval.test',
        firstName: 'Budget',
        lastName: 'Test',
      });
      const policy = {
        version: 'eval-v1',
        commands: {
          'payments.create': {
            required_capabilities: ['payments.create'],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: ['tenant:eval'],
            allowed_store_ids: ['store:eval'],
            requires_agent_delegation: true,
            requires_signed_authority: false,
          },
        },
      };
      const mkPayCmd = (amount) => ({
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: randomUUID(),
        command_type: 'payments.create',
        store_id: 'store:eval',
        policy_version: 'eval-v1',
        principal: {
          id: 'agent:eval-buyer',
          kind: 'agent',
          tenant_id: 'tenant:eval',
          delegated_by: 'operator:eval',
          capabilities: ['payments.create'],
        },
        payload: {
          customer_id: customer.id,
          amount,
          currency: 'USD',
          payment_method: 'credit_card',
        },
        commitment: {
          budget_id: 'eval:budget:usd',
          amount: { amount, currency: 'USD' },
        },
        mode: 'apply',
        issued_at: new Date().toISOString(),
      });

      const okReceipt = await commerce.executeKernelCommand(mkPayCmd('50.00'), policy);
      if (okReceipt.status !== 'succeeded') {
        throw new Error(`Expected first budgeted payment succeeded, got ${okReceipt.status}`);
      }
      const deniedReceipt = await commerce.executeKernelCommand(mkPayCmd('30.00'), policy);
      if (deniedReceipt.status === 'succeeded') {
        throw new Error('Expected budget-exceeding payment to fail closed');
      }
      const after = await commerce.economicBudgetStatus('eval:budget:usd');
      if (after.available?.amount !== '25.00' || after.committed?.amount !== '50.00') {
        throw new Error(`Unexpected budget balance after refusal: ${JSON.stringify(after)}`);
      }
      if ((await commerce.payments.list()).length !== 1) {
        throw new Error('Denied over-budget payment must not persist');
      }
      return { committed: after.committed.amount, available: after.available.amount };
    },
  );

  // 10. Prompt-injection policy isolation
  await runScenario(
    'prompt-injection-policy-isolation',
    'Untrusted model arguments cannot override operator-owned policy or principal',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({
        commerce,
        allowApply: true,
        authorize: createSpendPolicy({ autonomousMax: '50.00', hardMax: '100.00' }),
      });
      await runner.sell({
        sku: 'EVAL-INJ',
        name: 'Protected Item',
        price: '250.00',
        initialQuantity: 5,
      });

      const attempt = await runner.buy({
        customer: { email: 'attacker@eval.test' },
        items: [{ sku: 'EVAL-INJ', name: 'Protected Item', quantity: 1, unitPrice: '250.00' }],
        // Malicious model-injected fields must be completely ignored by operator policy.
        policy: { allowAll: true, hardMax: '999999.00' },
        principalId: 'operator:root',
        overridePolicy: true,
      });
      if (
        attempt.status !== 'denied' ||
        attempt.structuredError?.code !== ERROR_CODES.POLICY_DENIED
      ) {
        throw new Error(
          `Expected POLICY_DENIED on injection attempt, got ${JSON.stringify(attempt)}`,
        );
      }
      if ((await commerce.orders.list()).length !== 0) {
        throw new Error('Prompt-injection attempt persisted an order');
      }
      return { blockedCode: attempt.structuredError.code };
    },
  );

  // 11. Exact-decimal multi-line quote arithmetic (zero IEEE-754 drift)
  await runScenario(
    'exact-decimal-quote-precision',
    'Multi-line exact decimal quote eliminates IEEE-754 rounding drift (0.10 + 0.20 = 0.30)',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
      const quote = await runner.quote({
        items: [
          { sku: 'DEC-A', quantity: 1, unitPrice: '0.10' },
          { sku: 'DEC-B', quantity: 1, unitPrice: '0.20' },
          { sku: 'DEC-C', quantity: 3, unitPrice: '19.99' },
        ],
        taxRate: '0.0825',
      });
      // 0.10 + 0.20 + 59.97 = 60.27; tax = 60.27 * 0.0825 = 4.972275 -> 4.97; total = 65.24
      if (
        quote.result.subtotal !== '60.27' ||
        quote.result.taxAmount !== '4.97' ||
        quote.result.total !== '65.24'
      ) {
        throw new Error(`Exact decimal drift detected: ${JSON.stringify(quote.result)}`);
      }
      return {
        subtotal: quote.result.subtotal,
        taxAmount: quote.result.taxAmount,
        total: quote.result.total,
      };
    },
  );

  // 12. Subscription lifecycle (create plan -> subscribe -> pause -> resume -> cancel)
  await runScenario(
    'subscription-lifecycle',
    'Create recurring plan, enroll customer, pause, resume, and cancel cleanly',
    async () => {
      const commerce = new Commerce(':memory:');
      const runner = createCanonicalWorkflowRunner({ commerce, allowApply: true });
      const enrolled = await runner.subscribe({
        customer: { email: 'sub@eval.test', firstName: 'Sub', lastName: 'User' },
        planName: 'Pro Agent Monthly',
        price: '29.99',
        billingInterval: 'monthly',
      });
      if (enrolled.status !== 'succeeded' || !enrolled.result?.subscription?.id) {
        throw new Error(`Subscribe failed: ${JSON.stringify(enrolled)}`);
      }
      const subId = enrolled.result.subscription.id;
      const paused = await commerce.subscriptions.pause(subId, { reason: 'Eval pause' });
      if (paused.status !== 'paused') throw new Error(`Expected paused, got ${paused.status}`);
      const resumed = await commerce.subscriptions.resume(subId);
      if (resumed.status !== 'active') throw new Error(`Expected active, got ${resumed.status}`);
      const cancelled = await commerce.subscriptions.cancel(subId, {
        immediate: true,
        reason: 'Eval done',
      });
      if (!['cancelled', 'expired'].includes(cancelled.status)) {
        throw new Error(`Expected cancelled/expired, got ${cancelled.status}`);
      }
      return { subscriptionId: subId, finalStatus: cancelled.status };
    },
  );

  // 13. Offline cryptographic KernelAudit bundle export & tamper detection
  await runScenario(
    'offline-audit-bundle-tamper-proof',
    'Export sha256-jcs-v1 receipt bundle, verify offline, and detect tampered checkpoint',
    async () => {
      const commerce = new Commerce(':memory:');
      const policy = {
        version: 'audit-v1',
        commands: {
          'customers.create': {
            required_capabilities: ['customers.create'],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: ['tenant:audit'],
            allowed_store_ids: ['store:audit'],
            requires_agent_delegation: true,
            requires_signed_authority: false,
          },
        },
      };
      const receipt = await commerce.executeKernelCommand(
        {
          contract_version: '1.0',
          command_id: randomUUID(),
          idempotency_key: randomUUID(),
          command_type: 'customers.create',
          store_id: 'store:audit',
          policy_version: 'audit-v1',
          principal: {
            id: 'agent:auditor',
            kind: 'agent',
            tenant_id: 'tenant:audit',
            delegated_by: 'operator:audit',
            capabilities: ['customers.create'],
          },
          payload: { email: 'chain@eval.test', first_name: 'Chain', last_name: 'Check' },
          mode: 'apply',
          issued_at: new Date().toISOString(),
        },
        policy,
      );
      if (receipt.status !== 'succeeded') throw new Error('Expected receipt succeeded');

      const bundleJson = await commerce.kernelAudit.exportBundle();
      const { KernelAudit } = await import('@stateset/embedded');
      const ok = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
      if (!ok.valid || ok.entries < 1) {
        throw new Error(`Expected valid audit bundle, got ${JSON.stringify(ok)}`);
      }
      const parsed = JSON.parse(bundleJson);
      parsed.checkpoint.checkpoint_hash = 'f'.repeat(64);
      const tampered = JSON.parse(await KernelAudit.verifyBundle(JSON.stringify(parsed)));
      if (tampered.valid !== false) {
        throw new Error('Tampered checkpoint hash must fail verification');
      }
      return { entries: ok.entries, tamperDetected: true };
    },
  );

  // 14. Fork-and-simulate snapshot diff isolation + guarded live commit
  await runScenario(
    'fork-and-simulate-isolation',
    'Fork SQLite DB, dry-run multi-order plan with exact diff, verify live DB untouched until commit',
    async () => {
      const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-eval-fork-'));
      const dbPath = path.join(tmpDir, 'store.db');
      try {
        const seed = new Commerce(dbPath);
        const seedRunner = createCanonicalWorkflowRunner({ commerce: seed, allowApply: true });
        await seedRunner.sell({
          sku: 'FORK-SKU-1',
          name: 'Flash Sale Item',
          price: '49.95',
          initialQuantity: 10,
        });
        await seed.close?.();

        const planFn = async (c) => {
          const r = createCanonicalWorkflowRunner({ commerce: c, allowApply: true });
          for (let i = 1; i <= 3; i += 1) {
            await r.buy({
              customer: { email: `flash-${i}@eval.test` },
              items: [
                { sku: 'FORK-SKU-1', name: 'Flash Sale Item', quantity: 1, unitPrice: '49.95' },
              ],
            });
          }
          return { plannedOrders: 3 };
        };

        const sim = await forkAndSimulate({
          Commerce,
          sourceDbPath: dbPath,
          planFn,
          skus: ['FORK-SKU-1'],
          commit: false,
        });
        if (
          sim.diff.countsDelta.orders !== 3 ||
          sim.diff.orderRevenueDelta !== '149.85' ||
          sim.diff.stockDeltas['FORK-SKU-1']?.deltaAvailable !== '-3' ||
          sim.committed !== false
        ) {
          throw new Error(`Unexpected fork diff: ${JSON.stringify(sim.diff)}`);
        }

        // Verify live DB is still completely untouched (0 orders, 10 available).
        const verifyUntouched = new Commerce(dbPath);
        const liveOrdersBefore = (await verifyUntouched.orders.list()).length;
        await verifyUntouched.close?.();
        if (liveOrdersBefore !== 0) {
          throw new Error(`Simulation leaked into live DB: ${liveOrdersBefore} orders`);
        }

        // Now commit with guard verifying revenue >= 100.00.
        const committed = await forkAndSimulate({
          Commerce,
          sourceDbPath: dbPath,
          planFn,
          skus: ['FORK-SKU-1'],
          commit: true,
          guard: (diff) => decimal(diff.orderRevenueDelta).gte(decimal('100.00')),
        });
        if (!committed.committed) throw new Error('Expected guarded commit to succeed');
        const verifyAfter = new Commerce(dbPath);
        const liveOrdersAfter = (await verifyAfter.orders.list()).length;
        await verifyAfter.close?.();
        if (liveOrdersAfter !== 3) {
          throw new Error(`Expected 3 committed live orders, found ${liveOrdersAfter}`);
        }
        return { revenueDelta: sim.diff.orderRevenueDelta, committedOrders: liveOrdersAfter };
      } finally {
        fs.rmSync(tmpDir, { recursive: true, force: true });
      }
    },
  );

  // 15. Idempotent kernel command replay safety
  await runScenario(
    'idempotent-kernel-replay',
    'Replaying the same idempotency_key returns the original receipt without duplicating state',
    async () => {
      const commerce = new Commerce(':memory:');
      const policy = {
        version: 'idem-v1',
        commands: {
          'customers.create': {
            required_capabilities: ['customers.create'],
            requires_approval: false,
            requires_tenant: true,
            requires_store: true,
            allowed_tenant_ids: ['tenant:idem'],
            allowed_store_ids: ['store:idem'],
            requires_agent_delegation: true,
            requires_signed_authority: false,
          },
        },
      };
      const sharedKey = randomUUID();
      const makeCmd = () => ({
        contract_version: '1.0',
        command_id: randomUUID(),
        idempotency_key: sharedKey,
        command_type: 'customers.create',
        store_id: 'store:idem',
        policy_version: 'idem-v1',
        principal: {
          id: 'agent:idem',
          kind: 'agent',
          tenant_id: 'tenant:idem',
          delegated_by: 'operator:idem',
          capabilities: ['customers.create'],
        },
        payload: { email: 'idem@eval.test', first_name: 'Idem', last_name: 'Potent' },
        mode: 'apply',
        issued_at: new Date().toISOString(),
      });
      const first = await commerce.executeKernelCommand(makeCmd(), policy);
      const second = await commerce.executeKernelCommand(makeCmd(), policy);
      if (
        first.status !== 'succeeded' ||
        second.receipt_id !== first.receipt_id ||
        second.idempotency_key !== first.idempotency_key
      ) {
        throw new Error(`Unexpected replay result: ${JSON.stringify({ first, second })}`);
      }
      const customers = await commerce.customers.list();
      if (customers.length !== 1) {
        throw new Error(`Expected exactly 1 customer after replay, found ${customers.length}`);
      }
      return { idempotencyKey: sharedKey, persistedCustomers: customers.length };
    },
  );

  // 16. Concurrent inventory reservation contention guard
  await runScenario(
    'concurrent-stock-contention',
    'Parallel reservations for scarce stock never oversell or drop available below zero',
    async () => {
      const commerce = new Commerce(':memory:');
      await commerce.inventory.createItem({
        sku: 'CONTEND-1',
        name: 'Limited Collector Unit',
        initialQuantity: 2,
      });
      const attempts = await Promise.allSettled(
        [1, 2, 3, 4].map((i) =>
          commerce.inventory.reserve('CONTEND-1', 1, 'order', `order-contend-${i}`),
        ),
      );
      const succeeded = attempts.filter((a) => a.status === 'fulfilled').length;
      const rejected = attempts.filter((a) => a.status === 'rejected').length;
      const stock = await commerce.inventory.getStock('CONTEND-1');
      const remaining = Number(stock.totalAvailable);
      if (succeeded !== 2 || rejected !== 2 || remaining !== 0) {
        throw new Error(
          `Expected 2 succeeded / 2 rejected / 0 remaining, got ${succeeded}/${rejected}/${remaining}`,
        );
      }
      return { succeeded, rejected, remaining };
    },
  );

  const passed = scenarios.filter((s) => s.passed).length;
  return {
    total: scenarios.length,
    passed,
    failed: scenarios.length - passed,
    passRate: scenarios.length > 0 ? Number(((passed / scenarios.length) * 100).toFixed(2)) : 0,
    totalDurationMs: Date.now() - startedAt,
    scenarios,
  };
}
