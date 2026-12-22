import { describe, it, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';

import { createEscrowService } from '../../src/a2a/escrow.js';
import { createDisputeResolver } from '../../src/a2a/dispute-resolver.js';
import { createWebhookVerifier } from '../../src/a2a/webhook-verify.js';
import { createBillingExecutor } from '../../src/a2a/billing-executor.js';
import { createDataExportService } from '../../src/a2a/data-export.js';
import {
  createPaymentIntent,
  capturePaymentIntent,
  ingestPaymentProviderWebhook,
  createPaymentSettlementBatch,
  __resetPaymentProviderState,
} from '../../src/tools/providers/payments.js';
import { calculateTaxQuote, __resetTaxProviderState } from '../../src/tools/providers/tax.js';
import {
  createShippingLabel,
  ingestShippingProviderWebhook,
  __resetShippingProviderState,
} from '../../src/tools/providers/shipping.js';
import { a2aAutomationTools } from '../../src/tools/a2a-automation.js';
import { a2aIntelligenceTools } from '../../src/tools/a2a-intelligence.js';
import { a2aPlatformTools } from '../../src/tools/a2a-platform.js';

describe('Wave 2 A2A & MCP Provider Hardening', () => {
  beforeEach(() => {
    __resetPaymentProviderState();
    __resetTaxProviderState();
    __resetShippingProviderState();
  });

  it('settles disputed escrows via resolveDisputedEscrow while regular refund/release still reject disputed', async () => {
    const escrows = new Map();
    const store = {
      createEscrow: async (e) => escrows.set(e.id, { ...e }),
      getEscrow: async (id) => escrows.get(id) || null,
      updateEscrow: async (id, u) => escrows.set(id, { ...escrows.get(id), ...u }),
      listEscrows: async () => [...escrows.values()],
    };
    const escrowService = createEscrowService(store);
    const { escrow } = await escrowService.createEscrow({
      buyerAddress: '0xBuyer',
      sellerAddress: '0xSeller',
      amount: '100.00',
      asset: 'USDC',
    });
    await escrowService.fundEscrow(escrow.id);
    await escrowService.disputeEscrow(escrow.id, { reason: 'damaged' });

    await assert.rejects(() => escrowService.refundEscrow(escrow.id), /disputed/);
    await assert.rejects(() => escrowService.releaseEscrow(escrow.id), /disputed/);

    const settled = await escrowService.resolveDisputedEscrow(escrow.id, {
      resolutionType: 'split',
      buyerAmount: '40.00',
      sellerAmount: '60.00',
      note: 'Arbitrated split',
      resolvedBy: 'auto-resolver',
    });
    assert.equal(settled.success, true);
    assert.equal(settled.escrow.status, 'refunded');
    const meta = JSON.parse(escrows.get(escrow.id).metadata);
    assert.equal(meta.disputeResolution.buyerAmount, '40.00');
    assert.equal(meta.disputeResolution.sellerAmount, '60.00');
  });

  it('dispute resolver normalizes claimant_address/respondent_address and preserves string decimal precision', async () => {
    const disputes = [
      {
        id: 'disp-1',
        escrow_id: 'esc-1',
        status: 'under_review',
        category: 'other',
        claimant_address: '0xClaimant',
        respondent_address: '0xRespondent',
        amount_decimal: '0.000050',
        asset: 'USDC',
        review_deadline: new Date(Date.now() - 60_000).toISOString(),
      },
    ];
    const resolvedCalls = [];
    const settledEscrows = [];
    const store = {
      listDisputes: async ({ status }) => disputes.filter((d) => d.status === status),
      listEvidenceByDispute: async () => [
        { submitted_by: '0xClaimant' },
        { submitted_by: '0xRespondent' },
      ],
      getReputationScore: () => ({ average_score: 4.5 }),
    };
    const disputeService = {
      resolveDispute: async (id, params) => {
        resolvedCalls.push({ id, params });
        return {
          success: true,
          escrowAction: {
            action: 'split',
            escrowId: 'esc-1',
            buyerAmountDecimal: String(params.amount),
            sellerAmountDecimal: '0.000025',
          },
        };
      },
    };
    const escrowService = {
      resolveDisputedEscrow: async (id, params) => {
        settledEscrows.push({ id, params });
        return { success: true };
      },
    };

    const resolver = createDisputeResolver(store, disputeService, escrowService, null);
    const result = await resolver.tick();
    assert.equal(result.resolutions, 1);
    assert.equal(resolvedCalls[0].params.amount, '0.000025');
    assert.equal(settledEscrows.length, 1);
    assert.equal(settledEscrows[0].id, 'esc-1');
    assert.equal(settledEscrows[0].params.resolutionType, 'split');
  });

  it('webhook verifier rejects unsigned timestamp replay and event spoofing', () => {
    const secret = 'whsec_test_secret';
    const verifier = createWebhookVerifier(secret);
    const oldTimestamp = new Date(Date.now() - 3_600_000).toISOString();
    const freshTimestamp = new Date().toISOString();
    const rawBody = JSON.stringify({
      event_type: 'payment.completed',
      payload: { paymentId: 'pay-1' },
      timestamp: oldTimestamp,
    });
    const sig = `sha256=${createHmac('sha256', secret).update(rawBody).digest('hex')}`;

    const forgedTs = verifier.verify({
      headers: {
        'x-stateset-signature': sig,
        'x-stateset-timestamp': freshTimestamp,
        'x-stateset-event': 'payment.completed',
      },
      body: rawBody,
    });
    assert.equal(forgedTs.valid, false);
    assert.match(forgedTs.error, /Timestamp header does not match/);

    const validBody = JSON.stringify({
      event_type: 'payment.completed',
      payload: { paymentId: 'pay-1' },
      timestamp: freshTimestamp,
    });
    const validSig = `sha256=${createHmac('sha256', secret).update(validBody).digest('hex')}`;
    const forgedEvent = verifier.verify({
      headers: {
        'x-stateset-signature': validSig,
        'x-stateset-timestamp': freshTimestamp,
        'x-stateset-event': 'escrow.released',
      },
      body: validBody,
    });
    assert.equal(forgedEvent.valid, false);
    assert.match(forgedEvent.error, /Event header does not match/);
  });

  it('billing executor marks status=past_due on failure and isolates per-subscription errors', async () => {
    const updatesById = new Map();
    const pastIso = new Date(Date.now() - 60_000).toISOString();
    const subs = [
      {
        id: 'sub-bad',
        subscriber_address: '0xAlice',
        provider_address: '0xProv',
        plan_name: 'Bad Interval',
        status: 'active',
        billing_interval: 'nonexistent_interval',
        amount_decimal: '10.00',
        next_billing_date: pastIso,
      },
      {
        id: 'sub-fail',
        subscriber_address: '0xBob',
        provider_address: '0xProv',
        plan_name: 'Pro',
        status: 'active',
        billing_interval: 'monthly',
        amount_decimal: '25.00',
        next_billing_date: pastIso,
      },
    ];
    const store = {
      getExpiredTrials: async () => [],
      getDueSubscriptions: async () => subs,
      updateSubscription: async (id, u) => updatesById.set(id, u),
    };
    const a2a = {
      pay: async () => ({ success: false, error: 'insufficient funds' }),
    };

    const executor = createBillingExecutor(store, a2a, null, { maxRetries: 1 });
    const res = await executor.tick();
    assert.equal(res.failed, 2);
    assert.equal(updatesById.get('sub-fail').status, 'past_due');
    assert.ok(updatesById.get('sub-fail').past_due_since);
  });

  it('data export parses string amount_decimal, redacts string amounts & claimant/respondent, and neutralizes CSV formulas', async () => {
    const store = {
      listPayments: async (f) => {
        if (f.sender_address === '0xAlice') {
          return [
            {
              id: 'p1',
              sender_address: '0xAlice1234567890',
              recipient_address: '0xBob123456789012',
              amount_decimal: '123.456789',
              asset: 'USDC',
              network: 'set_chain',
              memo: '=HYPERLINK("http://evil.example","click")',
              created_at: '2026-01-15T00:00:00Z',
            },
          ];
        }
        return [];
      },
      listDisputes: async () => [
        {
          id: 'd1',
          claimant_address: '0xClaimant12345678',
          respondent_address: '0xRespondent123456',
          amount_decimal: '99.999',
        },
      ],
    };
    const exporter = createDataExportService(store);
    const report = await exporter.generateReport('0xAlice');
    assert.equal(report.summary.totalSent, 123.46);

    const redacted = await exporter.exportAgentData('0xAlice', { redact: true });
    assert.equal(redacted.data.payments[0].amount_decimal, '123.46');
    assert.equal(redacted.data.disputes[0].claimant_address, '0xClai...5678');
    assert.equal(redacted.data.disputes[0].respondent_address, '0xResp...3456');

    const csv = await exporter.exportCSV('0xAlice', 'payments');
    assert.ok(csv.includes(`"'=HYPERLINK`), `expected formula prefix escaped in CSV: ${csv}`);
  });

  it('payment provider guards failed capture, protects succeeded intents from failed webhook, and parses Unix-second settledAt', () => {
    const { intent } = createPaymentIntent({ amount: '50.00', captureMethod: 'manual' });
    ingestPaymentProviderWebhook({
      eventType: 'payment_intent.payment_failed',
      eventId: 'evt-fail-1',
      payload: { intentId: intent.id },
    });
    assert.throws(
      () => capturePaymentIntent({ intentId: intent.id }),
      /requires a new payment method/,
    );

    const { intent: auto } = createPaymentIntent({ amount: '75.00', captureMethod: 'automatic' });
    const ignored = ingestPaymentProviderWebhook({
      eventType: 'payment_intent.payment_failed',
      eventId: 'evt-fail-2',
      payload: { intentId: auto.id },
    });
    assert.equal(ignored.applied, false);
    assert.equal(ignored.reason, 'cannot_fail_in_current_status');
    assert.equal(ignored.intent.status, 'succeeded');

    const settled = createPaymentSettlementBatch({
      intentIds: [auto.id],
      settledAt: 1700000000,
    });
    assert.ok(settled.batch.settledAt.startsWith('2023-11-14T'));
  });

  it('tax provider does not include exempt line items in taxableAmount', () => {
    const { quote } = calculateTaxQuote({
      lineItems: [
        { unitPrice: '100.00', quantity: 1, taxCategory: 'exempt' },
        { unitPrice: '50.00', quantity: 1, taxCategory: 'standard' },
      ],
      shippingAddress: { country: 'US', state: 'CA' },
    });
    assert.equal(quote.lineItems[0].taxableAmount, '0.00');
    assert.equal(quote.lineItems[1].taxableAmount, '50.00');
    assert.equal(quote.taxableAmount, '50.00');
  });

  it('shipping provider webhook allowlists valid statuses and refuses to mutate delivered/voided labels', () => {
    const { label } = createShippingLabel({
      originAddress: { country: 'US', state: 'CA' },
      destinationAddress: { country: 'US', state: 'NY' },
      parcels: [{ weightGrams: 500 }],
    });
    const invalid = ingestShippingProviderWebhook({
      eventType: 'tracking.update',
      eventId: 'ship-invalid',
      payload: { labelId: label.id, status: 'bogus_status' },
    });
    assert.equal(invalid.applied, false);
    assert.equal(invalid.label.status, 'label_created');

    const delivered = ingestShippingProviderWebhook({
      eventType: 'shipment.delivered',
      eventId: 'ship-delivered',
      payload: { labelId: label.id },
    });
    assert.equal(delivered.applied, true);
    assert.equal(delivered.label.status, 'delivered');

    const regressed = ingestShippingProviderWebhook({
      eventType: 'shipment.in_transit',
      eventId: 'ship-regress',
      payload: { labelId: label.id },
    });
    assert.equal(regressed.applied, false);
    assert.equal(regressed.reason, 'terminal_label_status');
    assert.equal(regressed.label.status, 'delivered');
  });

  it('enforces explicit --apply guard on every write/admin A2A automation, intelligence, and platform tool', async () => {
    const allTools = [...a2aAutomationTools, ...a2aIntelligenceTools, ...a2aPlatformTools];
    const writeTools = allTools.filter((t) => t.permission === 'write' || t.permission === 'admin');
    assert.ok(
      writeTools.length >= 25,
      `expected >= 25 write/admin tools, got ${writeTools.length}`,
    );

    for (const tool of writeTools) {
      const result = await tool.handler({
        commerce: {},
        params: { payments: [{ to: '0x1', amount: 1 }] },
        agentConfig: { walletAddress: '0xAgent' },
        allowApply: false,
      });
      assert.equal(
        result.success,
        false,
        `tool ${tool.name} must return success=false without --apply`,
      );
      assert.match(
        String(result.error || ''),
        /--apply/i,
        `tool ${tool.name} error should mention --apply`,
      );
    }
  });
});
