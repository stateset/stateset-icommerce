/**
 * Modular Routes: Offline-First Retail Point-of-Sale (`/pos`, `/api/pos/checkout`)
 * and Card-Present Stripe Terminal (`/api/pos/terminal/connection-token`,
 * `/api/pos/terminal/payment-intent`).
 */

import crypto from 'node:crypto';
import {
  POS_PAYMENT_METHODS,
  POS_QR_PAYMENT_METHODS,
  calculateCashChange,
  calculateSplitTender,
  renderPosRegister,
} from '../pos-html.js';
import {
  computeOrderReceiptDigest,
  createStripeTerminalConnectionToken,
  createStripeTerminalPaymentIntent,
  renderPrintableOrderReceiptHtml,
} from '../payment-checkout.js';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from '../storefront.js';
import { renderOrderConfirmationEmail } from '../email-mailer.js';
import {
  buildZatcaPhase1TlvBase64,
  buildZeroSaasPaymentInstruction,
  computeIndiaGstBreakdown,
} from '../regional-compliance.js';
import { renderQrSvg } from '../qr.js';
import {
  buildPwaManifest,
  renderPosServiceWorkerJs,
  renderPosZReportHtml,
  renderPwaIconSvg,
} from '../pos-shifts.js';
import { renderBarcodeLabelSheetHtml, renderPosRefundReceiptHtml } from '../barcode-labels.js';

function safeDecodeParam(raw) {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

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
    checkSpendCap,
    listPublicStorefrontProducts,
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
      pricesIncludeTax: Boolean(sf.pricesIncludeTax),
      stripeTerminalEnabled: Boolean(stripeSecretKey),
      bankPaymentConfig: sf.bankPaymentConfig || {},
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

  if (method === 'GET' && pathname === '/pos/manifest.webmanifest') {
    const sf = store.getStorefrontConfig();
    const manifest = buildPwaManifest({
      appName: `${sf.storeName || meta.serverName} POS`,
      shortName: 'StateSet POS',
      startUrl: '/pos',
      scope: '/pos',
      iconPath: '/pos/icon.svg',
      themeColor: sf.accentColor || '#10b981',
    });
    res.writeHead(200, {
      'Content-Type': 'application/manifest+json; charset=utf-8',
      'Cache-Control': 'public, max-age=300',
      ...SECURITY_HEADERS,
    });
    res.end(JSON.stringify(manifest, null, 2));
    return true;
  }

  if (method === 'GET' && pathname === '/pos/icon.svg') {
    const sf = store.getStorefrontConfig();
    res.writeHead(200, {
      'Content-Type': 'image/svg+xml; charset=utf-8',
      'Cache-Control': 'public, max-age=3600',
      ...SECURITY_HEADERS,
    });
    res.end(renderPwaIconSvg({ accentColor: sf.accentColor || '#10b981', label: 'POS' }));
    return true;
  }

  if (method === 'GET' && pathname === '/pos/sw.js') {
    res.writeHead(200, {
      'Content-Type': 'application/javascript; charset=utf-8',
      'Cache-Control': 'no-cache',
      'Service-Worker-Allowed': '/pos',
      ...SECURITY_HEADERS,
    });
    res.end(renderPosServiceWorkerJs());
    return true;
  }

  if (method === 'GET' && pathname === '/api/pos/shifts') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    const shifts = store.listPosShifts({
      registerId: reqUrl.searchParams.get('registerId') || null,
      status: reqUrl.searchParams.get('status') || null,
      limit: reqUrl.searchParams.get('limit') || 50,
    });
    sendJson(res, 200, { shifts });
    return true;
  }

  if (method === 'GET' && pathname === '/api/pos/shifts/current') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    const registerId =
      String(reqUrl.searchParams.get('registerId') || 'register-1').trim() || 'register-1';
    const open = store.getOpenPosShift(registerId);
    if (!open) {
      sendJson(res, 200, { registerId, shift: null, events: [], zReport: null });
      return true;
    }
    const report = store.getPosShiftZReport(open.id);
    sendJson(res, 200, {
      registerId,
      shift: report.shift,
      events: report.events,
      zReport: report.zReport,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/pos/shifts/open') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const body = await readJsonBody(req);
    const sf = store.getStorefrontConfig();
    try {
      const opened = store.openPosShift({
        registerId: body.registerId || 'register-1',
        cashier: body.cashier || auth.principal.name,
        currency: body.currency || sf.currency || 'USD',
        openingFloat: body.openingFloat ?? '0.00',
        notes: body.notes ?? null,
      });
      eventBus.publish('commerce.pos.shift_opened', {
        shift_id: opened.shift.id,
        register_id: opened.shift.registerId,
        cashier: opened.shift.cashier,
        currency: opened.shift.currency,
        opening_float: opened.shift.openingFloat,
      });
      sendJson(res, 201, { success: true, ...opened });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const posShiftCashEventMatch = pathname.match(/^\/api\/pos\/shifts\/([^/]+)\/cash-event$/);
  if (method === 'POST' && posShiftCashEventMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const decodedShiftId = safeDecodeParam(posShiftCashEventMatch[1]);
    if (decodedShiftId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in shift ID.' });
      return true;
    }
    const shiftId = decodedShiftId.trim();
    const body = await readJsonBody(req);
    const evType = String(body.type || '')
      .trim()
      .toLowerCase();
    if (evType !== 'cash_in' && evType !== 'cash_out') {
      sendJson(res, 400, { error: 'type must be "cash_in" or "cash_out".' });
      return true;
    }
    try {
      const recorded = store.recordPosShiftEvent({
        shiftId,
        type: evType,
        amount: body.amount,
        note: body.note ?? body.reason ?? null,
        actor: auth.principal.name,
      });
      eventBus.publish('commerce.pos.shift_cash_event', {
        shift_id: shiftId,
        event_id: recorded.event.id,
        type: evType,
        amount: recorded.event.amount,
        expected_cash: recorded.zReport.expectedCash,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, ...recorded });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const posShiftCloseMatch = pathname.match(/^\/api\/pos\/shifts\/([^/]+)\/close$/);
  if (method === 'POST' && posShiftCloseMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const decodedShiftId = safeDecodeParam(posShiftCloseMatch[1]);
    if (decodedShiftId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in shift ID.' });
      return true;
    }
    const shiftId = decodedShiftId.trim();
    const body = await readJsonBody(req);
    try {
      const closed = store.closePosShift(shiftId, {
        countedCash: body.countedCash,
        notes: body.notes ?? null,
      });
      const thermalZReportUrl = `/api/pos/shifts/${encodeURIComponent(shiftId)}/z-report?layout=thermal`;
      const a4ZReportUrl = `/api/pos/shifts/${encodeURIComponent(shiftId)}/z-report?layout=a4`;
      eventBus.publish('commerce.pos.shift_closed', {
        shift_id: shiftId,
        register_id: closed.shift.registerId,
        expected_cash: closed.zReport.expectedCash,
        counted_cash: closed.zReport.countedCash,
        cash_variance: closed.zReport.cashVariance,
        variance_status: closed.zReport.cashVarianceStatus,
        z_report_digest: closed.zReport.zReportDigest,
        actor: auth.principal.name,
      });
      sendJson(res, 200, {
        success: true,
        ...closed,
        thermalZReportUrl,
        a4ZReportUrl,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const posShiftZReportMatch = pathname.match(/^\/api\/pos\/shifts\/([^/]+)\/z-report$/);
  if (method === 'GET' && posShiftZReportMatch) {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const decodedShiftId = safeDecodeParam(posShiftZReportMatch[1]);
    if (decodedShiftId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in shift ID.' });
      return true;
    }
    const shiftId = decodedShiftId.trim();
    const report = store.getPosShiftZReport(shiftId);
    if (!report) {
      sendJson(res, 404, { error: `POS shift not found: ${shiftId}` });
      return true;
    }
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    if (reqUrl.searchParams.get('format') === 'json') {
      sendJson(res, 200, report);
      return true;
    }
    const sf = store.getStorefrontConfig();
    const layout = reqUrl.searchParams.get('layout') === 'a4' ? 'a4' : 'thermal';
    const { html, csp } = renderPosZReportHtml({
      storeName: sf.storeName || meta.serverName,
      zReport: report.zReport,
      layout,
      accentColor: sf.accentColor,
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

  if (method === 'GET' && pathname === '/api/pos/labels') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    const sf = store.getStorefrontConfig();
    const layout = reqUrl.searchParams.get('layout') === 'a4' ? 'a4' : 'thermal';
    const qty = Math.max(
      1,
      Math.min(50, Number.parseInt(String(reqUrl.searchParams.get('qty') || '1'), 10) || 1),
    );
    const skuParam = String(reqUrl.searchParams.get('skus') || '').trim();
    const skuFilter = skuParam
      ? new Set(
          skuParam
            .split(',')
            .map((s) => s.trim().toLowerCase())
            .filter(Boolean),
        )
      : null;
    const products = listPublicStorefrontProducts ? await listPublicStorefrontProducts() : [];
    const selected = skuFilter
      ? products.filter((p) => skuFilter.has(String(p.sku || '').toLowerCase()))
      : products;
    const items = selected.map((p) => ({
      sku: p.sku,
      name: p.name,
      price: p.price,
      currency: p.currency || sf.currency,
      quantity: qty,
    }));
    const { html, csp } = renderBarcodeLabelSheetHtml({
      storeName: sf.storeName || meta.serverName,
      currency: sf.currency,
      pricesIncludeTax: Boolean(sf.pricesIncludeTax),
      items,
      layout,
      accentColor: sf.accentColor,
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

  if (method === 'GET' && pathname === '/api/pos/refunds') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    const refunds = store.listPosRefunds({
      orderId: reqUrl.searchParams.get('orderId') || null,
      shiftId: reqUrl.searchParams.get('shiftId') || null,
      limit: reqUrl.searchParams.get('limit') || 50,
    });
    sendJson(res, 200, { refunds });
    return true;
  }

  const posRefundReceiptMatch = pathname.match(/^\/api\/pos\/refunds\/([^/]+)\/receipt$/);
  if (method === 'GET' && posRefundReceiptMatch) {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const decodedRefundId = safeDecodeParam(posRefundReceiptMatch[1]);
    if (decodedRefundId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in refund ID.' });
      return true;
    }
    const refundId = decodedRefundId.trim();
    const refund = store.getPosRefund(refundId);
    if (!refund) {
      sendJson(res, 404, { error: `POS refund not found: ${refundId}` });
      return true;
    }
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    if (reqUrl.searchParams.get('format') === 'json') {
      sendJson(res, 200, { refund });
      return true;
    }
    const sf = store.getStorefrontConfig();
    const layout = reqUrl.searchParams.get('layout') === 'a4' ? 'a4' : 'thermal';
    const { html, csp } = renderPosRefundReceiptHtml({
      storeName: sf.storeName || meta.serverName,
      refund,
      layout,
      accentColor: sf.accentColor,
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

  const posOrderRefundMatch = pathname.match(/^\/api\/pos\/orders\/([^/]+)\/refund$/);
  if (method === 'POST' && posOrderRefundMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    if (!commerce?.orders) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const decodedRef = safeDecodeParam(posOrderRefundMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const body = await readJsonBody(req);
    let order = await commerce.orders.get(ref).catch(() => null);
    if (!order && typeof commerce.orders.getByNumber === 'function') {
      order = await commerce.orders.getByNumber(ref).catch(() => null);
    }
    if (!order) {
      const allOrders = await safeCommerceList(() => commerce.orders.list());
      order =
        allOrders.find(
          (o) => String(o?.orderNumber || '').trim() === ref || String(o?.id || '').trim() === ref,
        ) || null;
    }
    if (!order) {
      sendJson(res, 404, { error: `Order not found: ${ref}` });
      return true;
    }

    const sf = store.getStorefrontConfig();
    const orderRef = order.orderNumber || order.id;
    const currency = String(order.currency || sf.currency || 'USD').toUpperCase();
    const decimals = currencyMinorDecimals(currency);
    const refundMethod = String(body.refundMethod || 'cash')
      .trim()
      .toLowerCase();
    if (!['cash', 'card', 'store_credit', 'other'].includes(refundMethod)) {
      sendJson(res, 400, {
        error: 'refundMethod must be one of: cash, card, store_credit, other.',
      });
      return true;
    }

    try {
      const orderTotalScaled = parseDecimalToScaled(
        String(order.totalAmountExact ?? order.totalAmount ?? '0'),
        'orderTotal',
      );
      const priorRefundedScaled = store.sumPosRefundsForOrderScaled(order.id);
      const remainingScaled =
        orderTotalScaled > priorRefundedScaled ? orderTotalScaled - priorRefundedScaled : 0n;
      const requestedScaled =
        body.amount !== undefined && body.amount !== null && String(body.amount).trim() !== ''
          ? parseDecimalToScaled(String(body.amount), 'amount')
          : remainingScaled;
      if (requestedScaled <= 0n) {
        sendJson(res, 400, {
          error: 'Refund amount must be positive (order may already be fully refunded).',
        });
        return true;
      }
      if (requestedScaled > remainingScaled) {
        sendJson(res, 409, {
          error: `Refund amount ${formatScaledDecimal(requestedScaled, decimals)} ${currency} exceeds remaining refundable balance (${formatScaledDecimal(remainingScaled, decimals)} ${currency}).`,
        });
        return true;
      }
      const refundAmountStr = formatScaledDecimal(requestedScaled, decimals);
      if (
        checkSpendCap &&
        !checkSpendCap(
          res,
          refundAmountStr,
          store.getOperatorPolicy().maxSingleRefundAmount,
          'POS refund',
        )
      ) {
        return true;
      }

      const restock = body.restock !== false;
      const orderItemsList = Array.isArray(order.items) ? order.items : [];
      const orderQtyBySku = new Map();
      const orderNameBySku = new Map();
      for (const it of orderItemsList) {
        const sku = String(it?.sku || '').trim();
        const qty = Number.parseInt(String(it?.quantity || 0), 10) || 0;
        if (!sku || qty <= 0) continue;
        orderQtyBySku.set(sku, (orderQtyBySku.get(sku) || 0) + qty);
        if (!orderNameBySku.has(sku)) {
          orderNameBySku.set(sku, String(it?.name || sku).trim());
        }
      }
      const alreadyRestockedBySku =
        typeof store.sumRestockedPosRefundQtyBySku === 'function'
          ? store.sumRestockedPosRefundQtyBySku(order.id)
          : new Map();

      let refundItems = [];
      if (Array.isArray(body.items) && body.items.length > 0) {
        const requestedBySku = new Map();
        for (const it of body.items) {
          const sku = String(it?.sku || '').trim();
          const qty = Number.parseInt(String(it?.quantity ?? 0), 10);
          if (!sku || !Number.isInteger(qty) || qty <= 0) {
            sendJson(res, 400, {
              error: 'Each refund item must include a valid sku and positive integer quantity.',
            });
            return true;
          }
          if (orderQtyBySku.size > 0 && !orderQtyBySku.has(sku)) {
            sendJson(res, 400, {
              error: `Item SKU "${sku}" does not belong to order ${orderRef}.`,
            });
            return true;
          }
          const cumulative = (requestedBySku.get(sku) || 0) + qty;
          const orderedQty = orderQtyBySku.get(sku);
          if (orderedQty !== undefined) {
            const maxAllowed = restock
              ? Math.max(0, orderedQty - (alreadyRestockedBySku.get(sku) || 0))
              : orderedQty;
            if (cumulative > maxAllowed) {
              sendJson(res, 400, {
                error: `Refund quantity ${cumulative} for SKU "${sku}" exceeds remaining refundable/restockable quantity (${maxAllowed}).`,
              });
              return true;
            }
          }
          requestedBySku.set(sku, cumulative);
        }
        refundItems = Array.from(requestedBySku.entries()).map(([sku, quantity]) => ({
          sku,
          name: orderNameBySku.get(sku) || sku,
          quantity,
        }));
      } else {
        for (const [sku, orderedQty] of orderQtyBySku.entries()) {
          const remainingQty = restock
            ? Math.max(0, orderedQty - (alreadyRestockedBySku.get(sku) || 0))
            : orderedQty;
          if (remainingQty > 0) {
            refundItems.push({
              sku,
              name: orderNameBySku.get(sku) || sku,
              quantity: remainingQty,
            });
          }
        }
      }

      const restockedItems = [];
      if (restock && typeof commerce.inventory?.adjust === 'function') {
        for (const it of refundItems) {
          if (!it.sku || it.quantity <= 0) continue;
          try {
            await commerce.inventory.adjust(it.sku, it.quantity, `POS refund ${orderRef}`);
            restockedItems.push({ sku: it.sku, quantity: it.quantity });
          } catch {
            // Non-blocking if SKU has no tracked inventory record.
          }
        }
      }

      // Sync refund into the core commerce payments ledger when a completed payment exists.
      let ledgerRefund = null;
      if (
        commerce.payments &&
        typeof commerce.payments.list === 'function' &&
        typeof commerce.payments.createRefundExact === 'function'
      ) {
        try {
          const orderPayments = await safeCommerceList(() =>
            commerce.payments.list({ orderId: order.id }),
          );
          const paid = orderPayments.find((p) => {
            const st = String(p?.status || '').toLowerCase();
            return st === 'completed' || st === 'captured' || st === 'paid';
          });
          if (paid?.id) {
            ledgerRefund = await commerce.payments.createRefundExact({
              paymentId: paid.id,
              amount: refundAmountStr,
              reason: body.reason
                ? String(body.reason).trim().slice(0, 200)
                : `POS refund ${orderRef}`,
            });
          }
        } catch {
          // Best-effort payment ledger reconciliation.
        }
      }

      const registerId =
        String(body.registerId || 'register-1')
          .trim()
          .slice(0, 64) || 'register-1';
      let attachedShiftId = null;
      let shiftZReport = null;
      if (refundMethod === 'cash') {
        const openShift = store.getOpenPosShift(registerId);
        if (openShift && openShift.currency === currency) {
          const ev = store.recordPosShiftEvent({
            shiftId: openShift.id,
            type: 'refund',
            orderId: order.id,
            orderNumber: orderRef,
            paymentMethod: 'cash',
            amount: refundAmountStr,
            cashDelta: `-${refundAmountStr}`,
            note: body.reason
              ? String(body.reason).trim().slice(0, 200)
              : `POS cash refund ${orderRef}`,
            actor: auth.principal.name,
          });
          attachedShiftId = openShift.id;
          shiftZReport = ev.zReport;
        }
      }

      const refund = store.recordPosRefund({
        orderId: order.id,
        orderNumber: orderRef,
        shiftId: attachedShiftId,
        registerId,
        refundMethod,
        currency,
        amount: refundAmountStr,
        restocked: restockedItems.length > 0,
        items: refundItems,
        reason: body.reason ?? null,
        cashier: auth.principal.name,
      });

      eventBus.publish('commerce.pos.refund_completed', {
        refund_id: refund.id,
        order_id: order.id,
        order_number: orderRef,
        register_id: registerId,
        shift_id: attachedShiftId,
        refund_method: refundMethod,
        amount: refundAmountStr,
        currency,
        items: restockedItems,
        restocked_count: restockedItems.length,
        refund_digest: refund.refundDigest,
        cashier: auth.principal.name,
      });

      sendJson(res, 201, {
        success: true,
        refund,
        ledgerRefund,
        restockedItems,
        shiftId: attachedShiftId,
        zReport: shiftZReport,
        thermalReceiptUrl: `/api/pos/refunds/${encodeURIComponent(refund.id)}/receipt?layout=thermal`,
        a4ReceiptUrl: `/api/pos/refunds/${encodeURIComponent(refund.id)}/receipt?layout=a4`,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/pos/pickups') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    const pickups = store.listStorefrontPickups({
      status: reqUrl.searchParams.get('status') || null,
      limit: reqUrl.searchParams.get('limit') || 50,
    });
    sendJson(res, 200, { pickups });
    return true;
  }

  const posPickupCompleteMatch = pathname.match(/^\/api\/pos\/pickups\/([^/]+)\/complete$/);
  if (method === 'POST' && posPickupCompleteMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const decodedRef = safeDecodeParam(posPickupCompleteMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const body = await readJsonBody(req);
    const pickupCode = body.pickupCode ?? body.code ?? '';
    try {
      const pickup = store.completeStorefrontPickup(ref, {
        pickupCode,
        actor: auth.principal.name,
      });
      if (typeof commerce?.orders?.updateStatus === 'function') {
        await commerce.orders.updateStatus(pickup.orderId, 'delivered').catch(() => undefined);
      }
      eventBus.publish('commerce.pos.pickup_completed', {
        pickup_id: pickup.id,
        order_id: pickup.orderId,
        order_number: pickup.orderNumber,
        customer_email: pickup.customerEmail,
        picked_up_by: auth.principal.name,
      });
      sendJson(res, 200, { success: true, pickup });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/pos/qr-preview') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const qrMethod = String(body.paymentMethod || '')
      .trim()
      .toLowerCase();
    if (!POS_QR_PAYMENT_METHODS.includes(qrMethod)) {
      sendJson(res, 400, {
        error: `paymentMethod must be one of: ${POS_QR_PAYMENT_METHODS.join(', ')}.`,
      });
      return true;
    }
    try {
      const resolved = await resolveStorefrontQuote({
        items: body.items,
        couponCode: body.couponCode ?? null,
        giftCardCode: body.giftCardCode ?? null,
        inPerson: true,
      });
      const sf = resolved.storefront;
      const previewRef = String(body.reference || `POS-${Date.now().toString(36).toUpperCase()}`);
      const instruction = buildZeroSaasPaymentInstruction({
        paymentMethod: qrMethod,
        storeName: sf.storeName || meta.serverName,
        orderRef: previewRef,
        amountDue: resolved.quote.amountDue,
        currency: resolved.quote.currency,
        bankPaymentConfig: sf.bankPaymentConfig || {},
      });
      const qrSvg = instruction.qrPayload
        ? renderQrSvg(instruction.qrPayload, {
            size: 240,
            label: `${qrMethod} payment QR`,
          })
        : null;
      sendJson(res, 200, {
        success: true,
        quote: resolved.quote,
        instruction,
        qrSvg,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const posReceiptMatch = pathname.match(/^\/api\/pos\/orders\/([^/]+)\/receipt$/);
  if (method === 'GET' && posReceiptMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce?.orders) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const decodedRef = safeDecodeParam(posReceiptMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const reqUrl = new URL(req.url || '/', 'http://localhost');
    let order = await commerce.orders.get(ref).catch(() => null);
    if (!order && typeof commerce.orders.getByNumber === 'function') {
      order = await commerce.orders.getByNumber(ref).catch(() => null);
    }
    if (!order) {
      const allOrders = await safeCommerceList(() => commerce.orders.list());
      order =
        allOrders.find(
          (o) => String(o?.orderNumber || '').trim() === ref || String(o?.id || '').trim() === ref,
        ) || null;
    }
    if (!order) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
    }
    const sf = store.getStorefrontConfig();
    const receipt = {
      orderId: order.id,
      orderNumber: order.orderNumber || order.id,
      status: order.status || 'pending',
      currency: order.currency || sf.currency,
      totalAmount: String(order.totalAmountExact ?? order.totalAmount ?? '0.00'),
      items: Array.isArray(order.items)
        ? order.items.map((it) => ({
            sku: it.sku,
            name: it.name,
            quantity: it.quantity,
            unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? '0.00'),
          }))
        : [],
      createdAt: order.createdAt || null,
    };
    const digest = computeOrderReceiptDigest(receipt);
    const totalScaled = parseDecimalToScaled(receipt.totalAmount, 'receiptTotal');
    const taxBps = Math.max(
      0,
      Math.min(5000, Number.parseInt(String(sf.taxRateBps || 0), 10) || 0),
    );
    const taxScaled =
      taxBps > 0
        ? sf.pricesIncludeTax
          ? (totalScaled * BigInt(taxBps) + (10_000n + BigInt(taxBps)) / 2n) /
            (10_000n + BigInt(taxBps))
          : (totalScaled * BigInt(taxBps) + 5_000n) / 10_000n
        : 0n;
    const taxAmountStr = formatScaledDecimal(taxScaled, currencyMinorDecimals(receipt.currency));
    const compliance = sf.compliance
      ? {
          taxIdNumber: sf.compliance.taxIdNumber || null,
          taxIdLabel: sf.compliance.taxIdLabel || 'Tax ID',
          buyerTaxId: reqUrl.searchParams.get('buyerTaxId') || null,
          indiaGstBreakdown:
            sf.compliance.sellerCountry === 'IN' && taxScaled > 0n
              ? computeIndiaGstBreakdown({
                  taxAmount: taxAmountStr,
                  sellerState: sf.compliance.sellerState || 'MH',
                  buyerState:
                    reqUrl.searchParams.get('buyerState') || sf.compliance.sellerState || 'MH',
                  currency: receipt.currency,
                })
              : null,
          zatcaQrBase64:
            sf.compliance.enableZatcaQr || sf.compliance.sellerCountry === 'SA'
              ? buildZatcaPhase1TlvBase64({
                  sellerName: sf.storeName || meta.serverName,
                  vatNumber: sf.compliance.taxIdNumber || '',
                  timestampIso: receipt.createdAt || new Date().toISOString(),
                  totalWithVat: receipt.totalAmount,
                  vatTotal: taxAmountStr,
                })
              : null,
        }
      : null;
    if (reqUrl.searchParams.get('format') === 'json') {
      sendJson(res, 200, { receipt, receiptDigest: digest, compliance });
      return true;
    }
    const layout = reqUrl.searchParams.get('layout') === 'a4' ? 'a4' : 'thermal';
    const { html, csp } = renderPrintableOrderReceiptHtml({
      storeName: sf.storeName || meta.serverName,
      accentColor: sf.accentColor,
      supportEmail: sf.supportEmail,
      receipt,
      digest,
      layout,
      taxSummary:
        taxBps > 0
          ? {
              label: sf.pricesIncludeTax
                ? `Includes Tax (${(taxBps / 100).toFixed(2)}%)`
                : `Tax (${(taxBps / 100).toFixed(2)}%)`,
              amount: taxAmountStr,
            }
          : null,
      compliance,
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

    // Offline POS queue replay safety via atomic Idempotency-Key claim
    const rawIdemKey = String(req.headers['idempotency-key'] || body.idempotencyKey || '').trim();
    const posIdemKey = rawIdemKey ? `pos:${rawIdemKey.slice(0, 120)}` : null;
    const reqHash = posIdemKey
      ? crypto.createHash('sha256').update(JSON.stringify(body)).digest('hex')
      : null;
    let posIdemClaimed = false;
    let posIdemSaved = false;
    if (posIdemKey) {
      const claim = store.claimStorefrontIdempotency(posIdemKey, reqHash);
      if (!claim.claimed && claim.existing) {
        if (claim.existing.requestHash !== reqHash) {
          sendJson(res, 409, {
            error: 'Idempotency-Key was already used with a different POS payload.',
          });
          return true;
        }
        if (claim.existing.inFlight) {
          sendJson(res, 409, {
            error: 'A POS checkout with this Idempotency-Key is already in progress.',
          });
          return true;
        }
        sendJson(res, claim.existing.statusCode, claim.existing.payload, {
          'X-Idempotent-Replay': 'true',
        });
        return true;
      }
      posIdemClaimed = claim.claimed;
    }
    const releasePosClaimIfUnsaved = () => {
      if (posIdemClaimed && !posIdemSaved && posIdemKey) {
        store.releaseStorefrontIdempotency(posIdemKey, reqHash);
        posIdemClaimed = false;
      }
    };

    const paymentMethodRaw = String(body.paymentMethod || 'cash')
      .trim()
      .toLowerCase();
    if (!POS_PAYMENT_METHODS.includes(paymentMethodRaw)) {
      releasePosClaimIfUnsaved();
      sendJson(res, 400, {
        error: `paymentMethod must be one of: ${POS_PAYMENT_METHODS.join(', ')}.`,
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
        releasePosClaimIfUnsaved();
        sendJson(res, 409, {
          error: 'Insufficient inventory for one or more scanned items.',
          outOfStock: resolved.outOfStock,
        });
        return true;
      }

      let cash = null;
      let splitTender = null;
      const dueScaled = parseDecimalToScaled(resolved.quote.amountDue, 'amountDue');
      if (paymentMethodRaw === 'split' && dueScaled > 0n) {
        splitTender = calculateSplitTender(
          resolved.quote.amountDue,
          body.splitPayments,
          resolved.quote.currency,
        );
        if (!splitTender.sufficient) {
          releasePosClaimIfUnsaved();
          sendJson(res, 400, {
            error: `Insufficient split tender (short by ${splitTender.shortfall} ${splitTender.currency}).`,
            splitTender,
          });
          return true;
        }
      } else if (paymentMethodRaw === 'cash' && dueScaled > 0n) {
        const tenderedStr =
          body.tenderedAmount !== undefined && body.tenderedAmount !== null
            ? String(body.tenderedAmount)
            : resolved.quote.amountDue;
        cash = calculateCashChange(resolved.quote.amountDue, tenderedStr, resolved.quote.currency);
        if (!cash.sufficient) {
          releasePosClaimIfUnsaved();
          sendJson(res, 400, {
            error: `Insufficient cash tendered (short by ${cash.shortfall} ${cash.currency}).`,
            cash,
          });
          return true;
        }
      }

      // Validate QR payment rail configuration BEFORE creating order so errors fail cleanly without partial state.
      const isQrRail = POS_QR_PAYMENT_METHODS.includes(paymentMethodRaw);
      let paymentInstruction = null;
      let paymentQrSvg = null;
      if (isQrRail && dueScaled > 0n) {
        buildZeroSaasPaymentInstruction({
          paymentMethod: paymentMethodRaw,
          storeName: resolved.storefront.storeName || meta.serverName,
          orderRef: 'POS-CHECK',
          amountDue: resolved.quote.amountDue,
          currency: resolved.quote.currency,
          bankPaymentConfig: resolved.storefront.bankPaymentConfig || {},
        });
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
              stockPolicy: 'reject_if_insufficient',
            })
          : await commerce.orders.create({
              customerId: customer.id,
              items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
              currency: resolved.quote.currency,
              stockPolicy: 'reject_if_insufficient',
            });
      const orderRef = order.orderNumber || order.id;

      if (
        resolved.promotion?.id &&
        parseDecimalToScaled(resolved.quote.discountAmount || '0', 'discount') > 0n &&
        typeof commerce.promotions?.recordUsage === 'function'
      ) {
        await commerce.promotions
          .recordUsage(
            resolved.promotion.id,
            resolved.coupon?.id || null,
            customer.id,
            order.id,
            null,
            resolved.quote.discountAmount,
            resolved.quote.currency,
          )
          .catch(() => undefined);
      }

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
              : isQrRail
                ? 'bank_transfer'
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
      if (isQrRail && dueScaled > 0n) {
        paymentInstruction = buildZeroSaasPaymentInstruction({
          paymentMethod: paymentMethodRaw,
          storeName: resolved.storefront.storeName || meta.serverName,
          orderRef,
          amountDue: resolved.quote.amountDue,
          currency: resolved.quote.currency,
          bankPaymentConfig: resolved.storefront.bankPaymentConfig || {},
        });
        paymentQrSvg = paymentInstruction.qrPayload
          ? renderQrSvg(paymentInstruction.qrPayload, {
              size: 220,
              label: `${paymentMethodRaw} QR`,
            })
          : null;
      }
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
      const thermalReceiptUrl = `/api/pos/orders/${encodeURIComponent(orderRef)}/receipt?layout=thermal`;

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

      // Auto-record sale into active open cash drawer shift for this register (exact BigInt cash delta)
      const registerId =
        String(body.registerId || 'register-1')
          .trim()
          .slice(0, 64) || 'register-1';
      let attachedShiftId = null;
      const openShift = store.getOpenPosShift(registerId);
      if (openShift && openShift.currency === resolved.quote.currency) {
        const curDecimals = currencyMinorDecimals(resolved.quote.currency);
        let netCashDelta = formatScaledDecimal(0n, curDecimals);
        if (paymentMethodRaw === 'cash' && dueScaled > 0n) {
          netCashDelta = resolved.quote.amountDue;
        } else if (paymentMethodRaw === 'split' && splitTender) {
          let cashLegScaled = 0n;
          for (const leg of splitTender.legs) {
            if (leg.method === 'cash') {
              cashLegScaled += parseDecimalToScaled(leg.amount, 'splitCashLeg');
            }
          }
          const changeScaled = parseDecimalToScaled(splitTender.changeDue, 'splitChange');
          const netScaled = cashLegScaled > changeScaled ? cashLegScaled - changeScaled : 0n;
          netCashDelta = formatScaledDecimal(netScaled, curDecimals);
        }
        try {
          store.recordPosShiftEvent({
            shiftId: openShift.id,
            type: 'sale',
            orderId: order.id,
            orderNumber: orderRef,
            paymentMethod: paymentMethodRaw,
            amount: resolved.quote.total,
            taxAmount: resolved.quote.taxAmount,
            cashDelta: netCashDelta,
            actor: auth.principal.name,
          });
          attachedShiftId = openShift.id;
        } catch {
          // Non-blocking: order & ledger payment already succeeded.
        }
      }

      eventBus.publish('commerce.pos.sale_completed', {
        order_id: order.id,
        order_number: orderRef,
        register_id: registerId,
        shift_id: attachedShiftId,
        payment_method: paymentMethodRaw,
        items: resolved.quote.items.map((it) => ({ sku: it.sku, quantity: it.quantity })),
        total: resolved.quote.total,
        currency: resolved.quote.currency,
        change_due: cash?.changeDue || splitTender?.changeDue || '0.00',
        cashier: auth.principal.name,
        receipt_digest: receiptDigest,
      });
      eventBus.publish('commerce.order.created', {
        order_id: order.id,
        order_number: orderRef,
        source: 'pos',
        items: resolved.quote.items.map((it) => ({ sku: it.sku, quantity: it.quantity })),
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
        registerId,
        shiftId: attachedShiftId,
        paymentMethod: paymentMethodRaw,
        paymentRecord,
        paymentInstruction,
        paymentQrSvg,
        cash,
        splitTender,
        giftCard: giftCardRedemption,
        receiptDigest,
        receiptUrl,
        thermalReceiptUrl,
      };
      if (posIdemKey) {
        store.saveStorefrontIdempotency(posIdemKey, reqHash, 201, responsePayload);
        posIdemSaved = true;
      }
      sendJson(res, 201, responsePayload);
    } catch (err) {
      releasePosClaimIfUnsaved();
      const message = err instanceof Error ? err.message : String(err);
      const status =
        err?.statusCode ||
        (/insufficient.*(stock|inventory)|out of stock/i.test(message) ? 409 : 400);
      sendJson(res, status, {
        error: message,
      });
    }
    return true;
  }

  return false;
}
