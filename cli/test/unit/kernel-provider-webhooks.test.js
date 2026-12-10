import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { once } from 'node:events';
import { test } from 'node:test';
import { WebhookServer } from '../../src/webhooks/server.js';
import { webhookHostOperations } from '../../src/kernel-host/provider-handler.js';
import { openSqliteDatabase } from '../../src/server/sqlite.js';

test('a configured webhook source restores its identity and signature verification on a fresh listener', async (t) => {
  const db = openSqliteDatabase(':memory:');
  t.after(() => db.close());
  const secretEnv = 'STATESET_TEST_KERNEL_WEBHOOK_SOURCE_KEY';
  const previous = process.env[secretEnv];
  process.env[secretEnv] = 'source-signature-test';
  t.after(() => {
    if (previous === undefined) delete process.env[secretEnv];
    else process.env[secretEnv] = previous;
  });
  const options = {
    db,
    listenerId: 'tenant:warehouse',
    sources: {
      configure_woocommerce_webhooks: { id: 'woo-source', secretEnv },
    },
  };
  for (const restart of [false, true]) {
    const server = new WebhookServer({ host: '127.0.0.1', port: 0 });
    const operations = await webhookHostOperations({ ...options, server });
    const ready = once(server, 'started');
    server.start();
    await ready;
    try {
      if (!restart)
        assert.equal(
          (await operations.configure_woocommerce_webhooks({ args: {} })).reference,
          'woo-source',
        );
      const source = server.sources.get('woo-source');
      const url = 'http://127.0.0.1:' + server.server.address().port + source.path;
      const body = JSON.stringify({ action: 'order.updated' });
      const send = (signature) =>
        fetch(url, { method: 'POST', headers: { [source.signatureHeader]: signature }, body });
      assert.equal((await send('bogus')).status, 401);
      const signature = createHmac('sha256', process.env[secretEnv]).update(body).digest('base64');
      assert.equal((await send(signature)).status, 200);
    } finally {
      await server.stop();
    }
  }
});
