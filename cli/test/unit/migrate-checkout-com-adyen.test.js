import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { Commerce } from '@stateset/embedded';
import { IdMapStore } from '../../src/adapters/id-map-store.js';
import {
  checkoutComFileSource,
  migrateCheckoutCom,
  formatCheckoutComReport,
} from '../../src/migrate/checkout-com.js';
import { adyenFileSource, migrateAdyen, formatAdyenReport } from '../../src/migrate/adyen.js';

function createMemoryDb() {
  return new DatabaseSync(':memory:');
}

describe('Deterministic payment migrations (Checkout.com & Adyen)', () => {
  it('migrates Checkout.com customers, multi-currency payments, and refunds idempotently', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-cko-'));
    try {
      fs.writeFileSync(
        path.join(tmpDir, 'customers.json'),
        JSON.stringify([
          {
            id: 'cus_cko_1',
            email: 'ada@example.com',
            name: 'Ada Lovelace',
            phone: { number: '+15551234567' },
          },
        ]),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'payments.json'),
        JSON.stringify({
          data: [
            {
              id: 'pay_cko_usd',
              amount: 4995,
              currency: 'USD',
              status: 'Captured',
              approved: true,
              customer: { id: 'cus_cko_1', email: 'ada@example.com' },
              reference: 'ORD-CKO-1',
            },
            {
              id: 'pay_cko_jpy',
              amount: 1500,
              currency: 'JPY',
              status: 'Captured',
              approved: true,
              customer: 'cus_cko_1',
              reference: 'ORD-CKO-JPY',
            },
            {
              id: 'pay_cko_kwd',
              amount: 12345,
              currency: 'KWD',
              status: 'Paid',
              approved: true,
              customer: 'cus_cko_1',
              reference: 'ORD-CKO-KWD',
            },
            {
              id: 'pay_cko_declined',
              amount: 2500,
              currency: 'USD',
              status: 'Declined',
              approved: false,
              response_code: '20051',
              response_summary: 'Insufficient Funds',
            },
          ],
        }),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'refunds.json'),
        JSON.stringify([
          {
            action_id: 'act_cko_ref_1',
            payment_id: 'pay_cko_usd',
            amount: 1000,
            currency: 'USD',
            approved: true,
            reference: 'partial-refund-1',
          },
        ]),
      );

      const commerce = new Commerce(':memory:');
      const idMapDb = createMemoryDb();
      const idMap = new IdMapStore(idMapDb);
      const source = checkoutComFileSource(tmpDir);

      const first = await migrateCheckoutCom({ commerce, idMap, source });
      assert.equal(first.ok, true);
      assert.equal(first.customers.created, 1);
      assert.equal(first.payments.created, 4);
      assert.equal(first.refunds.created, 1);
      assert.match(formatCheckoutComReport(first), /CLEAN/);

      // Verify exact decimal amounts across 0/2/3-decimal currencies
      const usdPayId = idMap.lookup('checkout-com', 'payments', 'pay_cko_usd').statesetId;
      const jpyPayId = idMap.lookup('checkout-com', 'payments', 'pay_cko_jpy').statesetId;
      const kwdPayId = idMap.lookup('checkout-com', 'payments', 'pay_cko_kwd').statesetId;
      const decPayId = idMap.lookup('checkout-com', 'payments', 'pay_cko_declined').statesetId;

      const usdPay = await commerce.payments.get(usdPayId);
      const jpyPay = await commerce.payments.get(jpyPayId);
      const kwdPay = await commerce.payments.get(kwdPayId);
      const decPay = await commerce.payments.get(decPayId);

      assert.equal(usdPay.amountExact, '49.95');
      assert.equal(usdPay.amountRefundedExact, '10.00');
      assert.equal(jpyPay.amountExact, '1500');
      assert.equal(jpyPay.currency, 'JPY');
      assert.equal(kwdPay.amountExact, '12.345');
      assert.equal(kwdPay.currency, 'KWD');
      assert.equal(decPay.status, 'failed');

      // Re-run is completely idempotent
      const second = await migrateCheckoutCom({ commerce, idMap, source });
      assert.equal(second.ok, true);
      assert.equal(second.customers.created, 0);
      assert.equal(second.customers.skipped, 1);
      assert.equal(second.payments.created, 0);
      assert.equal(second.payments.skipped, 4);
      assert.equal(second.refunds.created, 0);
      assert.equal(second.refunds.skipped, 1);

      idMapDb.close();
      await commerce.close();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('migrates Adyen shoppers, payments, webhook notification envelopes, and refunds idempotently', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-adyen-'));
    try {
      fs.writeFileSync(
        path.join(tmpDir, 'shoppers.json'),
        JSON.stringify([
          {
            shopperReference: 'SHOPPER-42',
            shopperEmail: 'grace@example.com',
            shopperName: { firstName: 'Grace', lastName: 'Hopper' },
          },
        ]),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'payments.json'),
        JSON.stringify([
          {
            pspReference: 'ADYEN-PSP-JPY-1',
            resultCode: 'Authorised',
            captured: true,
            amount: { value: 3200, currency: 'JPY' },
            merchantReference: 'ORD-ADYEN-JPY',
            shopperReference: 'SHOPPER-42',
          },
        ]),
      );
      fs.writeFileSync(
        path.join(tmpDir, 'notifications.json'),
        JSON.stringify({
          live: 'false',
          notificationItems: [
            {
              NotificationRequestItem: {
                eventCode: 'AUTHORISATION',
                success: 'true',
                pspReference: 'ADYEN-PSP-EUR-1',
                merchantReference: 'ORD-ADYEN-EUR',
                amount: { value: 8950, currency: 'EUR' },
                additionalData: { shopperEmail: 'grace@example.com' },
              },
            },
            {
              NotificationRequestItem: {
                eventCode: 'CAPTURE',
                success: 'true',
                pspReference: 'ADYEN-CAP-EUR-1',
                originalReference: 'ADYEN-PSP-EUR-1',
                merchantReference: 'ORD-ADYEN-EUR',
                amount: { value: 8950, currency: 'EUR' },
              },
            },
            {
              NotificationRequestItem: {
                eventCode: 'REFUND',
                success: 'true',
                pspReference: 'ADYEN-REF-EUR-1',
                originalReference: 'ADYEN-PSP-EUR-1',
                merchantReference: 'ORD-ADYEN-EUR',
                amount: { value: 2500, currency: 'EUR' },
              },
            },
          ],
        }),
      );

      const commerce = new Commerce(':memory:');
      const idMapDb = createMemoryDb();
      const idMap = new IdMapStore(idMapDb);
      const source = adyenFileSource(tmpDir);

      const first = await migrateAdyen({ commerce, idMap, source });
      assert.equal(first.ok, true);
      assert.equal(first.customers.created, 1);
      assert.equal(first.payments.created, 2);
      assert.equal(first.refunds.created, 1);
      assert.match(formatAdyenReport(first), /CLEAN/);

      const jpyPayId = idMap.lookup('adyen', 'payments', 'ADYEN-PSP-JPY-1').statesetId;
      const eurPayId = idMap.lookup('adyen', 'payments', 'ADYEN-PSP-EUR-1').statesetId;
      const jpyPay = await commerce.payments.get(jpyPayId);
      const eurPay = await commerce.payments.get(eurPayId);

      assert.equal(jpyPay.amountExact, '3200');
      assert.equal(jpyPay.currency, 'JPY');
      assert.equal(jpyPay.status, 'completed');
      assert.equal(eurPay.amountExact, '89.50');
      assert.equal(eurPay.currency, 'EUR');
      assert.equal(eurPay.amountRefundedExact, '25.00');
      assert.equal(eurPay.status, 'partially_refunded');

      // Second run is idempotent
      const second = await migrateAdyen({ commerce, idMap, source });
      assert.equal(second.ok, true);
      assert.equal(second.customers.created, 0);
      assert.equal(second.customers.skipped, 1);
      assert.equal(second.payments.created, 0);
      assert.equal(second.payments.skipped, 2);
      assert.equal(second.refunds.created, 0);
      assert.equal(second.refunds.skipped, 1);

      idMapDb.close();
      await commerce.close();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
