// Fetch-compatible handler for an operator's host-effect provider. Mount it behind
// HTTPS with a bearer credential specific to this tenant, store and principal.
import { createHash, createPrivateKey, sign, timingSafeEqual } from 'node:crypto';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { stripeReconciliationOperations } from './stripe-reconciliation.js';
export { webhookHostOperations } from './webhooks.js';
export { WebhookServer } from '../webhooks/server.js';
export {
  a2aAutomationHostOperations,
  A2A_AUTOMATION_PROVIDER_COMMANDS,
} from './a2a-automation-provider.js';
import { prepareFiles } from './files.js';
import { prepareBackupProof } from './backup-proof.js';
import { hostToolDomains, requiresEndpoint } from './tools.js';

const protocol = 'stateset.host-effect.v1';
const err = (code) =>
  new Response(JSON.stringify({ error: code }), {
    status: code,
    headers: { 'content-type': 'application/json' },
  });
const hash = (s) => createHash('sha256').update(s).digest();
const id = /^[A-Za-z0-9_@.+:/=-]{1,256}$/;
async function bodyOf(request) {
  if (!request.body) throw new Error('Empty request');
  const chunks = [];
  let bytes = 0;
  for await (const chunk of request.body) {
    bytes += chunk.length;
    if (bytes > 1_048_576) throw new Error('Request too large');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export function createHostProviderHandler({
  providerId,
  scope,
  token,
  signingKey,
  db,
  operations,
  fileRoots,
  dbPath,
}) {
  if (
    !scope?.principal ||
    !scope?.tenant ||
    !scope?.store ||
    !providerId ||
    typeof token !== 'string' ||
    token.length < 24
  )
    throw new TypeError('An authenticated scoped provider configuration is required');
  const key = createPrivateKey(signingKey);
  if (key.asymmetricKeyType !== 'ed25519') throw new Error('Expected an Ed25519 signing key');
  const registered = new Map();
  for (const [name, op] of Object.entries(operations)) {
    if (!Object.hasOwn(hostToolDomains, name) || requiresEndpoint(name) || typeof op !== 'function')
      throw new TypeError('Invalid provider operation');
    registered.set(name, op);
  }
  const scopeDigest = hostEffectDigest(scope);
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_provider_dispatches(
    scope_digest TEXT NOT NULL, tool TEXT NOT NULL, idempotency_key TEXT NOT NULL,
    command_id TEXT NOT NULL, request_digest TEXT NOT NULL, completed_response TEXT,
    PRIMARY KEY(scope_digest,tool,idempotency_key), UNIQUE(scope_digest,command_id)
  )`);
  const claim = db.prepare(
    'INSERT INTO kernel_provider_dispatches(scope_digest,tool,idempotency_key,command_id,request_digest) VALUES(?,?,?,?,?) ON CONFLICT DO NOTHING',
  );
  const get = db.prepare(
    'SELECT request_digest,completed_response FROM kernel_provider_dispatches WHERE scope_digest=? AND tool=? AND idempotency_key=?',
  );
  const settle = db.prepare(
    'UPDATE kernel_provider_dispatches SET completed_response=? WHERE scope_digest=? AND tool=? AND idempotency_key=? AND request_digest=? AND completed_response IS NULL',
  );
  return async (request) => {
    if (
      request.method !== 'POST' ||
      !timingSafeEqual(hash(request.headers.get('authorization') ?? ''), hash('Bearer ' + token))
    )
      return err(403);
    let input;
    try {
      input = await bodyOf(request);
    } catch {
      return err(400);
    }
    const { tool, idempotency_key: idem, command_id: commandId, intent, args } = input ?? {};
    let digest;
    try {
      if (
        input.protocol !== protocol ||
        input.provider !== providerId ||
        hostEffectDigest(input.scope) !== scopeDigest ||
        !registered.has(tool) ||
        !id.test(commandId) ||
        typeof commandId !== 'string' ||
        typeof idem !== 'string' ||
        !idem.length ||
        idem.length > 255 ||
        request.headers.get('idempotency-key') !== idem ||
        intent?.effect?.tool !== tool ||
        !/^[0-9a-f]{64}$/.test(intent.context_digest) ||
        hostEffectDigest(args) !== intent.args_digest
      )
        return err(403);
      digest = hostEffectDigest(input);
    } catch {
      return err(400);
    }
    const params = [scopeDigest, tool, idem];
    if (!claim.run(...params, commandId, digest).changes) {
      const existing = get.get(...params);
      if (existing?.request_digest !== digest) return err(409);
      if (!existing.completed_response) return err(409);
      return new Response(existing.completed_response, {
        headers: { 'content-type': 'application/json' },
      });
    }
    try {
      const files = await prepareFiles(tool, args, fileRoots, dbPath);
      if (hostEffectDigest(files.inputs) !== hostEffectDigest(intent.effect.file_checksums ?? {}))
        return err(409);
      await files.recheck();
      const proveBackup =
        tool === 'backup_database'
          ? await prepareBackupProof(files.changes.backupPath, dbPath)
          : null;
      const outcome = await registered.get(tool)({
        args: { ...args, ...files.changes },
        scope: structuredClone(scope),
        commandId,
        idempotencyKey: idem,
        intent,
      });
      if (
        outcome?.confirmed !== true ||
        !id.test(outcome.reference) ||
        typeof outcome.reference !== 'string' ||
        !outcome.result ||
        outcome.result.success === false ||
        outcome.result.error ||
        outcome.result.preview ||
        outcome.result.dryRun
      )
        return err(409);
      if (proveBackup) {
        await files.recheck();
        await proveBackup(outcome);
      }
      const acknowledgement = {
        protocol,
        status: 'completed',
        reference: outcome.reference,
        request_digest: digest,
        result_digest: hostEffectDigest(outcome.result),
      };
      const signature = sign(
        null,
        Buffer.from(protocol + '\n' + hostEffectDigest(acknowledgement)),
        key,
      ).toString('base64');
      const content = JSON.stringify({ acknowledgement, signature, result: outcome.result });
      if (
        Buffer.byteLength(content) > 1_048_576 ||
        settle.run(content, ...params, digest).changes !== 1
      )
        return err(409);
      return new Response(content, { headers: { 'content-type': 'application/json' } });
    } catch {
      // The provider may already have acted. Retain the dispatch claim across
      // exceptions and restarts until an operator reconciles the provider record.
      return err(409);
    }
  };
}

// Reuse the established rail (including its provider idempotency key, native payment
// mirror and optional ledger reconciliation). Only publicly safe IDs/status are returned.
export function stripeHostOperations(rail) {
  async function run(op, args, commandId, idempotencyKey) {
    const opts = { idempotencyKey, actor: 'kernel:' + commandId };
    let response;
    if (op === 'create_payment_intent') {
      if (args.providerId && args.providerId !== 'stripe') throw new Error('Provider mismatch');
      response = await rail.createCharge({
        ...opts,
        amount: args.amount,
        currency: args.currency,
        orderId: args.orderId,
        customerId: args.customerId,
        paymentMethod: args.paymentMethodId,
        captureMethod: args.captureMethod,
        metadata: args.metadata,
      });
    } else {
      const target = { ...opts, paymentIntentId: args.intentId };
      if (op === 'capture_payment_intent')
        response = await rail.captureCharge({ ...target, amount: args.amount });
      if (op === 'cancel_payment_intent')
        response = await rail.cancelCharge({ ...target, cancellationReason: args.reason });
      if (op === 'refund_payment_intent')
        response = await rail.refundCharge({ ...target, amount: args.amount, reason: args.reason });
    }
    const object = op === 'refund_payment_intent' ? response.stripeRefund : response.paymentIntent;
    const expected = op === 'cancel_payment_intent' ? 'canceled' : 'succeeded';
    const complete =
      op === 'create_payment_intent'
        ? [
            'requires_payment_method',
            'requires_confirmation',
            'requires_action',
            'requires_capture',
            'processing',
            'succeeded',
          ].includes(object?.status)
        : object?.status === expected;
    if (
      !complete ||
      !object.id ||
      !response.payment?.id ||
      (op !== 'create_payment_intent' &&
        (op === 'refund_payment_intent' ? object.payment_intent : object.id) !== args.intentId)
    )
      return { confirmed: false };
    return {
      confirmed: true,
      reference: object.id,
      result: {
        success: true,
        provider: 'stripe',
        reference: object.id,
        paymentId: response.payment.id,
        status: object.status,
      },
    };
  }
  return {
    ...stripeReconciliationOperations(rail),
    ...Object.fromEntries(
      [
        'create_payment_intent',
        'capture_payment_intent',
        'cancel_payment_intent',
        'refund_payment_intent',
      ].map((op) => [
        op,
        ({ args, commandId, idempotencyKey }) => run(op, args, commandId, idempotencyKey),
      ]),
    ),
  };
}

export { easyPostHostOperations, stripeTaxHostOperations } from './fulfillment-provider.js';
export {
  shippoHostOperations,
  avalaraTaxHostOperations,
  taxJarHostOperations,
  reconcileUncertainProviderDispatch,
  createLiveFulfillmentOperations,
} from './live-adapters.js';

export { createHostScheduleWorker } from './schedules.js';
export { agentReceiptHostOperations } from './receipt-provider.js';
