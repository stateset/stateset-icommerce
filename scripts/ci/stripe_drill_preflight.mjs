#!/usr/bin/env node
/**
 * Preflight for live Stripe TEST-MODE drills (release-gate Step 5).
 *
 * This script makes no network calls and moves no money. It only decides
 * whether an operator may proceed to the drill procedure in
 * docs/src/kernel-release-gates.md. It fails closed:
 *
 *   - every required variable must be present in the ENVIRONMENT
 *     (operator-owned shell or file; never agent tool arguments),
 *   - the secret key must be a test-mode key (`sk_test_`); live keys are
 *     refused outright, because drills must never touch real funds,
 *   - values are never printed, logged, or echoed back.
 *
 * Exit 0: proceed with the manual drill procedure (charge, refund,
 * dispute, then double-entry reconciliation evidence). Exit 1: blocked;
 * the output names exactly what the operator must supply. A green
 * preflight is not settlement evidence and supports no production claim.
 */
import { pathToFileURL } from 'node:url';

export const REQUIRED_ENV = ['STRIPE_SECRET_KEY', 'STRIPE_WEBHOOK_SECRET', 'STRIPE_ACCOUNT_ID'];

/** Pure check over an env-like object. Returns { ok, missing, refused }. */
export function evaluateStripeDrillEnv(env) {
  const missing = REQUIRED_ENV.filter((name) => !env[name] || String(env[name]).trim() === '');
  const refused = [];
  const secret = String(env.STRIPE_SECRET_KEY ?? '');
  if (secret && !secret.startsWith('sk_test_')) {
    refused.push('STRIPE_SECRET_KEY is not a test-mode key (must start with sk_test_); live keys are refused for drills');
  }
  const account = String(env.STRIPE_ACCOUNT_ID ?? '');
  if (account && !account.startsWith('acct_')) {
    refused.push('STRIPE_ACCOUNT_ID does not look like an account id (must start with acct_)');
  }
  return { ok: missing.length === 0 && refused.length === 0, missing, refused };
}

function main() {
  const result = evaluateStripeDrillEnv(process.env);
  if (result.ok) {
    console.log('stripe drill preflight: READY (test-mode credentials present; no network call made)');
    console.log('next: run the drill procedure in docs/src/kernel-release-gates.md (charge, refund, dispute, reconcile)');
    return 0;
  }
  console.error('stripe drill preflight: BLOCKED');
  for (const name of result.missing) console.error(`- missing operator env: ${name}`);
  for (const reason of result.refused) console.error(`- refused: ${reason}`);
  console.error('supply credentials via operator-owned environment only; never via agent tool arguments');
  return 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exit(main());
}
