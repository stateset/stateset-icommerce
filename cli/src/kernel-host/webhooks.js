import { createHmac, timingSafeEqual } from 'node:crypto';
import {
  getStripeSourceTemplate,
  getCheckoutComSourceTemplate,
  getAdyenSourceTemplate,
  WebhookSourceTemplates,
} from '../webhooks/server.js';

const templates = {
  configure_stripe_webhooks: getStripeSourceTemplate,
  configure_checkout_com_webhooks: getCheckoutComSourceTemplate,
  configure_adyen_webhooks: getAdyenSourceTemplate,
  configure_woocommerce_webhooks: async () => ({
    ...WebhookSourceTemplates.woocommerce,
    customVerifier(raw, signature, secret) {
      const expected = createHmac('sha256', secret).update(raw).digest('base64');
      const supplied = Buffer.from(signature ?? '');
      const correct = Buffer.from(expected);
      return { valid: supplied.length === correct.length && timingSafeEqual(supplied, correct) };
    },
  }),
};
export function isWebhookConfiguration(name) {
  return Object.hasOwn(templates, name);
}

export function webhookOperation(name, service) {
  const { server, secretEnv, authorizationHeaderEnv, id } = service ?? {};
  const secret = process.env[secretEnv];
  if (
    !server ||
    typeof server.registerSource !== 'function' ||
    !id ||
    !secret ||
    (name === 'configure_adyen_webhooks' && !/^(?:[a-f0-9]{2})+$/i.test(secret))
  )
    throw new Error('A store-scoped webhook server and valid operator secret are required');
  return {
    binding: { id, port: server.port, secret_ref: secretEnv },
    async execute(args) {
      if (args.port !== undefined && args.port !== server.port)
        throw new Error('The webhook listener port is configured by the operator');
      const sourceTemplate = await templates[name]({
        authorizationHeader: authorizationHeaderEnv
          ? process.env[authorizationHeaderEnv]
          : undefined,
      });
      const match = [...server.sources.values()].find((s) => s.path === sourceTemplate.path);
      if (match && match.id !== id) throw new Error('Another source owns this webhook path');
      if (server.sources.has(id) && server.sources.get(id).path !== sourceTemplate.path)
        throw new Error('Webhook source ID belongs to another listener path');
      const source = server.registerSource({
        ...sourceTemplate,
        id,
        secret,
        requireSignature: true,
      });
      if (server.sources.get(source.id) !== source || !source.requireSignature)
        throw new Error('Webhook registration could not be confirmed');
      return {
        success: true,
        source: {
          id: source.id,
          path: source.path,
          name: source.name,
          signatureHeader: source.signatureHeader,
        },
      };
    },
  };
}

/** Mount on a long-lived provider. Restore configured sources before accepting
 * requests so a retry after restart can safely return its original receipt. */
export async function webhookHostOperations({ server, db, sources, listenerId }) {
  if (!listenerId || !server || !db || !sources)
    throw new Error('A scoped webhook listener, database and named sources are required');
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_webhook_sources(
    listener TEXT NOT NULL, tool TEXT NOT NULL, source_id TEXT NOT NULL,
    PRIMARY KEY(listener, tool), UNIQUE(listener, source_id)
  )`);
  const active = db.prepare(
    'SELECT source_id FROM kernel_webhook_sources WHERE listener=? AND tool=?',
  );
  const add = db.prepare(
    'INSERT INTO kernel_webhook_sources(listener,tool,source_id) VALUES(?,?,?) ON CONFLICT(listener,tool) DO NOTHING',
  );
  const ops = {};
  for (const [name, service] of Object.entries(sources)) {
    if (!isWebhookConfiguration(name)) throw new Error('Unknown webhook configuration tool');
    const operation = webhookOperation(name, { ...service, server });
    const previous = active.get(listenerId, name);
    if (previous) {
      if (previous.source_id !== service.id) throw new Error('Webhook source binding changed');
      const restored = await operation.execute({});
      if (restored.source.id !== service.id)
        throw new Error('Webhook source could not be restored');
    }
    ops[name] = async ({ args }) => {
      if (!server.isRunning) throw new Error('The configured webhook listener must be running');
      const { source } = await operation.execute(args);
      if (source.id !== service.id) throw new Error('Webhook source has a different identity');
      add.run(listenerId, name, source.id);
      if (active.get(listenerId, name)?.source_id !== source.id)
        throw new Error('Webhook registration could not be persisted');
      return { confirmed: true, reference: source.id, result: { success: true, source } };
    };
  }
  return ops;
}
