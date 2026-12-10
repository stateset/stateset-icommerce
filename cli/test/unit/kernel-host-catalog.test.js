import assert from 'node:assert/strict';
import { test } from 'node:test';
import { generateKeyPairSync, randomUUID } from 'node:crypto';
import { mkdtemp, readFile, writeFile, symlink, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import Database from 'better-sqlite3';
import {
  HOST_CAPABILITY_BY_TOOL,
  prepareHostEffect,
  strictHostToolDefinition,
} from '../../src/kernel-host-catalog.js';
import {
  createHostProviderHandler,
  stripeHostOperations,
} from '../../src/kernel-host/provider-handler.js';
import { auditTools } from '../../src/tools/audit.js';
import { policyTools } from '../../src/tools/policies.js';
import { checkoutTools } from '../../src/tools/checkout.js';
import { paymentTools } from '../../src/tools/payments.js';
import { importTools } from '../../src/tools/import.js';
import { WebhookServer } from '../../src/webhooks/server.js';
import { prepareBackupProof } from '../../src/kernel-host/backup-proof.js';
import { PolicyEngine } from '../../src/policies/engine.js';

const identity = () => ({ commandId: randomUUID(), idempotencyKey: randomUUID() });
const scope = { principal: 'buyer', tenant: 'tenant:A', store: 'store:A' };
function ctx(toolDef, toolContext = {}, hostEffects = {}) {
  return {
    kernel: {
      principal: {
        id: scope.principal,
        tenantId: scope.tenant,
        capabilities: ['host.' + toolDef.name],
      },
      policy: {
        commands: { ['host.' + toolDef.name]: { required_capabilities: ['host.' + toolDef.name] } },
      },
      storeId: scope.store,
      hostEffects,
    },
    toolContext,
    toolDef,
  };
}
const find = (tools, name) => tools.find((t) => t.name === name);

test('the backup receiver refuses stale, missing and digest-mismatched evidence', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'host-backup-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const source = path.join(dir, 'store.db');
  const backup = path.join(dir, 'snapshot.db');
  await writeFile(source, 'source');
  const confirm = await prepareBackupProof(backup, source);
  const checksum = 'a'.repeat(64);
  const outcome = { reference: checksum, result: { checksum, sizeBytes: 5 } };
  await assert.rejects(confirm(outcome), { code: 'ENOENT' });
  await writeFile(backup, 'image');
  await writeFile(
    backup + '.manifest.json',
    JSON.stringify({
      manifest_version: 1,
      source_path: source,
      checksum,
      size_bytes: 5,
    }),
  );
  await assert.rejects(confirm(outcome), /checksum/);
  await assert.rejects(prepareBackupProof(backup, source), /must be new/);
});

async function run(t, p, k = identity()) {
  const result = await t.invoke(p, k);
  const proof = t.proveResult(result);
  assert.equal(proof.confirmed, true, JSON.stringify(result));
  return proof.summary;
}
test('the published allowlist is identical to the registered host catalog', async () => {
  assert.deepEqual(
    Object.values(HOST_CAPABILITY_BY_TOOL).sort(),
    JSON.parse(await readFile(new URL('../../../kernel/host-effects.json', import.meta.url))),
  );
  assert.equal(HOST_CAPABILITY_BY_TOOL.constructor, undefined);
});
test('reports need a real claimed invocation and persist only an artifact reference', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'host-report-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const tool = find(auditTools, 'audit_export');
  const tc = ctx(
    tool,
    {
      getAuditStore: () => ({
        export: () => ({ entries: [{ user: 'sensitive@example.test' }], totalEntries: 1 }),
      }),
    },
    { fileRoots: { reports: dir } },
  );
  const prepared = await prepareHostEffect(tool.name, { format: 'json' }, tc);
  assert.deepEqual(prepared.proveResult({ success: true, exportedEntries: 1 }), {
    confirmed: false,
  });
  const summary = await run(prepared, prepared.args);
  assert.equal(summary.entries, 1);
  assert.doesNotMatch(JSON.stringify(summary), /sensitive/);
  assert.equal(
    JSON.parse(await readFile(summary.artifact.file)).entries[0].user,
    'sensitive@example.test',
  );
  await assert.rejects(prepared.invoke({ format: 'csv' }, identity()), /authorized claim/);
});
test('policy loads bind input content and reject symlink escapes and substitutions', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'host-policy-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const filename = path.join(dir, 'p.json');
  await writeFile(
    filename,
    JSON.stringify({ id: 'test', name: 'test', domain: 'orders', rules: [] }),
    { mode: 0o600 },
  );
  const tool = find(policyTools, 'load_policy_file');
  const context = ctx(tool, { policyEngine: new PolicyEngine() }, { fileRoots: { input: dir } });
  await symlink('/etc/passwd', path.join(dir, 'escape.json'));
  await assert.rejects(
    prepareHostEffect(tool.name, { filePath: 'escape.json' }, context),
    /regular input file/,
  );
  const p = await prepareHostEffect(tool.name, { filePath: 'p.json' }, context);
  await writeFile(filename, '{}');
  await assert.rejects(p.invoke(p.args, identity()), /changed after authorization/);
});
test('strict checkout buys real order and payment through governed children and serializes competing claims', async (t) => {
  const db = new Database(':memory:');
  t.after(() => db.close());
  const buyer = randomUUID();
  const store = { db, dbPath: ':memory:', init() {} };
  const context = {
    a2aStore: store,
    dbPath: ':memory:',
    async executeKernelChild(name, args) {
      if (name === 'create_order')
        return { result: { order: { id: 'order-actual', ...args } }, receiptId: 'receipt-order' };
      assert.equal(name, 'create_payment');
      assert.equal(args.orderId, 'order-actual');
      assert.equal(args.amount, '25.25');
      return { result: { result: { id: 'payment-actual' } }, receiptId: 'receipt-payment' };
    },
  };
  const create = find(checkoutTools, 'create_payment_link');
  const args = {
    customerId: buyer,
    items: [{ sku: 'A', name: 'A', quantity: 2, unitPrice: '12.625' }],
  };
  const prepared = await prepareHostEffect(create.name, args, ctx(create, context));
  assert.equal(
    db.prepare("SELECT count(*) n FROM sqlite_master WHERE name='payment_links'").get().n,
    0,
  );
  const link = await run(prepared, prepared.args);
  assert.equal(link.total, '25.25');
  const buy = find(checkoutTools, 'express_checkout');
  const quote = { linkId: link.linkId, customerId: buyer };
  const p = await prepareHostEffect(buy.name, quote, ctx(buy, context));
  const competing = await prepareHostEffect(buy.name, quote, ctx(buy, context));
  assert.equal((await run(p, p.args)).paymentId, 'payment-actual');
  await assert.rejects(competing.invoke(competing.args, identity()), /unavailable/);
  const saved = db.prepare('SELECT * FROM payment_links WHERE id=?').get(link.linkId);
  assert.equal(saved.order_id, 'order-actual');
  assert.equal(saved.payment_id, 'payment-actual');
});
test('webhook configuration registers the actual verifier using host-owned credentials', async (t) => {
  const token = 'test-webhook-secret';
  process.env.KERNEL_TEST_WEBHOOK = token;
  t.after(() => delete process.env.KERNEL_TEST_WEBHOOK);
  const server = new WebhookServer({ port: 4101 });
  const tool = find(importTools, 'configure_stripe_webhooks');
  const context = ctx(
    tool,
    {},
    { webhooks: { [tool.name]: { id: 'stripe-A', server, secretEnv: 'KERNEL_TEST_WEBHOOK' } } },
  );
  assert.equal(strictHostToolDefinition(tool).inputSchema.webhookSecret, undefined);
  await assert.rejects(
    prepareHostEffect(tool.name, { webhookSecret: 'injected', port: 4101 }, context),
    /credentials/,
  );
  const p = await prepareHostEffect(tool.name, { port: 4101 }, context);
  assert.equal(server.sources.size, 0);
  const summary = await run(p, p.args);
  const source = server.sources.get(summary.source.id);
  assert.equal(source.requireSignature, true);
  assert.equal(source.secret, token);
  assert.doesNotMatch(JSON.stringify(summary), /test-webhook-secret/);
});
test('a signed provider outcome binds the scope, exact amount and dispatch and survives repeated delivery', async (t) => {
  const { privateKey, publicKey } = generateKeyPairSync('ed25519');
  const token = 'a'.repeat(40);
  const keyName = 'KERNEL_TEST_PROVIDER_TOKEN';
  process.env[keyName] = token;
  t.after(() => delete process.env[keyName]);
  const tool = find(paymentTools, 'create_payment_intent');
  const db = new Database(':memory:');
  t.after(() => db.close());
  const charges = [];
  const rail = {
    async createCharge(args) {
      charges.push(args);
      return {
        paymentIntent: { id: 'pi_1', status: 'requires_confirmation' },
        payment: { id: 'p1' },
      };
    },
  };
  const receiver = createHostProviderHandler({
    providerId: 'rail',
    scope,
    token,
    signingKey: privateKey.export({ format: 'pem', type: 'pkcs8' }),
    db,
    operations: stripeHostOperations(rail),
  });
  let mode = 'normal';
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    const request = new Request(url, options);
    if (mode === 'replay') return receiver(request);
    const reply = await receiver(request);
    if (mode !== 'tamper') return reply;
    const forged = await reply.json();
    forged.result.reference = 'wrong';
    return Response.json(forged);
  });
  const context = ctx(
    tool,
    {},
    {
      commands: { [tool.name]: { provider: 'rail' } },
      providers: {
        rail: {
          id: 'rail',
          url: 'https://example.invalid/effects',
          tokenEnv: keyName,
          publicKey: publicKey.export({ format: 'pem', type: 'spki' }),
        },
      },
    },
  );
  const args = { amount: '1234.55', currency: 'USD', captureMethod: 'manual' };
  const p = await prepareHostEffect(tool.name, args, context);
  const id = identity();
  assert.equal((await run(p, p.args, id)).reference, 'pi_1');
  mode = 'replay';
  assert.equal((await run(p, p.args, id)).reference, 'pi_1');
  assert.equal(charges.length, 1);
  assert.equal(charges[0].amount, '1234.55');
  mode = 'tamper';
  await assert.rejects(p.invoke(p.args, id), /did not confirm/);
  assert.equal(charges.length, 1);
  await assert.rejects(prepareHostEffect(tool.name, { ...args, amount: 1234.55 }, context));
  const negative = await receiver(
    new Request('https://example.invalid/effects', {
      method: 'POST',
      headers: { authorization: 'Bearer ' + token, 'idempotency-key': id.idempotencyKey },
      body: JSON.stringify({
        protocol: 'stateset.host-effect.v1',
        provider: 'rail',
        tool: tool.name,
        scope: { ...scope, store: 'other' },
        args: p.args,
        intent: p.publicIntent,
        command_id: id.commandId,
        idempotency_key: id.idempotencyKey,
      }),
    }),
  );
  assert.equal(negative.status, 403);
});

test('preflight checks the principal grant before inspecting configured host resources', async () => {
  const def = find(policyTools, 'load_policy_file');
  const context = ctx(def, {}, { fileRoots: { input: '/unavailable/private/path' } });
  context.kernel.principal.capabilities = [];
  await assert.rejects(
    prepareHostEffect(def.name, { filePath: 'a.json' }, context),
    /explicit grant/,
  );
});
test('connector publishing, signing, certification, installation, bounded execution and uninstall use one private catalog', async (t) => {
  const { connectorTools } = await import('../../src/tools/connectors.js');
  const dir = await mkdtemp(path.join(tmpdir(), 'host-connector-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const bytes = Buffer.from(
    '0061736d0100000001070160027f7f017f030201000707010361646400000a09010700200020016a0b',
    'hex',
  );
  await writeFile(path.join(dir, 'module.wasm'), bytes, { mode: 0o600 });
  process.env.KERNEL_TEST_CONNECTOR_SIGNER = 'test-signing-credential-with-enough-entropy';
  t.after(() => delete process.env.KERNEL_TEST_CONNECTOR_SIGNER);
  const config = {
    fileRoots: { input: dir },
    connectors: {
      home: dir,
      identity: 'publisher:A',
      keyId: 'key:A',
      signingKeyEnv: 'KERNEL_TEST_CONNECTOR_SIGNER',
      minSafetyScore: 60,
      allowedActions: ['math@1.0.0:add'],
    },
  };
  const base = { connectorId: 'math', version: '1.0.0' };
  async function plan(name, args) {
    const tool = find(connectorTools, name);
    return prepareHostEffect(name, { ...base, ...args }, ctx(tool, {}, config));
  }
  async function apply(name, args) {
    const p = await plan(name, args);
    return run(p, p.args);
  }
  await apply('publish_wasm_connector', {
    wasmPath: 'module.wasm',
    actions: [{ name: 'add', args: ['x', 'y'] }],
  });
  await apply('sign_wasm_connector_attestation', {});
  await apply('certify_wasm_connector', {});
  await apply('install_wasm_connector', {});
  await assert.rejects(plan('execute_wasm_connector', { action: 'other' }), /not delegated/);
  const p = await plan('execute_wasm_connector', { action: 'add', params: { x: 3, y: 4 } });
  const result = await p.invoke(p.args, identity());
  assert.equal(result.output.value, 7);
  assert.equal(p.proveResult(result).confirmed, true);
  await apply('uninstall_wasm_connector', {});
});
test('an independent scheduler worker recovers the same child key after a lost reply', async (t) => {
  const { a2aIntelligenceTools } = await import('../../src/tools/a2a-intelligence.js');
  const { createHostScheduleWorker } = await import('../../src/kernel-host/schedules.js');
  const db = new Database(':memory:');
  t.after(() => db.close());
  const context = { a2aStore: { db, dbPath: ':memory:', init() {} } };
  const def = find(a2aIntelligenceTools, 'a2a_schedule_action');
  const p = await prepareHostEffect(
    def.name,
    {
      actionType: 'payment',
      payload: { amount: '0.01', to: 'seller' },
      executeAt: '2020-01-01T00:00:00Z',
    },
    ctx(def, context),
  );
  const job = await run(p, p.args);
  const keys = [];
  const worker = createHostScheduleWorker({
    db,
    scope,
    leaseMs: 1000,
    client: {
      async callTool(req) {
        keys.push(req._meta['stateset.com/idempotency-key']);
        if (keys.length === 1) throw new Error('lost reply');
        return {
          structuredContent: {
            success: true,
            receipt: { status: 'succeeded', audit_hash: 'sealed', idempotency_key: keys[1] },
          },
        };
      },
    },
  });
  await worker.runDue({ now: 2_000_000_000_000 });
  await worker.runDue({ now: 2_000_000_001_001 });
  assert.equal(keys.length, 2);
  assert.equal(keys[0], keys[1]);
  assert.equal(
    db.prepare('SELECT status FROM kernel_host_jobs WHERE id=?').get(job.actionId).status,
    'completed',
  );
});
test('governed runtime definitions and workflows survive a new request and preserve the workflow owner', async (t) => {
  const { A2AStore } = await import('../../src/a2a/store.js');
  const { agentRuntimeTools } = await import('../../src/tools/agent-runtime.js');
  const store = new A2AStore({ dbPath: ':memory:' });
  store.init();
  t.after(() => store.close());
  const context = {
    a2aStore: store,
    agentConfig: { walletAddress: '0xbuyer' },
    commerce: { a2a: () => store, x402: () => ({}) },
    async executeKernelChild(name, args, identity, index) {
      assert.equal(name, 'a2a_pay');
      assert.equal(args.amount, '0.02');
      assert.equal(index, 0);
      return { result: { success: true, reference: 'paid' }, receiptId: 'verified-child' };
    },
  };
  const apply = async (name, args, c = context) => {
    const def = find(agentRuntimeTools, name),
      p = await prepareHostEffect(name, args, ctx(def, c));
    return run(p, p.args);
  };
  const agent = await apply('agent_create_runtime', { name: 'monitor' });
  assert.ok(agent.agentId);
  const flow = await apply(
    'agent_create_workflow',
    {
      name: 'monitor',
      workflowName: 'pay-once',
      steps: [
        { name: 'purchase', type: 'payment', agentAddress: 'seller', params: { amount: '0.02' } },
      ],
    },
    { ...context },
  );
  await assert.rejects(
    apply(
      'agent_execute_workflow',
      { name: 'monitor', workflowId: flow.workflowId },
      { ...context, agentConfig: { walletAddress: 'other' } },
    ),
    /unavailable/,
  );
  const done = await apply(
    'agent_execute_workflow',
    { name: 'monitor', workflowId: flow.workflowId },
    { ...context },
  );
  assert.deepEqual(done.child_receipts, ['verified-child']);
  await assert.rejects(
    apply('agent_execute_workflow', { name: 'monitor', workflowId: flow.workflowId }),
    /already been claimed/,
  );
  await apply('agent_destroy_runtime', { name: 'monitor' });
});

test('deployment inventory identifies every provider dependency and rejects unconfigured providers', async () => {
  const { hostAdapterDelivery } = await import('../../src/kernel-host-catalog.js');
  const groups = Object.groupBy
    ? Object.groupBy(Object.keys(HOST_CAPABILITY_BY_TOOL), hostAdapterDelivery)
    : Object.keys(HOST_CAPABILITY_BY_TOOL).reduce((out, name) => {
        (out[hostAdapterDelivery(name)] ??= []).push(name);
        return out;
      }, {});
  assert.equal(groups.endpoint.length, 138);
  assert.equal(groups['bundled-provider'].length, 17);
  assert.equal(groups['operator-provider'].length, 12);
  for (const name of groups['operator-provider']) {
    const def = {
      name,
      inputSchema: {},
      handler() {
        assert.fail('legacy handler cannot attest to a provider effect');
      },
    };
    await assert.rejects(prepareHostEffect(name, {}, ctx(def)), /No scoped host effect adapter/);
  }
});

test('scoped signing keys persist across requests and only their public keys enter receipts', async (t) => {
  const { mkdir, stat } = await import('node:fs/promises');
  const { syncTools } = await import('../../src/tools/sync.js');
  const dir = await mkdtemp(path.join(tmpdir(), 'host-keys-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const home = path.join(dir, '.stateset');
  await mkdir(home, { mode: 0o700 });
  await writeFile(
    path.join(home, 'sync.json'),
    JSON.stringify({
      identity: { agentId: 'buyer', tenantId: 'A', storeId: 'A' },
      sync: { securityProfile: 'legacy' },
    }),
    { mode: 0o600 },
  );
  const args = { agentId: 'buyer', keyType: 'signing' };
  const plan = async (name, values = args) =>
    prepareHostEffect(name, values, ctx(find(syncTools, name), {}, { sync: { projectRoot: dir } }));
  const create = await plan('agent_key_generate');
  const key = await run(create, create.args);
  assert.ok(key.publicKey);
  assert.equal(key.agentId, 'buyer');
  const rotate = await plan('agent_key_rotate');
  const next = await run(rotate, rotate.args);
  assert.notEqual(next.publicKey, key.publicKey);
  assert.doesNotMatch(JSON.stringify(next), /private|secret/);
  assert.equal(
    (await stat(path.join(home, 'keys', 'buyer', 'signing-keys.json'))).mode & 0o777,
    0o600,
  );
  await assert.rejects(plan('agent_key_generate', { ...args, agentId: 'stranger' }), /operator/);
});

test('treasury deposit and both sides of a swap retain exact smallest units', async (t) => {
  const { treasuryTools } = await import('../../src/tools/treasury.js');
  const dir = await mkdtemp(path.join(tmpdir(), 'host-treasury-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const dbPath = path.join(dir, 'treasury.db'),
    treasuryContextOptions = { dbPath, registryPath: path.join(dir, 'tokens.json') };
  async function apply(name, args) {
    const p = await prepareHostEffect(
      name,
      args,
      ctx(find(treasuryTools, name), { treasuryContextOptions }),
    );
    return run(p, p.args);
  }
  await apply('treasury_register_token', {
    chainId: 'base',
    symbol: 'TEST',
    decimals: 3,
    priceUsd: '0.5',
  });
  const common = { chainId: 'base', agentId: 'buyer' };
  const deposit = { ...common, token: 'USDC', amount: '9007199254.740993', txId: 'receipt-123' };
  assert.equal((await apply('treasury_deposit', deposit)).amount, deposit.amount);
  await assert.rejects(apply('treasury_deposit', deposit), /already recorded/);
  const purchase = await apply('treasury_buy', {
    ...common,
    fromToken: 'USDC',
    toToken: 'TEST',
    amount: '0.125',
    slippagePct: '0',
  });
  assert.equal(purchase.to.amount, '0.25');
  const db = new Database(dbPath, { readonly: true });
  try {
    assert.deepEqual(
      db
        .prepare('SELECT amount_smallest FROM treasury_transactions ORDER BY rowid')
        .all()
        .map((r) => r.amount_smallest),
      ['9007199254740993', '125000', '250'],
    );
  } finally {
    db.close();
  }
});

test('claims for on-chain escrow require the delegated role, mined sender and resulting contract state', async () => {
  const { agentReceiptHostOperations } = await import('../../src/kernel-host/receipt-provider.js');
  const sender = '0x' + '1'.repeat(40),
    token = '0x' + '2'.repeat(40),
    escrow = '0x' + '3'.repeat(40),
    other = '0x' + '4'.repeat(40);
  let owner = sender,
    status = 5,
    calls = 0;
  const signer = {
    provider: {
      async getNetwork() {
        return { chainId: 1n };
      },
    },
    async getAddress() {
      return sender;
    },
  };
  const operations = agentReceiptHostOperations({
    chainId: 1,
    tokenAddress: token,
    escrowAddress: escrow,
    signers: { buyer: signer, operator: signer },
    allowedRecipients: [sender],
    contractFactory: () => ({
      async orders() {
        return { buyer: owner, token };
      },
      async refund() {
        calls++;
        return {
          async wait() {
            return { hash: '0xproof', to: escrow, from: sender, status: 1, blockNumber: 45 };
          },
        };
      },
      async statusOf() {
        return status;
      },
      async yieldAvailable() {
        return 0n;
      },
    }),
  });
  const runRefund = () =>
    operations.agent_receipt_refund({ args: { order_id_hash: '0x' + '0'.repeat(64) } });
  assert.equal((await runRefund()).reference, '0xproof');
  status = 3;
  assert.deepEqual(await runRefund(), { confirmed: false });
  owner = other;
  await assert.rejects(runRefund(), /outside signer scope/);
  assert.equal(calls, 2);
  assert.equal(
    (
      await operations.agent_receipt_sweep_yield({
        args: { recipient: sender, token_address: token },
      })
    ).result.swept,
    false,
  );
});

test('planner reuses durable rules, messages and coordination records across independently created contexts', async (t) => {
  const { a2aIntelligenceTools } = await import('../../src/tools/a2a-intelligence.js');
  const { a2aPlatformTools } = await import('../../src/tools/a2a-platform.js');
  const { strictHostReadDefinition } = await import('../../src/kernel-host/reads.js');
  const db = new Database(':memory:');
  t.after(() => db.close());
  const context = (wallet) => ({
    a2aStore: { db, init() {} },
    agentConfig: { walletAddress: wallet },
  });
  const defs = [...a2aIntelligenceTools, ...a2aPlatformTools];
  async function apply(wallet, name, args) {
    const def = find(defs, name),
      p = await prepareHostEffect(name, args, ctx(def, context(wallet)));
    return run(p, p.args);
  }
  function read(wallet, name, args) {
    const def = find(defs, name);
    return strictHostReadDefinition(def, () => context(wallet), ctx(def).kernel).handler({
      params: args,
    });
  }
  assert.deepEqual(await read('buyer', 'a2a_list_rules', {}), []);
  assert.equal(db.prepare("SELECT count(*) n FROM sqlite_master WHERE type='table'").get().n, 0);
  const rule = await apply('buyer', 'a2a_add_rule', {
    name: 'blocked',
    condition: { field: 'amount', operator: 'gt', value: 4 },
    action: { type: 'block' },
  });
  assert.equal((await read('buyer', 'a2a_list_rules', {}))[0].id, rule.reference);
  assert.deepEqual(await read('guest', 'a2a_list_rules', {}), []);
  const task = await apply('buyer', 'a2a_delegate_task', {
    to: 'seller',
    description: 'quote',
    reward: '0.000001',
    priority: 'low',
  });
  await assert.rejects(
    apply('guest', 'a2a_respond_to_task', { messageId: task.reference, status: 'accepted' }),
    /recipient/,
  );
  await apply('seller', 'a2a_respond_to_task', { messageId: task.reference, status: 'accepted' });
  assert.equal(
    (await read('buyer', 'a2a_get_thread', { parentMessageId: task.reference })).length,
    2,
  );
  const coordination = await apply('buyer', 'a2a_scatter', {
    targets: ['seller'],
    taskType: 'quote',
    payload: {},
    timeoutMs: 10000,
    joinStrategy: 'all',
  });
  await apply('seller', 'a2a_submit_response', {
    coordinationId: coordination.reference,
    response: { price: '0.011' },
  });
  assert.equal(
    (await read('buyer', 'a2a_join_results', { coordinationId: coordination.reference }))
      .aggregation.bestPrice,
    '0.011',
  );
});

test('x402 prepares and confirms exact native smallest-unit values beyond the JS safe integer range', async () => {
  const { x402Tools } = await import('../../src/tools/x402.js');
  const wallet = '0x' + '1'.repeat(40),
    balance = '9007199254740993';
  let value;
  const native = {
    async creditAccount(p) {
      assert.equal(p.amount, undefined);
      value = p.amountExact;
      return {
        id: 'credit',
        payerAddress: p.payerAddress,
        accountId: 'acct',
        direction: 'credit',
        amountExact: value,
        balanceAfterExact: value,
      };
    },
  };
  const def = find(x402Tools, 'x402_credit_deposit'),
    p = await prepareHostEffect(
      def.name,
      { payerAddress: wallet, amount: balance, asset: 'USDC', network: 'base' },
      ctx(def, { commerce: { x402: native }, agentConfig: { walletAddress: wallet } }),
    );
  assert.equal((await run(p, p.args)).transaction.balanceAfter, balance);
  await assert.rejects(
    prepareHostEffect(
      def.name,
      { payerAddress: wallet, amount: 9007199254740992 },
      ctx(def, { commerce: { x402: native }, agentConfig: { walletAddress: wallet } }),
    ),
  );
});

test('split execution authorizes exact child transfers and refuses a second economic execution', async (t) => {
  const { a2aTools } = await import('../../src/tools/a2a.js');
  const { createSplitPaymentService } = await import('../../src/a2a/splits.js');
  const { A2AStore } = await import('../../src/a2a/store.js');
  const store = new A2AStore({ dbPath: ':memory:' });
  store.init();
  t.after(() => store.close());
  const split = await createSplitPaymentService(store).createSplitPayment({
    senderAddress: 'buyer',
    totalAmount: '0.039',
    asset: 'USDC',
    network: 'base',
    splitType: 'fixed',
    recipients: [
      { address: 'seller1', amount: '0.021' },
      { address: 'seller2', amount: '0.018' },
    ],
  });
  const transfers = [];
  const context = {
    agentConfig: { walletAddress: 'buyer' },
    a2aStore: store,
    executeKernelChild: async (name, args, _identity, index) => {
      assert.equal(name, 'a2a_pay');
      transfers.push(args.amount);
      return {
        result: { success: true, payment: { id: 'payment' + index, status: 'completed' } },
        receiptId: 'receipt' + index,
      };
    },
  };
  const def = find(a2aTools, 'a2a_execute_split_payment'),
    args = { splitPaymentId: split.splitPayment.id };
  const p = await prepareHostEffect(def.name, args, ctx(def, context));
  await run(p, p.args);
  assert.deepEqual(transfers.sort(), ['0.018', '0.021']);
  const other = await prepareHostEffect(
    def.name,
    args,
    ctx(def, { ...context, agentConfig: { walletAddress: 'unknown' } }),
  );
  await assert.rejects(other.invoke(other.args, identity()), /another wallet/);
  await assert.rejects(p.invoke(p.args, identity()), /UNIQUE/);
  assert.equal(store.getSplitPayment(args.splitPaymentId).status, 'completed');
});

test('persisting a policy validates storage components and leaves adjacent policies intact', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'host-policy-store-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const engine = new PolicyEngine({ storePath: dir });
  engine.registerPolicySet({
    id: 'specific-existing',
    name: 'existing',
    domain: 'orders',
    rules: [],
  });
  assert.throws(
    () =>
      engine.registerPolicySet({
        id: 'specific-alias',
        name: 'other',
        domain: 'orders',
        rules: [],
      }),
    /already owns/,
  );
  assert.throws(
    () =>
      engine.registerPolicySet({ id: 'another', name: 'other', domain: 'sales/ops', rules: [] }),
    /simple identifiers/,
  );
  const restored = new PolicyEngine({ storePath: dir });
  await restored.load();
  assert.equal(restored.getPolicySet('specific-existing').name, 'existing');
});

test('a published catalog price stays exact across SQLite storage and price filtering', async (t) => {
  const { createAgentCatalog } = await import('../../src/catalog/agent-catalog.js');
  const db = new Database(':memory:');
  t.after(() => db.close());
  const catalog = createAgentCatalog({ db });
  catalog.publishProduct({
    productId: 'product',
    name: 'Priced',
    capabilities: ['buy'],
    maxPrice: '9007199254740993.01',
  });
  assert.equal(catalog.queryProducts({ maxPrice: '9007199254740993.00' }).total, 0);
  assert.equal(
    catalog.queryProducts({ maxPrice: '9007199254740993.01' }).products[0].max_price_exact,
    '9007199254740993.01',
  );
});
