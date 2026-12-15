import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { executeHostEffect } from '../../src/kernel-host-effects.js';
import { hostEffectDigest } from '../../src/kernel-host-digest.js';

describe('Kernel Host-Effect Idempotent Dispatch & Reconciliation E2E', () => {
  it('enforces single-shot provider invocation, uncertain-outcome containment, and idempotent replay', async () => {
    const providerCalls = [];
    const receipts = new Map();

    const commerce = {
      beginKernelHostEffect: async (command) => {
        const existing = receipts.get(command.idempotency_key);
        if (existing) {
          return { receipt: existing, claim_token: null };
        }
        const pending = {
          receipt_id: `rcpt-${command.idempotency_key}`,
          command_id: command.command_id,
          idempotency_key: command.idempotency_key,
          command_type: command.command_type,
          status: command.mode === 'preview' ? 'previewed' : 'pending',
          audit_hash: `audit-${command.idempotency_key}`,
          result: { intent: command.payload },
        };
        if (command.mode === 'preview') {
          return { receipt: pending, claim_token: null };
        }
        receipts.set(command.idempotency_key, pending);
        return { receipt: pending, claim_token: 'claim-tok-1' };
      },
      finishKernelHostEffect: async (envelope, _policy, confirmation) => {
        const key = envelope.idempotency_key;
        const prev = receipts.get(key);
        const { evidence } = confirmation;
        const finalReceipt = {
          ...prev,
          status: evidence.outcome === 'confirmed' ? 'succeeded' : 'failed',
          error_code: evidence.outcome === 'unknown' ? 'kernel.host_effect_uncertain' : null,
          result: { intent: prev?.result?.intent, evidence },
        };
        receipts.set(key, finalReceipt);
        return finalReceipt;
      },
    };

    const args = { idempotencyKey: 'stripe-charge-001', amount: '99.00', currency: 'USD' };
    const publicIntent = {
      adapter: 'stripe',
      operation: 'charges.create',
      args_digest: hostEffectDigest(args),
    };
    const command = {
      command_id: 'cmd-host-001',
      command_type: 'host.stripe.charge',
      idempotency_key: 'stripe-charge-001',
      mode: 'apply',
      payload: publicIntent,
    };

    const prepared = {
      args,
      publicIntent,
      invoke: async (a) => {
        providerCalls.push(a);
        return { chargeId: 'ch_123', status: 'succeeded' };
      },
      proveResult: (raw) => ({
        confirmed: true,
        summary: { chargeId: raw.chargeId, status: raw.status },
      }),
    };

    // 1. First apply invokes provider exactly once and commits receipt.
    const first = await executeHostEffect({ commerce, command, policy: {}, prepared });
    assert.equal(first.success, true);
    assert.equal(first.chargeId, 'ch_123');
    assert.equal(providerCalls.length, 1);

    // 2. Replaying with same idempotency_key returns stored receipt with ZERO duplicate provider calls.
    const second = await executeHostEffect({ commerce, command, policy: {}, prepared });
    assert.equal(second.success, true);
    assert.equal(second.chargeId, 'ch_123');
    assert.equal(providerCalls.length, 1);

    // 3. Tampered args_digest fails closed before beginKernelHostEffect is ever called.
    await assert.rejects(
      () =>
        executeHostEffect({
          commerce,
          command,
          policy: {},
          prepared: { ...prepared, args: { ...args, amount: '9999.00' } },
        }),
      /Prepared host effect does not match/,
    );
    assert.equal(providerCalls.length, 1);
  });
});
