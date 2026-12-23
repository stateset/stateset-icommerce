const test = require('node:test');
const assert = require('node:assert/strict');
const { Commerce } = require('../index.js');

test('Approvals and Outbox operator APIs work end-to-end with non-self-approval, minted evidence, and dead-letter redrive', async () => {
  const commerce = new Commerce(':memory:');
  try {
    const expiresAt = new Date(Date.now() + 3600_000).toISOString();
    const created = await commerce.approvals.create({
      commandType: 'payments.create_refund',
      idempotencyKey: 'node-approval-1',
      requestedBy: 'agent:refund-bot',
      tenantId: 'tenant:acme',
      storeId: 'store:prod',
      scope: 'payments.create_refund',
      reason: 'Damaged shipment',
      amountExact: '149.99',
      currency: 'USD',
      payloadSummaryJson: JSON.stringify({ order_id: 'ord-1' }),
      expiresAt,
    });
    assert.equal(created.status, 'pending');
    assert.equal(created.amountExact, '149.99');
    assert.equal(created.currency, 'USD');

    const byKey = await commerce.approvals.getByIdempotencyKey('node-approval-1');
    assert.equal(byKey?.id, created.id);

    // Self-approval must fail closed
    await assert.rejects(
      () => commerce.approvals.approve(created.id, 'agent:refund-bot', 'self'),
      /self-approval|cannot approve|not permitted/i,
    );

    // Operator approves -> evidence minted
    const approved = await commerce.approvals.approve(
      created.id,
      'operator:alice',
      'Verified return photo',
    );
    assert.equal(approved.status, 'approved');
    assert.equal(approved.decidedBy, 'operator:alice');

    const evidence = JSON.parse(await commerce.approvals.evidenceFor(created.id));
    assert.equal(evidence.approval_id, created.id);
    assert.equal(evidence.approved_by, 'operator:alice');
    assert.equal(evidence.idempotency_key, 'node-approval-1');

    const listed = await commerce.approvals.list({ status: 'approved', limit: 10 });
    assert.equal(listed.length, 1);
    assert.equal(listed[0].id, created.id);

    // Durable outbox received kernel.approval.created + kernel.approval.approved atomically
    const healthBefore = await commerce.outbox.deliveryHealth();
    assert.ok(healthBefore.ready >= 2);
    assert.equal(healthBefore.deadLettered, 0);

    const claimed = await commerce.outbox.claimPending('worker-node-1', 1, 30);
    assert.equal(claimed.length, 1);
    assert.ok(claimed[0].leaseOwner);

    // Fail once with maxAttempts = 1 -> moves straight to dead-letter queue
    const failed = await commerce.outbox.recordFailureBy(
      claimed[0].id,
      claimed[0].leaseOwner,
      'downstream 503',
      0,
      1,
    );
    assert.equal(failed, true);

    const dead = await commerce.outbox.deadLetters(10);
    assert.equal(dead.length, 1);
    assert.equal(dead[0].id, claimed[0].id);
    assert.equal(dead[0].lastError, 'downstream 503');

    // Redrive dead letter and publish cleanly
    const redriven = await commerce.outbox.redriveDeadLetter(dead[0].id, true);
    assert.equal(redriven, true);
    assert.equal((await commerce.outbox.deadLetters(10)).length, 0);

    const reclaimed = await commerce.outbox.claimPending('worker-node-2', 10, 30);
    assert.ok(reclaimed.length >= 2);
    for (const ev of reclaimed) {
      const ack = await commerce.outbox.markPublishedBy(ev.id, ev.leaseOwner);
      assert.equal(ack, true);
    }

    const healthAfter = await commerce.outbox.deliveryHealth();
    assert.equal(healthAfter.ready, 0);
    assert.equal(healthAfter.deadLettered, 0);
    assert.ok(healthAfter.published >= 2);
  } finally {
    commerce.close();
  }
});

test('generated native agent toolkit never auto-exposes operator approvals or outbox modules', async () => {
  const { loadToolDescriptors } = await import('../native-toolkit.mjs');
  const { tools } = loadToolDescriptors();
  const forbidden = tools.filter(
    (t) => t.module === 'approvals' || t.module === 'outbox' || t.module === 'kernelAudit',
  );
  assert.deepEqual(forbidden, []);
});
