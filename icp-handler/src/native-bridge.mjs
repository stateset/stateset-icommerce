import { createHash } from 'node:crypto';
import { canonicalJson } from './codec.mjs';
import { clone } from './clone.mjs';

const hash = (value) => createHash('sha256').update(canonicalJson(value)).digest('hex');

/**
 * Bridges ICP durable protocol state (`sqlite-store.mjs`) to native Commerce
 * aggregates (`NativeMerchantCheckout` and `NativeMerchantFulfillment`).
 *
 * When a buyer accepts an ICP quote, this bridge:
 *   1. Executes the operator-governed `NativeMerchantCheckout.accept()` so a real
 *      native Order, inventory reservation, and kernel ExecutionReceipt commit
 *      atomically in `Commerce`.
 *   2. Persists a durable `icp_native_order_links` mapping (`intentId -> orderId,
 *      receiptId, cartId, quoteId`) inside the merchant SQLite store.
 *   3. Exposes `getOrderForIntent(intentId)` and `fulfillIntent(...)` so protocol
 *      lifecycle transitions map directly onto real Commerce orders & shipments.
 */
export class NativeProtocolOrderBridge {
  constructor({ store, checkout, fulfillment = null, commerce = null }) {
    if (!store || !checkout) {
      throw new Error('NativeProtocolOrderBridge requires store and checkout');
    }
    this.store = store;
    this.checkout = checkout;
    this.fulfillment = fulfillment;
    this.commerce = commerce;
    this.links = store.collection('icp_native_order_links');
  }

  /**
   * Accept an ICP quote and materialize/link its native Commerce order.
   * Safe to retry with the same `intentId` and `quoteId`.
   */
  async acceptAndMaterializeOrder({ intentId, quoteId, idempotencyKey }) {
    if (!intentId || !quoteId) {
      throw new Error('intentId and quoteId are required');
    }
    const existing = this.links.get(intentId);
    if (existing) {
      if (existing.quoteId !== quoteId) {
        throw new Error(`intent ${intentId} already linked to different quote ${existing.quoteId}`);
      }
      return { linked: true, existing: true, link: clone(existing) };
    }

    const key = idempotencyKey || `icp-bridge:${hash([intentId, quoteId])}`;
    const checkoutOutcome = await this.checkout.accept({ quoteId, idempotencyKey: key });

    if (checkoutOutcome.status === 'preview') {
      return {
        linked: false,
        status: 'preview',
        checkoutOutcome,
      };
    }

    const orderId =
      checkoutOutcome.orderId ||
      checkoutOutcome.receipt?.result?.order_id ||
      checkoutOutcome.receipt?.result?.id ||
      null;

    const record = {
      intentId,
      quoteId,
      checkoutOperationId: checkoutOutcome.id,
      status: checkoutOutcome.status,
      orderId,
      receiptId: checkoutOutcome.receipt?.receipt_id ?? null,
      linkedAt: new Date().toISOString(),
    };
    this.links.set(intentId, record);

    let nativeOrder = null;
    if (orderId && this.commerce?.orders?.get) {
      nativeOrder = await this.commerce.orders.get(orderId).catch(() => null);
    }

    return {
      linked: true,
      existing: false,
      link: clone(record),
      checkoutOutcome,
      nativeOrder,
    };
  }

  /**
   * Look up the persisted protocol-to-native order linkage and optionally hydrate
   * the live native `Order` from `Commerce`.
   */
  async getOrderForIntent(intentId) {
    const link = this.links.get(intentId);
    if (!link) return null;
    let nativeOrder = null;
    if (link.orderId && this.commerce?.orders?.get) {
      nativeOrder = await this.commerce.orders.get(link.orderId).catch(() => null);
    }
    return { link: clone(link), nativeOrder };
  }

  /**
   * Trigger native fulfillment for an already-materialized ICP intent.
   */
  async fulfillIntent(intentId, fulfillmentInput) {
    const link = this.links.get(intentId);
    if (!link || !link.orderId) {
      throw new Error(`No native order linked for ICP intent ${intentId}`);
    }
    if (!this.fulfillment) {
      throw new Error('NativeMerchantFulfillment is not configured on this bridge');
    }
    const result = await this.fulfillment.fulfill({
      ...fulfillmentInput,
      orderId: link.orderId,
    });
    const updated = {
      ...link,
      fulfillmentStatus: result.status || 'fulfilled',
      shipmentId: result.shipmentId ?? result.receipt?.result?.id ?? null,
      fulfilledAt: new Date().toISOString(),
    };
    this.links.set(intentId, updated);
    return { link: clone(updated), fulfillment: result };
  }
}
