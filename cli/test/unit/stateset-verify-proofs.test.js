import assert from 'node:assert/strict';
import { mkdtempSync, readdirSync, readFileSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { describe, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Commerce } from '@stateset/embedded';
import { runVerifyCli, verifyProofApprovals } from '../../bin/stateset-verify.js';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { loadKernelConfig } from '../../src/kernel-config.js';
import {
  auditProofApprovals,
  createFileProofStore,
  PROOF_APPROVAL_PREFIX,
  proofDigest,
} from '../../src/kernel-proof-approver.js';

const COMMAND_TYPE = 'payments.create_refund';
const here = dirname(fileURLToPath(import.meta.url));
const SCRIPTED_ENGINE = join(here, '..', 'fixtures', 'scripted-nsr-engine.cjs');
const REAL_ENGINE = process.env.STATESET_NSR_EMBEDDED || null;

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

const PRINCIPAL = {
  id: 'agent:refund',
  kind: 'agent',
  tenantId: 'tenant:test',
  delegatedBy: 'operator:test',
  capabilities: [COMMAND_TYPE],
};

const REFUND_POLICY = JSON.parse(
  readFileSync(new URL('../../../kernel/examples/nsr-refund-policy.json', import.meta.url), 'utf8'),
);

/**
 * A governed store that has approved some refunds on proofs and declined
 * others, exported as an audit bundle beside its proof store.
 */
async function auditedStore(
  t,
  { engine = SCRIPTED_ENGINE, refunds = ['10.00', '90.00', '20.00'] } = {},
) {
  const directory = mkdtempSync(join(tmpdir(), 'verify-proof-approvals-'));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const write = (name, value) => {
    const path = join(directory, name);
    writeFileSync(path, JSON.stringify(value));
    return path;
  };
  write('refund-policy.json', REFUND_POLICY);
  const kernel = loadKernelConfig({
    policyPath: write('kernel-policy.json', KERNEL_POLICY),
    principalPath: write('principal.json', PRINCIPAL),
    storeId: 'store:test',
    approverPath: write('approver.json', {
      engine,
      proofs: './proofs',
      commands: {
        [COMMAND_TYPE]: {
          policy: './refund-policy.json',
          routing_thresholds: { act: 0.8, confirm: 0.5 },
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
  const outcomes = [];
  for (const [index, amount] of refunds.entries()) {
    const result = await toolkit.executeTool(
      'create_refund',
      { paymentId: payment.id, amount, reason: 'arrived damaged' },
      { idempotencyKey: `refund-${index}` },
    );
    outcomes.push(result.success);
  }
  const auditBundle = JSON.parse(await commerce.kernelAudit.exportBundle());
  await toolkit.server.close();
  await commerce.close();
  const proofs = join(directory, 'proofs');
  return {
    directory,
    proofs,
    outcomes,
    auditBundle,
    bundlePath: write('audit-bundle.json', auditBundle),
    proofFiles: () => readdirSync(proofs).sort(),
  };
}

const verify = (store, verifier = SCRIPTED_ENGINE, extra = []) =>
  runVerifyCli([
    store.bundlePath,
    '--proofs',
    store.proofs,
    '--proof-verifier',
    verifier,
    ...extra,
  ]);

describe('stateset-verify re-checks NSR proof approvals', () => {
  test('a chain whose proof approvals all hold passes', async (t) => {
    const store = await auditedStore(t);
    assert.deepEqual(store.outcomes, [true, false, true]);

    const json = verify(store, SCRIPTED_ENGINE, ['--json']);
    assert.equal(json.exitCode, 0, json.stdout + json.stderr);
    const report = JSON.parse(json.stdout);
    assert.equal(report.bundle.valid, true);
    assert.deepEqual(report.proofApprovals, { valid: true, checked: 2, verified: 2, failures: [] });

    const text = verify(store);
    assert.equal(text.exitCode, 0);
    assert.match(
      text.stdout,
      /^PASS: VALID audit bundle \(3 entries, .*; 2 NSR proof approval\(s\) re-verified\n$/,
    );
  });

  test('a proof that was swapped, lost or reassigned fails the chain', async (t) => {
    const store = await auditedStore(t);
    const [first, second] = store.proofFiles();
    const firstPath = join(store.proofs, first);
    const secondPath = join(store.proofs, second);

    // Swap the proofs between the two records.
    const firstRecord = JSON.parse(readFileSync(firstPath, 'utf8'));
    const secondRecord = JSON.parse(readFileSync(secondPath, 'utf8'));
    writeFileSync(firstPath, JSON.stringify({ ...firstRecord, bundle: secondRecord.bundle }));
    let result = verify(store);
    assert.equal(result.exitCode, 1);
    assert.match(result.stderr, /the proof on record is not the one that was approved/);

    // Restore it but file it as another command's.
    writeFileSync(
      firstPath,
      JSON.stringify({ ...firstRecord, command: { ...firstRecord.command, command_id: 'other' } }),
    );
    result = verify(store);
    assert.equal(result.exitCode, 1);
    assert.match(result.stderr, /the proof was issued for a different command/);

    // Lose it.
    unlinkSync(firstPath);
    result = verify(store, SCRIPTED_ENGINE, ['--json']);
    assert.equal(result.exitCode, 1);
    const report = JSON.parse(result.stdout);
    assert.equal(report.bundle.valid, true, 'the hash chain itself is intact');
    assert.equal(report.proofApprovals.verified, 1);
    assert.deepEqual(
      report.proofApprovals.failures.map(({ reason }) => reason),
      ['no proof is on record for this approval'],
    );
  });

  test('it agrees with the approver module on what fails and why', async (t) => {
    const store = await auditedStore(t);
    const [first, second] = store.proofFiles();
    const record = JSON.parse(readFileSync(join(store.proofs, first), 'utf8'));
    writeFileSync(
      join(store.proofs, first),
      JSON.stringify({ ...record, subject: 'someone-else' }),
    );
    unlinkSync(join(store.proofs, second));

    const scripted = (await import(SCRIPTED_ENGINE)).default;
    const fromVerify = verifyProofApprovals(store.auditBundle, {
      proofsDir: store.proofs,
      verifyProof: scripted.verifyProof,
    });
    const fromApprover = await auditProofApprovals({
      auditBundle: store.auditBundle,
      proofStore: createFileProofStore(store.proofs),
      verifyProof: scripted.verifyProof,
    });
    assert.equal(fromVerify.failures.length, 2);
    assert.deepEqual({ ...fromVerify, valid: undefined }, { ...fromApprover, valid: undefined });
  });

  test('a proof filed correctly but unsound fails on the verifier', (t) => {
    // What an engine fault at issue time would leave: the receipt names this
    // exact proof, it was filed for this command, and it claims the right
    // goal. Only checking it shows it proves nothing.
    const directory = mkdtempSync(join(tmpdir(), 'verify-unsound-proof-'));
    t.after(() => rmSync(directory, { recursive: true, force: true }));
    const bundle = {
      proof: {
        goal: { predicate: 'may_refund', negated: false, terms: [{ EntityRef: 'PAY-1' }] },
        steps: [],
      },
    };
    const approvalId = `${PROOF_APPROVAL_PREFIX}${proofDigest(bundle)}`;
    createFileProofStore(directory).put({
      approval_id: approvalId,
      goal: 'may_refund',
      subject: 'PAY-1',
      command: { command_id: 'cmd-1', idempotency_key: 'key-1' },
      bundle,
    });
    const auditBundle = {
      entries: [
        {
          receipt: {
            status: 'succeeded',
            command_id: 'cmd-1',
            idempotency_key: 'key-1',
            economic_context: { approval_id: approvalId },
          },
        },
      ],
    };
    const report = verifyProofApprovals(auditBundle, {
      proofsDir: directory,
      verifyProof: () => ({ verified: false, reason: 'step 1 does not follow' }),
    });
    assert.deepEqual(report.failures, [
      {
        command_id: 'cmd-1',
        approval_id: approvalId,
        reason: 'the proof did not verify: step 1 does not follow',
      },
    ]);
    assert.equal(report.valid, false);
  });

  test('a verifier that accepts a known forgery is refused before it is used', async (t) => {
    const store = await auditedStore(t, { refunds: ['10.00'] });
    const lax = join(store.directory, 'accepts-anything.cjs');
    writeFileSync(lax, 'module.exports = { verifyProof: () => ({ verified: true }) };');
    let result = verify(store, lax);
    assert.equal(result.exitCode, 2);
    assert.match(result.stderr, /accepted a known forged proof; it is out of date or unsound/);

    const wasmShaped = join(store.directory, 'accepts-anything-wasm.cjs');
    writeFileSync(
      wasmShaped,
      'module.exports = { verify: () => JSON.stringify({ verified: true }) };',
    );
    result = verify(store, wasmShaped);
    assert.equal(result.exitCode, 2);
    assert.match(result.stderr, /accepted a known forged proof/);

    const notAVerifier = join(store.directory, 'not-a-verifier.cjs');
    writeFileSync(notAVerifier, 'module.exports = { hello: 1 };');
    result = verify(store, notAVerifier);
    assert.equal(result.exitCode, 2);
    assert.match(result.stderr, /exports neither verifyProof nor verify/);
  });

  test('the proof options come as a pair, with a bundle', () => {
    for (const argv of [
      ['bundle.json', '--proofs', './proofs'],
      ['bundle.json', '--proof-verifier', SCRIPTED_ENGINE],
      ['--proofs', './proofs', '--proof-verifier', SCRIPTED_ENGINE],
    ]) {
      assert.equal(runVerifyCli(argv).exitCode, 2, argv.join(' '));
    }
  });

  test('without the proof options nothing about proofs is claimed', async (t) => {
    const store = await auditedStore(t, { refunds: ['10.00'] });
    const result = runVerifyCli([store.bundlePath, '--json']);
    assert.equal(result.exitCode, 0);
    assert.equal(JSON.parse(result.stdout).proofApprovals, null);
  });
});

describe(
  'stateset-verify with the real NSR checker',
  REAL_ENGINE ? {} : { skip: 'the NSR decision engine is not installed' },
  () => {
    test('proofs the engine issued re-verify with its checker, and a doctored one does not', async (t) => {
      const store = await auditedStore(t, { engine: REAL_ENGINE, refunds: ['10.00', '60.00'] });
      assert.deepEqual(store.outcomes, [true, false]);

      let result = verify(store, REAL_ENGINE, ['--json']);
      assert.equal(result.exitCode, 0, result.stdout + result.stderr);
      assert.deepEqual(JSON.parse(result.stdout).proofApprovals, {
        valid: true,
        checked: 1,
        verified: 1,
        failures: [],
      });

      // Doctor the proof in place, as someone with write access to the proof

      // store could. The receipt still names the original digest.
      const [file] = store.proofFiles();
      const record = JSON.parse(readFileSync(join(store.proofs, file), 'utf8'));
      record.bundle.proof.goal.terms[0].EntityRef = 'some-other-payment';
      writeFileSync(join(store.proofs, file), JSON.stringify(record));
      result = verify(store, REAL_ENGINE);
      assert.equal(result.exitCode, 1);
      assert.match(result.stderr, /the proof on record is not the one that was approved/);
    });
  },
);
