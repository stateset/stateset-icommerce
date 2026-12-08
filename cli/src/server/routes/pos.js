/**
 * Modular Routes: Offline-First Retail Point-of-Sale (`/pos`, `/api/pos/checkout`)
 * and Card-Present Stripe Terminal (`/api/pos/terminal/connection-token`,
 * `/api/pos/terminal/payment-intent`).
 */

import crypto from 'node:crypto';
import { calculateCashChange, renderPosRegister } from '../pos-html.js';
import {
  computeOrderReceiptDigest,
  createStripeTerminalConnectionToken,
  createStripeTerminalPaymentIntent,
} from '../payment-checkout.js';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from '../storefront.js';
import { renderOrderConfirmationEmail } from '../email-mailer.js';

export async function handlePosRoutes(req, res, pathname, method, ctx) {
  const {
    store,
    commerce,
    eventBus,
    emailService,
    meta,
    allowApply,
    stripeSecretKey,
    stripeApiBaseUrl,
    requireAuth,
    checkCommerceWriteGuards,
    readJsonBody,
    sendJson,
    safeCommerceList,
    resolveStorefrontQuote,
    getOrigin,
    SECURITY_HEADERS,
  } = ctx;

  if (method === 'GET' && (pathname === '/pos' || pathname === '/pos/')) {
    const sf = store.getStorefrontConfig();
    const { html, csp } = renderPosRegister({
      serverName: sf.storeName || meta.serverName,
      currency: sf.currency,
      locale: sf.locale,
      accentColor: sf.accentColor,
      allowApply,
      stripeTerminalEnabled: Boolean(stripeSecretKey),
    });
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      ...SECURITY_HEADERS,
    });
    res.end(html);
    return true;
  }

  if (method === 'POST' && pathname === '/api/pos/terminal/connection-token') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    if (!stripeSecretKey) {
      sendJson(res, 503, {
        error: 'Stripe Terminal requires STATESET_STRIPE_SECRET_KEY to be configured.',
      });
      return true;
    }
    const body = await readJsonBody(req);
    try {
      const token = await createStripeTerminalConnectionToken({
        secretKey: stripeSecretKey,
        location: typeof body.location === 'string' ? body.location : null,
        apiBaseUrl: stripeApiBaseUrl,
      });
      sendJson(res, 200, { success: true, ...token });
    } catch (err) {
      sendJson(res, 502, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/pos/terminal/payment-intent') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    if (!stripeSecretKey) {
      sendJson(res, 503, {
        error: 'Stripe Terminal requires STATESET_STRIPE_SECRET_KEY to be configured.',
      });
      return true;
    }
    const body = await readJsonBody(req);
    const sf = store.getStorefrontConfig();
    const currency = String(body.currency || sf.currency || 'USD').toUpperCase();
    const amount = body.amount !== undefined && body.amount !== null ? String(body.amount) : '';
    if (!amount) {
      sendJson(res, 400, { error: 'amount is required (exact decimal string).' });
      return true;
    }
    const rawIdemKey = String(req.headers['idempotency-key'] || body.idempotencyKey || '').trim();
    try {
      const intent = await createStripeTerminalPaymentIntent({
        secretKey: stripeSecretKey,
        amount,
        currency,
        description:
          typeof body.description === 'string'
            ? body.description
            : `${sf.storeName || meta.serverName} POS Sale`,
        metadata: {
          cashier: auth.principal.name,
          ...(body.orderId ? { order_id: String(body.orderId) } : {}),
        },
        captureMethod: body.captureMethod === 'manual' ? 'manual' : 'automatic',
        idempotencyKey: rawIdemKey || null,
        apiBaseUrl: stripeApiBaseUrl,
      });
      sendJson(res, 201, { success: true, ...intent });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/pos/checkout') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    if (!commerce?.orders) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const body = await readJsonBody(req);

    // Offline POS queue replay safety via Idempotency-Key
    const rawIdemKey = String(req.headers['idempotency-key'] || body.idempotencyKey || '').trim();
    const posIdemKey = rawIdemKey ? `pos:${rawIdemKey.slice(0, 120)}` : null;
    const reqHash = posIdemKey
      ? crypto.createHash('sha256').update(JSON.stringify(body)).digest('hex')
      : null;
    if (posIdemKey) {
      const cached = store.getStorefrontIdempotency(posIdemKey);
      if (cached) {
        if (cached.requestHash !== reqHash) {
          sendJson(res, 409, {
            error: 'Idempotency-Key was already used with a different POS payload.',
          });
          return true;
        }
        sendJson(res, cached.statusCode, cached.payload, { 'X-Idempotent-Replay': 'true' });
        return true;
      }
    }

    const paymentMethodRaw = String(body.paymentMethod || 'cash')
      .trim()
      .toLowerCase();
    if (!['cash', 'card', 'card_present', 'gift_card', 'other'].includes(paymentMethodRaw)) {
      sendJson(res, 400, {
        error: 'paymentMethod must be one of: cash, card, card_present, gift_card, other.',
      });
      return true;
    }
    const customerEmail =
      typeof body.customerEmail === 'string' && body.customerEmail.trim()
        ? body.customerEmail.trim().toLowerCase()
        : 'pos-walkin@store.local';

    try {
      const resolved = await resolveStorefrontQuote({
        items: body.items,
        couponCode: body.couponCode ?? null,
        giftCardCode: body.giftCardCode ?? null,
        inPerson: true,
      });
      if (resolved.outOfStock.length > 0) {
        sendJson(res, 409, {
          error: 'Insufficient inventory for one or more scanned items.',
          outOfStock: resolved.outOfStock,
        });
        return true;
      }

      let cash = null;
      const dueScaled = parseDecimalToScaled(resolved.quote.amountDue, 'amountDue');
      if (paymentMethodRaw === 'cash' && dueScaled > 0n) {
        const tenderedStr =
          body.tenderedAmount !== undefined && body.tenderedAmount !== null
            ? String(body.tenderedAmount)
            : resolved.quote.amountDue;
        cash = calculateCashChange(resolved.quote.amountDue, tenderedStr, resolved.quote.currency);
        if (!cash.sufficient) {
          sendJson(res, 400, {
            error: `Insufficient cash tendered (short by ${cash.shortfall} ${cash.currency}).`,
            cash,
          });
          return true;
        }
      }

      let customer = null;
      if (typeof commerce.customers?.getByEmail === 'function') {
        customer = await commerce.customers.getByEmail(customerEmail).catch(() => null);
      }
      if (!customer) {
        const allCust = await safeCommerceList(() => commerce.customers?.list?.());
        customer =
          allCust.find(
            (c) =>
              String(c?.email || '')
                .trim()
                .toLowerCase() === customerEmail,
          ) || null;
      }
      if (!customer) {
        customer = await commerce.customers.create({
          email: customerEmail,
          firstName: customerEmail === 'pos-walkin@store.local' ? 'Walk-In' : 'POS',
          lastName: 'Customer',
        });
      }

      const orderItems = resolved.quote.items.map((it) => ({
        sku: it.sku,
        name: it.name,
        quantity: it.quantity,
        unitPrice: it.unitPrice,
      }));
      const order =
        typeof commerce.orders.createExact === 'function'
          ? await commerce.orders.createExact({
              customerId: customer.id,
              items: orderItems,
              currency: resolved.quote.currency,
            })
          : await commerce.orders.create({
              customerId: customer.id,
              items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
              currency: resolved.quote.currency,
            });
      const orderRef = order.orderNumber || order.id;

      let giftCardRedemption = null;
      if (
        resolved.giftCard &&
        resolved.quote.appliedGiftCard &&
        parseDecimalToScaled(resolved.quote.appliedGiftCard.appliedAmount, 'giftCard') > 0n &&
        typeof commerce.giftCards?.charge === 'function'
      ) {
        const tx = await commerce.giftCards.charge(
          resolved.giftCard.id,
          resolved.quote.appliedGiftCard.appliedAmount,
          order.id,
          `POS sale ${orderRef}`,
        );
        giftCardRedemption = {
          code: resolved.giftCard.code,
          amountApplied: resolved.quote.appliedGiftCard.appliedAmount,
          balanceAfter: String(tx?.balanceAfter ?? resolved.quote.appliedGiftCard.remainingBalance),
        };
      }

      // Record settled payment in the commerce ledger (capped to order ledger total so tax never overflows invariant)
      let paymentRecord = null;
      if (dueScaled > 0n && commerce.payments) {
        const orderTotalScaled = parseDecimalToScaled(
          String(order.totalAmountExact ?? order.totalAmount ?? resolved.quote.amountDue),
          'orderTotal',
        );
        const recordScaled = dueScaled <= orderTotalScaled ? dueScaled : orderTotalScaled;
        if (recordScaled > 0n) {
          const decimals = currencyMinorDecimals(resolved.quote.currency);
          const recordAmt = formatScaledDecimal(recordScaled, decimals);
          const ledgerMethod =
            paymentMethodRaw === 'card' || paymentMethodRaw === 'card_present'
              ? 'credit_card'
              : 'other';
          let pay =
            typeof commerce.payments.createExact === 'function'
              ? await commerce.payments.createExact({
                  orderId: order.id,
                  amount: recordAmt,
                  currency: resolved.quote.currency,
                  paymentMethod: ledgerMethod,
                })
              : await commerce.payments.create({
                  orderId: order.id,
                  amount: Number(recordAmt),
                  currency: resolved.quote.currency,
                  method: ledgerMethod,
                });
          if (pay?.id && typeof commerce.payments.markCompleted === 'function') {
            pay = await commerce.payments.markCompleted(pay.id).catch(() => pay);
          }
          paymentRecord = pay;
        }
      }

      const createdAt = order.createdAt || new Date().toISOString();
      const receiptDigest = computeOrderReceiptDigest({
        orderId: order.id,
        orderNumber: orderRef,
        currency: resolved.quote.currency,
        totalAmount: resolved.quote.total,
        amountDue: resolved.quote.amountDue,
        giftCardApplied: resolved.quote.giftCardApplied,
        items: resolved.quote.items,
        createdAt,
      });
      const receiptUrl = `/api/storefront/orders/${encodeURIComponent(orderRef)}/receipt?email=${encodeURIComponent(customerEmail)}`;

      // Send digital POS receipt email when a real shopper email is provided and autoOrderConfirm is enabled
      if (customerEmail !== 'pos-walkin@store.local' && emailService) {
        const emailCfg = emailService.getResolvedConfig();
        if (emailCfg.autoOrderConfirm) {
          const sf = resolved.storefront;
          const rendered = renderOrderConfirmationEmail({
            storeName: sf.storeName || meta.serverName,
            accentColor: sf.accentColor,
            orderNumber: orderRef,
            customerName: customer?.firstName || 'Customer',
            currency: resolved.quote.currency,
            items: resolved.quote.items,
            subtotal: resolved.quote.subtotal,
            discountAmount: resolved.quote.discountAmount,
            shippingAmount: resolved.quote.shippingAmount,
            taxAmount: resolved.quote.taxAmount,
            total: resolved.quote.total,
            receiptUrl: `${getOrigin(req)}${receiptUrl}`,
            receiptDigest,
          });
          await emailService
            .send({
              to: customerEmail,
              subject: rendered.subject,
              html: rendered.html,
              text: rendered.text,
              template: 'pos_receipt',
              metadata: { orderId: order.id, orderNumber: orderRef, source: 'pos' },
            })
            .catch(() => undefined);
        }
      }

      eventBus.publish('commerce.pos.sale_completed', {
        order_id: order.id,
        order_number: orderRef,
        payment_method: paymentMethodRaw,
        total: resolved.quote.total,
        currency: resolved.quote.currency,
        change_due: cash?.changeDue || '0.00',
        cashier: auth.principal.name,
        receipt_digest: receiptDigest,
      });
      eventBus.publish('commerce.order.created', {
        order_id: order.id,
        order_number: orderRef,
        source: 'pos',
        total: resolved.quote.total,
        currency: resolved.quote.currency,
        actor: auth.principal.name,
      });

      const responsePayload = {
        success: true,
        order: {
          id: order.id,
          orderNumber: orderRef,
          status: order.status || 'pending',
          currency: resolved.quote.currency,
          totalAmount: resolved.quote.total,
          amountDue: resolved.quote.amountDue,
          items: resolved.quote.items,
          createdAt,
        },
        quote: resolved.quote,
        paymentMethod: paymentMethodRaw,
        paymentRecord,
        cash,
        giftCard: giftCardRedemption,
        receiptDigest,
        receiptUrl,
      };
      if (posIdemKey) {
        store.saveStorefrontIdempotency(posIdemKey, reqHash, 201, responsePayload);
      }
      sendJson(res, 201, responsePayload);
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  return false;
}
