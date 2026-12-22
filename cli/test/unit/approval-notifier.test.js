import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import {
  sendApprovalEscalation,
  buildSlackApprovalPayload,
  buildTeamsApprovalPayload,
} from '../../src/kernel-host/approval-notifier.js';

const SAMPLE_APPROVAL = {
  id: 'apr_01',
  commandType: 'payments.refund',
  requestedBy: 'agent:support-bot',
  scope: 'refunds:high-value',
  tenantId: 'tenant:acme',
  storeId: 'store:us',
  amount: '499.99',
  currency: 'USD',
  expiresAt: '2026-12-22T12:00:00Z',
};

describe('Approval Queue Escalation Notifier (Slack, Teams, Signed Webhook)', () => {
  it('builds valid Slack and Teams cards with Admin review links', () => {
    const slack = buildSlackApprovalPayload(SAMPLE_APPROVAL, {
      adminBaseUrl: 'https://admin.stateset.example',
    });
    assert.match(slack.text, /payments\.refund/);
    assert.ok(
      JSON.stringify(slack).includes('https://admin.stateset.example/governance?approval=apr_01'),
    );

    const teams = buildTeamsApprovalPayload(SAMPLE_APPROVAL, {
      adminBaseUrl: 'https://admin.stateset.example',
    });
    assert.equal(teams['@type'], 'MessageCard');
    assert.equal(
      teams.potentialAction[0].targets[0].uri,
      'https://admin.stateset.example/governance?approval=apr_01',
    );
  });

  it('rejects private/HTTP URLs and signs generic webhooks with HMAC-SHA256 + redirect: error', async () => {
    await assert.rejects(
      () =>
        sendApprovalEscalation({
          channel: 'webhook',
          webhookUrl: 'http://169.254.169.254/latest',
          approval: SAMPLE_APPROVAL,
        }),
      /Invalid approval webhook URL/,
    );

    const secret = 'operator-webhook-signing-secret';
    let captured;
    const res = await sendApprovalEscalation({
      channel: 'webhook',
      webhookUrl: 'https://hooks.acme.example/stateset/approvals',
      signingSecret: secret,
      approval: SAMPLE_APPROVAL,
      fetchImpl: async (url, init) => {
        captured = { url, init };
        return { ok: true, status: 200 };
      },
    });
    assert.equal(res.delivered, true);
    assert.equal(captured.init.redirect, 'error');
    const ts = captured.init.headers['x-stateset-timestamp'];
    const expectedSig = createHmac('sha256', secret)
      .update(`${ts}.${captured.init.body}`)
      .digest('hex');
    assert.equal(captured.init.headers['x-stateset-signature'], `t=${ts},v1=${expectedSig}`);
  });
});
