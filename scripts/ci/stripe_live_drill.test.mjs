import test from 'node:test';
import assert from 'node:assert/strict';
import { runStripeDrill } from './stripe_live_drill.mjs';

test('simulated Stripe drill completes authorize, capture, refund, dispute, payout, and GL tie-out', async () => {
  const report = await runStripeDrill({ mode: 'simulated' });
  assert.equal(report.ok, true);
  assert.equal(report.mode, 'simulated');
  assert.equal(report.liveSettlementEvidence, false);
  assert.equal(report.reconciliation.reconciled, true);
  assert.equal(report.reconciliation.trialBalance.isBalanced, true);
  assert.equal(report.reconciliation.glBalances.CASH, '32.10');
  assert.equal(report.reconciliation.glBalances.CLEARING, '0.00');
  assert.equal(report.reconciliation.variances.revenue, '0.00');
  assert.equal(report.reconciliation.variances.refunds, '0.00');
  assert.equal(report.reconciliation.variances.disputeHold, '0.00');
  assert.match(report.reportSha256, /^[0-9a-f]{64}$/);
});

test('live-test-mode refuses missing env and sk_live_ keys before making network calls', async () => {
  await assert.rejects(
    () => runStripeDrill({ mode: 'live-test-mode', env: {} }),
    /preflight blocked/,
  );
  await assert.rejects(
    () =>
      runStripeDrill({
        mode: 'live-test-mode',
        env: {
          STRIPE_SECRET_KEY: 'sk_live_forbidden',
          STRIPE_WEBHOOK_SECRET: 'whsec_test',
          STRIPE_ACCOUNT_ID: 'acct_test',
        },
      }),
    /live keys are refused/,
  );
});
