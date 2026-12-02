#!/usr/bin/env node
/**
 * 5-Minute Shopify → StateSet iCommerce Golden Path Demo & Self-Test
 *
 * Proves the complete end-to-end migration and live commerce handoff in under
 * a few seconds with zero external services, zero API keys, and zero floats:
 *
 *   1. Rehearse migration (`stateset-migrate shopify --from <dir> --json`) without
 *      writing to disk — verifies exact customer, product, variant, stock, and
 *      open-vs-archived order reconciliation.
 *   2. Apply migration (`--apply`) into a durable SQLite file (`store.db`) + sidecar
 *      ID map + archived historical orders JSONL.
 *   3. Prove idempotent re-run (`--apply` a second time creates 0 duplicates and skips
 *      every already-mapped entity).
 *   4. Verify active-only storefront catalog filtering (draft products stay hidden
 *      from storefront queries while active products & multi-option variants appear).
 *   5. Execute a governed live checkout against the migrated catalog & inventory
 *      (customer -> cart -> checkout -> payment -> complete) with exact decimals.
 *   6. Export and verify the tamper-evident offline audit bundle (`KernelAudit`).
 *
 * Run from the repository root:
 *   node examples/shopify-migration/demo.mjs --self-test
 */

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');
const require = createRequire(import.meta.url);

const { Commerce, KernelAudit } = require(path.join(repoRoot, 'bindings', 'node'));
const migrateBin = path.join(repoRoot, 'cli', 'bin', 'stateset-migrate.js');
const fixtureDir = path.join(repoRoot, 'cli', 'test', 'fixtures', 'shopify-golden-path');

const selfTest = process.argv.includes('--self-test');
const keepDir = process.argv.includes('--keep');

function runMigrate(args) {
  const stdout = execFileSync(process.execPath, [migrateBin, ...args], {
    cwd: repoRoot,
    encoding: 'utf-8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  return JSON.parse(stdout);
}

function buildStrictPolicy() {
  const commands = [
    'customers.create',
    'carts.create',
    'carts.item.add',
    'carts.shipping_address.set',
    'carts.payment_method.set',
    'checkout.commit',
    'payments.create',
    'payments.complete',
  ];
  return {
    version: 'shopify-golden-path-v1',
    trusted_authority_keys: {},
    commands: Object.fromEntries(
      commands.map((cmd) => [
        cmd,
        {
          required_capabilities: [cmd],
          requires_approval: false,
          requires_tenant: true,
          requires_store: true,
          allowed_tenant_ids: ['tenant:migrated-shop'],
          allowed_store_ids: ['store:migrated-shop'],
          requires_agent_delegation: true,
          requires_signed_authority: false,
        },
      ]),
    ),
  };
}

function makeEnvelope(commandType, payload, capabilities) {
  return {
    contract_version: '1.0',
    command_id: randomUUID(),
    idempotency_key: randomUUID(),
    command_type: commandType,
    store_id: 'store:migrated-shop',
    policy_version: 'shopify-golden-path-v1',
    principal: {
      id: 'agent:storefront-checkout',
      kind: 'agent',
      tenant_id: 'tenant:migrated-shop',
      delegated_by: 'operator:merchant-owner',
      capabilities,
    },
    payload,
    mode: 'apply',
    issued_at: new Date().toISOString(),
  };
}

async function main() {
  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-shopify-golden-'));
  const dbPath = path.join(workDir, 'store.db');
  const archivePath = path.join(workDir, 'archived-orders.jsonl');
  const idMapPath = path.join(workDir, 'shopify-idmap.db');

  try {
    // 1. Rehearsal (dry-run, no disk writes)
    const dryRun = runMigrate(['shopify', '--from', fixtureDir, '--db', dbPath, '--json']);
    assert.equal(dryRun.ok, true, 'Rehearsal report must succeed cleanly');
    assert.equal(dryRun.applied, false);
    assert.equal(fs.existsSync(dbPath), false, 'Rehearsal must not create store.db');
    assert.equal(dryRun.counts.customers.created, 3);
    assert.equal(dryRun.counts.products.created, 3);
    assert.equal(dryRun.counts.orders.created, 2); // #2001 open + #2002 partial (1 remaining line)
    assert.equal(dryRun.counts.orders.notOpen, 2); // #2000 fulfilled + #1999 cancelled
    assert.equal(dryRun.counts.orders.archived, 0); // Rehearsal writes no archive file to disk

    // 2. Apply migration to SQLite
    const applied = runMigrate([
      'shopify',
      '--from',
      fixtureDir,
      '--db',
      dbPath,
      '--archive',
      archivePath,
      '--id-map',
      idMapPath,
      '--apply',
      '--json',
    ]);
    assert.equal(applied.ok, true, 'Applied migration must reconcile cleanly');
    assert.equal(applied.applied, true);
    assert.equal(fs.existsSync(dbPath), true);
    assert.equal(fs.existsSync(archivePath), true);
    assert.equal(fs.existsSync(idMapPath), true);
    assert.equal(applied.counts.customers.created, 3);
    assert.equal(applied.counts.products.created, 3);
    assert.equal(applied.counts.orders.created, 2);
    assert.equal(applied.counts.orders.notOpen, 2);
    assert.equal(applied.counts.orders.archived, 4);

    const archivedLines = fs
      .readFileSync(archivePath, 'utf-8')
      .trim()
      .split('\n')
      .filter(Boolean);
    assert.equal(archivedLines.length, 4, 'All source orders archived to JSONL for historical audit');

    // 3. Idempotent re-run creates 0 duplicates
    const rerun = runMigrate([
      'shopify',
      '--from',
      fixtureDir,
      '--db',
      dbPath,
      '--archive',
      archivePath,
      '--id-map',
      idMapPath,
      '--apply',
      '--json',
    ]);
    assert.equal(rerun.ok, true);
    assert.equal(rerun.counts.customers.created, 0);
    assert.equal(rerun.counts.customers.skipped, 3);
    assert.equal(rerun.counts.products.created, 0);
    assert.equal(rerun.counts.products.skipped, 3);
    assert.equal(rerun.counts.orders.created, 0);
    assert.equal(rerun.counts.orders.skipped, 2);

    // 4. Inspect migrated store & verify active-only catalog + exact stock + multi-option variants
    const commerce = new Commerce(dbPath);
    let auditBundleJson;
    try {
      const allProducts = await commerce.products.list();
      assert.equal(allProducts.length, 3);

      const activeProducts = allProducts.filter(
        (p) => String(p.status).toLowerCase() === 'active',
      );
      assert.equal(activeProducts.length, 2, 'Draft product must be excluded from active storefront');

      const hoodie = activeProducts.find((p) => p.name === 'Merino Travel Hoodie');
      assert.ok(hoodie, 'Migrated Merino Travel Hoodie found');
      const hoodieVariants = await commerce.products.getVariants(hoodie.id);
      assert.equal(hoodieVariants.length, 2, 'Image-only rows must not create phantom variants');
      assert.deepEqual(
        hoodieVariants.map((v) => v.sku).sort(),
        ['HOODIE-L-CHAR', 'HOODIE-M-CHAR'],
      );
      const mediumVariant = hoodieVariants.find((v) => v.sku === 'HOODIE-M-CHAR');
      assert.equal(mediumVariant.priceExact || mediumVariant.price, '129.95');

      // Available inventory matches Shopify export exactly even after migrating open order #2001
      const hoodieStock = await commerce.inventory.getStock('HOODIE-M-CHAR');
      assert.equal(hoodieStock.totalAvailable, '15');

      const bottleStock = await commerce.inventory.getStock('BOTTLE-SLATE');
      assert.equal(bottleStock.totalAvailable, '24');

      // 5. Execute a governed live checkout against the migrated store
      const policy = buildStrictPolicy();
      const caps = Object.keys(policy.commands);

      const buyer = await commerce.executeKernelCommand(
        makeEnvelope(
          'customers.create',
          {
            email: 'new-buyer@golden-shop.example',
            first_name: 'Katherine',
            last_name: 'Johnson',
          },
          caps,
        ),
        policy,
      );
      assert.equal(buyer.status, 'succeeded');
      const buyerId = buyer.result.id;

      const cart = await commerce.executeKernelCommand(
        makeEnvelope(
          'carts.create',
          {
            customer_id: buyerId,
            currency: 'USD',
          },
          caps,
        ),
        policy,
      );
      assert.equal(cart.status, 'succeeded');
      const cartId = cart.result.id;

      const added = await commerce.executeKernelCommand(
        makeEnvelope(
          'carts.item.add',
          {
            cart_id: cartId,
            item: {
              sku: 'HOODIE-M-CHAR',
              name: 'Merino Travel Hoodie - Medium / Charcoal',
              quantity: 1,
              unit_price: '129.95',
            },
          },
          caps,
        ),
        policy,
      );
      assert.equal(added.status, 'succeeded');

      const shipping = await commerce.executeKernelCommand(
        makeEnvelope(
          'carts.shipping_address.set',
          {
            cart_id: cartId,
            address: {
              first_name: 'Katherine',
              last_name: 'Johnson',
              line1: '100 Orbital Blvd',
              city: 'Hampton',
              state: 'VA',
              postal_code: '23666',
              country: 'US',
              email: 'new-buyer@golden-shop.example',
            },
          },
          caps,
        ),
        policy,
      );
      assert.equal(shipping.status, 'succeeded');

      const paymentMethod = await commerce.executeKernelCommand(
        makeEnvelope(
          'carts.payment_method.set',
          {
            cart_id: cartId,
            payment: { payment_method: 'credit_card', payment_token: 'tok_golden_test' },
          },
          caps,
        ),
        policy,
      );
      assert.equal(paymentMethod.status, 'succeeded');

      const checkout = await commerce.executeKernelCommand(
        makeEnvelope(
          'checkout.commit',
          { cart_id: cartId, stock_policy: 'reject_if_insufficient' },
          caps,
        ),
        policy,
      );
      assert.equal(checkout.status, 'succeeded', `checkout failed: ${JSON.stringify(checkout)}`);
      const orderId = checkout.result.order_id;

      // Verify strict checkout reserved 1 unit from migrated inventory (15 -> 14 available)
      const postCheckoutStock = await commerce.inventory.getStock('HOODIE-M-CHAR');
      assert.equal(postCheckoutStock.totalAvailable, '14');

      const pay = await commerce.executeKernelCommand(
        makeEnvelope(
          'payments.create',
          {
            order_id: orderId,
            customer_id: buyerId,
            amount: '129.95',
            currency: 'USD',
            payment_method: 'credit_card',
          },
          caps,
        ),
        policy,
      );
      assert.equal(pay.status, 'succeeded');
      const paymentId = pay.result.id;

      const settled = await commerce.executeKernelCommand(
        makeEnvelope('payments.complete', { payment_id: paymentId }, caps),
        policy,
      );
      assert.equal(settled.status, 'succeeded');

      // 6. Export tamper-evident audit bundle & verify offline
      auditBundleJson = await commerce.kernelAudit.exportBundle();
    } finally {
      await commerce.close?.();
    }

    const verification = JSON.parse(await KernelAudit.verifyBundle(auditBundleJson));
    assert.equal(verification.valid, true, 'Offline audit bundle verification must pass');
    assert.equal(verification.entries, 8);

    const summary = {
      ok: true,
      rehearsal: {
        customers: dryRun.counts.customers.created,
        products: dryRun.counts.products.created,
        openOrders: dryRun.counts.orders.created,
        archivedOrders: applied.counts.orders.archived,
      },
      idempotentRerun: {
        created:
          rerun.counts.customers.created +
          rerun.counts.products.created +
          rerun.counts.orders.created,
        skipped:
          rerun.counts.customers.skipped +
          rerun.counts.products.skipped +
          rerun.counts.orders.skipped,
      },
      governedCheckout: {
        receiptCount: verification.entries,
        auditVerified: verification.valid,
      },
    };

    if (selfTest) {
      console.log(JSON.stringify(summary, null, 2));
    } else {
      console.log('Shopify -> StateSet iCommerce 5-minute golden path succeeded:');
      console.log(JSON.stringify(summary, null, 2));
    }
  } finally {
    if (!keepDir) {
      fs.rmSync(workDir, { recursive: true, force: true });
    }
  }
}

await main();
