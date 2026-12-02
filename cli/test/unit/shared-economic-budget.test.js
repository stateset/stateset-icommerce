import assert from 'node:assert/strict';
import { it } from 'node:test';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import Database from 'better-sqlite3';
import { SqliteBudgetStore, budgetScope } from '../../../bindings/node/economic-budget.mjs';
import { SqlitePurchaseStore, PurchaseRuntime } from '../../../bindings/node/purchase-runtime.mjs';
import { A2AStore } from '../../src/a2a/store.js';
import { createA2AService } from '../../src/a2a/index.js';
import { createAgentRuntime, makeCommerceProxy } from '../../src/a2a/agent-runtime.js';
import { createEmbeddedAgentToolkit } from '../../src/agent-toolkit.js';
import { _getRuntimeRegistry } from '../../src/tools/agent-runtime.js';

const asset = `eip155:8453/erc20:0x${'1'.repeat(40)}`;
const payer = `0x${'2'.repeat(40)}`;
const identity = {
  principalId: 'principal:shared',
  tenantId: 'tenant:one',
  storeId: 'store:one',
  agentId: 'agent:a',
};
const scope = budgetScope(identity);
const binding = {
  symbol: 'USDC',
  network: 'base',
  asset,
  decimals: 6,
  payer,
  budgetIds: ['shared'],
};
const definition = { id: 'shared', asset, limit: '10', expiresAt: '2099-01-01T00:00:00Z' };
const request = {
  to: 'seller',
  amount: '7',
  asset: 'USDC',
  network: 'base',
  idempotencyKey: 'payment-one',
};
function configuration(agent = 'a', extra = {}) {
  return {
    identity: { ...identity, agentId: `agent:${agent}` },
    policyVersion: 'policy:1',
    walletAddress: `wallet:${agent}`,
    capabilities: ['a2a.pay'],
    bindings: [binding],
    allowApply: true,
    authorize: () => ({ allowed: true, reason: 'operator-approved' }),
    ...extra,
  };
}
function fixture(t, limit = '10') {
  const dir = mkdtempSync(join(tmpdir(), 'shared-economic-budget-'));
  const dbPath = join(dir, 'store.db');
  const db = new Database(dbPath);
  db.pragma('journal_mode = WAL');
  const purchases = new SqlitePurchaseStore(db);
  purchases.provisionBudget(scope, { ...definition, limit });
  const stores = [];
  t.after(() => {
    for (const store of stores) store.close();
    db.close();
    rmSync(dir, { recursive: true, force: true });
  });
  const open = (config = configuration()) => {
    const store = new A2AStore({ dbPath, paymentAuthority: config });
    store.init();
    stores.push(store);
    return store;
  };
  return { db, dbPath, purchases, budgets: purchases.budgets, open };
}
function service(store, agent = 'a') {
  return createA2AService(makeCommerceProxy(store), {
    walletAddress: `wallet:${agent}`,
    agentId: `agent:${agent}`,
  });
}
function runtime(store, calls, agent = 'a', override = {}, options = {}) {
  return createAgentRuntime({
    ...options,
    commerce: makeCommerceProxy(store),
    walletAddress: `wallet:${agent}`,
    agentId: `agent:${agent}`,
    settlement: {
      chainId: 'base',
      getAddress: async () => payer,
      getAssetIdentity: async () => ({ asset, decimals: 6, payer }),
      hasSufficientFunds: async () => ({ sufficient: true }),
      settle: async (input) => {
        calls.push(input);
        return { success: true, txHash: `tx-${calls.length}` };
      },
      ...override,
    },
  });
}
function purchase(store, amount = '7') {
  const adapters = Object.fromEntries(
    ['reserve_inventory', 'pay', 'create_order', 'confirm_inventory', 'release_inventory'].map(
      (step) => [
        step,
        {
          execute: async () => ({ status: 'pending' }),
          lookup: async () => ({ status: 'pending' }),
        },
      ],
    ),
  );
  return new PurchaseRuntime({
    store,
    identity: { ...identity, agentId: 'agent:purchase' },
    policyVersion: 'policy:1',
    allowApply: true,
    authorize: () => ({ allowed: true }),
    adapters,
    resolveQuote: async () => ({
      id: 'quote',
      counterpartyId: 'merchant',
      amount,
      asset,
      expiresAt: definition.expiresAt,
    }),
  });
}
const buyRequest = {
  quoteId: 'quote',
  idempotencyKey: 'buy-one',
  budgetId: 'shared',
  maxAmount: '10',
  asset,
};

it('document projection and callback failure retain the shared hold after a remote commitment', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  const seller = createA2AService(makeCommerceProxy(store), { walletAddress: 'seller' });
  const { request: invoice } = await seller.requestPayment({
    amount: '7',
    description: 'bound request',
    network: 'base',
    callbackUrl: 'https://seller.example/paid',
  });
  store.db
    .exec(`CREATE TRIGGER document_completion_failure BEFORE INSERT ON a2a_document_payment_receipts
    WHEN NEW.action='reconcile' AND json_extract(NEW.data,'$.next.status')='paid'
    BEGIN SELECT RAISE(ABORT,'document completion receipt unavailable'); END`);
  await assert.rejects(rt.payRequest(invoice.id), /document completion receipt unavailable/);
  const payment = store.listPayments()[0];
  assert.equal(payment.status, 'unknown');
  assert.equal(payment.tx_hash, 'tx-1');
  assert.equal(store.getPaymentRequest(invoice.id).amount_paid, '0');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.budget(scope, 'shared').spent, '0');
  assert.equal(store.getNotificationLog(`payment-request:${invoice.id}:paid`), null);
  const replay = await rt.payRequest(invoice.id);
  assert.equal(replay.reconciliationRequired, true);
  assert.equal(calls.length, 1);
  store.db.exec('DROP TRIGGER document_completion_failure');
  store.updatePayment(payment.id, { status: 'completed', tx_hash: payment.tx_hash });
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
  assert.equal(store.getPaymentRequest(invoice.id).status, 'paid');
  assert.equal(store.getNotificationLog(`payment-request:${invoice.id}:paid`).status, 'pending');
  assert.equal((await rt.payRequest(invoice.id)).payment.id, payment.id);
  assert.equal(calls.length, 1);
});

it('a document attachment receipt failure rolls back every shared reservation', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const seller = createA2AService(makeCommerceProxy(store), { walletAddress: 'seller' });
  const { request: invoice } = await seller.requestPayment({
    amount: '7',
    description: 'atomic',
    network: 'base',
  });
  store.db
    .exec(`CREATE TRIGGER reject_document_attachment BEFORE INSERT ON a2a_document_payment_receipts
    BEGIN SELECT RAISE(ABORT,'attachment receipt unavailable'); END`);
  await assert.rejects(service(store).payRequest(invoice.id), /attachment receipt unavailable/);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
  assert.equal(store.listPayments().length, 0);
  assert.equal(store.getPaymentRequest(invoice.id).status, 'pending');
});

it('older embedded packages keep the core store available and refuse configured authority cleanly', () => {
  const child = spawnSync(
    process.execPath,
    [
      '--input-type=module',
      '-e',
      `
    import assert from 'node:assert/strict';
    import Module from 'node:module';
    const original = Module._resolveFilename;
    Module._resolveFilename = function(request, ...args) {
      if (request === '@stateset/embedded/economic-budget') {
        const error = new Error('economic-budget is not exported');
        error.code = 'ERR_PACKAGE_PATH_NOT_EXPORTED'; throw error;
      }
      return original.call(this, request, ...args);
    };
    const { A2AStore } = await import(${JSON.stringify(new URL('../../src/a2a/store.js', import.meta.url).href)});
    const plain = new A2AStore(':memory:'); plain.init(); plain.close();
    const configured = new A2AStore({ dbPath: ':memory:', paymentAuthority: {} });
    assert.throws(() => configured.init(), /requires @stateset\\/embedded with the economic-budget entrypoint/);
    assert.equal(configured.db, null);
  `,
    ],
    { encoding: 'utf8', timeout: 10000 },
  );
  assert.equal(child.status, 0, child.stderr);
});

it('purchases and A2A transfers contend for the same durable budget', async (t) => {
  const f = fixture(t);
  const op = await purchase(f.purchases).buy(buyRequest);
  assert.equal(op.budgetState, 'reserved');
  await assert.rejects(service(f.open()).pay(request), /budget exceeded/);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.budget(scope, 'shared').available, '3');
  assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM a2a_payments').get().n, 0);
});

it('governed payment requests require a stable caller-supplied key before reserving funds', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const { idempotencyKey, ...withoutKey } = request;
  await assert.rejects(service(store).pay(withoutKey), /stable idempotencyKey/);
  assert.equal(store.listPayments().length, 0);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
});

it('a retained transfer hold prevents a purchase from spending the same funds', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const result = await service(store).pay(request);
  store.claimPayment(result.payment.id);
  store.updatePayment(result.payment.id, {
    status: 'unknown',
    metadata: JSON.stringify({ error: 'response lost' }),
  });
  store.close();
  assert.equal((await service(f.open()).pay(request)).reconciliationRequired, true);
  await assert.rejects(purchase(f.purchases).buy(buyRequest), /budget exceeded/);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
});

it('concurrent runtimes sharing a principal cannot overspend or double-capture', async (t) => {
  const f = fixture(t);
  const calls = [];
  const a = runtime(f.open(configuration('a')), calls, 'a');
  const b = runtime(f.open(configuration('b')), calls, 'b');
  t.after(() => {
    a.destroy();
    b.destroy();
  });
  const results = await Promise.allSettled([
    a.pay(request),
    b.pay({ ...request, idempotencyKey: 'payment-two' }),
  ]);
  assert.equal(results.filter((r) => r.status === 'fulfilled').length, 1);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].assetBinding.asset, asset);
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
  const winner = results[0].status === 'fulfilled' ? a : b;
  const key = results[0].status === 'fulfilled' ? request.idempotencyKey : 'payment-two';
  await winner.pay({ ...request, idempotencyKey: key });
  assert.equal(calls.length, 1);
  assert.equal(winner.getBudget().durable.bindings[0].budgets[0].available, '3');
  assert.equal(f.budgets.receipts(scope).filter((r) => r.action === 'capture').length, 1);
});

it('cross-process transfers share atomic reservation accounting', async (t) => {
  const f = fixture(t);
  f.open().close();
  const attempt = (agent) =>
    new Promise((resolve, reject) => {
      const config = configuration(agent);
      delete config.authorize;
      const child = spawn(process.execPath, [
        '--input-type=module',
        '-e',
        `
      import { A2AStore } from ${JSON.stringify(new URL('../../src/a2a/store.js', import.meta.url).href)};
      import { createA2AService } from ${JSON.stringify(new URL('../../src/a2a/index.js', import.meta.url).href)};
      import { makeCommerceProxy } from ${JSON.stringify(new URL('../../src/a2a/agent-runtime.js', import.meta.url).href)};
      const config = JSON.parse(process.argv[2]); config.authorize = () => ({ allowed: true });
      const store = new A2AStore({dbPath: process.argv[1], paymentAuthority: config});
      const service = createA2AService(makeCommerceProxy(store), {walletAddress: config.walletAddress, agentId: config.identity.agentId});
      try { await service.pay(JSON.parse(process.argv[3])); process.stdout.write('reserved'); }
      catch (error) { if (!/budget exceeded/.test(error.message)) throw error; process.stdout.write('refused'); }
      finally { store.close(); }
    `,
        f.dbPath,
        JSON.stringify(config),
        JSON.stringify({ ...request, idempotencyKey: agent }),
      ]);
      let output = '';
      let errors = '';
      child.stdout.on('data', (chunk) => {
        output += chunk;
      });
      child.stderr.on('data', (chunk) => {
        errors += chunk;
      });
      child.on('error', reject);
      child.on('close', (code) => (code === 0 ? resolve(output) : reject(new Error(errors))));
    });
  assert.deepEqual((await Promise.all([attempt('a'), attempt('b')])).sort(), [
    'refused',
    'reserved',
  ]);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
});

it('SIGKILL after dispatch retains the shared hold and forbids a second attempt', async (t) => {
  const f = fixture(t);
  f.open().close();
  const config = configuration();
  delete config.authorize;
  const child = spawn(process.execPath, [
    '--input-type=module',
    '-e',
    `
    import { A2AStore } from ${JSON.stringify(new URL('../../src/a2a/store.js', import.meta.url).href)};
    import { createA2AService } from ${JSON.stringify(new URL('../../src/a2a/index.js', import.meta.url).href)};
    import { makeCommerceProxy } from ${JSON.stringify(new URL('../../src/a2a/agent-runtime.js', import.meta.url).href)};
    const config = JSON.parse(process.argv[2]); config.authorize = () => ({ allowed: true });
    const store = new A2AStore({dbPath: process.argv[1], paymentAuthority: config});
    const service = createA2AService(makeCommerceProxy(store), {walletAddress: config.walletAddress, agentId: config.identity.agentId});
    const { payment } = await service.pay(JSON.parse(process.argv[3]));
    store.claimPayment(payment.id);
    process.stdout.write('claimed');
    process.stdin.resume();
  `,
    f.dbPath,
    JSON.stringify(config),
    JSON.stringify(request),
  ]);
  t.after(() => {
    if (child.exitCode === null && !child.killed) child.kill('SIGKILL');
  });
  await new Promise((resolve, reject) => {
    let output = '';
    let errors = '';
    child.stdout.on('data', (chunk) => {
      output += chunk;
      if (output.includes('claimed')) child.kill('SIGKILL');
    });
    child.stderr.on('data', (chunk) => {
      errors += chunk;
    });
    child.on('error', reject);
    child.on('close', (_code, signal) =>
      signal === 'SIGKILL' && output === 'claimed'
        ? resolve()
        : reject(new Error(`child did not reach dispatch: ${errors}`)),
    );
  });
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  const replay = await rt.pay(request);
  assert.equal(replay.reconciliationRequired, true);
  assert.equal(replay.payment.status, 'processing');
  assert.equal(calls.length, 0);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.receipts(scope).filter((r) => r.action === 'dispatch').length, 1);
  await assert.rejects(purchase(f.purchases).buy(buyRequest), /budget exceeded/);
});

it('large exact settlement captures the same decimal amount without numeric coercion', async (t) => {
  const amount = '9007199254740993.000001';
  const f = fixture(t, amount);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  const result = await rt.pay({ ...request, amount });
  assert.equal(calls[0].amount, amount);
  assert.equal(store.getPayment(result.payment.id).amount, '9007199254740993000001');
  assert.equal(f.budgets.budget(scope, 'shared').spent, amount);
  assert.equal(f.budgets.budget(scope, 'shared').available, '0');
});

it('payment, all budget holds and authorization roll back when a receipt cannot persist', async (t) => {
  const f = fixture(t);
  const store = f.open();
  f.db.exec(
    "CREATE TRIGGER fail_budget_receipt BEFORE INSERT ON _stateset_budget_receipts WHEN NEW.action='reserve' BEGIN SELECT RAISE(ABORT,'receipt unavailable'); END",
  );
  await assert.rejects(service(store).pay(request), /receipt unavailable/);
  assert.equal(store.listPayments().length, 0);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
  assert.equal(
    f.db.prepare('SELECT COUNT(*) AS n FROM _stateset_a2a_payment_authorizations').get().n,
    0,
  );
});

it('completion and budget capture roll back together if the receipt fails', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const { payment } = await service(store).pay(request);
  store.claimPayment(payment.id);
  f.db.exec(
    "CREATE TRIGGER fail_capture_receipt BEFORE INSERT ON _stateset_budget_receipts WHEN NEW.action='capture' BEGIN SELECT RAISE(ABORT,'capture receipt unavailable'); END",
  );
  assert.throws(
    () => store.updatePayment(payment.id, { status: 'completed', tx_hash: 'tx' }),
    /capture receipt unavailable/,
  );
  assert.equal(store.getPayment(payment.id).status, 'processing');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.budget(scope, 'shared').spent, '0');
});

it('retains known transaction evidence when accounting fails after the external transfer', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  f.db.exec(
    "CREATE TRIGGER fail_capture_receipt BEFORE INSERT ON _stateset_budget_receipts WHEN NEW.action='capture' BEGIN SELECT RAISE(ABORT,'capture receipt unavailable'); END",
  );
  await assert.rejects(rt.pay(request), /capture receipt unavailable/);
  const payment = store.listPayments()[0];
  assert.equal(payment.status, 'unknown');
  assert.equal(payment.tx_hash, 'tx-1');
  assert.equal(JSON.parse(payment.metadata).settlement_evidence.txHash, 'tx-1');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  const replay = await rt.pay(request);
  assert.equal(replay.reconciliationRequired, true);
  assert.equal(calls.length, 1);
  f.db.exec('DROP TRIGGER fail_capture_receipt');
  store.updatePayment(payment.id, { status: 'completed' });
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
});

it('dispatch receipt failure leaves the payment unclaimed and no external attempt occurs', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  f.db.exec(
    "CREATE TRIGGER fail_dispatch_receipt BEFORE INSERT ON _stateset_budget_receipts WHEN NEW.action='dispatch' BEGIN SELECT RAISE(ABORT,'dispatch receipt unavailable'); END",
  );
  await assert.rejects(rt.pay(request), /dispatch receipt unavailable/);
  assert.equal(calls.length, 0);
  assert.equal(store.listPayments()[0].status, 'pending');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  f.db.exec('DROP TRIGGER fail_dispatch_receipt');
  await rt.pay(request);
  assert.equal(calls.length, 1);
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
});

it('an observer exception cannot undo completed settlement or its budget capture', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls);
  t.after(() => rt.destroy());
  rt.on('settlement:confirmed', () => {
    throw new Error('observer unavailable');
  });
  const result = await rt.pay(request);
  assert.equal(result.payment.status, 'completed');
  assert.equal(store.getPayment(result.payment.id).status, 'completed');
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '0');
  assert.throws(
    () => store.updatePayment(result.payment.id, { status: 'unknown' }),
    /finalized payment/,
  );
  assert.equal((await rt.pay(request)).replayed, true);
  assert.equal(calls.length, 1);
});

it('completed replay succeeds with an exhausted advisory budget and unavailable balance RPC', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  let balanceChecks = 0;
  const rt = runtime(
    store,
    calls,
    'a',
    {
      hasSufficientFunds: async () => {
        if (++balanceChecks > 1) throw new Error('balance RPC unavailable');
        return { sufficient: true };
      },
    },
    { budget: { daily: '7', perTransaction: '7' } },
  );
  t.after(() => rt.destroy());
  const initial = await rt.pay(request);
  const replay = await rt.pay(request);
  assert.equal(replay.replayed, true);
  assert.equal(replay.payment.id, initial.payment.id);
  assert.equal(calls.length, 1);
  assert.equal(balanceChecks, 1);
  await assert.rejects(rt.pay({ ...request, amount: '6' }), /different request/);
  await assert.rejects(rt.pay({ ...request, idempotencyKey: 'new' }), /budget exceeded/);
});

it('expiry blocks dispatch but does not release an existing hold', async (t) => {
  const f = fixture(t);
  let now = Date.parse('2098-12-31T23:59:00Z');
  const store = f.open(configuration('a', { clock: () => now }));
  const { payment } = await service(store).pay(request);
  now = Date.parse('2099-01-01T00:00:00Z');
  assert.throws(() => store.claimPayment(payment.id), /expired/);
  assert.equal(store.getPayment(payment.id).status, 'pending');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.receipts(scope).filter((r) => r.action === 'release').length, 0);
});

it('MCP direct tools, plans and replay use the endpoint authority and the same budget', async (t) => {
  const f = fixture(t);
  const store = f.open();
  let bypassCalls = 0;
  const registry = _getRuntimeRegistry();
  const foreign = {
    name: 'foreign-test-runtime',
    walletAddress: 'wallet:a',
    pay: async () => {
      bypassCalls++;
      throw new Error('foreign runtime used');
    },
    executeSplitDeal: async () => {
      bypassCalls++;
      throw new Error('foreign runtime used');
    },
    processSubscriptionBilling: async () => {
      bypassCalls++;
      throw new Error('foreign runtime used');
    },
  };
  registry.set(foreign.name, foreign);
  t.after(() => registry.delete(foreign.name));
  const toolkit = createEmbeddedAgentToolkit({
    commerce: makeCommerceProxy(store),
    dbPath: f.dbPath,
    policyStorePath: join(f.dbPath, '..', 'policy'),
    allowApply: true,
    capabilities: ['*'],
    toolProfile: 'agents',
    agentConfig: { walletAddress: 'wallet:a', agentId: 'agent:a' },
    a2aPaymentAuthority: configuration(),
  });
  t.after(() => toolkit.server.close());
  const direct = await toolkit.executeTool('a2a_pay', request);
  assert.equal(direct.success, true, JSON.stringify(direct));
  assert.equal(direct.result.payment.status, 'pending');
  assert.equal(direct.result.viaRuntime, false);
  const plan = await toolkit.executeTool('agentic_execute_plan', {
    steps: [{ tool: 'a2a_pay', params: { ...request, idempotencyKey: 'plan' } }],
    dryRun: false,
  });
  assert.equal(plan.success, false, JSON.stringify(plan));
  const replay = await toolkit.executeTool('agentic_replay_mutation', {
    requestId: direct.requestId,
    tool: 'a2a_pay',
    dryRun: false,
  });
  assert.equal(replay.success, true, JSON.stringify(replay));
  assert.equal(store.listPayments().length, 1);
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  assert.equal(f.budgets.receipts(scope).filter((r) => r.action === 'reserve').length, 1);
  assert.equal(bypassCalls, 0);
  const split = await toolkit.executeTool('a2a_execute_split_payment', {
    splitPaymentId: 'missing',
  });
  assert.equal(split.success, false);
  assert.doesNotMatch(JSON.stringify(split), /foreign runtime/);
  const billing = await toolkit.executeTool('a2a_process_subscription_billing', {});
  assert.equal(billing.success, false);
  assert.match(JSON.stringify(billing), /Governed subscription billing requires/);
  assert.equal(bypassCalls, 0);
  // Omitting the authority when reopening a governed database cannot make
  // a process-global runtime eligible again.
  const unconfigured = createEmbeddedAgentToolkit({
    commerce: makeCommerceProxy(store),
    dbPath: f.dbPath,
    policyStorePath: join(f.dbPath, '..', 'policy-unconfigured'),
    allowApply: true,
    capabilities: ['*'],
    toolProfile: 'agents',
    agentConfig: { walletAddress: 'wallet:a', agentId: 'agent:a' },
  });
  t.after(() => unconfigured.server.close());
  const denied = await unconfigured.executeTool('a2a_pay', {
    ...request,
    idempotencyKey: 'bypass',
  });
  assert.equal(denied.success, false);
  assert.match(JSON.stringify(denied), /Operator payment authority/);
  assert.equal(bypassCalls, 0);
});

it('a rejected second budget rolls back the first hold and the payment', async (t) => {
  const f = fixture(t);
  f.budgets.provisionBudget(scope, { ...definition, id: 'daily', limit: '5' });
  const store = f.open(
    configuration('a', { bindings: [{ ...binding, budgetIds: ['shared', 'daily'] }] }),
  );
  await assert.rejects(service(store).pay(request), /budget exceeded/);
  for (const id of ['shared', 'daily']) assert.equal(f.budgets.budget(scope, id).reserved, '0');
  assert.equal(store.listPayments().length, 0);
});

it('refuses spoofed identity, model-selected budgets, policy errors and unconfigured connections', async (t) => {
  const f = fixture(t);
  const store = f.open();
  await assert.rejects(service(store, 'spoofed').pay(request), /identity does not match/);
  const result = await service(store).pay({
    ...request,
    budgetId: 'attacker-budget',
    principalId: 'attacker',
  });
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  const unconfigured = new A2AStore(f.dbPath);
  t.after(() => unconfigured.close());
  assert.throws(() => unconfigured.claimPayment(result.payment.id), /Operator payment authority/);
  await assert.rejects(
    service(unconfigured).pay({ ...request, idempotencyKey: 'bypass' }),
    /Operator payment authority/,
  );
  const denied = f.open(
    configuration('a', {
      authorize: () => {
        throw new Error('policy unavailable');
      },
    }),
  );
  await assert.rejects(
    service(denied).pay({ ...request, idempotencyKey: 'policy-failed' }),
    /policy unavailable/,
  );
  assert.equal(store.listPayments().length, 1);
});

it('refuses wrong adapter assets and releases only a proven pre-dispatch failure', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const calls = [];
  const rt = runtime(store, calls, 'a', {
    getAssetIdentity: async () => ({ asset: 'wrong-token', decimals: 6, payer }),
  });
  t.after(() => rt.destroy());
  await assert.rejects(rt.pay(request), /does not match operator binding/);
  assert.equal(calls.length, 0);
  assert.equal(store.listPayments()[0].status, 'failed');
  assert.equal(f.budgets.budget(scope, 'shared').available, '10');
  assert.equal(f.budgets.receipts(scope).filter((r) => r.action === 'release').length, 1);
});

it('lost responses retain reservations; successful reconciliation accounts after policy revocation', async (t) => {
  const f = fixture(t);
  let allowed = true;
  const store = f.open(configuration('a', { authorize: () => ({ allowed }) }));
  const calls = [];
  const rt = runtime(store, calls, 'a', {
    settle: async (input) => {
      calls.push(input);
      throw new Error('response lost');
    },
  });
  t.after(() => rt.destroy());
  await assert.rejects(rt.pay(request), /response lost/);
  const payment = store.listPayments()[0];
  assert.equal(payment.status, 'unknown');
  assert.equal(f.budgets.budget(scope, 'shared').reserved, '7');
  allowed = false;
  await assert.rejects(rt.pay(request), /not authorized/);
  // Operator reconciliation records authoritative evidence for the original effect.
  store.updatePayment(payment.id, { status: 'completed', tx_hash: 'verified-existing-effect' });
  assert.equal(f.budgets.budget(scope, 'shared').spent, '7');
  assert.equal(calls.length, 1);
});

it('apply-disabled authority cannot create or finalize payments', async (t) => {
  const f = fixture(t);
  const store = f.open();
  const { payment } = await service(store).pay(request);
  const readonly = f.open(configuration('a', { allowApply: false }));
  await assert.rejects(
    service(readonly).pay({ ...request, idempotencyKey: 'disabled' }),
    /apply is disabled/,
  );
  assert.throws(
    () => readonly.updatePayment(payment.id, { status: 'completed', tx_hash: 'fake' }),
    /apply is disabled/,
  );
  assert.equal(f.budgets.budget(scope, 'shared').spent, '0');
});

it('imports existing purchase reservations without resetting or duplicating balances', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'legacy-budget-'));
  const db = new Database(join(dir, 'store.db'));
  t.after(() => {
    db.close();
    rmSync(dir, { recursive: true, force: true });
  });
  db.exec(`CREATE TABLE _stateset_purchase_budgets(scope TEXT,id TEXT,definition TEXT,reserved TEXT,spent TEXT,PRIMARY KEY(scope,id));
    CREATE TABLE _stateset_purchases(id TEXT PRIMARY KEY,scope TEXT,agent TEXT,request_key TEXT,fingerprint TEXT,data TEXT,lease_owner TEXT,lease_until INTEGER DEFAULT 0);`);
  db.prepare('INSERT INTO _stateset_purchase_budgets VALUES (?,?,?,?,?)').run(
    scope,
    'shared',
    JSON.stringify(definition),
    '3',
    '4',
  );
  for (const [state, amount] of [
    ['reserved', '3'],
    ['spent', '4'],
    ['released', '2'],
  ]) {
    const op = {
      id: state,
      scope,
      agent: 'legacy-agent',
      request: { budgetId: 'shared' },
      fingerprint: state,
      quote: { amount, asset },
      budgetState: state,
      createdAt: '2026-01-01T00:00:00Z',
    };
    db.prepare('INSERT INTO _stateset_purchases(id,scope,data) VALUES (?,?,?)').run(
      state,
      scope,
      JSON.stringify(op),
    );
  }
  const budgets = new SqliteBudgetStore(db);
  assert.equal(budgets.budget(scope, 'shared').available, '3');
  assert.equal(budgets.receipts(scope).length, 3);
  assert.equal(new SqliteBudgetStore(db).receipts(scope).length, 3);
  assert.throws(() => db.exec('DELETE FROM _stateset_budget_receipts'), /immutable/);
  db.prepare('UPDATE _stateset_purchase_budgets SET spent=?').run('0');
  assert.throws(() => new SqliteBudgetStore(db), /require reconciliation/);
});
