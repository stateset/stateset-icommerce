import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { access, mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fixture } from '../helpers/kernel-workflow.js';
import { createStatesetMcpServer } from '../../src/mcp-server.js';
import { getGlobalManager } from '../../src/database.js';

const customer = { firstName: 'Nora', lastName: 'Test', email: 'nora@example.invalid' };

test('strict stores isolate policy registration, replay and checkpoints while retaining legacy denials', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'kernel-state-isolation-'));
  const legacy = join(dir, '.stateset', 'policies');
  await mkdir(legacy, { recursive: true });
  const baseline = {
    id: 'existing-hold',
    name: 'Hold orders',
    domain: 'orders',
    rules: [],
    defaultAction: { type: 'deny' },
  };
  await writeFile(join(legacy, 'hold.json'), JSON.stringify(baseline));
  const commands = ['host.load_policy_file', 'host.a2a_save_checkpoint'];
  const { kernel } = await fixture(t, 'all', commands);
  kernel.hostEffects = { fileRoots: { input: dir } };
  const files = [join(dir, 'first.db'), join(dir, 'second.db')];
  const servers = [];
  const open = (dbPath, options) => {
    const server = createStatesetMcpServer({
      dbPath,
      allowApply: true,
      kernel,
      agentConfig: { walletAddress: '0x0000000000000000000000000000000000000017' },
      ...options,
    });
    servers.push(server);
    return server;
  };
  t.after(async () => {
    await Promise.all(servers.map((s) => s.close()));
    for (const file of files) getGlobalManager().close(file);
    await rm(dir, { recursive: true, force: true });
  });
  const call = (s, name, args = {}, options = {}) => s.executeTool(name, args, options);
  async function evidence(s, name, args = {}, options = {}) {
    const result = await call(s, name, args, options);
    assert.equal(result.ok, true, JSON.stringify(result.failure ?? result.result));
    return result.result;
  }
  const active = open(files[0]);
  const local = { ...baseline, id: 'warehouse-hold', name: 'Hold inventory', domain: 'inventory' };
  const localFile = 'inventory.json';
  await writeFile(join(dir, localFile), JSON.stringify(local), { mode: 0o600 });
  const authorize = (s, name = localFile, key = 'add-warehouse-hold') =>
    call(s, 'load_policy_file', { filePath: name }, { idempotencyKey: key });
  const added = await authorize(active);
  assert.equal(added.ok, true, JSON.stringify(added.failure ?? added.result));
  await active.servicesReady;
  await evidence(
    active,
    'a2a_save_checkpoint',
    { data: { cursor: 17 } },
    { idempotencyKey: 'save-cursor' },
  );

  const reopened = open(files[0]);
  const neighbor = open(files[1]);
  const decisions = async (s) => {
    const verdict = (domain) =>
      evidence(s, 'evaluate_policy', { domain, context: {}, dryRun: true }).then((r) => r.decision);
    return [await verdict('orders'), await verdict('inventory')];
  };
  assert.deepEqual(await decisions(reopened), ['deny', 'deny']);
  assert.deepEqual(await decisions(neighbor), ['deny', 'allow']);
  for (const s of [reopened, neighbor]) {
    const blocked = await call(s, 'list_orders');
    assert.equal(blocked.ok, false);
    assert.match(JSON.stringify(blocked), /policy/i);
  }
  await Promise.all([reopened.servicesReady, neighbor.servicesReady]);
  assert.equal((await evidence(reopened, 'a2a_load_checkpoint')).cursor, 17);
  assert.equal((await evidence(neighbor, 'a2a_load_checkpoint')).exists, false);
  const checkpointEvents = await reopened.getReplayLog({ tool: 'a2a_save_checkpoint' });
  assert.ok(checkpointEvents.count > 0);
  assert.equal((await stat(checkpointEvents.source.path)).mode & 0o077, 0);
  const checkpoints = join(dirname(checkpointEvents.source.path), 'a2a-checkpoints');
  const [checkpoint] = await readdir(checkpoints);
  assert.equal((await stat(join(checkpoints, checkpoint))).mode & 0o077, 0);
  assert.equal((await neighbor.getReplayLog({ tool: 'a2a_save_checkpoint' })).count, 0);
  assert.deepEqual(await readdir(legacy), ['hold.json']);
  await writeFile(
    join(dir, 'replacement.json'),
    JSON.stringify({ ...baseline, defaultAction: { type: 'allow' } }),
    { mode: 0o600 },
  );
  assert.equal((await authorize(reopened, 'replacement.json', 'replace-inherited')).ok, false);
  assert.deepEqual(await decisions(reopened), ['deny', 'deny']);
  assert.deepEqual(await decisions(open(files[1], { kernel: null })), ['deny', 'allow']);

  const explicit = open(files[1], { policyStorePath: join(dir, 'operator-state') });
  assert.deepEqual(await decisions(explicit), ['allow', 'allow']);
  assert.equal(dirname((await explicit.getReplayLog()).source.path), join(dir, 'operator-state'));
});

test('strict in-memory endpoints have private replay and policy storage removed on close', async (t) => {
  const { kernel } = await fixture(t, 'all', ['host.register_policy_template']);
  const first = createStatesetMcpServer({ dbPath: ':memory:', kernel, allowApply: true });
  const second = createStatesetMcpServer({ dbPath: ':memory:', kernel, allowApply: true });
  t.after(() => Promise.all([first.close(), second.close()]));
  const paths = await Promise.all(
    [first, second].map(async (s) => dirname((await s.getReplayLog()).source.path)),
  );
  assert.notEqual(paths[0], paths[1]);
  assert.ok(paths.every((p) => dirname(p) === tmpdir()));
  const applied = await first.executeTool(
    'register_policy_template',
    { templateName: 'inventoryRestock' },
    { idempotencyKey: 'ephemeral-registration' },
  );
  assert.equal(applied.ok, true, JSON.stringify(applied.failure ?? applied.result));
  assert.equal((await readdir(join(paths[0], 'policies'))).length, 1);
  await assert.rejects(access(join(paths[1], 'policies')), { code: 'ENOENT' });
  assert.equal((await second.getReplayLog({ tool: 'register_policy_template' })).count, 0);
  await first.close();
  await assert.rejects(access(paths[0]), { code: 'ENOENT' });
});

test('strict export binds the file, replays the sealed receipt and keeps private arguments out of history', async (t) => {
  const { checker, commerce, kernel, dbPath } = await fixture(t, 'all', ['host.export_full_data']);
  await commerce.customers.create(customer);
  const dir = join(dirname(dbPath), 'exports');
  await mkdir(dir, { mode: 0o700 });
  kernel.hostEffects = { fileRoots: { output: dir } };
  const args = { exportPath: 'private-customers.json', domains: ['customers'] };
  const path = join(dir, args.exportPath);
  const key = { idempotencyKey: 'first-store-export' };
  const run = (params = args, options = key) =>
    checker.executeTool('export_full_data', params, options);
  const preview = await run(args, { dryRun: true });
  assert.equal(preview.ok, true, JSON.stringify(preview.failure));
  assert.equal(preview.result.receipt.status, 'previewed');
  await assert.rejects(access(path), { code: 'ENOENT' });
  assert.equal((await run(args, {})).ok, false);
  const escaping = await run({ ...args, exportPath: '../outside.json' });
  assert.equal(escaping.ok, false);
  await assert.rejects(access(join(dirname(dbPath), 'outside.json')), { code: 'ENOENT' });
  const first = await run();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  const bytes = await readFile(path);
  assert.ok(bytes.includes(customer.email));
  assert.equal(first.result.artifact.sha256, createHash('sha256').update(bytes).digest('hex'));
  const original = await stat(path, { bigint: true });
  const repeated = await run();
  assert.equal(repeated.result.receipt.audit_hash, first.result.receipt.audit_hash);
  assert.equal((await stat(path, { bigint: true })).mtimeNs, original.mtimeNs);
  const conflict = await run({ ...args, exportPath: 'second.json' });
  assert.equal(conflict.ok, false);
  await assert.rejects(access(join(dir, 'second.json')), { code: 'ENOENT' });
  const history = await checker.executeTool('agentic_replay', {
    tool: 'export_full_data',
    requestId: first.requestId,
  });
  const [event] = history.result.events;
  assert.ok(event.argumentsRedacted);
  assert.deepEqual(event.params, {});
  assert.equal(event.result, null);
  assert.equal(event.kernelReceipt.receipt_id, first.result.receipt.receipt_id);
  assert.equal(JSON.stringify(event).includes(args.exportPath), false);
  const replay = await checker.executeTool('agentic_replay_mutation', {
    eventId: event.eventId,
    originalParams: args,
    dryRun: false,
  });
  assert.equal(replay.result.replay.status, 'success', JSON.stringify(replay.result));
  assert.equal(replay.result.replay.result.receipt.receipt_id, first.result.receipt.receipt_id);
  assert.equal((await stat(path, { bigint: true })).mtimeNs, original.mtimeNs);
});

for (const grantChild of [false, true]) {
  test(`strict delegation ${grantChild ? 'applies and seals' : 'denies'} a child customer write`, async (t) => {
    const commands = ['host.delegate_to_agent'];
    if (grantChild) commands.push('customers.create');
    let planned = 0;
    const autonomousEngine = {
      async planAgentRequest() {
        planned++;
        return { steps: [{ tool: 'create_customer', params: customer }] };
      },
    };
    const { checker, commerce } = await fixture(t, 'all', commands, true, { autonomousEngine });
    const delegate = () =>
      checker.executeTool(
        'delegate_to_agent',
        {
          agent_name: 'customer-service',
          task_description: 'Create this customer',
        },
        { idempotencyKey: 'delegate-create-customer' },
      );
    const first = await delegate();
    assert.equal(first.ok, grantChild, JSON.stringify(first.failure ?? first.result));
    const retry = await delegate();
    assert.equal(retry.ok, grantChild);
    assert.equal(planned, 1);
    const rows = await commerce.customers.list({});
    assert.equal(rows.filter((row) => row.email === customer.email).length, Number(grantChild));
    if (grantChild) {
      assert.equal(retry.result.receipt.audit_hash, first.result.receipt.audit_hash);
      assert.equal(first.result.children[0].tool, 'create_customer');
      assert.ok(first.result.children[0].receiptId);
    }
  });
}

test('fulfillment arbitration opens a governed return once across retries', async (t) => {
  const { checker, commerce } = await fixture(t, 'all', [
    'host.handle_fulfillment_exception',
    'returns.create',
  ]);
  const buyer = await commerce.customers.create(customer);
  const order = await commerce.orders.create({
    customerId: buyer.id,
    items: [{ sku: 'RETURN', name: 'Widget', quantity: 1, unitPriceExact: '6.25' }],
  });
  await commerce.orders.updateStatus(order.id, 'confirmed');
  await commerce.orders.updateStatus(order.id, 'processing');
  await commerce.orders.ship(order.id, 'TRACK');
  const arbitrate = () =>
    checker.executeTool(
      'handle_fulfillment_exception',
      {
        exceptionType: 'returns_arbitration',
        autoExecuteCompensation: true,
        orderId: order.id,
        details: {
          returnRequest: {
            reason: 'defective',
            items: [{ orderItemId: order.items[0].id, quantity: 1 }],
          },
        },
      },
      { idempotencyKey: 'arbitrate-defective-item' },
    );
  const first = await arbitrate();
  assert.equal(first.ok, true, JSON.stringify(first.failure ?? first.result));
  assert.equal(first.result.children[0].tool, 'create_return');
  assert.ok(first.result.children[0].receiptId);
  const again = await arbitrate();
  assert.equal(again.result.receipt.audit_hash, first.result.receipt.audit_hash);
  assert.equal(await commerce.returns.count(), 1);
});
