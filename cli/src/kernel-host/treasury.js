import path from 'node:path';
import { randomUUID } from 'node:crypto';
import { open, unlink, rename, lstat, realpath, writeFile } from 'node:fs/promises';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { TreasuryStore } from '../treasury/store.js';
import { resolveToken } from '../treasury/index.js';
import { loadTokenRegistry, upsertToken } from '../treasury/registry.js';
import { isStablecoinSymbol } from '../treasury/pricing.js';
import { getDefaultPaymentToken } from '../chains/config.js';
import { toSmallestUnitExact, fromSmallestUnitExact } from '../a2a/assets.js';
import { parseDecimal } from '../utils/exact-decimal.js';

export async function prepareTreasury(name, args, ctx, scope, command) {
  const { dbPath, registryPath } = ctx.treasuryContextOptions ?? {};
  if (!dbPath || !registryPath || !path.isAbsolute(dbPath) || !path.isAbsolute(registryPath))
    throw new Error('A scoped treasury database and registry are required');
  for (const file of [dbPath, registryPath]) {
    const parent = path.dirname(file),
      dir = await lstat(parent);
    if ((await realpath(parent)) !== parent || !dir.isDirectory() || dir.mode & 0o022)
      throw new Error('Unsafe treasury directory');
    try {
      const st = await lstat(file);
      if (!st.isFile() || st.nlink !== 1 || st.mode & 0o022)
        throw new Error('Unsafe treasury file');
    } catch (err) {
      if (err.code !== 'ENOENT') throw err;
    }
  }
  const identity = command.bindings?.agentId ?? scope.principal;
  if (
    (args.agentId && args.agentId !== identity) ||
    (args.issuerAgentId && args.issuerAgentId !== identity)
  )
    throw new Error('The treasury agent must match the delegated identity');
  const registry = await loadTokenRegistry(registryPath),
    chain = args.chainId;
  const target =
    name === 'treasury_register_token'
      ? null
      : resolveToken(chain, args.toToken ?? args.token, registry);
  const source =
    name === 'treasury_buy'
      ? resolveToken(chain, args.fromToken ?? getDefaultPaymentToken(chain)?.symbol, registry)
      : null;
  if (name === 'treasury_buy' && (!target || !source || !isStablecoinSymbol(source.symbol)))
    throw new Error('Unsupported swap token pair');
  const price =
    name === 'treasury_buy'
      ? String(args.priceUsd ?? target.priceUsd ?? (isStablecoinSymbol(target.symbol) ? '1' : ''))
      : null;
  const slippage = name === 'treasury_buy' ? parseDecimal(args.slippagePct ?? '1') : null;
  const bound = {
    dbPath,
    registryPath,
    scope,
    source: source?.symbol ?? null,
    target: target?.symbol ?? null,
    price,
    token_definitions: hostEffectDigest([source, target]),
  };
  return {
    binding: bound,
    async execute(_, execution) {
      const lock = registryPath + '.kernel-lock',
        handle = await open(lock, 'wx', 0o600);
      let store;
      try {
        const latest = await loadTokenRegistry(registryPath);
        if (name === 'treasury_register_token') {
          const { symbol, chainId, decimals, address, priceUsd, issuerAgentId } = args;
          const next = upsertToken(latest, {
            symbol,
            chainId,
            decimals,
            address: address ?? null,
            priceUsd: priceUsd ?? null,
            issuerAgentId: issuerAgentId ?? null,
          });
          const temp = registryPath + '.' + randomUUID() + '.tmp';
          try {
            await writeFile(temp, JSON.stringify(next, null, 2), { flag: 'wx', mode: 0o600 });
            await rename(temp, registryPath);
          } finally {
            await unlink(temp).catch((e) => {
              if (e.code !== 'ENOENT') throw e;
            });
          }
          return { token: symbol.toUpperCase(), chain: chainId, decimals };
        }
        if (
          !target ||
          hostEffectDigest(target) !==
            hostEffectDigest(resolveToken(chain, target.symbol, latest)) ||
          (source &&
            hostEffectDigest(source) !==
              hostEffectDigest(resolveToken(chain, source.symbol, latest)))
        )
          throw new Error('Treasury asset changed after authorization');
        // SQLite inherits the process umask for a new database. Create the ledger with
        // private permissions before it can become visible to another local account.
        const ledger = await open(dbPath, 'a', 0o600);
        await ledger.close();
        store = new TreasuryStore({ dbPath });
        store.init();
        if (store.backend !== 'sqlite')
          throw new Error('Transactional treasury storage is required');
        return store.db
          .transaction(() => {
            const record = (token, units, direction, ref, metadata) =>
              store.record({
                event_id: randomUUID(),
                agent_id: identity,
                chain_id: chain,
                token_symbol: token.symbol,
                token_address: token.address ?? null,
                token_decimals: token.decimals,
                direction,
                amount_smallest: units.toString(),
                amount_display: fromSmallestUnitExact(units, token.decimals),
                tx_id: args.txId ?? null,
                related_event_id: ref,
                request_id: execution.commandId,
                tool_name: name,
                source: 'kernel',
                metadata,
              });
            if (name === 'treasury_deposit') {
              const units = toSmallestUnitExact(args.amount, target.decimals);
              if (units <= 0n) throw new Error('Amount must be positive');
              if (
                args.txId &&
                store.db
                  .prepare(
                    'SELECT 1 FROM treasury_transactions WHERE agent_id=? AND chain_id=? AND token_symbol=? AND tx_id=? AND direction=?',
                  )
                  .get(identity, chain, target.symbol, args.txId, 'deposit')
              )
                throw new Error('Treasury transaction already recorded');
              const r = record(target, units, 'deposit', null, {
                fromAddress: args.fromAddress ?? null,
              });
              return {
                reference: r.event_id,
                agentId: identity,
                asset: target.symbol,
                amount: r.amount_display,
              };
            }
            const units = toSmallestUnitExact(args.amount, source.decimals);
            const balance = store.getBalance({
              agentId: identity,
              chainId: chain,
              tokenSymbol: source.symbol,
              tokenDecimals: source.decimals,
            });
            const p = parseDecimal(price),
              pctScale = 10n ** BigInt(slippage.scale);
            if (
              units <= 0n ||
              p.units <= 0n ||
              units > balance.balanceSmallest ||
              slippage.units > 100n * pctScale
            )
              throw new Error('Invalid price, amount or treasury balance');
            const output =
              (units *
                10n ** BigInt(target.decimals + p.scale) *
                (100n * pctScale - slippage.units)) /
              (10n ** BigInt(source.decimals) * p.units * 100n * pctScale);
            if (output <= 0n) throw new Error('Swap output is below one token unit');
            const ref = randomUUID();
            const out = record(source, units, 'swap_out', ref, {
              toToken: target.symbol,
              priceUsd: price,
            });
            const received = record(target, output, 'swap_in', ref, {
              fromToken: source.symbol,
              priceUsd: price,
            });
            return {
              swapId: ref,
              from: { asset: source.symbol, amount: out.amount_display },
              to: { asset: target.symbol, amount: received.amount_display },
            };
          })
          .immediate();
      } finally {
        store?.close();
        await handle.close();
        await unlink(lock);
      }
    },
  };
}
