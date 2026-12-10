import { createExpressCheckout } from '../checkout/express.js';
import { addDecimals, multiplyDecimals, compareDecimals } from '../utils/exact-decimal.js';
import { loadDatabaseCtor } from '../a2a/store/sqlite.js';
import { scopedService } from '../tools/scoped-store.js';

export const checkoutCommands = new Set([
  'create_payment_link',
  'express_checkout',
  'agent_instant_checkout',
  'checkout_with_crypto',
  'revoke_payment_link',
]);

export async function prepareCheckout(name, args, ctx, config) {
  let existing = null;
  if (args.linkId) {
    const Db = loadDatabaseCtor();
    const stored = ctx.a2aStore?.db;
    if (!stored && (ctx.dbPath === ':memory:' || !ctx.dbPath || !Db))
      throw new Error('Unknown payment link in this store');
    const db = stored ?? new Db(ctx.dbPath, { readonly: true, fileMustExist: true });
    try {
      if (
        db.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='payment_links'").get()
      )
        existing = db
          .prepare('SELECT * FROM payment_links WHERE id=? OR short_code=? COLLATE NOCASE')
          .get(args.linkId, args.linkId);
    } finally {
      if (!stored) db.close();
    }
  }
  if (args.linkId && !existing) throw new Error('Unknown payment link in this store');
  const items = existing ? JSON.parse(existing.items) : args.items;
  const total = addDecimals(
    items.map((i) => multiplyDecimals(String(i.unitPrice), String(i.quantity))),
  );
  const currency = existing?.currency ?? args.currency ?? 'USD';
  const customerId = existing?.customer_id ?? args.customerId ?? config.customerId;
  if (existing?.customer_id && args.customerId && existing.customer_id !== args.customerId)
    throw new Error('Payment link belongs to a different customer');
  if (existing?.total_exact && compareDecimals(existing.total_exact, total) !== 0)
    throw new Error('Payment link price does not match its line items');
  const binding = {
    customer_id: customerId ?? null,
    currency,
    total,
    seller_wallet: config.sellerWallet ?? null,
    items: items.map((i) => ({
      sku: i.sku ?? null,
      quantity: i.quantity,
      unit_price: String(i.unitPrice),
    })),
  };
  return {
    binding,
    async execute(actual, identity) {
      const svc = await scopedService(ctx, 'checkout', async (store) =>
        createExpressCheckout(store),
      );
      if (name === 'create_payment_link')
        return { success: true, ...svc.createPaymentLink(actual) };
      if (name === 'revoke_payment_link') return svc.revokePaymentLink(actual.linkId);
      if (!customerId) throw new Error('A customer account is required for a purchased order');
      if (name === 'checkout_with_crypto' && !config.sellerWallet)
        throw new Error('A receiving wallet must be bound by the operator');
      const child = async (tool, params, index) => {
        const out = await ctx.executeKernelChild(tool, params, identity, index);
        if (!out.receiptId) throw new Error('The checkout child is missing its governed receipt');
        return out.result;
      };
      const id =
        name === 'agent_instant_checkout'
          ? (await child('create_payment_link', { items: actual.items, currency, customerId }, 0))
              .linkId
          : actual.linkId;
      const row = svc.claimConversion(id, identity.commandId, customerId, existing);
      const order = await child(
        'create_order',
        {
          customerId,
          currency,
          items: items.map((i, index) => ({
            name: i.name,
            sku: i.sku ?? 'payment-link-' + row.id + '-' + index,
            quantity: i.quantity,
            unitPrice: String(i.unitPrice),
          })),
        },
        1,
      );
      const orderId = order.order.id;
      const pay = await child(
        'create_payment',
        {
          orderId,
          currency,
          amount: total,
          method: name === 'express_checkout' ? (actual.paymentMethod ?? 'credit_card') : 'crypto',
        },
        2,
      );
      const paymentId = pay.payment?.id ?? pay.result?.id;
      if (!paymentId) throw new Error('Checkout payment is missing');
      let e = {};
      if (name === 'agent_instant_checkout') {
        const r = await child(
          'a2a_create_escrow',
          {
            buyerAddress: actual.buyerAgent,
            sellerAddress: actual.sellerAgent,
            amount: total,
            asset: config.asset ?? currency,
            network: config.network ?? 'set_chain',
          },
          3,
        );
        const escrowId = r.escrow?.id ?? r.result?.id;
        if (!escrowId) throw new Error('Checkout escrow is missing');
        e = { escrowId };
      }
      if (name === 'checkout_with_crypto') {
        const transfer = await child(
          'create_stablecoin_payment',
          {
            toAddress: config.sellerWallet,
            chain: actual.network,
            token: config.asset ?? currency,
            amount: total,
            orderId,
            customerId,
          },
          3,
        );
        e = { transfer: transfer.receipt.receipt_id };
        await child('complete_payment', { paymentId }, 4);
      }
      svc.finishConversion(row, identity.commandId, orderId, paymentId, customerId);
      return { success: true, linkId: row.id, orderId, paymentId, ...e };
    },
  };
}
export function checkoutSummary(name, result) {
  if (!result || result.success !== true) return null;
  if (name === 'revoke_payment_link')
    return result.link?.status === 'revoked' ? { linkId: result.link.id, status: 'revoked' } : null;
  if (name === 'create_payment_link')
    return result.linkId
      ? {
          linkId: result.linkId,
          shortCode: result.shortCode,
          total: result.total,
          status: result.status,
        }
      : null;
  return result.orderId && result.paymentId
    ? {
        orderId: result.orderId,
        paymentId: result.paymentId,
        linkId: result.linkId,
        ...(result.escrowId && { escrowId: result.escrowId }),
        ...(result.transfer && { transfer: result.transfer }),
      }
    : null;
}
