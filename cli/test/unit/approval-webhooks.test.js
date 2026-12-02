import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  ApprovalQueue,
  ApprovalChain,
  ApprovalTier,
  buildSlackApprovalPayload,
  issueDecisionToken,
  verifyDecisionToken,
  ApprovalWebhookNotifier,
  GovernedApprovalBridge,
} from '../../src/approvals/index.js';

describe('Approval webhooks & signed human-in-the-loop resume', () => {
  const SECRET = 'super-secret-operator-key';

  it('issues and verifies signed decision tokens and fails closed on tampering or expiry', () => {
    const now = 1_700_000_000_000;
    const token = issueDecisionToken({
      requestId: 'req-1',
      decision: 'approve',
      approverId: 'ops:alice',
      secret: SECRET,
      ttlSeconds: 60,
      nowMs: now,
    });

    const ok = verifyDecisionToken(token, SECRET, now + 30_000);
    assert.equal(ok.valid, true);
    assert.equal(ok.payload.requestId, 'req-1');
    assert.equal(ok.payload.decision, 'approve');

    const expired = verifyDecisionToken(token, SECRET, now + 120_000);
    assert.equal(expired.valid, false);
    assert.match(expired.error, /expired/i);

    const wrongSecret = verifyDecisionToken(token, 'other-secret', now + 10_000);
    assert.equal(wrongSecret.valid, false);
  });

  it('delivers Slack Block Kit & HMAC-signed webhook notifications and resumes suspended actions once', async () => {
    const queue = new ApprovalQueue({});
    queue.registerChain(
      new ApprovalChain({
        name: 'High-Value Refunds',
        domain: 'returns',
        tiers: [new ApprovalTier({ level: 1, name: 'Finance', approvers: ['ops:bob'], requiredApprovals: 1 })],
      }),
    );

    const delivered = [];
    const notifier = new ApprovalWebhookNotifier({
      url: 'https://hooks.example.test/approvals',
      format: 'slack',
      signingSecret: SECRET,
      callbackBaseUrl: 'http://127.0.0.1:4173',
      defaultApproverId: 'ops:bob',
      fetchImpl: async (url, init) => {
        delivered.push({ url, headers: init.headers, body: JSON.parse(init.body) });
        return { ok: true, status: 200 };
      },
    });

    const bridge = new GovernedApprovalBridge({ queue, signingSecret: SECRET, notifier });
    let executedPayload = null;
    const suspended = await bridge.suspendAction({
      domain: 'returns',
      title: 'Refund $750.00',
      description: 'Customer damaged item escalation',
      amount: 750,
      requestedBy: 'agent:support-1',
      actionPayload: { paymentId: 'pay-99', amount: '750.00' },
      resumeFn: async (payload) => {
        executedPayload = payload;
        return { refunded: true, ...payload };
      },
    });

    assert.equal(suspended.status, 'pending_approval');
    assert.equal(delivered.length, 1);
    assert.ok(delivered[0].headers['x-stateset-signature'].startsWith('sha256='));
    assert.ok(Array.isArray(delivered[0].body.blocks));

    const slackCheck = buildSlackApprovalPayload(suspended.request, {
      approveUrl: 'http://127.0.0.1:4173/approve',
    });
    assert.ok(slackCheck.blocks.some((b) => b.type === 'actions'));

    const token = issueDecisionToken({
      requestId: suspended.requestId,
      decision: 'approve',
      approverId: 'ops:bob',
      secret: SECRET,
    });
    const resumed = await bridge.applySignedDecision(token);
    assert.equal(resumed.ok, true);
    assert.equal(resumed.resumed, true);
    assert.deepEqual(executedPayload, { paymentId: 'pay-99', amount: '750.00' });

    // Token replay must fail closed
    const replay = await bridge.applySignedDecision(token);
    assert.equal(replay.ok, false);
    assert.match(replay.error, /already used/i);
  });
});
