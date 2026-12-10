import path from 'node:path';
import { checkSignerStorage } from './sync.js';
import { requireScopedA2AStore } from '../tools/scoped-store.js';
import { realpath, lstat } from 'node:fs/promises';
import { resolveCommerceApi } from '../commerce.js';
import { createSettlementService } from '../a2a/settlement.js';
import { createAgentRuntime } from '../a2a/agent-runtime.js';
import { signIntentWithLocalAgent } from '../tools/x402.js';
import { getDefaultPaymentToken, getChain } from '../chains/config.js';
import { hostEffectDigest } from '../kernel-host-digest.js';

export const chainPaymentOperations = new Set([
  'a2a_pay',
  'a2a_accept_quote',
  'a2a_pay_request',
  'create_stablecoin_payment',
  'x402_sign_intent',
  'x402_execute_agent_payment',
  'x402_settle_intent_onchain',
  'x402_record_incoming_settlement',
]);
export async function prepareChainPayment(name, args, ctx, scope, settings, command, toolDef) {
  const root = settings.sync?.projectRoot;
  if (!root) throw new Error('A scoped signer project is required');
  const configDir = path.join(root, '.stateset');
  const incoming = name === 'x402_record_incoming_settlement';
  const account = ctx.agentConfig?.agentId ?? scope.principal;
  const agentId =
    incoming && command.bindings?.payeeAgentId ? command.bindings.payeeAgentId : account;
  const wallet =
    incoming && agentId !== account ? command.sellerWallet : ctx.agentConfig?.walletAddress;
  if ((await realpath(configDir)) !== configDir || (await lstat(configDir)).mode & 0o077 || !wallet)
    throw new Error('Private scoped signer storage and a bound wallet are required');
  await checkSignerStorage(configDir, agentId);
  if (args.payeeAgentId && args.payeeAgentId !== agentId)
    await checkSignerStorage(configDir, args.payeeAgentId);
  for (const field of ['agentId', 'payerAgentId'])
    if (args[field] && args[field] !== agentId)
      throw new Error('Payer key belongs to another principal');
  if (
    args.payeeAgentId &&
    (name === 'x402_record_incoming_settlement'
      ? args.payeeAgentId !== agentId
      : args.payeeAgentId !== command.bindings?.payeeAgentId)
  )
    throw new Error('Payee key is outside the operator grant');
  if (
    args.signature ||
    args.publicKey ||
    (args.keyId !== undefined && args.keyId !== command.bindings?.keyId)
  )
    throw new Error('Only the bound signer may sign an intent');
  const getRecord = async () => {
    if (args.quoteId) return ctx.a2aStore.getQuote(args.quoteId);
    if (args.requestId) return ctx.a2aStore.getPaymentRequest(args.requestId);
    if (args.intentId)
      return await resolveCommerceApi(ctx.commerce, 'x402').getIntent(args.intentId);
    return null;
  };
  const record = await getRecord();
  if ((args.quoteId || args.requestId || args.intentId) && !record)
    throw new Error('Unknown payment document in this store');
  const payer = record?.payerAddress ?? record?.buyer_address ?? record?.payer_address;
  const receiver =
    record?.payeeAddress ??
    record?.seller_address ??
    record?.requester_address ??
    args.payeeAddress ??
    args.toAddress ??
    args.to;
  const exact = record?.amountExact ?? record?.total ?? record?.amount;
  if (
    record &&
    (name === 'x402_record_incoming_settlement' ? receiver !== wallet : payer && payer !== wallet)
  )
    throw new Error('Payment document belongs to another wallet');
  const rail = String(
    args.chain ?? args.network ?? record?.network ?? record?.accepted_networks?.[0] ?? 'set_chain',
  ).toLowerCase();
  const token = String(
    args.token ?? args.asset ?? record?.asset ?? getDefaultPaymentToken(rail)?.symbol ?? '',
  );
  if (
    !getChain(rail) ||
    !token ||
    (record?.network && String(record.network).toLowerCase() !== rail) ||
    (record?.asset && String(record.asset).toUpperCase() !== token.toUpperCase())
  )
    throw new Error('Settlement terms differ from the bound rail');
  if (
    [
      'create_stablecoin_payment',
      'x402_settle_intent_onchain',
      'x402_record_incoming_settlement',
    ].includes(name) &&
    !['dbPath', 'pricingPath', 'registryPath'].every(
      (k) => ctx.treasuryContextOptions?.[k] && path.isAbsolute(ctx.treasuryContextOptions[k]),
    )
  )
    throw new Error('A scoped treasury ledger, pricing file and token registry are required');
  const terms = (r) =>
    r
      ? hostEffectDigest([
          r.id,
          r.amountExact ?? r.total ?? r.amount ?? null,
          r.asset ?? null,
          r.network ?? r.accepted_networks ?? null,
          r.payerAddress ?? r.buyer_address ?? r.payer_address ?? null,
          r.payeeAddress ?? r.seller_address ?? r.requester_address ?? null,
          r.expires_at ?? null,
        ])
      : null;
  const digest = terms(record);
  return {
    binding: {
      configDir,
      wallet,
      agentId,
      rail,
      token,
      receiver: receiver ?? null,
      amount: exact === undefined ? null : String(exact),
      document_digest: digest,
      treasury: ctx.treasuryContextOptions ?? {},
    },
    async execute(actual, identity) {
      if (terms(await getRecord()) !== digest)
        throw new Error('The payment document changed after authorization');
      const settlement = createSettlementService({
        agentId,
        chainId: rail,
        tokenSymbol: token,
        configDir,
        simulate: false,
      });
      const addr = await settlement.getAddress();
      if (
        addr !== wallet &&
        !(addr.startsWith('0x') && addr.toLowerCase() === wallet.toLowerCase())
      )
        throw new Error('Signer key does not control the delegated wallet');
      if (name === 'x402_execute_agent_payment') {
        let index = 0;
        const children = [];
        async function child(tool, params) {
          const call = await ctx.executeKernelChild(
            tool,
            Object.fromEntries(Object.entries(params).filter(([, v]) => v !== undefined)),
            identity,
            index++,
          );
          if (!call.receiptId || !call.result?.success) throw new Error('A payment child failed');
          children.push(call.receiptId);
          return call.result;
        }
        let payee = actual.payeeAddress;
        if (actual.payeeAgentId) {
          const s = createSettlementService({
            agentId: actual.payeeAgentId,
            chainId: rail,
            configDir,
            simulate: false,
          });
          const derived = await s.getAddress();
          if (payee && payee !== derived) throw new Error('Payee account mismatch');
          payee = derived;
        }
        const create = await child('x402_create_payment_intent', {
          payerAddress: wallet,
          payeeAddress: payee,
          amount: actual.amount,
          asset: token,
          network: rail,
          description: actual.description,
          orderId: actual.orderId,
          cartId: actual.cartId,
          validitySeconds: actual.validitySeconds,
        });
        const intentId = create.intent.id;
        await child('x402_sign_intent', { intentId, agentId, keyId: actual.keyId, chain: rail });
        const send = await child('x402_settle_intent_onchain', {
          intentId,
          agentId,
          chain: rail,
          token,
        });
        if (actual.payeeAgentId && actual.recordIncoming !== false)
          await child('x402_record_incoming_settlement', {
            intentId,
            payeeAgentId: actual.payeeAgentId,
            chain: rail,
            token,
          });
        return { intentId, transaction: send.transaction, child_receipts: children };
      }
      if (name === 'x402_sign_intent') {
        const signed = await signIntentWithLocalAgent({
          commerce: ctx.commerce,
          intentId: actual.intentId,
          agentId,
          keyId: actual.keyId,
          chain: rail,
          configDir,
        });
        if (
          !signed?.signature ||
          signed.signed?.status !== 'signed' ||
          signed.signed?.id !== actual.intentId
        )
          throw new Error('Signing was not confirmed');
        return { intentId: actual.intentId, status: 'signed', publicKey: signed.publicKey };
      }
      if (name.startsWith('a2a_')) {
        const rt = createAgentRuntime({
          name: scope.principal,
          agentId,
          walletAddress: wallet,
          signingKey: ctx.agentConfig.signingKey,
          commerce: ctx.commerce,
          settlement,
          logger: () => {},
        });
        let r;
        try {
          r =
            name === 'a2a_pay'
              ? await rt.pay({
                  ...actual,
                  asset: token,
                  network: rail,
                  idempotencyKey: identity.idempotencyKey,
                })
              : name === 'a2a_pay_request'
                ? await rt.payRequest(actual.requestId, {
                    amount: actual.amount,
                    idempotencyKey: identity.idempotencyKey,
                  })
                : await rt.acceptQuote(actual.quoteId);
        } finally {
          rt.destroy();
        }
        if (
          r.success === false ||
          r.payment?.status !== 'completed' ||
          !r.payment.txHash ||
          r.payment.simulated === true
        )
          throw new Error('A2A transfer was not confirmed');
        return {
          reference: r.payment.id,
          payment: { id: r.payment.id, status: r.payment.status, txHash: r.payment.txHash },
          ...(actual.quoteId ? { quoteId: actual.quoteId } : {}),
          ...(actual.requestId ? { requestId: actual.requestId } : {}),
        };
      }
      if (name === 'x402_settle_intent_onchain' || incoming) {
        if (!incoming && record.status !== 'signed')
          throw new Error('Only a signed unsettled intent can be dispatched');
        const db = requireScopedA2AStore(ctx).db;
        db.exec(
          'CREATE TABLE IF NOT EXISTS kernel_onchain_intent_dispatch(intent_id TEXT PRIMARY KEY,parent_command TEXT NOT NULL)',
        );
        // A different caller key must never transfer funds again for the same ambiguous intent.
        db.prepare('INSERT INTO kernel_onchain_intent_dispatch VALUES(?,?)').run(
          incoming ? 'incoming:' + record.id : record.id,
          identity.commandId,
        );
      }
      const r = await toolDef.handler({
        ...ctx,
        params: actual,
        allowApply: true,
        kernelChainConfig: { configDir },
        resolveTreasuryAgentId: async () => agentId,
        extra: identity,
      });
      const tx = r.txHash ?? r.settlement?.txHash;
      if (
        !r.success ||
        !tx ||
        r.simulated === true ||
        r.settlement?.simulated === true ||
        (name !== 'x402_record_incoming_settlement' &&
          (r.confirmations ?? r.settlement?.confirmations ?? 0) < 1)
      )
        throw new Error('Settlement was not confirmed');
      return {
        transaction: tx,
        asset: token,
        network: rail,
        reference: r.intentId ?? args.intentId ?? tx,
      };
    },
  };
}
