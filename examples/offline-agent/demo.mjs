#!/usr/bin/env node
/**
 * Airplane-mode agent purchase.
 *
 * Proves the embedded claim end to end with no network APIs, no hosted
 * service, and no API keys: an agent carries the commerce engine in-process,
 * completes a purchase against one database file, and the order survives a
 * process restart (reopen). Every step asserts; any failure exits non-zero.
 *
 * Run from the repo root, with the network on or off:
 *   node examples/offline-agent/demo.mjs
 *   node examples/offline-agent/demo.mjs --self-test   (same, CI form)
 *
 * Prints carry metrics (native binary size, engine load time, RSS) so size
 * and startup regressions are visible per run. Budgets live in
 * examples/offline-agent/budgets.json and fail the run when exceeded.
 */
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdtempSync, readdirSync, readFileSync, statSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { performance } from 'node:perf_hooks';

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, '..', '..');
const require = createRequire(import.meta.url);

function nativeBinary() {
  const dir = join(repoRoot, 'bindings', 'node');
  const file = readdirSync(dir).find((name) => name.endsWith('.node'));
  assert.ok(file, 'no built native binding in bindings/node (run: npm --prefix bindings/node run build)');
  return join(dir, file);
}

async function main() {
  const binary = nativeBinary();
  const binaryBytes = statSync(binary).size;

  const loadStart = performance.now();
  const { Commerce } = require(join(repoRoot, 'bindings', 'node'));
  const loadMs = performance.now() - loadStart;

  const work = mkdtempSync(join(tmpdir(), 'stateset-offline-agent-'));
  const dbPath = join(work, 'store.db');
  try {
    const commerce = new Commerce(dbPath);

    const product = await commerce.products.create({
      name: 'Offline Widget',
      description: 'Sold with the network unplugged',
      variants: [{ sku: 'WIDGET-1', name: 'Standard', price: 25.0 }],
    });
    await commerce.products.activate(product.id);
    await commerce.inventory.createItem({ sku: 'WIDGET-1', name: 'Widget', initialQuantity: 5 });
    const customer = await commerce.customers.create({
      email: 'agent-buyer@example.com',
      firstName: 'Ada',
      lastName: 'Agent',
    });

    const cart = await commerce.carts.create({
      customerId: customer.id,
      customerEmail: customer.email,
      currency: 'USD',
      expiresInMinutes: 60,
    });
    await commerce.carts.addItem(cart.id, {
      productId: product.id,
      sku: 'WIDGET-1',
      name: 'Offline Widget',
      quantity: 2,
      unitPrice: 25.0,
      requiresShipping: true,
    });
    await commerce.carts.setShipping(cart.id, {
      shippingAddress: {
        firstName: 'Ada',
        lastName: 'Agent',
        line1: '1 Sandbox Way',
        city: 'Localhost',
        state: 'CA',
        postalCode: '94105',
        country: 'US',
        email: 'agent-buyer@example.com',
      },
      shippingMethod: 'standard',
      shippingAmount: 0,
    });
    await commerce.carts.reserveInventory(cart.id);
    await commerce.carts.setPayment(cart.id, { paymentMethod: 'credit_card', paymentToken: 'tok_offline_test' });
    await commerce.carts.recalculate(cart.id);
    await commerce.carts.beginCheckout(cart.id);
    await commerce.carts.markReadyForPayment(cart.id);
    const result = await commerce.carts.complete(cart.id);
    assert.ok(result.orderId, 'checkout must produce an order');

    const order = await commerce.orders.get(result.orderId);
    assert.equal(order.items.length, 1);
    const stock = await commerce.inventory.getStock('WIDGET-1');
    assert.equal(Number(stock.totalAvailable), 3, `expected 3 widgets left, got ${stock.totalAvailable}`);
    console.log(`purchase: order ${result.orderNumber ?? result.orderId}, total ${result.totalCharged} ${result.currency}`);

    // Restart proof: a fresh engine over the same file sees the order.
    const reopened = new Commerce(dbPath);
    const survived = await reopened.orders.get(result.orderId);
    assert.equal(survived.id, order.id, 'order must survive reopening the database file');
    console.log('restart: order reloaded from the same database file');

    const budgets = JSON.parse(readFileSync(join(here, 'budgets.json'), 'utf8'));
    const rssMb = process.memoryUsage().rss / 1e6;
    console.log(`carry: binary ${(binaryBytes / 1e6).toFixed(1)} MB, engine load ${loadMs.toFixed(0)} ms, rss ${rssMb.toFixed(0)} MB`);
    assert.ok(
      binaryBytes <= budgets.maxNativeBinaryBytes,
      `native binary ${binaryBytes} exceeds budget ${budgets.maxNativeBinaryBytes} (hint: rebuild release binding with 'npm --prefix bindings/node run build' — debug builds are ~600 MB and never budgeted)`,
    );
    assert.ok(loadMs <= budgets.maxEngineLoadMs, `engine load ${loadMs.toFixed(0)} ms exceeds budget ${budgets.maxEngineLoadMs} ms`);

    console.log('OFFLINE AGENT PURCHASE: PASS (no network APIs used)');
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(`OFFLINE AGENT PURCHASE: FAIL\n${error.stack ?? error}`);
  process.exit(1);
});
