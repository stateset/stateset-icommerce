#!/usr/bin/env node
/**
 * Executable Stripe Test-Mode Drill Runner (Release Gate Step 2 / Step 5).
 *
 * Modes:
 *   --simulate         Offline drill against real @stateset/embedded SQLite +
 *                      durable StripeRailStore using a deterministic in-process
 *                      Stripe transport mock (zero network, CI-safe).
 *                      Output is explicitly labeled `mode: "simulated"`.
 *
 *   --live-test-mode   Real Stripe test-mode API drill using operator-owned
 *                      environment credentials (STRIPE_SECRET_KEY=sk_test_*,
 *                      STRIPE_WEBHOOK_SECRET=whsec_*, STRIPE_ACCOUNT_ID=acct_*).
 *                      Refuses live keys (`sk_live_*`) outright via
 *                      evaluateStripeDrillEnv().
 *
 * Usage:
 *   node scripts/ci/stripe_live_drill.mjs --simulate [--report <file>]
 *   node scripts/ci/stripe_live_drill.mjs --live-test-mode [--report <file>]
 */

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

import { evaluateStripeDrillEnv } from './stripe_drill_preflight.mjs';
import {
  StripeLiveRail,
  computeSignature,
} from '../../cli/src/adapters/stripe/index.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');
const require = createRequire(import.meta.url);
const { Commerce } = require(path.join(repoRoot, 'bindings', 'node'));

function signWebhook(eventObj, secret, timestamp = Math.floor(Date.now() / 1000)) {
  const rawBody = JSON.stringify(eventObj);
  const sig = computeSignature(rawBody, timestamp, secret);
  return { rawBody, signatureHeader: `t=${timestamp},v1=${sig}` };
}

function createSimulatedStripeFetch() {
  let seq = 1;
  const intents = new Map();

  return async function simulatedFetch(url, options = {}) {
    const parsed = new URL(url);
    const params = new URLSearchParams(options.body || '');
    const reply = (payload, status = 200) => ({
      ok: status >= 200 && status < 300,
      status,
      headers: new Map([['request-id', `req_sim_${seq++}`]]),
      async json() {
        return payload;
      },
    });

    if (options.method === 'POST' && parsed.pathname === '/v1/payment_intents') {
      const id = `pi_sim_${seq++}`;
      const amount = Number(params.get('amount'));
      const currency = params.get('currency') || 'usd';
      const captureMethod = params.get('capture_method') || 'automatic';
      const confirm = params.get('confirm') === 'true';
      const status = confirm
        ? captureMethod === 'manual'
          ? 'requires_capture'
          : 'succeeded'
        : 'requires_payment_method';
      const intent = {
        id,
        object: 'payment_intent',
        amount,
        amount_received: status === 'succeeded' ? amount : 0,
        currency,
        status,
        created: Math.floor(Date.now() / 1000),
        latest_charge:
          status === 'succeeded'
            ? {
                id: `ch_sim_${seq++}`,
                object: 'charge',
                amount,
                currency,
                balance_transaction: {
                  id: `txn_sim_${seq++}`,
                  amount,
                  fee: 320,
                  net: amount - 320,
                  currency,
                },
              }
            : null,
      };
      intents.set(id, intent);
      return reply(intent);
    }

    const captureMatch = parsed.pathname.match(/^\/v1\/payment_intents\/([^/]+)\/capture$/);
    if (options.method === 'POST' && captureMatch) {
      const id = decodeURIComponent(captureMatch[1]);
      const intent = intents.get(id);
      if (!intent) return reply({ error: { message: 'PaymentIntent not found' } }, 404);
      const captured = params.get('amount_to_capture')
        ? Number(params.get('amount_to_capture'))
        : intent.amount;
      intent.status = 'succeeded';
      intent.amount_received = captured;
      intent.latest_charge = {
        id: `ch_sim_${seq++}`,
        object: 'charge',
        amount: captured,
        currency: intent.currency,
        balance_transaction: {
          id: `txn_sim_${seq++}`,
          amount: captured,
          fee: 290,
          net: captured - 290,
          currency: intent.currency,
        },
      };
      return reply(intent);
    }

    if (options.method === 'POST' && parsed.pathname === '/v1/refunds') {
      const id = `re_sim_${seq++}`;
      const piId = params.get('payment_intent');
      const intent = intents.get(piId);
      const amount = params.get('amount') ? Number(params.get('amount')) : intent.amount;
      return reply({
        id,
        object: 'refund',
        payment_intent: piId,
        amount,
        currency: intent?.currency || 'usd',
        status: 'succeeded',
        reason: params.get('reason') || 'requested_by_customer',
        created: Math.floor(Date.now() / 1000),
      });
    }

    const disputeMatch = parsed.pathname.match(/^\/v1\/disputes\/([^/]+)$/);
    if (options.method === 'POST' && disputeMatch) {
      const id = decodeURIComponent(disputeMatch[1]);
      return reply({
        id,
        object: 'dispute',
        amount: 2500,
        currency: 'usd',
        status: 'under_review',
        reason: 'fraudulent',
        evidence_details: { due_by: Math.floor(Date.now() / 1000) + 86400 * 7 },
      });
    }

    return reply({ error: { message: `Unhandled simulated route: ${options.method} ${parsed.pathname}` } }, 404);
  };
}

/**
 * Execute the full charge -> capture -> refund -> dispute -> payout -> GL reconciliation drill.
 */
export async function runStripeDrill({
  mode = 'simulated',
  env = process.env,
  fetchImpl = null,
} = {}) {
  if (!['simulated', 'live-test-mode'].includes(mode)) {
    throw new Error(`Invalid drill mode "${mode}"; expected "simulated" or "live-test-mode"`);
  }

  let config;
  if (mode === 'live-test-mode') {
    const preflight = evaluateStripeDrillEnv(env);
    if (!preflight.ok) {
      const details = [
        ...preflight.missing.map((k) => `missing ${k}`),
        ...preflight.refused,
      ].join('; ');
      throw new Error(`Stripe live test-mode preflight blocked: ${details}`);
    }
    config = {
      apiKey: env.STRIPE_SECRET_KEY.trim(),
      webhookSecret: env.STRIPE_WEBHOOK_SECRET.trim(),
      stripeAccountId: env.STRIPE_ACCOUNT_ID.trim(),
      ...(fetchImpl ? { fetchImpl } : {}),
    };
  } else {
    config = {
      apiKey: 'sk_test_simulated_drill',
      webhookSecret: 'whsec_simulated_drill_secret',
      stripeAccountId: 'acct_simulated_drill',
      fetchImpl: fetchImpl || createSimulatedStripeFetch(),
    };
  }

  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-stripe-drill-'));
  const dbPath = path.join(workDir, 'drill-store.db');
  const inboxPath = path.join(workDir, 'drill-stripe-inbox.db');
  const today = new Date().toISOString().slice(0, 10);
  const runId = `drill-${Date.now()}-${crypto.randomBytes(4).toString('hex')}`;

  const commerce = new Commerce(dbPath);
  const rail = new StripeLiveRail({
    commerce,
    config,
    store: inboxPath,
    autoReconcileGl: true,
    actor: `operator:stripe-drill:${mode}`,
  });

  const steps = [];
  try {
    // 1. Authorize + idempotent replay check
    const auth = await rail.createCharge({
      amount: '50.00',
      currency: 'USD',
      captureMethod: 'manual',
      confirm: true,
      paymentMethod: 'pm_card_visa',
      description: `StateSet Stripe drill ${runId}`,
      idempotencyKey: `${runId}:auth`,
      entryDate: today,
    });
    const authReplay = await rail.createCharge({
      amount: '50.00',
      currency: 'USD',
      captureMethod: 'manual',
      confirm: true,
      paymentMethod: 'pm_card_visa',
      description: `StateSet Stripe drill ${runId}`,
      idempotencyKey: `${runId}:auth`,
      entryDate: today,
    });
    assert.equal(authReplay.replayed, true, 'Identical retry must replay durably');
    steps.push({
      step: 'authorize_and_idempotent_replay',
      ok: true,
      paymentIntentId: auth.paymentIntent.id,
      statesetPaymentId: auth.payment.id,
    });

    // 2. Capture + GL posting
    const cap = await rail.captureCharge({
      paymentIntentId: auth.paymentIntent.id,
      idempotencyKey: `${runId}:capture`,
      entryDate: today,
    });
    assert.equal(cap.payment.status, 'completed');
    assert.ok(cap.glEntry?.id);
    steps.push({
      step: 'capture_and_gl_post',
      ok: true,
      paymentIntentId: cap.paymentIntent.id,
      glEntryId: cap.glEntry.id,
    });

    // 3. Partial refund + GL contra-revenue
    const ref = await rail.refundCharge({
      paymentIntentId: auth.paymentIntent.id,
      amount: '15.00',
      reason: 'requested_by_customer',
      idempotencyKey: `${runId}:refund`,
      entryDate: today,
    });
    assert.equal(ref.refund.status, 'completed');
    assert.equal(ref.payment.amountRefundedExact, '15.00');
    steps.push({
      step: 'partial_refund_and_gl_post',
      ok: true,
      stripeRefundId: ref.stripeRefund.id,
      statesetRefundId: ref.refund.id,
      glEntryId: ref.glEntry?.id || null,
    });

    // 4. Signed webhook dispute + reinstatement + payout verification (in simulated mode)
    if (mode === 'simulated') {
      const nowSec = Math.floor(Date.now() / 1000);
      const disputeId = `dp_${runId}`;
      const signedEvents = [
        {
          id: `evt_${runId}_disp_created`,
          type: 'charge.dispute.created',
          created: nowSec,
          data: {
            object: {
              id: disputeId,
              payment_intent: auth.paymentIntent.id,
              amount: 2500,
              currency: 'usd',
              status: 'needs_response',
              reason: 'fraudulent',
            },
          },
        },
        {
          id: `evt_${runId}_disp_withdrawn`,
          type: 'charge.dispute.funds_withdrawn',
          created: nowSec,
          data: {
            object: {
              id: disputeId,
              payment_intent: auth.paymentIntent.id,
              amount: 2500,
              currency: 'usd',
              status: 'needs_response',
              balance_transactions: [{ id: 'txn_sim_dw', amount: -2500, fee: 1500 }],
            },
          },
        },
        {
          id: `evt_${runId}_disp_reinstated`,
          type: 'charge.dispute.funds_reinstated',
          created: nowSec,
          data: {
            object: {
              id: disputeId,
              payment_intent: auth.paymentIntent.id,
              amount: 2500,
              currency: 'usd',
              status: 'won',
              balance_transactions: [{ id: 'txn_sim_dr', amount: 2500, fee: -1500 }],
            },
          },
        },
        {
          id: `evt_${runId}_disp_closed`,
          type: 'charge.dispute.closed',
          created: nowSec,
          data: {
            object: {
              id: disputeId,
              payment_intent: auth.paymentIntent.id,
              amount: 2500,
              currency: 'usd',
              status: 'won',
            },
          },
        },
        {
          id: `evt_${runId}_payout`,
          type: 'payout.paid',
          created: nowSec,
          data: {
            object: {
              id: `po_${runId}`,
              amount: 3210, // $50.00 - $2.90 fee - $15.00 refund
              currency: 'usd',
              arrival_date: nowSec,
            },
          },
        },
      ];

      for (const evt of signedEvents) {
        const signed = signWebhook(evt, config.webhookSecret, nowSec);
        const res = await rail.processWebhook(signed.rawBody, signed.signatureHeader);
        assert.equal(res.duplicate, false);
        // Prove duplicate replay is safely ignored
        const replay = await rail.processWebhook(signed.rawBody, signed.signatureHeader);
        assert.equal(replay.duplicate, true);
      }

      const evidenceRes = await rail.submitDisputeEvidence({
        disputeId,
        evidence: { product_description: 'Signed delivery proof' },
        submit: true,
        idempotencyKey: `${runId}:evidence`,
      });
      assert.equal(evidenceRes.dispute.status, 'under_review');

      steps.push({
        step: 'dispute_and_payout_webhooks_with_dedup',
        ok: true,
        disputeId,
        eventsProcessed: signedEvents.length,
      });
    }

    // 5. Full General Ledger tie-out
    const reconciliation = await rail.reconcile({ asOfDate: today, currency: 'USD' });
    assert.equal(reconciliation.reconciled, true, 'Subledger must tie out to General Ledger');
    assert.equal(reconciliation.trialBalance.isBalanced, true, 'Trial balance must be balanced');
    steps.push({
      step: 'double_entry_gl_reconciliation',
      ok: reconciliation.reconciled,
      trialBalance: reconciliation.trialBalance,
      variances: reconciliation.variances,
    });

    const reportBody = {
      schemaVersion: 1,
      runId,
      mode,
      liveSettlementEvidence: mode === 'live-test-mode',
      generatedAt: new Date().toISOString(),
      ok: true,
      steps,
      reconciliation,
    };
    const reportSha256 = crypto
      .createHash('sha256')
      .update(JSON.stringify(reportBody), 'utf-8')
      .digest('hex');

    return { ...reportBody, reportSha256 };
  } finally {
    rail.close();
    await commerce.close?.();
    fs.rmSync(workDir, { recursive: true, force: true });
  }
}

async function main() {
  const { values } = parseArgs({
    options: {
      simulate: { type: 'boolean', default: false },
      'live-test-mode': { type: 'boolean', default: false },
      report: { type: 'string' },
      help: { type: 'boolean', short: 'h', default: false },
    },
    strict: true,
  });

  if (values.help || (!values.simulate && !values['live-test-mode'])) {
    console.log(
      'Usage: node scripts/ci/stripe_live_drill.mjs (--simulate | --live-test-mode) [--report <file>]',
    );
    return values.help ? 0 : 2;
  }
  if (values.simulate && values['live-test-mode']) {
    console.error('Pass exactly one of --simulate or --live-test-mode');
    return 2;
  }

  const mode = values['live-test-mode'] ? 'live-test-mode' : 'simulated';
  const report = await runStripeDrill({ mode });

  if (values.report) {
    const outPath = path.resolve(values.report);
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`, 'utf-8');
  }

  console.log(JSON.stringify(report, null, 2));
  return report.ok ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main()
    .then((code) => process.exit(code))
    .catch((err) => {
      console.error(`stripe_live_drill failed: ${err.message}`);
      process.exit(1);
    });
}
