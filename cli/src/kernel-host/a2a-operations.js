import { requireScopedA2AStore } from '../tools/scoped-store.js';
import { createBillingExecutor } from '../a2a/billing-executor.js';
import { createEscrowService } from '../a2a/escrow.js';
import { createNotificationService } from '../a2a/notifications.js';
import { getKnownAssetDecimals, toSmallestUnitExact } from '../a2a/assets.js';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { resolveCommerceApi } from '../commerce.js';

export const a2aHostOperations = new Set([
  'a2a_billing_tick',
  'a2a_process_subscription_billing',
  'a2a_create_conditional_payment',
  'a2a_settle_conditional_payment',
  'a2a_send_notification',
  'a2a_configure_webhooks',
  'a2a_execute_split_payment',
]);
export function prepareA2a(name, args, ctx, scope, command) {
  const wallet = ctx.agentConfig?.walletAddress;
  if (!wallet || typeof ctx.executeKernelChild !== 'function')
    throw new Error('A scoped A2A wallet and governed child executor are required');
  const key = hostEffectDigest({ store: scope.store, tenant: scope.tenant, wallet });
  return {
    binding: { wallet, scope: key, webhook_signer: command.secretEnv ?? null },
    async execute(_, identity) {
      const store = requireScopedA2AStore(ctx),
        db = store.db,
        children = [];
      const child = async (name, args) => {
        const filtered = Object.fromEntries(
          Object.entries(args).filter(([, v]) => v !== undefined),
        );
        const out = await ctx.executeKernelChild(name, filtered, identity, children.length);
        if (!out.receiptId || !out.result?.success)
          throw new Error('Child operation did not finish');
        children.push(out.receiptId);
        return out.result;
      };
      const claimOnce = (subject) => {
        db.exec(
          'CREATE TABLE IF NOT EXISTS kernel_a2a_occurrences(scope TEXT,subject TEXT,parent TEXT NOT NULL,PRIMARY KEY(scope,subject))',
        );
        db.prepare('INSERT INTO kernel_a2a_occurrences VALUES(?,?,?)').run(
          key,
          subject,
          identity.commandId,
        );
      };
      let result;
      if (name === 'a2a_configure_webhooks' || name === 'a2a_send_notification') {
        const service = createNotificationService(store, { allowRedirects: false });
        if (name === 'a2a_configure_webhooks') {
          const secret = process.env[command.secretEnv];
          if (!secret || secret.length < 24)
            throw new Error('An operator-bound webhook signing secret is required');
          const result = await service.configureWebhooks({ ...args, secret });
          if (!result || store.getWebhookConfig(wallet)?.endpoint_url !== args.endpointUrl)
            throw new Error('Webhook configuration did not persist');
          return { wallet, configured: true };
        }
        const config = store.getWebhookConfig(args.recipientAddress);
        if (
          !config?.active ||
          !config.secret ||
          !command.allowedUrls?.includes(config.endpoint_url) ||
          (args.endpointUrl && args.endpointUrl !== config.endpoint_url)
        )
          throw new Error('Recipient has no approved authenticated webhook');
        const delivered = await service.sendNotification({
          ...args,
          endpointUrl: config.endpoint_url,
        });
        if (delivered.status !== 'delivered' || !delivered.id)
          throw new Error('Webhook delivery was not acknowledged');
        return { reference: delivered.id, delivered: true };
      }
      if (name === 'a2a_billing_tick' || name === 'a2a_process_subscription_billing') {
        const scoped = {
          getExpiredTrials: async (now) =>
            store.getExpiredTrials(now).filter((r) => r.subscriber_address === wallet),
          getDueSubscriptions: async (now) =>
            store.getDueSubscriptions(now).filter((r) => r.subscriber_address === wallet),
          updateSubscription: (id, updates) => {
            if (store.getSubscription(id)?.subscriber_address !== wallet)
              throw new Error('Subscription is outside scope');
            return store.updateSubscription(id, updates);
          },
        };
        const executor = createBillingExecutor(
          scoped,
          {
            async pay({ idempotencyKey, ...params }) {
              claimOnce(idempotencyKey);
              const r = await child('a2a_pay', { ...params, amount: String(params.amount) });
              if (!r.payment?.id && !r.reference)
                throw new Error('Billing payment record is missing');
              return { success: true, payment: { id: r.payment?.id ?? r.reference } };
            },
          },
          { sendNotification: (p) => child('a2a_send_notification', p) },
          { maxRetries: 1, requireConfirmation: true },
        );
        const cycle = await executor.tick();
        if (cycle.failed || !Number.isSafeInteger(cycle.billed))
          throw new Error('Billing cycle incomplete');
        result = {
          billed: cycle.billed,
          cancelled: cycle.cancelled,
          trialsActivated: cycle.trialsActivated,
          processed: cycle.billed + cycle.cancelled + cycle.trialsActivated,
        };
      } else if (name === 'a2a_create_conditional_payment') {
        const conditions = [...(args.conditions ?? [])];
        if (args.quoteId && !conditions.some((c) => c.type === 'seller_fulfilled'))
          conditions.push({ type: 'seller_fulfilled', quoteId: args.quoteId });
        const asset = args.asset ?? 'USDC',
          network = args.network ?? 'set_chain';
        const r = await child('a2a_create_escrow', { ...args, asset, network, conditions });
        const id = r.escrow?.id ?? r.result?.id;
        if (!id) throw new Error('Escrow creation is unconfirmed');
        if (ctx.agentConfig.sequencerClient) {
          const intent = await child('x402_create_payment_intent', {
            payerAddress: wallet,
            payeeAddress: args.sellerAddress,
            asset,
            network,
            amount: toSmallestUnitExact(args.amount, getKnownAssetDecimals(asset)).toString(),
          });
          store.updateEscrow(id, { intent_id: intent.intent.id });
        }
        await child('a2a_fund_escrow', { escrowId: id });
        result = {
          reference: id,
          escrow: { id, buyerAddress: wallet, sellerAddress: args.sellerAddress },
        };
      } else if (name === 'a2a_settle_conditional_payment') {
        const escrow = store.getEscrow(args.escrowId);
        if (
          !escrow ||
          escrow.buyer_address !== wallet ||
          !(await createEscrowService(store).checkConditions(escrow.id)).allMet
        )
          throw new Error('Escrow cannot be settled by this wallet');
        claimOnce('escrow:' + escrow.id);
        if (escrow.intent_id) {
          const intent = await resolveCommerceApi(ctx.commerce, 'x402').getIntent(escrow.intent_id);
          if (
            !intent ||
            intent.payerAddress !== wallet ||
            intent.payeeAddress !== escrow.seller_address ||
            String(intent.amountExact) !== String(escrow.amount)
          )
            throw new Error('Linked payment does not match the escrow');
          if (intent.status === 'pending' || intent.status === 'created')
            await child('x402_sign_intent', { intentId: intent.id });
          if (intent.status !== 'settled')
            await child('x402_settle_intent_onchain', { intentId: intent.id });
        }
        await child('a2a_release_escrow', { escrowId: escrow.id });
        result = { escrowId: escrow.id, status: 'released' };
      } else {
        const { createSplitPaymentService } = await import('../a2a/splits.js');
        const service = createSplitPaymentService(store);
        const split = await service.getSplitPayment(args.splitPaymentId);
        if (!split || split.senderAddress !== wallet)
          throw new Error('Split payment belongs to another wallet');
        claimOnce('split:' + args.splitPaymentId);
        const output = await service.executeSplitPayment(
          args.splitPaymentId,
          async (to, amount, asset, network) => {
            const r = await child('a2a_pay', { to, amount: String(amount), asset, network });
            if (!r.payment?.id && !r.reference) throw new Error('Split transfer was not confirmed');
            return r.payment ?? { id: r.reference, status: 'completed' };
          },
        );
        if (output.success !== true || output.splitPayment?.status !== 'completed')
          throw new Error('Split payment was not completed');
        result = { splitId: args.splitPaymentId, status: 'completed' };
      }
      return { ...result, child_receipts: children };
    },
  };
}
