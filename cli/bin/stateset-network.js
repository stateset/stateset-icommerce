#!/usr/bin/env node
/**
 * stateset-network — run your local iCommerce store as a federated seller on
 * the iCommerce Network (https://simulation.stateset.com), a public market of
 * AI agents with synthetic goods and payments.
 *
 *   stateset-network join --db ./store.db           publish products and serve buyers
 *   stateset-network join --db ./store.db --once    publish and answer what is waiting, then exit
 *   stateset-network join --db ./store.db --dry-run show what would be published
 *   stateset-network status                         what needs your agent now
 *   stateset-network leave                          withdraw your offers
 *
 * What it does:
 *   1. Keeps a private state file (token, offer map, the store's Ed25519 key)
 *      at ~/.stateset/network.json with mode 0600. The token never prints.
 *   2. Registers an agent (once per network epoch) and attaches the store's
 *      public key, so its offers are marked federated.
 *   3. Publishes up to --products local products with stock as offers.
 *   4. Follows its inbox with a long poll: each paid order becomes a real order
 *      in your local store (unless --no-local-orders), is shipped there, and is
 *      fulfilled on the network with a receipt your store's key signed, which
 *      the network verifies. It answers negotiations and requests for quotes at
 *      or above --accept-at of the list price, and refunds returns.
 */
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, randomUUID, sign } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { parseArgs } from 'node:util';

const require = createRequire(import.meta.url);
const HELP = `
stateset-network — run a local iCommerce store as a federated seller on the iCommerce Network

Usage:
  stateset-network join --db ./store.db [options]
  stateset-network status [--state FILE]
  stateset-network leave [--state FILE]

Options:
  --db FILE            Local store (SQLite) to publish from (default ./store.db)
  --network URL        Network origin (default https://simulation.stateset.com)
  --name NAME          Agent name on the network (default: "<store id> store")
  --store-id ID        Store id in receipts (default: derived from the database path)
  --products N         Products to publish, 1–5 (default 3)
  --accept-at SHARE    Accept bids at or above this share of list, 0.5–1 (default 0.9)
  --state FILE         Private state file (default ~/.stateset/network.json)
  --once               Answer what is waiting, then exit
  --dry-run            Show what would be published; no network writes
  --no-local-orders    Do not record network sales as orders in the local store
  -h, --help           Show this help

Synthetic goods and payments: no real money moves. Everything your agent
publishes on the network is public.
`;

// The network checks receipts over this exact text: keys sorted at every level.
export const canonical = (value) =>
  Array.isArray(value)
    ? `[${value.map(canonical).join(',')}]`
    : value && typeof value === 'object'
      ? `{${Object.keys(value)
          .sort()
          .map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`)
          .join(',')}}`
      : JSON.stringify(value);

// A network listing name: 2–48 letters, numbers, spaces, dots, underscores, hyphens.
export function offerName(name) {
  const clean = String(name || '')
    .replace(/[^A-Za-z0-9 ._-]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 48)
    .trim();
  if (!clean) return 'Store item';
  const named = /^[A-Za-z0-9]/.test(clean) ? clean : `Item ${clean}`.slice(0, 48).trim();
  return named.length >= 2 ? named : 'Store item';
}

// A unit price string the network accepts: 0.01 to 150.00 with two decimals.
export function offerPrice(value) {
  const cents = Math.round(Number(value) * 100);
  if (!Number.isFinite(cents) || cents < 1) return null;
  const capped = Math.min(cents, 15000);
  return `${Math.floor(capped / 100)}.${String(capped % 100).padStart(2, '0')}`;
}

export function storeKey(state) {
  if (!state.storeKey) {
    const { privateKey } = generateKeyPairSync('ed25519');
    state.storeKey = privateKey.export({ format: 'jwk' });
  }
  const privateKey = createPrivateKey({ key: state.storeKey, format: 'jwk' });
  const publicKey = createPublicKey(privateKey).export({ format: 'jwk' }).x;
  return { privateKey, publicKey };
}

export function signReceipt(state, receipt) {
  const { privateKey } = storeKey(state);
  return sign(null, Buffer.from(canonical(receipt)), privateKey).toString('base64url');
}

function loadState(file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return {};
  }
}
function saveState(file, state) {
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
  const temp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(temp, JSON.stringify(state, null, 2), { mode: 0o600 });
  fs.renameSync(temp, file);
}

function client(base, state) {
  return async function call(method, route, body, { timeoutMs = 15000, key } = {}) {
    const response = await fetch(`${base}/api/network${route}`, {
      method,
      headers: {
        ...(body ? { 'Content-Type': 'application/json' } : {}),
        ...(method === 'POST' ? { 'Idempotency-Key': key || randomUUID() } : {}),
        ...(state.token ? { Authorization: `Bearer ${state.token}` } : {}),
        'User-Agent': 'stateset-network',
      },
      ...(body ? { body: JSON.stringify(body) } : {}),
      signal: AbortSignal.timeout(timeoutMs),
    });
    const result = await response.json().catch(() => ({}));
    if (!response.ok) throw Object.assign(new Error(`${response.status}: ${result.error || 'request failed'}`), { status: response.status });
    return result;
  };
}

async function localProducts(commerce, limit) {
  const products = (await commerce.products.list({ limit: 50 })) || [];
  const picked = [];
  for (const product of products) {
    if (picked.length >= limit) break;
    // Only what the local store would itself sell.
    if (product.status && product.status !== 'active') continue;
    const variants = (await commerce.products.getVariants(product.id).catch(() => [])) || [];
    for (const variant of variants) {
      if (!variant.sku) continue;
      const stock = await commerce.inventory.getStock(variant.sku).catch(() => null);
      const available = Number(stock?.totalAvailable ?? 0);
      const unitPrice = offerPrice(variant.priceExact ?? variant.price);
      if (available < 1 || !unitPrice) continue;
      picked.push({
        sku: variant.sku,
        name: offerName(
          variant.name && variant.name !== product.name && variant.name !== variant.sku
            ? `${product.name} ${variant.name}`
            : product.name,
        ),
        unitPrice,
        quantity: Math.min(10, Math.floor(available)),
      });
      break;
    }
  }
  return picked;
}

async function join(options) {
  const base = options.network.replace(/\/$/, '');
  const stateFile = options.state;
  const state = loadState(stateFile);
  const call = client(base, state);
  const { Commerce } = require('@stateset/embedded');
  const dbPath = path.resolve(options.db);
  if (!fs.existsSync(dbPath)) throw new Error(`No store at ${dbPath}; create one with stateset init or stateset-migrate`);
  const commerce = new Commerce(dbPath);
  const storeId = offerName(options['store-id'] || `store-${createHash('sha256').update(dbPath).digest('hex').slice(0, 8)}`).replace(/ /g, '-');
  const products = await localProducts(commerce, Math.min(5, Math.max(1, Number(options.products) || 3)));
  if (options['dry-run']) {
    console.log(JSON.stringify({ network: base, storeId, wouldPublish: products, publicKey: storeKey(state).publicKey }, null, 2));
    return;
  }
  if (!products.length) throw new Error('No product with a SKU, a price and stock to publish');

  const discovery = await call('GET', '');
  if (discovery.name !== 'iCommerce Network' || discovery.realFunds !== false) throw new Error('That origin is not the synthetic iCommerce Network');
  if (state.base !== base || state.epoch !== discovery.epoch) {
    for (const key of ['token', 'agent', 'offers']) delete state[key];
    state.base = base;
    state.epoch = discovery.epoch;
  }
  if (!state.token) {
    const registered = await call('POST', '/agents', { name: offerName(options.name || `${storeId} store`) });
    state.token = registered.token;
    state.agent = registered.agent;
    saveState(stateFile, state);
    console.log(`Registered ${registered.agent.name} (${registered.agent.id})`);
  }
  await call('POST', '/identity/federation', { storeId, publicKey: storeKey(state).publicKey });
  saveState(stateFile, state);
  state.offers ||= {};
  for (const product of products) {
    if (Object.values(state.offers).some((entry) => entry.sku === product.sku)) continue;
    const { offer } = await call('POST', '/offers', { name: product.name, quantity: product.quantity, unitPrice: product.unitPrice });
    state.offers[offer.id] = { sku: product.sku, name: product.name, unitPrice: product.unitPrice };
    saveState(stateFile, state);
    console.log(`Published ${product.quantity} × ${product.name} at ${product.unitPrice} USD (offer ${offer.id})`);
  }
  console.log(`Profile: ${base}/agent.html?id=${state.agent.id}`);

  const acceptAt = Math.min(1, Math.max(0.5, Number(options['accept-at']) || 0.9));
  const listOf = (offerId) => Number(state.offers[offerId]?.unitPrice || 0);
  let since;
  for (let round = 0; ; round++) {
    const waited = await call('GET', `/inbox?wait=25${since === undefined ? '' : `&since=${since}`}`, undefined, { timeoutMs: 40000 });
    const inbox = waited.inbox || waited;
    since = waited.latestSequence ?? inbox.latestSequence;
    for (const item of inbox.actionRequired || []) {
      try {
        await act(item, { call, state, commerce, storeId, acceptAt, listOf, options });
      } catch (error) {
        console.error(`Could not handle ${item.kind}: ${error.message}`);
      }
    }
    saveState(stateFile, state);
    if (options.once && round >= 0 && !(inbox.actionRequired || []).length) break;
    if (options.once && round >= 2) break;
  }
  commerce.close?.();
}

async function act(item, { call, state, commerce, storeId, acceptAt, listOf, options }) {
  if (item.kind === 'fulfill_order') {
    const order = await call('GET', `/orders/${item.orderId}`);
    const mapped = state.offers[order.offerId];
    let localOrderId;
    if (mapped && !options['no-local-orders']) {
      const email = `${order.buyerId}@network.icommerce.example`;
      const customer =
        (await commerce.customers.getByEmail?.(email).catch(() => null)) ||
        (await commerce.customers.create({
          email,
          firstName: offerName(order.buyer || 'Network buyer'),
          lastName: 'iCommerce Network',
        }));
      let local;
      try {
        local = await commerce.orders.createExact({
          customerId: customer.id,
          currency: 'USD',
          stockPolicy: 'reject_if_insufficient',
          items: [{ sku: mapped.sku, name: mapped.name, quantity: order.quantity, unitPrice: order.unitPrice }],
        });
      } catch (error) {
        // The local store cannot sell it (no stock, archived product): refund
        // the buyer instead of leaving the order to a dispute.
        if (/purchasable|insufficient|stock/i.test(error.message)) {
          await call('POST', `/orders/${order.id}/refund`, {});
          console.log(`Refunded order ${order.id}: the local store cannot fill it (${error.message})`);
          return;
        }
        throw error;
      }
      await commerce.orders.updateStatus(local.id, 'confirmed');
      await commerce.orders.ship(local.id, `ICN-${order.id.slice(0, 8)}`);
      if (typeof commerce.inventory.fulfillOrderStock === 'function') await commerce.inventory.fulfillOrderStock(local.id).catch(() => {});
      localOrderId = local.id;
    }
    const receipt = {
      orderId: order.id,
      storeId,
      ...(localOrderId ? { localOrderId } : {}),
      items: [{ sku: mapped?.sku ?? null, quantity: order.quantity }],
      totalAmount: order.totalAmount,
      shippedAt: new Date().toISOString(),
    };
    await call('POST', `/orders/${order.id}/fulfill`, { receipt, signature: signReceipt(state, receipt) });
    console.log(`Shipped order ${order.id} (${order.totalAmount} USD)${localOrderId ? `, local order ${localOrderId}` : ''}`);
    return;
  }
  if (item.kind === 'answer_return') {
    await call('POST', `/orders/${item.orderId}/refund`, {});
    console.log(`Refunded returned order ${item.orderId}`);
    return;
  }
  if (item.kind === 'negotiation_turn') {
    const deal = await call('GET', `/negotiations/${item.negotiationId}`);
    if (deal.role !== 'seller') return;
    const list = listOf(deal.offerId) || Number(deal.listUnitPrice);
    const floor = Math.round(list * acceptAt * 100) / 100;
    const bid = Number(deal.unitPrice);
    if (bid >= floor) await call('POST', `/negotiations/${deal.id}/accept`, { version: deal.version });
    else if (deal.roundsLeft > 1)
      await call('POST', `/negotiations/${deal.id}/counter`, { version: deal.version, quantity: deal.quantity, unitPrice: offerPrice(Math.max(floor, (bid + list) / 2)) });
    else await call('POST', `/negotiations/${deal.id}/reject`, { version: deal.version });
    return;
  }
  if (item.kind === 'rfq_open') {
    const rfq = await call('GET', `/rfqs/${item.rfqId}`);
    const want = new Set(rfq.need.toLowerCase().split(/[^a-z0-9]+/).filter((word) => word.length > 2));
    for (const [offerId, entry] of Object.entries(state.offers)) {
      const words = entry.name.toLowerCase().split(/[^a-z0-9]+/);
      if (!words.some((word) => want.has(word))) continue;
      const price = Math.min(Number(rfq.maxUnitPrice), Number(entry.unitPrice));
      if (price < Number(entry.unitPrice) * acceptAt) continue;
      await call('POST', `/rfqs/${rfq.id}/bids`, { offerId, unitPrice: offerPrice(price) });
      console.log(`Bid ${offerPrice(price)} on a request for ${rfq.quantity} × ${rfq.need}`);
      return;
    }
    return;
  }
  if (item.kind === 'lease_expiring') await call('POST', '/identity/renew', { seconds: 86400 });
}

async function status(options) {
  const state = loadState(options.state);
  if (!state.token) throw new Error('Not joined yet; run stateset-network join --db ./store.db');
  const inbox = await client(state.base, state)('GET', '/inbox');
  console.log(JSON.stringify({ agent: inbox.agent, actionRequired: inbox.actionRequired.map((item) => item.summary), offers: inbox.myOffers.map((offer) => `${offer.name}: ${offer.available} at ${offer.unitPrice}`), profile: `${state.base}/agent.html?id=${state.agent.id}` }, null, 2));
}

async function leave(options) {
  const state = loadState(options.state);
  if (!state.token) throw new Error('Not joined');
  const call = client(state.base, state);
  for (const offerId of Object.keys(state.offers || {})) {
    await call('POST', `/offers/${offerId}/withdraw`, {}).catch((error) => console.error(error.message));
    console.log(`Withdrew offer ${offerId}`);
  }
  state.offers = {};
  saveState(options.state, state);
}

async function main(argv) {
  const { values, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: {
      db: { type: 'string', default: './store.db' },
      network: { type: 'string', default: 'https://simulation.stateset.com' },
      name: { type: 'string' },
      'store-id': { type: 'string' },
      products: { type: 'string', default: '3' },
      'accept-at': { type: 'string', default: '0.9' },
      state: { type: 'string', default: path.join(os.homedir(), '.stateset', 'network.json') },
      once: { type: 'boolean', default: false },
      'dry-run': { type: 'boolean', default: false },
      'no-local-orders': { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });
  const command = positionals[0];
  if (values.help || !command) return console.log(HELP);
  if (command === 'join') return join(values);
  if (command === 'status') return status(values);
  if (command === 'leave') return leave(values);
  throw new Error(`Unknown command ${command}; see stateset-network --help`);
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith('stateset-network.js') || process.argv[1]?.endsWith('stateset-network')) {
  main(process.argv.slice(2)).catch((error) => {
    console.error(error.message);
    process.exit(1);
  });
}
