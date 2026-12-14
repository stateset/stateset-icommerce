import assert from 'node:assert/strict';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, test } from 'node:test';
import { Commerce } from '@stateset/embedded';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { loadKernelConfig } from '../../src/kernel-config.js';
import {
  auditProofApprovals,
  createFileProofStore,
  createProofApprover,
  paymentRefundFacts,
  PROOF_APPROVAL_PREFIX,
  proofDigest,
  proofIsFor,
} from '../../src/kernel-proof-approver.js';

const COMMAND_TYPE = 'payments.create_refund';

// ── the approver's own rules, against a scripted engine ──────────────────────

const goalFor = (subject, extra = {}) => ({
  predicate: 'may_refund',
  negated: false,
  terms: [{ EntityRef: subject }],
  ...extra,
});

const bundleFor = (subject, extra = {}) => ({
  as_of: '2026-06-01T12:00:00Z',
  proof: { goal: goalFor(subject), steps: [] },
  rules: [],
  ...extra,
});

function approvedDecision(overrides = {}) {
  return {
    decision: 'approved',
    decision_id: 'dec_1',
    engine_version: 'scripted',
    evaluated_at: '2026-06-01T12:00:00Z',
    shadow: false,
    plain_explanation: 'Approved: PAY-1 is within the automatic refund limit.',
    routing: { band: 'act', reason: 'reported confidence meets the act threshold' },
    proof: { cited_rules: ['refund_within_auto_limit'], request_policy_hash: null },
    verifiable_bundle: bundleFor('PAY-1'),
    ...overrides,
  };
}

function refundCommand(overrides = {}) {
  return {
    command_id: 'cmd-1',
    command_type: COMMAND_TYPE,
    idempotency_key: 'key-1',
    principal: { id: 'agent:refund', kind: 'agent', tenant_id: 'tenant:test' },
    store_id: 'store:test',
    mode: 'apply',
    payload: { payment_id: 'PAY-1', amount: '10.00', reason: 'damaged' },
    ...overrides,
  };
}

function scripted(t, { decide, registration = {}, ...options } = {}) {
  const directory = mkdtempSync(join(tmpdir(), 'proof-approver-'));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const proofs = join(directory, 'proofs');
  const events = [];
  const calls = [];
  const approval = createProofApprover({
    engine: {
      decide: async (request, decideOptions) => {
        calls.push({ request, options: decideOptions });
        return decide(request, decideOptions);
      },
    },
    policyRequest: (policy, subject, facts, judgmentState) => ({
      authorization_goal: { name: policy.goal, args: [subject] },
      facts,
      ...(judgmentState === undefined ? {} : { judgment_state: judgmentState }),
    }),
    verifyProof: () => ({ verified: true }),
    proofStore: createFileProofStore(proofs),
    onDecision: (event) => events.push(event),
    now: () => new Date('2026-06-01T12:00:00.000Z'),
    policies: {
      [COMMAND_TYPE]: {
        policy: { goal: 'may_refund', rules: [] },
        subject: (command) => command.payload.payment_id,
        facts: async () => [],
        ...registration,
      },
    },
    ...options,
  });
  return {
    approval,
    events,
    calls,
    proofs,
    store: { ...createFileProofStore(proofs), directory: proofs },
  };
}

describe('proof approver', () => {
  test('an approval binds the command it was issued for and names its proof', async (t) => {
    const decision = approvedDecision();
    const { approval, events, store } = scripted(t, { decide: () => decision });

    const evidence = await approval(refundCommand());
    const approvalId = `${PROOF_APPROVAL_PREFIX}${proofDigest(decision.verifiable_bundle)}`;
    assert.deepEqual(evidence, {
      approval_id: approvalId,
      approved_by: 'nsr-decision-engine',
      scope: COMMAND_TYPE,
      tenant_id: 'tenant:test',
      store_id: 'store:test',
      idempotency_key: 'key-1',
      approved_at: '2026-06-01T12:00:00.000Z',
      expires_at: '2026-06-01T12:05:00.000Z',
    });
    assert.match(approvalId, /^nsr-proof:sha256:[0-9a-f]{64}$/);

    const record = store.get(approvalId);
    assert.deepEqual(record.bundle, decision.verifiable_bundle);
    assert.deepEqual(record.command, {
      command_id: 'cmd-1',
      command_type: COMMAND_TYPE,
      idempotency_key: 'key-1',
      tenant_id: 'tenant:test',
      store_id: 'store:test',
    });
    assert.equal(record.subject, 'PAY-1');
    assert.equal(record.decision.decision_id, 'dec_1');

    assert.equal(events.length, 1);
    assert.equal(events[0].outcome, 'approved');
    assert.equal(events[0].command_id, 'cmd-1');
    assert.deepEqual(events[0].approval, evidence);
  });

  const declines = [
    ['a refusal', { decide: () => approvedDecision({ decision: 'refused' }) }, 'declined'],
    ['a denial', { decide: () => approvedDecision({ decision: 'denied' }) }, 'declined'],
    ['no decision at all', { decide: () => null }, 'declined'],
    ['a shadow decision', { decide: () => approvedDecision({ shadow: true }) }, 'needs_review'],
    [
      'a decision that does not say it is live',
      { decide: () => approvedDecision({ shadow: undefined }) },
      'needs_review',
    ],
    [
      'an approval routed to confirm',
      { decide: () => approvedDecision({ routing: { band: 'confirm', reason: 'below act' } }) },
      'needs_review',
    ],
    [
      'an approval routed to escalate',
      { decide: () => approvedDecision({ routing: { band: 'escalate' } }) },
      'needs_review',
    ],
    [
      'an approval with no routing',
      { decide: () => approvedDecision({ routing: undefined }) },
      'needs_review',
    ],
    [
      'an approval with no proof',
      { decide: () => approvedDecision({ verifiable_bundle: undefined }) },
      'unverified',
    ],
    [
      'a proof that does not verify',
      {
        decide: () => approvedDecision(),
        verifyProof: () => ({ verified: false, reason: 'step 2 does not follow' }),
      },
      'unverified',
    ],
    [
      'a proof about a different payment',
      { decide: () => approvedDecision({ verifiable_bundle: bundleFor('PAY-2') }) },
      'unverified',
    ],
    [
      'a proof of a different goal',
      {
        decide: () =>
          approvedDecision({
            verifiable_bundle: {
              ...bundleFor('PAY-1'),
              proof: { goal: goalFor('PAY-1', { predicate: 'may_view' }), steps: [] },
            },
          }),
      },
      'unverified',
    ],
    [
      'a proof that the refund is not allowed',
      {
        decide: () =>
          approvedDecision({
            verifiable_bundle: {
              ...bundleFor('PAY-1'),
              proof: { goal: goalFor('PAY-1', { negated: true }), steps: [] },
            },
          }),
      },
      'unverified',
    ],
    [
      'a typed goal the verifier did not confirm',
      {
        decide: () =>
          approvedDecision({
            verifiable_bundle: bundleFor('PAY-1', {
              goal_binding: { version: 1, registry: 'r', args: ['PAY-1'] },
            }),
          }),
      },
      'unverified',
    ],
    [
      'an engine failure',
      {
        decide: () => {
          throw new Error('engine unavailable');
        },
      },
      'error',
    ],
    [
      'a command with no subject',
      { decide: () => approvedDecision(), registration: { subject: () => '' } },
      'error',
    ],
    [
      'facts that could not be gathered',
      {
        decide: () => approvedDecision(),
        registration: {
          facts: async () => {
            throw new Error('store unreachable');
          },
        },
      },
      'error',
    ],
    [
      'facts in the wrong shape',
      { decide: () => approvedDecision(), registration: { facts: async () => ({}) } },
      'error',
    ],
    [
      'a proof that could not be kept',
      {
        decide: () => approvedDecision(),
        proofStore: {
          put() {
            throw new Error('disk full');
          },
        },
      },
      'error',
    ],
  ];
  for (const [name, options, outcome] of declines) {
    test(`${name} yields no approval`, async (t) => {
      const { approval, events, proofs } = scripted(t, options);
      assert.equal(await approval(refundCommand()), null);
      assert.equal(events.length, 1);
      assert.equal(events[0].outcome, outcome, JSON.stringify(events[0]));
      assert.equal(typeof events[0].reason, 'string');
      assert.equal(events[0].approval, undefined);
      assert.deepEqual(readdirSync(proofs), []);
    });
  }

  test('a command no policy covers is left to the kernel', async (t) => {
    const { approval, events, calls } = scripted(t, { decide: () => approvedDecision() });
    for (const commandType of ['orders.create', 'constructor', '__proto__', undefined]) {
      assert.equal(await approval(refundCommand({ command_type: commandType })), null);
    }
    assert.equal(await approval(null), null);
    assert.deepEqual(calls, []);
    assert.deepEqual(events, []);
  });

  test('host thresholds and answers reach the engine', async (t) => {
    const { approval, calls } = scripted(t, {
      decide: () => approvedDecision(),
      registration: {
        routingThresholds: { act: 0.7, confirm: 0.5 },
        facts: async (command) => [
          { predicate: { name: 'refund_requested', args: [command.payload.payment_id, 1000] } },
        ],
        judgments: async (command) => ({
          state: { customer_message: command.payload.reason },
          answers: { damage_plausible: 0.9 },
        }),
      },
    });
    assert.notEqual(await approval(refundCommand()), null);
    assert.deepEqual(calls, [
      {
        request: {
          authorization_goal: { name: 'may_refund', args: ['PAY-1'] },
          facts: [{ predicate: { name: 'refund_requested', args: ['PAY-1', 1000] } }],
          judgment_state: { customer_message: 'damaged' },
          routing_thresholds: { act: 0.7, confirm: 0.5 },
        },
        options: { answers: { damage_plausible: 0.9 } },
      },
    ]);
  });

  test('an observer that throws does not change the outcome', async (t) => {
    const { approval } = scripted(t, {
      decide: () => approvedDecision(),
      onDecision: () => {
        throw new Error('logging is down');
      },
    });
    assert.notEqual(await approval(refundCommand()), null);
  });

  test('a misconfigured approver is refused when it is built', () => {
    const valid = {
      engine: { decide: async () => null },
      policyRequest: () => ({}),
      verifyProof: () => ({ verified: true }),
      proofStore: { put() {} },
      policies: {
        [COMMAND_TYPE]: { policy: { goal: 'may_refund' }, subject: () => 'x', facts: () => [] },
      },
    };
    assert.doesNotThrow(() => createProofApprover(valid));
    for (const broken of [
      { engine: {} },
      { policyRequest: null },
      { verifyProof: null },
      { proofStore: {} },
      { ttlSeconds: 0 },
      { policies: null },
      { policies: { [COMMAND_TYPE]: { policy: {}, subject: () => 'x', facts: () => [] } } },
      { policies: { [COMMAND_TYPE]: { policy: { goal: 'g' }, facts: () => [] } } },
      { policies: { [COMMAND_TYPE]: { policy: { goal: 'g' }, subject: () => 'x' } } },
    ]) {
      assert.throws(() => createProofApprover({ ...valid, ...broken }), TypeError);
    }
  });

  test('a proof is only for the goal and subject it proves', () => {
    assert.equal(proofIsFor(bundleFor('PAY-1'), 'may_refund', 'PAY-1'), true);
    assert.equal(proofIsFor(bundleFor('PAY-1'), 'may_refund', 'PAY-2'), false);
    assert.equal(proofIsFor(bundleFor('PAY-1'), 'may_cancel', 'PAY-1'), false);
    assert.equal(
      proofIsFor({ proof: { goal: goalFor('PAY-1', { terms: [] }) } }, 'may_refund', 'PAY-1'),
      false,
    );
    assert.equal(
      proofIsFor(
        { proof: { goal: goalFor('PAY-1', { terms: [{ Variable: '?p' }] }) } },
        'may_refund',
        'PAY-1',
      ),
      false,
    );
    assert.equal(proofIsFor({}, 'may_refund', 'PAY-1'), false);
    assert.equal(proofIsFor(null, 'may_refund', 'PAY-1'), false);
  });

  test('the proof store takes only proof ids', (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'proof-store-'));
    t.after(() => rmSync(directory, { recursive: true, force: true }));
    const store = createFileProofStore(join(directory, 'proofs'));
    const approvalId = `${PROOF_APPROVAL_PREFIX}${proofDigest(bundleFor('PAY-1'))}`;

    assert.equal(store.get(approvalId), null);
    store.put({ approval_id: approvalId, bundle: bundleFor('PAY-1') });
    assert.deepEqual(store.get(approvalId).bundle, bundleFor('PAY-1'));
    assert.deepEqual(readdirSync(join(directory, 'proofs')), [`${approvalId.slice(-64)}.json`]);

    for (const hostile of ['../../etc/passwd', `${approvalId}/../x`, 'nsr-proof:sha256:zz', '']) {
      assert.equal(store.get(hostile), null);
      assert.throws(
        () => store.put({ approval_id: hostile, bundle: {} }),
        /not a proof approval id/,
      );
    }
  });

  test('one proof backs one command', async (t) => {
    // An engine that answers every request with the very same proof.
    const { approval, events, store } = scripted(t, { decide: () => approvedDecision() });

    const first = await approval(refundCommand());
    assert.notEqual(first, null);
    assert.equal(
      await approval(refundCommand({ command_id: 'cmd-2', idempotency_key: 'key-2' })),
      null,
    );
    assert.equal(events[1].outcome, 'error');
    assert.match(events[1].reason, /already on record for another command/);
    // The first command's record is untouched, and asking again for it is fine.
    assert.equal(store.get(first.approval_id).command.command_id, 'cmd-1');
    assert.deepEqual(await approval(refundCommand()), first);
    assert.equal(readdirSync(join(store.directory)).length, 1);
  });

  test('an audit finds a proof that was lost, swapped, reassigned or broken', async (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'proof-audit-'));
    t.after(() => rmSync(directory, { recursive: true, force: true }));
    const proofs = join(directory, 'proofs');
    const store = createFileProofStore(proofs);
    const issue = (subject, commandId, recordedSubject = subject) => {
      const bundle = bundleFor(subject);
      const approvalId = `${PROOF_APPROVAL_PREFIX}${proofDigest(bundle)}`;
      store.put({
        approval_id: approvalId,
        goal: 'may_refund',
        subject: recordedSubject,
        command: { command_id: commandId, idempotency_key: `key-${commandId}` },
        bundle,
      });
      return approvalId;
    };
    const receipt = (
      commandId,
      approvalId,
      { status = 'succeeded', idempotencyKey = `key-${commandId}` } = {},
    ) => ({
      receipt: {
        status,
        command_id: commandId,
        idempotency_key: idempotencyKey,
        economic_context: { approval_id: approvalId },
      },
    });

    const sound = issue('PAY-1', 'cmd-1');
    const swapped = issue('PAY-2', 'cmd-2');
    const reassigned = issue('PAY-3', 'cmd-3');
    const rekeyed = issue('PAY-5', 'cmd-5');
    const broken = issue('PAY-4', 'cmd-4');
    // Filed as a proof about PAY-7; it proves something about PAY-8.
    const mislabelled = issue('PAY-8', 'cmd-10', 'PAY-7');
    const lost = `${PROOF_APPROVAL_PREFIX}sha256:${'0'.repeat(64)}`;
    // The record for cmd-2 now holds some other proof.
    writeFileSync(
      join(proofs, `${swapped.slice(-64)}.json`),
      JSON.stringify({ ...store.get(swapped), bundle: bundleFor('PAY-9') }),
    );

    const report = await auditProofApprovals({
      auditBundle: {
        entries: [
          receipt('cmd-1', sound),
          receipt('cmd-2', swapped),
          // The same retry key on another command, and the same command under another key.
          receipt('cmd-other', reassigned, { idempotencyKey: 'key-cmd-3' }),
          receipt('cmd-5', rekeyed, { idempotencyKey: 'key-other' }),
          receipt('cmd-4', broken),
          receipt('cmd-10', mislabelled),
          receipt('cmd-9', lost),
          // Not this module's to check: a person's approval, no approval, a rejection.
          receipt('cmd-6', 'approval:operator-7'),
          receipt('cmd-7', null),
          receipt('cmd-8', sound, { status: 'rejected' }),
        ],
      },
      proofStore: store,
      verifyProof: (bundle) =>
        bundle.proof.goal.terms[0].EntityRef === 'PAY-4'
          ? { verified: false, reason: 'step 1 does not follow' }
          : { verified: true },
    });

    assert.equal(report.checked, 7);
    assert.equal(report.verified, 1);
    assert.deepEqual(
      report.failures.map(({ command_id: commandId, reason }) => [commandId, reason]),
      [
        ['cmd-2', 'the proof on record is not the one that was approved'],
        ['cmd-other', 'the proof was issued for a different command'],
        ['cmd-5', 'the proof was issued for a different command'],
        ['cmd-4', 'the proof did not verify: step 1 does not follow'],
        ['cmd-10', 'the proof is not for may_refund(PAY-7)'],
        ['cmd-9', 'no proof is on record for this approval'],
      ],
    );
  });
});

// ── end to end: the real engine approving a real governed refund ─────────────

/**
 * The NSR engine is a separate install. Point STATESET_NSR_EMBEDDED at it (a
 * package name or a path) to run these; without it they are skipped.
 */
function loadNsr() {
  const require = createRequire(import.meta.url);
  for (const candidate of [process.env.STATESET_NSR_EMBEDDED, '@stateset/nsr-embedded']) {
    if (!candidate) continue;
    try {
      return require(candidate);
    } catch (error) {
      if (candidate === process.env.STATESET_NSR_EMBEDDED) throw error;
    }
  }
  return null;
}

const nsr = loadNsr();
const withEngine = nsr ? {} : { skip: 'the NSR decision engine is not installed' };

/** The shipped example: refunds up to $50.00 against a captured payment that can cover them. */
const refundPolicy = JSON.parse(
  readFileSync(new URL('../../../kernel/examples/nsr-refund-policy.json', import.meta.url), 'utf8'),
);

const PRINCIPAL = {
  id: 'agent:refund',
  kind: 'agent',
  tenantId: 'tenant:test',
  delegatedBy: 'operator:test',
  capabilities: [COMMAND_TYPE],
};

const KERNEL_POLICY = {
  version: 'refund-v1',
  trusted_authority_keys: {},
  commands: {
    [COMMAND_TYPE]: {
      required_capabilities: [COMMAND_TYPE],
      requires_approval: true,
      requires_tenant: true,
      requires_store: true,
      requires_agent_delegation: true,
      allowed_tenant_ids: ['tenant:test'],
      allowed_store_ids: ['store:test'],
      requires_signed_authority: false,
    },
  },
};

async function governedStore(t, { routingThresholds } = {}) {
  const directory = mkdtempSync(join(tmpdir(), 'proof-approved-refund-'));
  const dbPath = join(directory, 'store.db');
  const commerce = new Commerce(dbPath);
  const payment = await commerce.payments.createExact({
    amount: '80.00',
    currency: 'USD',
    paymentMethod: 'credit_card',
  });
  await commerce.payments.markCompleted(payment.id);

  const events = [];
  const proofStore = createFileProofStore(join(directory, 'proofs'));
  const approval = createProofApprover({
    engine: new nsr.DecisionEngine(),
    policyRequest: nsr.policyRequest,
    verifyProof: nsr.verifyProof,
    proofStore,
    onDecision: (event) => events.push(event),
    policies: {
      [COMMAND_TYPE]: {
        policy: refundPolicy,
        routingThresholds,
        subject: (command) => command.payload.payment_id,
        // What the store knows about the payment, plus the amount under review.
        facts: paymentRefundFacts(commerce),
      },
    },
  });
  const toolkit = createEmbeddedAgentToolkit({
    commerce,
    dbPath,
    policyStorePath: join(directory, 'policy'),
    allowApply: true,
    capabilities: ['*'],
    kernel: {
      strict: true,
      storeId: 'store:test',
      principal: PRINCIPAL,
      policy: KERNEL_POLICY,
      approval,
    },
  });
  t.after(async () => {
    await toolkit.server.close();
    await commerce.close();
    rmSync(directory, { recursive: true, force: true });
  });
  const refund = (amount, idempotencyKey) =>
    toolkit.executeTool(
      'create_refund',
      { paymentId: payment.id, amount, reason: 'arrived damaged' },
      { idempotencyKey },
    );
  return { commerce, payment, events, proofStore, refund };
}

// The store's bar for refunding on a proof alone. The engine's own is 0.9.
const ACT_ON_PROVEN_REFUNDS = { act: 0.8, confirm: 0.5 };

describe('proof-approved refunds', withEngine, () => {
  test('a refund the policy proves goes through, and its receipt names a proof that still verifies', async (t) => {
    const store = await governedStore(t, { routingThresholds: ACT_ON_PROVEN_REFUNDS });

    const result = await store.refund('10.00', 'refund-proven');
    assert.equal(result.success, true, JSON.stringify(result.failure ?? result.error));
    const { receipt } = result.result;
    assert.equal(receipt.status, 'succeeded');
    assert.equal(receipt.result.amount, '10.00');

    // The sealed receipt names the proof by digest.
    const approvalId = receipt.economic_context.approval_id;
    assert.match(approvalId, /^nsr-proof:sha256:[0-9a-f]{64}$/);
    const record = store.proofStore.get(approvalId);
    assert.equal(`${PROOF_APPROVAL_PREFIX}${proofDigest(record.bundle)}`, approvalId);
    assert.equal(record.command.command_id, receipt.command_id);
    assert.equal(record.subject, store.payment.id);
    assert.deepEqual(nsr.verifyProof(record.bundle), { verified: true });
    assert.ok(record.decision.cited_rules.includes('refund_within_auto_limit'));

    assert.equal(store.events.length, 1);
    assert.equal(store.events[0].outcome, 'approved');

    // And the whole chain can be re-checked from the outside.
    assert.equal(JSON.parse(await store.commerce.kernelAudit.verifyChain()).valid, true);
    const audit = await auditProofApprovals({
      auditBundle: JSON.parse(await store.commerce.kernelAudit.exportBundle()),
      proofStore: store.proofStore,
      verifyProof: nsr.verifyProof,
    });
    assert.deepEqual(audit, { checked: 1, verified: 1, failures: [] });
  });

  test('a refund the policy does not prove is rejected by the kernel, and says why', async (t) => {
    const store = await governedStore(t, { routingThresholds: ACT_ON_PROVEN_REFUNDS });

    // Over the automatic limit.
    const overLimit = await store.refund('60.00', 'refund-over-limit');
    assert.equal(overLimit.success, false);
    assert.equal(overLimit.failure.code, 'kernel.policy_denied');
    const rejected = overLimit.result.receipt;
    assert.equal(rejected.status, 'rejected');
    assert.deepEqual(rejected.policy.reason_codes, ['policy.approval_required']);
    assert.equal(rejected.economic_context.approval_id, null);

    assert.equal(store.events[0].outcome, 'declined');
    assert.equal(store.events[0].decision.decision, 'refused');
    assert.ok(store.events[0].decision.refusal.failed_constraints.length > 0);

    // More than the payment can cover.
    const overBalance = await store.refund('90.00', 'refund-over-balance');
    assert.equal(overBalance.success, false);
    assert.equal(store.events[1].outcome, 'declined');

    // Nothing moved, and the rejections are on the record.
    assert.equal((await store.commerce.payments.get(store.payment.id)).amountRefundedExact, '0');
    const chain = JSON.parse(await store.commerce.kernelAudit.exportBundle());
    assert.deepEqual(
      chain.entries.map(({ receipt }) => receipt.status),
      ['rejected', 'rejected'],
    );
    const audit = await auditProofApprovals({
      auditBundle: chain,
      proofStore: store.proofStore,
      verifyProof: nsr.verifyProof,
    });
    assert.deepEqual(audit, { checked: 0, verified: 0, failures: [] });
  });

  test('the policy counts refunds in flight and will not guess at an amount', async (t) => {
    const store = await governedStore(t, { routingThresholds: ACT_ON_PROVEN_REFUNDS });

    // $80 captured: two refunds of $40 exhaust it.
    assert.equal((await store.refund('40.00', 'refund-first')).success, true);
    assert.equal((await store.refund('40.00', 'refund-second')).success, true);
    const third = await store.refund('40.00', 'refund-third');
    assert.equal(third.success, false);
    // Refused by the policy, on the balance, before the store had to.
    assert.deepEqual(third.result.receipt.policy.reason_codes, ['policy.approval_required']);
    assert.equal(store.events[2].outcome, 'declined');
    assert.ok(store.events[2].decision.refusal.failed_constraints.length > 0);

    // An amount the facts cannot read exactly is not rounded into an approval.
    const subCent = await store.refund('0.999', 'refund-sub-cent');
    assert.equal(subCent.success, false);
    assert.equal(store.events[3].outcome, 'error');
    assert.match(store.events[3].reason, /not a currency amount/);

    assert.deepEqual(
      store.events.map(({ outcome }) => outcome),
      ['approved', 'approved', 'declined', 'error'],
    );
    const audit = await auditProofApprovals({
      auditBundle: JSON.parse(await store.commerce.kernelAudit.exportBundle()),
      proofStore: store.proofStore,
      verifyProof: nsr.verifyProof,
    });
    assert.deepEqual(audit, { checked: 2, verified: 2, failures: [] });
  });

  test("on the engine's own bar a proven refund still waits for a person", async (t) => {
    const store = await governedStore(t);

    const result = await store.refund('10.00', 'refund-default-bar');
    assert.equal(result.success, false);
    assert.deepEqual(result.result.receipt.policy.reason_codes, ['policy.approval_required']);

    const [event] = store.events;
    assert.equal(event.outcome, 'needs_review');
    assert.equal(event.decision.decision, 'approved');
    assert.notEqual(event.decision.routing.band, 'act');
  });

  test("an operator's approver file puts the engine in charge of refunds, with no code", async (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'configured-proof-approver-'));
    const write = (name, value) => {
      const path = join(directory, name);
      writeFileSync(path, JSON.stringify(value));
      return path;
    };
    write('refund-policy.json', refundPolicy);
    const kernel = loadKernelConfig({
      policyPath: write('kernel-policy.json', KERNEL_POLICY),
      principalPath: write('principal.json', PRINCIPAL),
      storeId: 'store:test',
      approverPath: write('approver.json', {
        engine: process.env.STATESET_NSR_EMBEDDED || '@stateset/nsr-embedded',
        proofs: './proofs',
        commands: {
          [COMMAND_TYPE]: {
            policy: './refund-policy.json',
            routing_thresholds: ACT_ON_PROVEN_REFUNDS,
          },
        },
      }),
      env: {},
    });
    const dbPath = join(directory, 'store.db');
    const commerce = new Commerce(dbPath);
    const payment = await commerce.payments.createExact({
      amount: '80.00',
      currency: 'USD',
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(payment.id);
    const toolkit = createEmbeddedAgentToolkit({
      commerce,
      dbPath,
      policyStorePath: join(directory, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      kernel,
    });
    t.after(async () => {
      await toolkit.server.close();
      await commerce.close();
      rmSync(directory, { recursive: true, force: true });
    });
    const refund = (amount, idempotencyKey) =>
      toolkit.executeTool(
        'create_refund',
        { paymentId: payment.id, amount, reason: 'arrived damaged' },
        { idempotencyKey },
      );

    const approved = await refund('10.00', 'configured-proven');
    assert.equal(approved.success, true, JSON.stringify(approved.failure ?? approved.error));
    const approvalId = approved.result.receipt.economic_context.approval_id;
    assert.equal(approved.result.approvalDecision.outcome, 'approved');
    assert.equal(approved.result.approvalDecision.approval_id, approvalId);

    const declined = await refund('60.00', 'configured-over-limit');
    assert.equal(declined.success, false);
    const why = declined.result.approvalDecision;
    assert.equal(why.outcome, 'declined');
    assert.equal(why.decision, 'refused');
    assert.ok(why.refusal.failed_constraints.length > 0, JSON.stringify(why));

    const proofStore = createFileProofStore(join(directory, 'proofs'));
    assert.deepEqual(nsr.verifyProof(proofStore.get(approvalId).bundle), { verified: true });
    const audit = await auditProofApprovals({
      auditBundle: JSON.parse(await commerce.kernelAudit.exportBundle()),
      proofStore,
      verifyProof: nsr.verifyProof,
    });
    assert.deepEqual(audit, { checked: 1, verified: 1, failures: [] });
  });
});

describe('proof-approved returns', withEngine, () => {
  const RETURN_COMMAND = 'returns.transition';

  async function returnsStore(t) {
    const directory = mkdtempSync(join(tmpdir(), 'proof-approved-returns-'));
    const write = (name, value) => {
      const path = join(directory, name);
      writeFileSync(path, JSON.stringify(value));
      return path;
    };
    write(
      'return-policy.json',
      JSON.parse(
        readFileSync(
          new URL('../../../kernel/examples/nsr-return-policy.json', import.meta.url),
          'utf8',
        ),
      ),
    );
    const kernel = loadKernelConfig({
      policyPath: write('kernel-policy.json', {
        ...KERNEL_POLICY,
        commands: {
          [RETURN_COMMAND]: {
            ...KERNEL_POLICY.commands[COMMAND_TYPE],
            required_capabilities: [RETURN_COMMAND],
          },
        },
      }),
      principalPath: write('principal.json', { ...PRINCIPAL, capabilities: [RETURN_COMMAND] }),
      storeId: 'store:test',
      approverPath: write('approver.json', {
        engine: process.env.STATESET_NSR_EMBEDDED || '@stateset/nsr-embedded',
        proofs: './proofs',
        commands: {
          [RETURN_COMMAND]: {
            policy: './return-policy.json',
            routing_thresholds: ACT_ON_PROVEN_REFUNDS,
          },
        },
      }),
      env: {},
    });
    const dbPath = join(directory, 'store.db');
    const commerce = new Commerce(dbPath);
    const customer = await commerce.customers.create({
      email: 'shopper@example.com',
      firstName: 'Sam',
      lastName: 'Shopper',
    });
    const requestReturn = async (unitPrice) => {
      const order = await commerce.orders.create({
        customerId: customer.id,
        items: [{ sku: 'MUG-1', name: 'Mug', quantity: 1, unitPrice }],
      });
      await commerce.orders.ship(order.id, 'TRACK-1');
      await commerce.orders.deliver(order.id);
      return commerce.returns.create({
        orderId: order.id,
        reason: 'damaged',
        items: [{ orderItemId: order.items[0].id, quantity: 1 }],
      });
    };
    const toolkit = createEmbeddedAgentToolkit({
      commerce,
      dbPath,
      policyStorePath: join(directory, 'policy'),
      allowApply: true,
      capabilities: ['*'],
      kernel,
    });
    t.after(async () => {
      await toolkit.server.close();
      await commerce.close();
      rmSync(directory, { recursive: true, force: true });
    });
    let key = 0;
    const run = (tool, returnId, params = {}) =>
      toolkit.executeTool(
        tool,
        { returnId, ...params },
        { idempotencyKey: `return-${(key += 1)}` },
      );
    return { commerce, requestReturn, run };
  }

  test('a return the policy covers is approved and received on proofs; the rest wait', async (t) => {
    const store = await returnsStore(t);
    const small = await store.requestReturn(22.5);

    const approved = await store.run('approve_return', small.id);
    assert.equal(approved.success, true, JSON.stringify(approved.result?.approvalDecision));
    assert.match(approved.result.receipt.economic_context.approval_id, /^nsr-proof:sha256:/);
    assert.equal((await store.commerce.returns.get(small.id)).status, 'approved');

    // Receiving needs the return in transit, as the store requires.
    const early = await store.run('mark_return_received', small.id);
    assert.equal(early.success, false);
    assert.equal(early.result.approvalDecision.outcome, 'declined');
    await store.commerce.returns.addTracking(small.id, 'RETURN-TRACK-1');
    const received = await store.run('mark_return_received', small.id);
    assert.equal(received.success, true, JSON.stringify(received.result?.approvalDecision));
    assert.equal((await store.commerce.returns.get(small.id)).status, 'received');

    // Over the cap: the agent cannot approve it.
    const large = await store.requestReturn(150);
    const overCap = await store.run('approve_return', large.id);
    assert.equal(overCap.success, false);
    assert.equal(overCap.result.approvalDecision.outcome, 'declined');
    assert.ok(overCap.result.approvalDecision.refusal.failed_constraints.length > 0);
    assert.equal((await store.commerce.returns.get(large.id)).status, 'requested');

    // No rule lets an agent reject a return.
    const rejected = await store.run('reject_return', large.id, { reason: 'outside policy' });
    assert.equal(rejected.success, false);
    assert.equal(rejected.result.approvalDecision.outcome, 'declined');
    assert.equal((await store.commerce.returns.get(large.id)).status, 'requested');
  });
});
