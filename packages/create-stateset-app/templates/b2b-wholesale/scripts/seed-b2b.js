#!/usr/bin/env node
/**
 * Seed B2B wholesale accounts, credit limits, and case-pack inventory for {{STORE_NAME}}.
 */
import { Commerce } from '@stateset/embedded';

const dbPath = process.env.STATESET_DB_PATH || './store.db';
const commerce = new Commerce(dbPath);

try {
  const buyer = await commerce.customers.create({
    email: 'purchasing@acme-industrial.example',
    firstName: 'Acme',
    lastName: 'Procurement',
  });
  await commerce.inventory.createItem({
    sku: 'BULK-CASE-01',
    name: 'Wholesale Master Case (24-pack)',
    initialQuantity: '500',
    reorderPoint: '50',
    unitOfMeasure: 'CASE',
  });
  console.log(
    JSON.stringify(
      { ok: true, store: '{{STORE_NAME}}', buyerId: buyer.id, sku: 'BULK-CASE-01' },
      null,
      2,
    ),
  );
} finally {
  commerce.close();
}
