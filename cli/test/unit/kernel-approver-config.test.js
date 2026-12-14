import assert from 'node:assert/strict';
import {
  copyFileSync,
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { describe, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { loadKernelConfig } from '../../src/kernel-config.js';
import {
  minorUnits,
  paymentRefundFacts,
  PROOF_APPROVAL_PREFIX,
  returnTransitionFacts,
} from '../../src/kernel-proof-approver.js';
import { createKernelToolExecutor } from '../../src/kernel-tool-execution.js';

const COMMAND_TYPE = 'payments.create_refund';
const SCRIPTED_ENGINE = join(
  dirname(fileURLToPath(import.meta.url)),
  '..',
  'fixtures',
  'scripted-nsr-engine.cjs',
);

const kernelPolicy = (rule = {}) => ({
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
      ...rule,
    },
  },
});

const principal = {
  id: 'agent:refund',
  kind: 'agent',
  tenantId: 'tenant:test',
  delegatedBy: 'operator:test',
  capabilities: [COMMAND_TYPE],
};

const decisionPolicy = {
  goal: 'may_refund',
  action: 'issue_refund',
  rules: [
    {
      name: 'refund_within_balance',
      effect: 'permit',
      if: [
        { name: 'payment_captured', args: ['?p'] },
        { name: 'refund_requested', args: ['?p', '?a'] },
        { name: 'refundable_balance', args: ['?p', '?b'] },
        { name: 'leq', args: ['?a', '?b'] },
      ],
      then: [{ name: 'may_refund', args: ['?p'] }],
    },
  ],
};

const approverFile = (directory, overrides = {}) => ({
  engine: relative(directory, SCRIPTED_ENGINE).startsWith('.')
    ? relative(directory, SCRIPTED_ENGINE)
    : `./${relative(directory, SCRIPTED_ENGINE)}`,
  proofs: './proofs',
  commands: {
    [COMMAND_TYPE]: {
      policy: './refund-policy.json',
      routing_thresholds: { act: 0.8, confirm: 0.5 },
    },
  },
  ...overrides,
});

/** Operator files in a fresh directory. Returns loadKernelConfig's arguments. */
function operatorFiles(t, { approver, policy = kernelPolicy(), decision = decisionPolicy } = {}) {
  const directory = mkdtempSync(join(tmpdir(), 'kernel-approver-config-'));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const write = (name, value) => {
    const path = join(directory, name);
    writeFileSync(path, JSON.stringify(value));
    return path;
  };
  write('refund-policy.json', decision);
  return {
    directory,
    args: {
      policyPath: write('kernel-policy.json', policy),
      principalPath: write('principal.json', principal),
      storeId: 'store:test',
      approverPath: write(
        'approver.json',
        typeof approver === 'function'
          ? approver(approverFile(directory))
          : (approver ?? approverFile(directory)),
      ),
      env: {},
    },
  };
}

describe('kernel approver configuration', () => {
  test('an approver file loads with its paths resolved beside it', (t) => {
    const { directory, args } = operatorFiles(t);
    const kernel = loadKernelConfig(args);

    assert.equal(kernel.approver.engine, SCRIPTED_ENGINE);
    assert.equal(kernel.approver.proofs, join(directory, 'proofs'));
    assert.equal(kernel.approver.ttlSeconds, 300);
    assert.deepEqual(Object.keys(kernel.approver.commands), [COMMAND_TYPE]);
    const command = kernel.approver.commands[COMMAND_TYPE];
    assert.deepEqual(command.policy, decisionPolicy);
    assert.equal(command.policyPath, join(directory, 'refund-policy.json'));
    assert.deepEqual(command.routingThresholds, { act: 0.8, confirm: 0.5 });
    // Nothing is created until the approver is used.
    assert.equal(existsSync(join(directory, 'proofs')), false);
  });

  test('the approver file can come from the environment', (t) => {
    const { args } = operatorFiles(t);
    const { approverPath, ...rest } = args;
    const kernel = loadKernelConfig({ ...rest, env: { STATESET_KERNEL_APPROVER: approverPath } });
    assert.equal(kernel.approver.engine, SCRIPTED_ENGINE);
    assert.equal(loadKernelConfig({ ...rest }).approver, undefined);
  });

  test('an approver alone is not a kernel configuration', (t) => {
    const { args } = operatorFiles(t);
    assert.throws(
      () => loadKernelConfig({ approverPath: args.approverPath, env: {} }),
      /missing --kernel-policy, --kernel-principal, --kernel-store-id/,
    );
  });

  const refusals = [
    ['an unknown field', (file) => ({ ...file, engines: file.engine }), /unknown fields: engines/],
    ['no engine', (file) => ({ ...file, engine: '' }), /requires an engine module/],
    [
      'an engine that cannot be found',
      (file) => ({ ...file, engine: './no-such-engine.cjs' }),
      /engine \.\/no-such-engine\.cjs cannot be found/,
    ],
    ['no proofs directory', (file) => ({ ...file, proofs: undefined }), /requires a proofs/],
    ['a zero lifetime', (file) => ({ ...file, ttl_seconds: 0 }), /ttl_seconds/],
    ['an hour-plus lifetime', (file) => ({ ...file, ttl_seconds: 3601 }), /ttl_seconds/],
    ['no commands', (file) => ({ ...file, commands: {} }), /at least one command/],
    [
      'a command with no built-in facts',
      (file) => ({ ...file, commands: { 'orders.create': file.commands[COMMAND_TYPE] } }),
      /orders\.create has no built-in facts; supported: payments\.create_refund/,
    ],
    [
      'a misspelt field on a command',
      (file) => ({
        ...file,
        commands: {
          [COMMAND_TYPE]: {
            policy: './refund-policy.json',
            routingThresholds: { act: 0.8, confirm: 0.5 },
          },
        },
      }),
      /unknown fields: routingThresholds/,
    ],
    [
      'no thresholds',
      (file) => ({ ...file, commands: { [COMMAND_TYPE]: { policy: './refund-policy.json' } } }),
      /requires routing_thresholds/,
    ],
    [
      'a confirm bar above the act bar',
      (file) => ({
        ...file,
        commands: {
          [COMMAND_TYPE]: {
            policy: './refund-policy.json',
            routing_thresholds: { act: 0.6, confirm: 0.7 },
          },
        },
      }),
      /confirm no higher than act/,
    ],
    [
      'a threshold above one',
      (file) => ({
        ...file,
        commands: {
          [COMMAND_TYPE]: {
            policy: './refund-policy.json',
            routing_thresholds: { act: 1.5, confirm: 0.5 },
          },
        },
      }),
      /between 0 and 1/,
    ],
    [
      'a missing policy file',
      (file) => ({
        ...file,
        commands: {
          [COMMAND_TYPE]: {
            policy: './nowhere.json',
            routing_thresholds: { act: 0.8, confirm: 0.5 },
          },
        },
      }),
      /Unable to load payments\.create_refund decision policy/,
    ],
  ];
  for (const [name, approver, expected] of refusals) {
    test(`an approver file with ${name} is refused`, (t) => {
      const { args } = operatorFiles(t, { approver });
      assert.throws(() => loadKernelConfig(args), expected);
    });
  }

  test('a policy file that is not a policy is refused', (t) => {
    const { args } = operatorFiles(t, { decision: { goal: 'may_refund' } });
    assert.throws(() => loadKernelConfig(args), /is not an NSR policy; it needs a goal and rules/);
  });

  test('an approver the kernel would not enforce is refused', (t) => {
    for (const rule of [{ requires_approval: false }, { requires_approval: undefined }]) {
      const { args } = operatorFiles(t, { policy: kernelPolicy(rule) });
      assert.throws(() => loadKernelConfig(args), /must set requires_approval/);
    }
  });

  test('code and configuration cannot both supply the approval', (t) => {
    const { args } = operatorFiles(t);
    const kernel = loadKernelConfig(args);
    assert.throws(
      () =>
        createKernelToolExecutor({
          commerce: {},
          kernel: { ...kernel, approval: async () => null },
          allowApply: true,
        }),
      /alternatives; configure one/,
    );
  });

  test('an engine module without the engine exports is refused when the store starts', (t) => {
    const { directory, args } = operatorFiles(t);
    writeFileSync(join(directory, 'not-an-engine.cjs'), 'module.exports = { hello: 1 };');
    const kernel = loadKernelConfig({
      ...args,
      approverPath: (() => {
        const path = join(directory, 'approver-bad-engine.json');
        writeFileSync(
          path,
          JSON.stringify({ ...approverFile(directory), engine: './not-an-engine.cjs' }),
        );
        return path;
      })(),
    });
    assert.throws(
      () => createKernelToolExecutor({ commerce: {}, kernel, allowApply: true }),
      /is not an NSR decision engine: it has no DecisionEngine/,
    );
  });
});

describe('shipped kernel examples', () => {
  test('the example approver loads against the example strict policy', (t) => {
    const examples = new URL('../../../kernel/examples/', import.meta.url);
    const directory = mkdtempSync(join(tmpdir(), 'kernel-approver-example-'));
    t.after(() => rmSync(directory, { recursive: true, force: true }));
    const example = JSON.parse(readFileSync(new URL('nsr-approver.json', examples), 'utf8'));
    copyFileSync(
      new URL('nsr-refund-policy.json', examples),
      join(directory, 'nsr-refund-policy.json'),
    );
    // The engine is a separate install; everything else is the file as shipped.
    const approverPath = join(directory, 'nsr-approver.json');
    writeFileSync(approverPath, JSON.stringify({ ...example, engine: SCRIPTED_ENGINE }));

    const kernel = loadKernelConfig({
      policyPath: fileURLToPath(new URL('strict-policy.json', examples)),
      principalPath: fileURLToPath(new URL('strict-principal.json', examples)),
      storeId: 'store:replace-me',
      approverPath,
      env: {},
    });
    assert.deepEqual(Object.keys(kernel.approver.commands), [COMMAND_TYPE]);
    assert.equal(kernel.approver.commands[COMMAND_TYPE].policy.goal, 'may_refund');
    assert.deepEqual(kernel.approver.commands[COMMAND_TYPE].routingThresholds, {
      act: 0.8,
      confirm: 0.5,
    });
    assert.equal(example.engine, '@stateset/nsr-embedded');
  });
});

describe('refund facts', () => {
  test('amounts are read exactly in the currency’s own minor unit', () => {
    assert.equal(minorUnits('10', 2), 1000);
    assert.equal(minorUnits('10.5', 2), 1050);
    assert.equal(minorUnits('0.01', 2), 1);
    assert.equal(minorUnits(10, 2), 1000);
    assert.equal(minorUnits(0.1, 2), 10);
    assert.equal(minorUnits('8000', 0), 8000);
    assert.equal(minorUnits('1.234', 3), 1234);
    for (const [amount, places] of [
      ['0.999', 2],
      ['80.5', 0],
      ['-1', 2],
      ['1e3', 2],
      [' 1', 2],
      ['0x10', 2],
      ['', 2],
      [null, 2],
      [undefined, 2],
      [Number.NaN, 2],
      [1e21, 2],
      ['90071992547409.92', 2],
    ]) {
      assert.throws(() => minorUnits(amount, places), /currency amount|too large/, String(amount));
    }
    assert.throws(() => minorUnits('1', -1), TypeError);
    assert.throws(() => minorUnits('1', 2.5), TypeError);
  });

  test('the store, not the command, says what a payment can still refund', async (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'refund-facts-'));
    const commerce = new Commerce(join(directory, 'store.db'));
    t.after(async () => {
      await commerce.close();
      rmSync(directory, { recursive: true, force: true });
    });
    const payment = await commerce.payments.createExact({
      amount: '80.00',
      currency: 'USD',
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(payment.id);
    await commerce.payments.createRefundExact({ paymentId: payment.id, amount: '10.00' });
    const failed = await commerce.payments.createRefundExact({
      paymentId: payment.id,
      amount: '30.00',
    });
    await commerce.payments.failRefund(failed.id, 'declined by the processor');

    const facts = paymentRefundFacts(commerce);
    const command = (payload) => ({ command_type: COMMAND_TYPE, payload });
    const named = (list) =>
      Object.fromEntries(list.map(({ predicate }) => [predicate.name, predicate.args]));

    assert.deepEqual(named(await facts(command({ payment_id: payment.id, amount: '25.50' }))), {
      payment_currency: [payment.id, 'USD'],
      refund_requested: [payment.id, 2550],
      // The failed refund released its claim; the pending one did not.
      refundable_balance: [payment.id, 7000],
      prior_refunds: [payment.id, 1],
      payment_captured: [payment.id],
    });

    // A payment the store does not know: no facts, so the policy refuses.
    assert.deepEqual(
      await facts(command({ payment_id: '00000000-0000-4000-8000-000000000000', amount: '1' })),
      [],
    );
    assert.deepEqual(await facts(command({ amount: '1' })), []);
    // No amount, or one USD cannot express, is not decided at all.
    await assert.rejects(facts(command({ payment_id: payment.id, amount: null })), /no amount/);
    await assert.rejects(
      facts(command({ payment_id: payment.id, amount: '1.001' })),
      /not a currency amount/,
    );

    // Yen have no minor unit: 500 yen is 500, and half a yen is not an amount.
    const yen = await commerce.payments.createExact({
      amount: '8000',
      currency: 'JPY',
      paymentMethod: 'credit_card',
    });
    await commerce.payments.markCompleted(yen.id);
    assert.deepEqual(named(await facts(command({ payment_id: yen.id, amount: '500' }))), {
      payment_currency: [yen.id, 'JPY'],
      refund_requested: [yen.id, 500],
      refundable_balance: [yen.id, 8000],
      prior_refunds: [yen.id, 0],
      payment_captured: [yen.id],
    });
    await assert.rejects(
      facts(command({ payment_id: yen.id, amount: '0.5' })),
      /not a currency amount/,
    );
  });
});

describe('return facts', () => {
  test('the store says where a return stands, what it is worth and whose it is', async (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'return-facts-'));
    const commerce = new Commerce(join(directory, 'store.db'));
    t.after(async () => {
      await commerce.close();
      rmSync(directory, { recursive: true, force: true });
    });
    const customer = await commerce.customers.create({
      email: 'shopper@example.com',
      firstName: 'Sam',
      lastName: 'Shopper',
    });
    const order = async ({ deliver = true } = {}) => {
      const placed = await commerce.orders.create({
        customerId: customer.id,
        items: [{ sku: 'MUG-1', name: 'Mug', quantity: 2, unitPrice: 22.5 }],
      });
      await commerce.orders.ship(placed.id, 'TRACK-1');
      if (deliver) await commerce.orders.deliver(placed.id);
      return placed;
    };
    const requestReturn = async (placed) =>
      commerce.returns.create({
        orderId: placed.id,
        reason: 'damaged',
        items: [{ orderItemId: placed.items[0].id, quantity: 1 }],
      });

    const delivered = await order();
    const first = await requestReturn(delivered);
    const inTransit = await order({ deliver: false });
    const second = await requestReturn(inTransit);

    const placedAt = Date.parse(delivered.createdAt);
    const facts = returnTransitionFacts(commerce, {
      now: () => new Date(placedAt + 3.5 * 86400000),
    });
    const command = (returnId, status) => ({
      command_type: 'returns.transition',
      payload: { return_id: returnId, status },
    });
    const named = (list) =>
      Object.fromEntries(list.map(({ predicate }) => [predicate.name, predicate.args]));

    assert.deepEqual(named(await facts(command(first.id, 'approved'))), {
      return_transition: [first.id, 'approved'],
      return_status: [first.id, 'requested'],
      return_amount: [first.id, 2250],
      return_currency: [first.id, 'USD'],
      days_since_order: [first.id, 3],
      prior_returns: [first.id, 1],
      return_reason: [first.id, 'damaged'],
      order_delivered: [first.id],
    });
    // Shipped but not delivered: no delivery fact, so a policy that needs one refuses.
    const notDelivered = named(await facts(command(second.id, 'approved')));
    assert.equal(notDelivered.order_delivered, undefined);
    assert.deepEqual(notDelivered.return_transition, [second.id, 'approved']);

    assert.deepEqual(await facts(command('00000000-0000-4000-8000-000000000000', 'approved')), []);
    assert.deepEqual(await facts(command(undefined, 'approved')), []);
    await assert.rejects(facts(command(first.id, 'refunded')), /not a return transition/);
  });
});

describe('a configured approver in the governed tool path', () => {
  async function store(t, { approver } = {}) {
    const { directory, args } = operatorFiles(t, { approver });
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
      kernel: loadKernelConfig(args),
    });
    t.after(async () => {
      await toolkit.server.close();
      await commerce.close();
    });
    const refund = (amount, idempotencyKey) =>
      toolkit.executeTool(
        'create_refund',
        { paymentId: payment.id, amount, reason: 'arrived damaged' },
        { idempotencyKey },
      );
    return { directory, commerce, payment, refund };
  }

  test('a covered refund goes through on an approval that names its proof', async (t) => {
    const s = await store(t);
    const result = await s.refund('10.00', 'configured-covered');
    assert.equal(result.success, true, JSON.stringify(result.failure ?? result.error));

    const approvalId = result.result.receipt.economic_context.approval_id;
    assert.match(approvalId, /^nsr-proof:sha256:[0-9a-f]{64}$/);
    assert.deepEqual(result.result.approvalDecision, {
      outcome: 'approved',
      reason: `Approved: ${s.payment.id} covers a refund of 1000.`,
      decision: 'approved',
      decision_id: result.result.approvalDecision.decision_id,
      refusal: null,
      routing: { band: 'act', reason: 'meets the act threshold' },
      approval_id: approvalId,
    });
    assert.deepEqual(readdirSync(join(s.directory, 'proofs')), [
      `${approvalId.slice(PROOF_APPROVAL_PREFIX.length + 'sha256:'.length)}.json`,
    ]);
  });

  test('a refund the policy refuses is rejected, and the result says why', async (t) => {
    const s = await store(t);
    const result = await s.refund('90.00', 'configured-over-balance');
    assert.equal(result.success, false);
    assert.deepEqual(result.result.receipt.policy.reason_codes, ['policy.approval_required']);

    const why = result.result.approvalDecision;
    assert.equal(why.outcome, 'declined');
    assert.equal(why.decision, 'refused');
    assert.match(why.reason, /cannot cover a refund of 9000/);
    assert.deepEqual(why.refusal.failed_constraints, [
      { constraint: 'leq(requested, balance)', explanation: '9000 > 8000' },
    ]);
    assert.equal(why.approval_id, null);
    assert.equal((await s.commerce.payments.get(s.payment.id)).amountRefundedExact, '0');
  });

  test('a decision short of the act bar waits for a person', async (t) => {
    const s = await store(t, {
      approver: (file) => ({
        ...file,
        commands: {
          [COMMAND_TYPE]: {
            ...file.commands[COMMAND_TYPE],
            routing_thresholds: { act: 0.95, confirm: 0.5 },
          },
        },
      }),
    });
    const result = await s.refund('10.00', 'configured-high-bar');
    assert.equal(result.success, false);
    assert.equal(result.result.approvalDecision.outcome, 'needs_review');
    assert.deepEqual(result.result.approvalDecision.routing, {
      band: 'confirm',
      reason: 'below the act threshold',
    });
  });
});
