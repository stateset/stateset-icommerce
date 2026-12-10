import { resolveCommerceApi } from '../commerce.js';

export const x402LedgerOperations = new Set([
  'x402_create_payment_intent',
  'x402_credit_deposit',
  'x402_credit_debit',
]);
export async function runX402Ledger(tool, args, ctx, execution) {
  const { amount, ...rest } = args;
  if (!/^\d+$/.test(amount) || BigInt(amount) <= 0n || BigInt(amount) > 9223372036854775807n)
    throw new Error('Amount must be a positive signed-64-bit smallest-unit integer');
  const api = resolveCommerceApi(ctx.commerce, 'x402');
  const input = { ...rest, amountExact: amount };
  const canonical = BigInt(amount).toString();
  if (tool === 'x402_create_payment_intent') {
    const intent = await api.createIntent({ ...input, idempotencyKey: execution.idempotencyKey });
    if (
      !intent?.id ||
      intent.amountExact !== canonical ||
      !intent.signingHash ||
      intent.payerAddress !== args.payerAddress ||
      intent.payeeAddress !== args.payeeAddress
    )
      throw new Error('Intent creation was not confirmed');
    return {
      intent: {
        id: intent.id,
        status: intent.status,
        payerAddress: intent.payerAddress,
        payeeAddress: intent.payeeAddress,
        amount: intent.amountExact,
        asset: intent.asset,
        network: intent.network,
        signingHash: intent.signingHash,
      },
    };
  }
  const credit = tool === 'x402_credit_deposit';
  const txn = await (credit ? api.creditAccount(input) : api.debitAccount(input));
  if (
    !txn?.id ||
    txn.payerAddress !== args.payerAddress ||
    txn.amountExact !== canonical ||
    txn.direction !== (credit ? 'credit' : 'debit') ||
    !/^\d+$/.test(txn.balanceAfterExact)
  )
    throw new Error('Credit ledger entry was not confirmed');
  return {
    transaction: {
      id: txn.id,
      accountId: txn.accountId,
      direction: txn.direction,
      amount: txn.amountExact,
      balanceAfter: txn.balanceAfterExact,
    },
  };
}
