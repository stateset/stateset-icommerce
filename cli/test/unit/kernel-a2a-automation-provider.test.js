import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  a2aAutomationHostOperations,
  A2A_AUTOMATION_PROVIDER_COMMANDS,
} from '../../src/kernel-host/provider-handler.js';

describe('a2aAutomationHostOperations', () => {
  it('covers all 12 operator-provisioned A2A and agent-receipt host commands', () => {
    assert.equal(A2A_AUTOMATION_PROVIDER_COMMANDS.length, 12);
    const services = {
      disputeResolver: {
        tick: async () => ({ confirmed: true, reference: 'disp-tick-1', result: { resolved: 2 } }),
      },
      escrowExecutor: {
        processAll: async () => ({
          confirmed: true,
          reference: 'escrow-batch-1',
          result: { processed: 4 },
        }),
      },
      marketplaceService: {
        autoAward: async () => ({
          confirmed: true,
          reference: 'rfq-award-1',
          result: { awarded: 1 },
        }),
        runMaintenance: async () => ({
          confirmed: true,
          reference: 'mkt-maint-1',
          result: { expired: 3 },
        }),
      },
      notificationService: {
        retryAll: async () => ({
          confirmed: true,
          reference: 'notif-retry-1',
          result: { sent: 5 },
        }),
        replay: async () => ({ confirmed: true, reference: 'notif-replay-1', result: { sent: 1 } }),
      },
      sagaCoordinator: {
        cancel: async () => ({
          confirmed: true,
          reference: 'saga-cancel-1',
          result: { cancelled: true },
        }),
        execute: async () => ({
          confirmed: true,
          reference: 'saga-exec-1',
          result: { status: 'completed' },
        }),
      },
      slaEnforcer: {
        enforce: async () => ({ confirmed: true, reference: 'sla-1', result: { breached: false } }),
        enforceAll: async () => ({
          confirmed: true,
          reference: 'sla-all-1',
          result: { checked: 7 },
        }),
      },
      receiptBridge: {
        purchase: async () => ({
          confirmed: true,
          reference: 'ves-purchase-1',
          result: { settled: true },
        }),
        requestPayout: async () => ({
          confirmed: true,
          reference: 'ves-payout-1',
          result: { payoutId: 'po_1' },
        }),
      },
    };

    const ops = a2aAutomationHostOperations(services);
    assert.deepEqual(Object.keys(ops).sort(), [...A2A_AUTOMATION_PROVIDER_COMMANDS].sort());
  });

  it('omits unprovisioned commands so signed providers fail closed', () => {
    const ops = a2aAutomationHostOperations({
      disputeResolver: { tick: async () => ({ confirmed: true, reference: 'tick-1' }) },
    });
    assert.deepEqual(Object.keys(ops), ['a2a_dispute_resolver_tick']);
  });

  it('rejects malformed service definitions eagerly', () => {
    assert.throws(() => a2aAutomationHostOperations(null), TypeError);
    assert.throws(
      () => a2aAutomationHostOperations({ disputeResolver: {} }),
      /disputeResolver\.tick must be a function/,
    );
  });

  it('refuses unconfirmed or ambiguous outcomes and preserves confirmed references', async () => {
    let mode = 'ambiguous';
    const ops = a2aAutomationHostOperations({
      receiptBridge: {
        purchase: async ({ idempotencyKey }) => {
          if (mode === 'ambiguous') return { confirmed: false, reference: 'queued-1' };
          if (mode === 'no-ref') return { confirmed: true, result: { receiptId: 'rcpt-1' } };
          return {
            confirmed: true,
            reference: `ves-${idempotencyKey}`,
            result: { settled: true, amount: '42.00' },
          };
        },
        requestPayout: async () => ({
          confirmed: true,
          reference: 'payout-1',
          result: { ok: true },
        }),
      },
    });

    const ambiguous = await ops.agent_receipt_purchase({
      args: { amount: '42.00' },
      idempotencyKey: 'idem-1',
      commandId: 'cmd-1',
      scope: { tenant: 't1', store: 's1', principal: 'agent:1' },
    });
    assert.deepEqual(ambiguous, { confirmed: false });

    mode = 'no-ref';
    const fallbackRef = await ops.agent_receipt_purchase({
      args: { amount: '42.00' },
      idempotencyKey: 'idem-2',
      commandId: 'cmd-2',
      scope: { tenant: 't1', store: 's1', principal: 'agent:1' },
    });
    assert.equal(fallbackRef.confirmed, true);
    assert.match(fallbackRef.reference, /^agent_receipt_purchase:[0-9a-f]{24}$/);
    assert.deepEqual(fallbackRef.result, { receiptId: 'rcpt-1' });

    mode = 'confirmed';
    const confirmed = await ops.agent_receipt_purchase({
      args: { amount: '42.00' },
      idempotencyKey: 'idem-3',
      commandId: 'cmd-3',
      scope: { tenant: 't1', store: 's1', principal: 'agent:1' },
    });
    assert.deepEqual(confirmed, {
      confirmed: true,
      reference: 'ves-idem-3',
      result: { settled: true, amount: '42.00' },
    });
  });
});
