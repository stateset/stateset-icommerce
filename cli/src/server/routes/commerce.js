/**
 * Modular Routes: Direct Commerce Store Inspection & Governed CRUD (`/api/commerce/*`)
 *
 * Covers summary, analytics, orders, shipments, returns, payments/refunds, products,
 * customers, inventory, promotions/coupons, gift cards, store credits, subscriptions,
 * carts, B2B invoices, reviews, loyalty, formula-safe CSV export, and Shopify/CSV import.
 */

import crypto from 'node:crypto';
import { MAX_CSV_BYTES, importCsvIntoCommerce } from '../csv-import.js';
import {
  dispatchBackInStockAlertsForSku,
  renderReturnUpdateEmail,
  renderShipmentDispatchedEmail,
} from '../email-mailer.js';
import { computeOrderReceiptDigest } from '../payment-checkout.js';
import { listEInvoiceFormats, renderRegionalEInvoice } from '../e-invoicing.js';
import { listAccountingExportFormats, renderAccountingExport } from '../accounting-exports.js';

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function renderOrderPackingSlipHtml({ storeName, order, customer, shipments = [] }) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const orderRef = order.orderNumber || order.id;
  const currency = String(order.currency || 'USD').toUpperCase();
  const items = Array.isArray(order.items) ? order.items : [];
  const totalUnits = items.reduce((acc, it) => acc + Number(it?.quantity || 0), 0);
  const tracking =
    order.trackingNumber || shipments.find((s) => s?.trackingNumber)?.trackingNumber || null;
  const customerName = customer
    ? `${customer.firstName || ''} ${customer.lastName || ''}`.trim() ||
      customer.email ||
      'Customer'
    : 'Walk-in / Guest';
  const shipAddress =
    typeof order.shippingAddress === 'string'
      ? order.shippingAddress
      : order.shippingAddress && typeof order.shippingAddress === 'object'
        ? [
            order.shippingAddress.line1,
            order.shippingAddress.line2,
            order.shippingAddress.city,
            order.shippingAddress.state,
            order.shippingAddress.postalCode,
            order.shippingAddress.country,
          ]
            .filter(Boolean)
            .join(', ')
        : '';

  const rowsHtml =
    items.length > 0
      ? items
          .map(
            (it) => `<tr>
          <td class="chk">&#9744;</td>
          <td class="mono">${escapeHtml(it.sku || '-')}</td>
          <td>${escapeHtml(it.name || it.sku || 'Item')}</td>
          <td class="num">${escapeHtml(it.quantity ?? 1)}</td>
          <td class="num mono">${escapeHtml(currency)} ${escapeHtml(it.unitPriceExact ?? it.unitPrice ?? '0.00')}</td>
          <td class="num mono">${escapeHtml(currency)} ${escapeHtml(it.totalExact ?? it.total ?? it.unitPriceExact ?? '0.00')}</td>
        </tr>`,
          )
          .join('\n')
      : '<tr><td colspan="6" class="muted">No line items recorded on order.</td></tr>';

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>Packing Slip — ${escapeHtml(orderRef)}</title>
  <style nonce="${nonce}">
    * { box-sizing: border-box; }
    body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; color: #0f172a; margin: 0; padding: 28px; background: #fff; }
    .sheet { max-width: 780px; margin: 0 auto; border: 1px solid #cbd5e1; border-radius: 12px; padding: 28px; }
    .top { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; border-bottom: 2px solid #0f172a; padding-bottom: 16px; margin-bottom: 20px; }
    h1 { margin: 0 0 4px; font-size: 1.35rem; }
    .badge { display: inline-block; padding: 4px 10px; border-radius: 6px; background: #0f172a; color: #fff; font-size: 0.78rem; font-weight: 700; letter-spacing: 0.08em; }
    .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin-bottom: 20px; font-size: 0.9rem; }
    .box { border: 1px solid #e2e8f0; border-radius: 8px; padding: 12px; }
    .label { font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.06em; color: #64748b; margin-bottom: 4px; font-weight: 700; }
    table { width: 100%; border-collapse: collapse; margin-bottom: 18px; font-size: 0.9rem; }
    th, td { border-bottom: 1px solid #e2e8f0; padding: 9px 8px; text-align: left; }
    th { background: #f8fafc; font-size: 0.76rem; text-transform: uppercase; letter-spacing: 0.05em; color: #475569; }
    .chk { width: 32px; font-size: 1.15rem; text-align: center; }
    .num { text-align: right; }
    .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
    .muted { color: #64748b; }
    .summary { display: flex; justify-content: space-between; align-items: center; padding-top: 12px; border-top: 2px solid #0f172a; font-weight: 700; }
    .actions { margin-top: 20px; display: flex; gap: 10px; }
    button { padding: 9px 16px; border-radius: 8px; border: 1px solid #0f172a; background: #0f172a; color: #fff; font-weight: 600; cursor: pointer; }
    @media print { .actions { display: none; } body { padding: 0; } .sheet { border: none; padding: 0; } }
  </style>
</head>
<body>
  <div class="sheet">
    <div class="top">
      <div>
        <h1>${escapeHtml(storeName)}</h1>
        <div class="muted">Order <span class="mono">${escapeHtml(orderRef)}</span> · ${escapeHtml(order.createdAt || new Date().toISOString())}</div>
      </div>
      <span class="badge">PACKING SLIP</span>
    </div>
    <div class="grid">
      <div class="box">
        <div class="label">Ship To</div>
        <div><strong>${escapeHtml(customerName)}</strong></div>
        ${customer?.email ? `<div class="muted">${escapeHtml(customer.email)}</div>` : ''}
        ${shipAddress ? `<div style="margin-top:4px">${escapeHtml(shipAddress)}</div>` : '<div class="muted">In-person / digital fulfillment</div>'}
      </div>
      <div class="box">
        <div class="label">Fulfillment Details</div>
        <div>Status: <strong>${escapeHtml(order.status || 'pending')}</strong></div>
        <div>Units to pick: <strong>${escapeHtml(totalUnits)}</strong></div>
        ${tracking ? `<div>Tracking: <span class="mono">${escapeHtml(tracking)}</span></div>` : ''}
      </div>
    </div>
    <table>
      <thead>
        <tr>
          <th class="chk">Pick</th>
          <th>SKU</th>
          <th>Item</th>
          <th class="num">Qty</th>
          <th class="num">Unit</th>
          <th class="num">Line Total</th>
        </tr>
      </thead>
      <tbody>
        ${rowsHtml}
      </tbody>
    </table>
    <div class="summary">
      <span>Packed by: _______________________</span>
      <span class="mono">Total: ${escapeHtml(currency)} ${escapeHtml(order.totalAmountExact ?? order.totalAmount ?? '0.00')}</span>
    </div>
    <div class="actions">
      <button id="print-slip-btn" type="button">Print Packing Slip</button>
    </div>
  </div>
  <script nonce="${nonce}">
    document.getElementById('print-slip-btn').addEventListener('click', function () { window.print(); });
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "frame-ancestors 'none'",
    "base-uri 'none'",
  ].join('; ');

  return { html, csp };
}

function getGiftCardsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.giftCards === 'function') return commerce.giftCards();
  if (commerce.giftCards && typeof commerce.giftCards === 'object') return commerce.giftCards;
  return null;
}

function getStoreCreditsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.storeCredits === 'function') return commerce.storeCredits();
  if (commerce.storeCredits && typeof commerce.storeCredits === 'object')
    return commerce.storeCredits;
  return null;
}

function getSubscriptionsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.subscriptions === 'function') return commerce.subscriptions();
  if (commerce.subscriptions && typeof commerce.subscriptions === 'object')
    return commerce.subscriptions;
  return null;
}

function getAnalyticsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.analytics === 'function') return commerce.analytics();
  if (commerce.analytics && typeof commerce.analytics === 'object') return commerce.analytics;
  return null;
}

function getReviewsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.reviews === 'function') return commerce.reviews();
  if (commerce.reviews && typeof commerce.reviews === 'object') return commerce.reviews;
  return null;
}

function getLoyaltyApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.loyalty === 'function') return commerce.loyalty();
  if (commerce.loyalty && typeof commerce.loyalty === 'object') return commerce.loyalty;
  return null;
}

function escapeCsvCell(value) {
  const str = value === null || value === undefined ? '' : String(value);
  const safe = /^[=+\-@\t\r]/.test(str) ? `'${str}` : str;
  if (/[",\n\r]/.test(safe)) {
    return `"${safe.replace(/"/g, '""')}"`;
  }
  return safe;
}

function toFormulaSafeCsv(headers, rows) {
  const lines = [headers.map(escapeCsvCell).join(',')];
  for (const row of rows) {
    lines.push(row.map(escapeCsvCell).join(','));
  }
  return `${lines.join('\r\n')}\r\n`;
}

export async function handleCommerceRoutes(req, res, pathname, method, url, ctx) {
  if (!pathname.startsWith('/api/commerce/')) return false;
  const {
    store,
    commerce,
    eventBus,
    emailService,
    meta,
    allowApply,
    kernel,
    requireAuth,
    checkCommerceWriteGuards,
    checkSpendCap,
    readJsonBody,
    sendJson,
    parseIntParam,
    safeCommerceList,
    safeCommerceCall,
    getPromotionsApi,
    getShipmentsApi,
    getCartsApi,
    getInvoicesApi,
    getOrigin,
    SECURITY_HEADERS,
  } = ctx;

  async function dispatch() {
    // ------------------------------------------------------------------------
    // Direct Commerce Store Inspection (`/api/commerce/*`)
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/commerce/summary') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const [
        orders,
        customers,
        products,
        inventory,
        reorder,
        pendingReturns,
        payments,
        promotions,
        shipments,
        abandonedCarts,
        overdueInvoices,
      ] = await Promise.all([
        safeCommerceList(() => commerce.orders.list()),
        safeCommerceList(() => commerce.customers.list()),
        safeCommerceList(() => commerce.products.list()),
        safeCommerceList(() => commerce.inventory.list()),
        safeCommerceList(() => commerce.inventory.getReorderNeeded()),
        safeCommerceList(() => commerce.returns.listPending()),
        safeCommerceList(() => commerce.payments?.list?.()),
        safeCommerceList(() => getPromotionsApi(commerce)?.list?.({})),
        safeCommerceList(() => getShipmentsApi(commerce)?.list?.()),
        safeCommerceList(() => getCartsApi(commerce)?.getAbandoned?.()),
        safeCommerceList(() => getInvoicesApi(commerce)?.getOverdue?.()),
      ]);
      const activePromotions = promotions.filter(
        (p) => String(p?.status || '').toLowerCase() === 'active',
      ).length;
      const policy = store.getOperatorPolicy();
      return sendJson(res, 200, {
        serverId: meta.serverId,
        serverName: meta.serverName,
        allowApply,
        kernelEnabled: Boolean(kernel),
        maintenanceMode: Boolean(policy.maintenanceMode),
        webhookSources: store.listWebhookSources().length,
        counts: {
          orders: orders.length,
          customers: customers.length,
          products: products.length,
          inventoryItems: inventory.length,
          reorderNeeded: reorder.length,
          pendingReturns: pendingReturns.length,
          payments: payments.length,
          activePromotions,
          shipments: shipments.length,
          abandonedCarts: abandonedCarts.length,
          overdueInvoices: overdueInvoices.length,
        },
        observedAt: new Date().toISOString(),
      });
    }

    if (method === 'GET' && pathname === '/api/commerce/orders') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const orders = await safeCommerceList(() => commerce.orders.list());
      return sendJson(res, 200, {
        orders: orders.slice(0, limit),
        total: orders.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/orders') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
      const rawItems = Array.isArray(body.items) ? body.items : [];
      if (!customerId || rawItems.length === 0) {
        return sendJson(res, 400, { error: 'customerId and at least one item are required.' });
      }
      const normalizedItems = [];
      for (const item of rawItems) {
        const sku = typeof item?.sku === 'string' ? item.sku.trim() : '';
        const name = typeof item?.name === 'string' && item.name.trim() ? item.name.trim() : sku;
        const quantity = Math.floor(Number(item?.quantity));
        const priceStr = String(item?.unitPrice ?? '').trim();
        if (
          !sku ||
          !Number.isFinite(quantity) ||
          quantity < 1 ||
          !/^\d+(?:\.\d{1,4})?$/.test(priceStr)
        ) {
          return sendJson(res, 400, {
            error: 'Each item requires sku, quantity >= 1, and a decimal unitPrice (e.g. "29.99").',
          });
        }
        normalizedItems.push({ sku, name, quantity, unitPrice: priceStr });
      }
      const currency =
        typeof body.currency === 'string' && body.currency.trim()
          ? body.currency.trim().toUpperCase()
          : 'USD';
      try {
        const order =
          typeof commerce.orders.createExact === 'function'
            ? await commerce.orders.createExact({ customerId, items: normalizedItems, currency })
            : await commerce.orders.create({
                customerId,
                items: normalizedItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
                currency,
              });
        eventBus.publish('commerce.order.created', {
          order_id: order.id,
          order_number: order.orderNumber || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, order });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const orderPackingSlipMatch = pathname.match(
      /^\/api\/commerce\/orders\/([^/]+)\/packing-slip$/,
    );
    if (method === 'GET' && orderPackingSlipMatch) {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const orderId = decodeURIComponent(orderPackingSlipMatch[1]);
      const order = await commerce.orders.get(orderId).catch(() => null);
      if (!order) return sendJson(res, 404, { error: 'Order not found' });
      const shipApi = getShipmentsApi(commerce);
      const [customer, allShipments] = await Promise.all([
        order.customerId ? commerce.customers.get(order.customerId).catch(() => null) : null,
        shipApi && typeof shipApi.list === 'function'
          ? safeCommerceList(() => shipApi.list())
          : Promise.resolve([]),
      ]);
      const sf = store.getStorefrontConfig();
      const { html, csp } = renderOrderPackingSlipHtml({
        storeName: sf.storeName || meta.serverName,
        order,
        customer,
        shipments: allShipments.filter((s) => s?.orderId === order.id),
      });
      res.writeHead(200, {
        'Content-Type': 'text/html; charset=utf-8',
        'Cache-Control': 'no-store',
        'Content-Security-Policy': csp,
        ...ctx.SECURITY_HEADERS,
      });
      res.end(html);
      return;
    }

    const orderEInvoiceMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)\/e-invoice$/);
    if (method === 'GET' && orderEInvoiceMatch) {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const orderId = decodeURIComponent(orderEInvoiceMatch[1]);
      const order = await commerce.orders.get(orderId).catch(() => null);
      if (!order) return sendJson(res, 404, { error: 'Order not found' });
      const customer = order.customerId
        ? await commerce.customers.get(order.customerId).catch(() => null)
        : null;
      const sf = store.getStorefrontConfig();
      const orderRef = order.orderNumber || order.id;
      const receiptDigest = computeOrderReceiptDigest({
        orderId: order.id,
        orderNumber: orderRef,
        currency: order.currency || sf.currency || 'EUR',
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
      });
      const format = (url.searchParams.get('format') || 'ubl').trim().toLowerCase();
      try {
        const doc = renderRegionalEInvoice(format, {
          storeName: sf.storeName || meta.serverName,
          sellerTaxId: sf.compliance?.taxIdNumber || null,
          sellerCountry: sf.compliance?.sellerCountry || 'DE',
          sellerState: sf.compliance?.sellerState || 'MH',
          buyerState: url.searchParams.get('buyerState') || null,
          order,
          customer,
          buyerTaxId: url.searchParams.get('buyerTaxId') || null,
          taxRateBps: sf.taxRateBps || 0,
          pricesIncludeTax: Boolean(sf.pricesIncludeTax),
          receiptDigest,
        });
        res.writeHead(200, {
          'Content-Type': doc.contentType,
          'Content-Disposition': `attachment; filename="${doc.filename}"`,
          'Cache-Control': 'no-store',
          ...ctx.SECURITY_HEADERS,
        });
        res.end(doc.body);
      } catch (err) {
        return sendJson(res, 400, {
          error: err instanceof Error ? err.message : String(err),
          availableFormats: listEInvoiceFormats().map((f) => f.id),
        });
      }
      return;
    }

    const orderDetailMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)$/);
    if (method === 'GET' && orderDetailMatch) {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const orderId = decodeURIComponent(orderDetailMatch[1]);
      const order = await commerce.orders.get(orderId).catch(() => null);
      if (!order) return sendJson(res, 404, { error: 'Order not found' });
      const [customer, returns] = await Promise.all([
        order.customerId ? commerce.customers.get(order.customerId).catch(() => null) : null,
        safeCommerceList(() => commerce.returns.listForOrder(orderId)),
      ]);
      return sendJson(res, 200, { order, customer, returns, allowApply });
    }

    if (method === 'GET' && pathname === '/api/commerce/returns') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [allReturns, pendingReturns] = await Promise.all([
        safeCommerceList(() => commerce.returns.list()),
        safeCommerceList(() => commerce.returns.listPending()),
      ]);
      return sendJson(res, 200, {
        returns: allReturns.slice(0, limit),
        pending: pendingReturns.slice(0, limit),
        total: allReturns.length,
        allowApply,
      });
    }

    const returnApproveMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/approve$/);
    if (method === 'POST' && returnApproveMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const returnId = decodeURIComponent(returnApproveMatch[1]);
      try {
        const ret = await commerce.returns.approve(returnId);
        if (emailService.getResolvedConfig().autoReturnNotice && ret?.orderId) {
          const ord = await commerce.orders?.get?.(ret.orderId).catch(() => null);
          const cust = ord?.customerId
            ? await commerce.customers?.get?.(ord.customerId).catch(() => null)
            : null;
          if (cust?.email) {
            const sf = store.getStorefrontConfig();
            const rendered = renderReturnUpdateEmail({
              storeName: sf.storeName || meta.serverName,
              accentColor: sf.accentColor,
              orderNumber: ord?.orderNumber || ret.orderId,
              customerName: cust.firstName || 'Customer',
              returnId,
              status: 'approved',
            });
            await emailService
              .send({
                to: cust.email,
                subject: rendered.subject,
                html: rendered.html,
                text: rendered.text,
                template: 'return_approved',
                metadata: { returnId, orderId: ret.orderId },
              })
              .catch(() => undefined);
          }
        }
        eventBus.publish('commerce.return.approved', {
          return_id: returnId,
          order_id: ret?.orderId || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, return: ret });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const returnRejectMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/reject$/);
    if (method === 'POST' && returnRejectMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const returnId = decodeURIComponent(returnRejectMatch[1]);
      const body = await readJsonBody(req);
      const reason =
        typeof body.reason === 'string' && body.reason.trim()
          ? body.reason.trim()
          : 'Rejected via iCommerce Server';
      try {
        const ret = await commerce.returns.reject(returnId, reason);
        if (emailService.getResolvedConfig().autoReturnNotice && ret?.orderId) {
          const ord = await commerce.orders?.get?.(ret.orderId).catch(() => null);
          const cust = ord?.customerId
            ? await commerce.customers?.get?.(ord.customerId).catch(() => null)
            : null;
          if (cust?.email) {
            const sf = store.getStorefrontConfig();
            const rendered = renderReturnUpdateEmail({
              storeName: sf.storeName || meta.serverName,
              accentColor: sf.accentColor,
              orderNumber: ord?.orderNumber || ret.orderId,
              customerName: cust.firstName || 'Customer',
              returnId,
              status: 'rejected',
              reason,
            });
            await emailService
              .send({
                to: cust.email,
                subject: rendered.subject,
                html: rendered.html,
                text: rendered.text,
                template: 'return_rejected',
                metadata: { returnId, orderId: ret.orderId },
              })
              .catch(() => undefined);
          }
        }
        eventBus.publish('commerce.return.rejected', {
          return_id: returnId,
          order_id: ret?.orderId || null,
          reason,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, return: ret });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const returnCompleteMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/complete$/);
    if (method === 'POST' && returnCompleteMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const returnId = decodeURIComponent(returnCompleteMatch[1]);
      const body = await readJsonBody(req);
      const validDispositions = new Set(['restock', 'damaged', 'discard', 'refurbish']);
      const disposition = validDispositions.has(String(body.disposition || '').toLowerCase())
        ? String(body.disposition).toLowerCase()
        : 'restock';
      const trackingNumber =
        typeof body.trackingNumber === 'string' && body.trackingNumber.trim()
          ? body.trackingNumber.trim()
          : `RET-${returnId.slice(0, 8).toUpperCase()}`;
      try {
        let current = await commerce.returns.get(returnId);
        if (!current) {
          return sendJson(res, 404, { error: 'Return not found.' });
        }
        if (current.status === 'approved') {
          current = await commerce.returns.addTracking(returnId, trackingNumber);
        }
        if (current.status === 'in_transit') {
          current = await commerce.returns.markReceived(returnId);
        }
        if (current.status === 'received' && Array.isArray(current.items)) {
          for (const item of current.items) {
            if (item?.id) {
              await commerce.returns.setItemDisposition(returnId, item.id, { disposition });
            }
          }
        }
        const completed = await commerce.returns.complete(returnId);
        eventBus.publish('commerce.return.completed', {
          return_id: returnId,
          order_id: completed?.orderId || null,
          disposition,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, return: completed });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/inventory') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [items, reorderNeeded] = await Promise.all([
        safeCommerceList(() => commerce.inventory.list()),
        safeCommerceList(() => commerce.inventory.getReorderNeeded()),
      ]);
      const reorderSkuSet = new Set(
        reorderNeeded.map((r) => String(r?.sku || '').toUpperCase()).filter(Boolean),
      );
      const sliced = items.slice(0, limit);
      const enriched = await Promise.all(
        sliced.map(async (item) => {
          let stock = null;
          if (item?.sku && typeof commerce.inventory.getStock === 'function') {
            try {
              stock = await commerce.inventory.getStock(item.sku);
            } catch {
              stock = null;
            }
          }
          return {
            ...item,
            totalOnHand: stock?.totalOnHand ?? null,
            totalAllocated: stock?.totalAllocated ?? null,
            totalAvailable: stock?.totalAvailable ?? null,
            needsReorder: reorderSkuSet.has(String(item?.sku || '').toUpperCase()),
          };
        }),
      );
      return sendJson(res, 200, {
        items: enriched,
        reorderNeeded: reorderNeeded.slice(0, limit),
        total: items.length,
        allowApply,
      });
    }

    if (method === 'GET' && pathname === '/api/commerce/customers') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const customers = await safeCommerceList(() => commerce.customers.list());
      return sendJson(res, 200, {
        customers: customers.slice(0, limit),
        total: customers.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/customers') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const email = typeof body.email === 'string' ? body.email.trim() : '';
      const firstName = typeof body.firstName === 'string' ? body.firstName.trim() : '';
      const lastName = typeof body.lastName === 'string' ? body.lastName.trim() : '';
      if (!email || !firstName || !lastName) {
        return sendJson(res, 400, { error: 'email, firstName, and lastName are required.' });
      }
      try {
        const customer = await commerce.customers.create({
          email,
          firstName,
          lastName,
          ...(typeof body.phone === 'string' && body.phone.trim()
            ? { phone: body.phone.trim() }
            : {}),
        });
        eventBus.publish('commerce.customer.created', {
          customer_id: customer.id,
          email: customer.email,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, customer });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/products') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const products = await safeCommerceList(() => commerce.products.list());
      return sendJson(res, 200, {
        products: products.slice(0, limit),
        total: products.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/products') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const name = typeof body.name === 'string' ? body.name.trim() : '';
      const sku = typeof body.sku === 'string' ? body.sku.trim() : '';
      const priceStr = String(body.price ?? '').trim();
      if (!name || !sku || !/^\d+(?:\.\d{1,4})?$/.test(priceStr)) {
        return sendJson(res, 400, {
          error: 'name, sku, and a non-negative decimal price (e.g. "29.99") are required.',
        });
      }
      const price = Number(priceStr);
      const initialQuantity = Number.isFinite(Number(body.initialQuantity))
        ? Math.max(0, Math.floor(Number(body.initialQuantity)))
        : 0;
      const shouldActivate = body.activate !== false;
      try {
        let product = await commerce.products.create({
          name,
          ...(typeof body.description === 'string' && body.description.trim()
            ? { description: body.description.trim() }
            : {}),
          variants: [{ sku, name, price }],
        });
        if (shouldActivate && typeof commerce.products.activate === 'function') {
          product = await commerce.products.activate(product.id);
        }
        let inventoryItem = null;
        if (typeof commerce.inventory?.createItem === 'function') {
          inventoryItem = await commerce.inventory
            .createItem({ sku, name, initialQuantity })
            .catch(() => null);
        }
        let media = null;
        if (typeof body.imageUrl === 'string' && body.imageUrl.trim()) {
          media = store.setProductMedia(sku, {
            imageUrl: body.imageUrl.trim(),
            altText: typeof body.imageAlt === 'string' ? body.imageAlt.trim() : name,
          });
        }
        let categoryRecord = null;
        if (typeof body.category === 'string' && body.category.trim()) {
          categoryRecord = store.setProductCategory(sku, body.category.trim());
        }
        eventBus.publish('commerce.product.created', {
          product_id: product.id,
          sku,
          name: product.name,
          category: categoryRecord?.category || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, {
          success: true,
          product,
          inventoryItem,
          media,
          category: categoryRecord?.category || null,
        });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const prodCatMatch = pathname.match(/^\/api\/commerce\/products\/([^/]+)\/category$/);
    if (method === 'PUT' && prodCatMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!checkCommerceWriteGuards(res)) return;
      const sku = decodeURIComponent(prodCatMatch[1]);
      const body = await readJsonBody(req);
      try {
        const record = store.setProductCategory(sku, body.category ?? '');
        return sendJson(res, 200, { success: true, sku, category: record?.category || null });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'POST' && pathname === '/api/commerce/import/csv') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const body = await readJsonBody(req, MAX_CSV_BYTES + 65536);
      const entity = String(body.entity || 'products')
        .trim()
        .toLowerCase();
      const csv = typeof body.csv === 'string' ? body.csv : '';
      const format = typeof body.format === 'string' ? body.format.trim().toLowerCase() : 'auto';
      const onConflict =
        typeof body.onConflict === 'string'
          ? body.onConflict.trim().toLowerCase()
          : typeof body.on_conflict === 'string'
            ? body.on_conflict.trim().toLowerCase()
            : 'skip';
      const apply = Boolean(body.apply);

      if (apply && !checkCommerceWriteGuards(res)) return;

      try {
        const result = await importCsvIntoCommerce(commerce, {
          entity: /** @type {'products' | 'customers'} */ (entity),
          csv,
          format: /** @type {'auto' | 'shopify' | 'generic'} */ (format),
          apply,
          onConflict: /** @type {'skip' | 'update'} */ (onConflict),
          onProductMedia: (sku, media) => store.setProductMedia(sku, media),
          onProductCategory: (sku, category) => store.setProductCategory(sku, category),
        });
        if (apply) {
          eventBus.publish('commerce.import.completed', {
            entity: result.entity,
            format: result.format,
            created: result.summary.created ?? 0,
            updated: result.summary.updated ?? 0,
            skipped: result.summary.skipped ?? 0,
            errors: result.summary.errors ?? 0,
            actor: auth.principal.name,
          });
        }
        return sendJson(res, apply ? 201 : 200, { success: true, ...result });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/export') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const exportType = String(url.searchParams.get('type') || 'orders').toLowerCase();
      let csv = '';
      if (exportType === 'orders') {
        const orders = await safeCommerceList(() => commerce.orders.list());
        csv = toFormulaSafeCsv(
          [
            'id',
            'orderNumber',
            'status',
            'currency',
            'totalAmount',
            'fulfillmentStatus',
            'createdAt',
          ],
          orders.map((o) => [
            o.id,
            o.orderNumber || '',
            o.status,
            o.currency || 'USD',
            o.totalAmountExact ?? o.totalAmount ?? '0',
            o.fulfillmentStatus || '',
            o.createdAt || '',
          ]),
        );
      } else if (exportType === 'inventory') {
        const items = await safeCommerceList(() => commerce.inventory.list());
        const rows = await Promise.all(
          items.map(async (it) => {
            const stock =
              it?.sku && typeof commerce.inventory.getStock === 'function'
                ? await commerce.inventory.getStock(it.sku).catch(() => null)
                : null;
            return [
              it.sku,
              it.name || '',
              stock?.totalOnHand ?? '',
              stock?.totalAllocated ?? '',
              stock?.totalAvailable ?? '',
              it.isActive ? 'active' : 'inactive',
            ];
          }),
        );
        csv = toFormulaSafeCsv(['sku', 'name', 'onHand', 'allocated', 'available', 'status'], rows);
      } else if (exportType === 'customers') {
        const customers = await safeCommerceList(() => commerce.customers.list());
        csv = toFormulaSafeCsv(
          ['id', 'email', 'firstName', 'lastName', 'status', 'createdAt'],
          customers.map((c) => [
            c.id,
            c.email || '',
            c.firstName || '',
            c.lastName || '',
            c.status || '',
            c.createdAt || '',
          ]),
        );
      } else if (exportType === 'returns') {
        const returns = await safeCommerceList(() => commerce.returns.list());
        csv = toFormulaSafeCsv(
          ['id', 'orderId', 'status', 'reason', 'refundAmount', 'createdAt'],
          returns.map((r) => [
            r.id,
            r.orderId || '',
            r.status || '',
            r.reason || '',
            r.refundAmount || '',
            r.createdAt || '',
          ]),
        );
      } else if (exportType === 'payments') {
        const payments = await safeCommerceList(() => commerce.payments?.list?.());
        csv = toFormulaSafeCsv(
          ['id', 'orderId', 'status', 'currency', 'amount', 'paymentMethod', 'createdAt'],
          payments.map((p) => [
            p.id,
            p.orderId || '',
            p.status || '',
            p.currency || 'USD',
            p.amountExact ?? p.amount ?? '0',
            p.paymentMethod || p.method || '',
            p.createdAt || '',
          ]),
        );
      } else if (exportType === 'shipments') {
        const shipments = await safeCommerceList(() => getShipmentsApi(commerce)?.list?.());
        csv = toFormulaSafeCsv(
          ['id', 'shipmentNumber', 'orderId', 'status', 'carrier', 'trackingNumber', 'createdAt'],
          shipments.map((s) => [
            s.id,
            s.shipmentNumber || '',
            s.orderId || '',
            s.status || '',
            s.carrier || '',
            s.trackingNumber || '',
            s.createdAt || '',
          ]),
        );
      } else if (exportType === 'carts') {
        const carts = await safeCommerceList(() => getCartsApi(commerce)?.list?.());
        csv = toFormulaSafeCsv(
          [
            'id',
            'cartNumber',
            'status',
            'customerEmail',
            'currency',
            'grandTotal',
            'itemCount',
            'createdAt',
          ],
          carts.map((c) => [
            c.id,
            c.cartNumber || '',
            c.status || '',
            c.customerEmail || '',
            c.currency || 'USD',
            c.grandTotalExact ?? c.grandTotal ?? '0',
            c.itemCount ?? 0,
            c.createdAt || '',
          ]),
        );
      } else if (exportType === 'invoices') {
        const invoices = await safeCommerceList(() => getInvoicesApi(commerce)?.list?.());
        csv = toFormulaSafeCsv(
          [
            'id',
            'invoiceNumber',
            'customerId',
            'status',
            'currency',
            'total',
            'amountPaid',
            'balanceDue',
            'dueDate',
            'createdAt',
          ],
          invoices.map((inv) => [
            inv.id,
            inv.invoiceNumber || '',
            inv.customerId || '',
            inv.status || '',
            inv.currency || 'USD',
            inv.totalExact ?? inv.total ?? '0',
            inv.amountPaidExact ?? inv.amountPaid ?? '0',
            inv.balanceDue ?? '0',
            inv.dueDate || '',
            inv.createdAt || '',
          ]),
        );
      } else {
        return sendJson(res, 400, {
          error:
            'Invalid export type. Expected orders, inventory, customers, returns, payments, shipments, carts, or invoices.',
        });
      }
      res.writeHead(200, {
        ...SECURITY_HEADERS,
        'Content-Type': 'text/csv; charset=utf-8',
        'Content-Disposition': `attachment; filename="stateset-${exportType}.csv"`,
      });
      res.end(csv);
      return;
    }

    if (method === 'GET' && pathname === '/api/commerce/accounting/formats') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      return sendJson(res, 200, {
        formats: listAccountingExportFormats(),
      });
    }

    if (method === 'GET' && pathname === '/api/commerce/accounting/export') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const format = (url.searchParams.get('format') || 'datev').trim().toLowerCase();
      const sf = store.getStorefrontConfig();
      const [orders, customers] = await Promise.all([
        safeCommerceList(() => commerce.orders?.list?.()),
        safeCommerceList(() => commerce.customers?.list?.()),
      ]);
      const customerMap = new Map(customers.map((c) => [c.id, c]));
      const enrichedOrders = orders.map((ord) => {
        const cust = ord.customerId ? customerMap.get(ord.customerId) : null;
        return {
          ...ord,
          customerEmail: cust?.email || ord.customerEmail || '',
          customerName: cust
            ? `${cust.firstName || ''} ${cust.lastName || ''}`.trim() || cust.email || ''
            : ord.customerName || '',
        };
      });
      try {
        const exported = renderAccountingExport(format, enrichedOrders, {
          storeName: sf.storeName || meta.serverName,
          currency: url.searchParams.get('currency') || sf.currency || 'USD',
          taxRateBps:
            url.searchParams.get('taxRateBps') !== null
              ? Number.parseInt(url.searchParams.get('taxRateBps'), 10)
              : sf.taxRateBps || 0,
          pricesIncludeTax: Boolean(sf.pricesIncludeTax),
          chart: url.searchParams.get('chart') || 'skr03',
          from: url.searchParams.get('from') || null,
          to: url.searchParams.get('to') || null,
          sellerTaxId: url.searchParams.get('gstin') || sf.compliance?.taxIdNumber || null,
          gstin: url.searchParams.get('gstin') || sf.compliance?.taxIdNumber || null,
          sellerCountry:
            url.searchParams.get('sellerCountry') || sf.compliance?.sellerCountry || 'DE',
          sellerState: url.searchParams.get('sellerState') || sf.compliance?.sellerState || 'MH',
        });
        res.writeHead(200, {
          ...SECURITY_HEADERS,
          'Content-Type': exported.contentType,
          'Content-Disposition': `attachment; filename="${exported.filename}"`,
          'Cache-Control': 'no-store',
        });
        res.end(exported.body);
      } catch (err) {
        return sendJson(res, 400, {
          error: err instanceof Error ? err.message : String(err),
          availableFormats: listAccountingExportFormats().map((f) => f.id),
        });
      }
      return;
    }

    const productLifecycleMatch = pathname.match(
      /^\/api\/commerce\/products\/([^/]+)\/(activate|archive)$/,
    );
    if (method === 'POST' && productLifecycleMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const productId = decodeURIComponent(productLifecycleMatch[1]);
      const action = productLifecycleMatch[2];
      try {
        const product =
          action === 'activate'
            ? await commerce.products.activate(productId)
            : await commerce.products.archive(productId);
        eventBus.publish(`commerce.product.${action === 'activate' ? 'activated' : 'archived'}`, {
          product_id: productId,
          name: product?.name || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, product });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const orderShipMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)\/ship$/);
    if (method === 'POST' && orderShipMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const orderId = decodeURIComponent(orderShipMatch[1]);
      const body = await readJsonBody(req);
      const trackingNumber =
        typeof body.trackingNumber === 'string' ? body.trackingNumber.trim() : undefined;
      try {
        const order = await commerce.orders.ship(orderId, trackingNumber);
        eventBus.publish('commerce.order.shipped', {
          order_id: orderId,
          tracking_number: trackingNumber || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, order });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const orderCancelMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)\/cancel$/);
    if (method === 'POST' && orderCancelMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const orderId = decodeURIComponent(orderCancelMatch[1]);
      try {
        const order = await commerce.orders.cancel(orderId);
        eventBus.publish('commerce.order.cancelled', {
          order_id: orderId,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, order });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const invAdjustMatch = pathname.match(/^\/api\/commerce\/inventory\/([^/]+)\/adjust$/);
    if (method === 'POST' && invAdjustMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const sku = decodeURIComponent(invAdjustMatch[1]);
      const body = await readJsonBody(req);
      const delta = Number(body.delta ?? body.quantity);
      if (!Number.isFinite(delta) || delta === 0) {
        return sendJson(res, 400, { error: 'Non-zero numeric delta is required.' });
      }
      const reason =
        typeof body.reason === 'string' && body.reason.trim()
          ? body.reason.trim()
          : 'Manual adjustment via iCommerce Server';
      try {
        const result = await commerce.inventory.adjust(sku, delta, reason);
        let stockAlerts = null;
        if (delta > 0) {
          stockAlerts = await dispatchBackInStockAlertsForSku({
            store,
            commerce,
            emailService,
            eventBus,
            meta,
            sku,
            origin: getOrigin(req),
          }).catch(() => null);
        }
        eventBus.publish('commerce.inventory.adjusted', {
          sku,
          delta,
          reason,
          stock_alerts_notified: stockAlerts?.notifiedCount || 0,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, {
          success: true,
          sku,
          delta,
          result,
          ...(stockAlerts ? { stockAlerts } : {}),
        });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    // ------------------------------------------------------------------------
    // Payments, Refunds & Operator-Configured Promotions
    // ------------------------------------------------------------------------
    if (method === 'GET' && pathname === '/api/commerce/payments') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const payments = await safeCommerceList(() => commerce.payments?.list?.());
      return sendJson(res, 200, {
        payments: payments.slice(0, limit),
        total: payments.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/payments') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const orderId = typeof body.orderId === 'string' ? body.orderId.trim() : '';
      const amountStr = String(body.amount ?? '').trim();
      if (!orderId || !/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
        return sendJson(res, 400, {
          error: 'orderId and a positive decimal amount (e.g. "49.99") are required.',
        });
      }
      const currency =
        typeof body.currency === 'string' && body.currency.trim()
          ? body.currency.trim().toUpperCase()
          : 'USD';
      const paymentMethod =
        typeof body.method === 'string' && body.method.trim()
          ? body.method.trim()
          : typeof body.paymentMethod === 'string' && body.paymentMethod.trim()
            ? body.paymentMethod.trim()
            : 'credit_card';
      try {
        let payment =
          typeof commerce.payments.createExact === 'function'
            ? await commerce.payments.createExact({
                orderId,
                amount: amountStr,
                currency,
                paymentMethod,
              })
            : await commerce.payments.create({
                orderId,
                amount: Number(amountStr),
                currency,
                method: paymentMethod,
              });
        if (
          body.capture === true &&
          payment?.id &&
          typeof commerce.payments.markCompleted === 'function'
        ) {
          payment = await commerce.payments.markCompleted(payment.id);
        }
        eventBus.publish('commerce.payment.created', {
          payment_id: payment.id,
          order_id: orderId,
          amount: amountStr,
          currency,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, payment });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const paymentCaptureMatch = pathname.match(/^\/api\/commerce\/payments\/([^/]+)\/capture$/);
    if (method === 'POST' && paymentCaptureMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const paymentId = decodeURIComponent(paymentCaptureMatch[1]);
      try {
        const payment = await commerce.payments.markCompleted(paymentId);
        eventBus.publish('commerce.payment.captured', {
          payment_id: paymentId,
          order_id: payment?.orderId || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, payment });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const paymentRefundMatch = pathname.match(/^\/api\/commerce\/payments\/([^/]+)\/refund$/);
    if (method === 'POST' && paymentRefundMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const paymentId = decodeURIComponent(paymentRefundMatch[1]);
      const body = await readJsonBody(req);
      const amountStr = String(body.amount ?? '').trim();
      if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
        return sendJson(res, 400, {
          error: 'A positive decimal refund amount (e.g. "19.99") is required.',
        });
      }
      if (
        !checkSpendCap(res, amountStr, store.getOperatorPolicy().maxSingleRefundAmount, 'Refund')
      ) {
        return;
      }
      const reason =
        typeof body.reason === 'string' && body.reason.trim()
          ? body.reason.trim()
          : 'Refunded via iCommerce Server';
      try {
        let refund =
          typeof commerce.payments.createRefundExact === 'function'
            ? await commerce.payments.createRefundExact({
                paymentId,
                amount: amountStr,
                reason,
              })
            : await commerce.payments.createRefund({
                paymentId,
                amount: Number(amountStr),
                reason,
              });
        if (
          body.complete !== false &&
          refund?.id &&
          typeof commerce.payments.completeRefund === 'function'
        ) {
          refund = await commerce.payments.completeRefund(refund.id).catch(() => refund);
        }
        eventBus.publish('commerce.payment.refunded', {
          payment_id: paymentId,
          refund_id: refund?.id || null,
          amount: amountStr,
          reason,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, refund });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/promotions') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const promos = await safeCommerceList(() => getPromotionsApi(commerce)?.list?.({}));
      return sendJson(res, 200, {
        promotions: promos.slice(0, limit),
        total: promos.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/promotions') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const promosApi = getPromotionsApi(commerce);
      if (!promosApi) {
        return sendJson(res, 503, { error: 'Promotions engine unavailable' });
      }
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const name = typeof body.name === 'string' ? body.name.trim() : '';
      const rawType = String(body.type || body.promotionType || 'percentage_off')
        .trim()
        .toLowerCase();
      const promotionType =
        rawType === 'percentage' || rawType === 'percentage_off'
          ? 'percentage_off'
          : rawType === 'fixed' || rawType === 'fixed_amount' || rawType === 'fixed_amount_off'
            ? 'fixed_amount_off'
            : rawType === 'free_shipping'
              ? 'free_shipping'
              : null;
      if (!name || !promotionType) {
        return sendJson(res, 400, {
          error:
            'name and valid type (percentage_off, fixed_amount_off, or free_shipping) are required.',
        });
      }
      const valueStr = String(body.value ?? '').trim();
      const couponCode =
        typeof body.couponCode === 'string' && body.couponCode.trim()
          ? body.couponCode.trim().toUpperCase()
          : typeof body.code === 'string' && body.code.trim()
            ? body.code.trim().toUpperCase()
            : null;

      const createPayload = {
        name,
        promotionType,
        trigger: couponCode ? 'coupon_code' : 'automatic',
        target: 'order',
        stacking: 'stackable',
        priority: 1,
      };
      if (typeof body.description === 'string' && body.description.trim()) {
        createPayload.description = body.description.trim();
      }
      if (promotionType === 'percentage_off') {
        if (!/^\d+(?:\.\d{1,4})?$/.test(valueStr) || !/[1-9]/.test(valueStr)) {
          return sendJson(res, 400, {
            error: 'percentage_off requires a positive value (e.g. "20" for 20% or "0.20").',
          });
        }
        const num = Number(valueStr);
        const fraction = num > 1 ? num / 100 : num;
        if (fraction <= 0 || fraction > 1) {
          return sendJson(res, 400, {
            error: 'Percentage discount must be between 0% and 100%.',
          });
        }
        createPayload.percentageOff = fraction;
      } else if (promotionType === 'fixed_amount_off') {
        if (!/^\d+(?:\.\d{1,4})?$/.test(valueStr) || !/[1-9]/.test(valueStr)) {
          return sendJson(res, 400, {
            error: 'fixed_amount_off requires a positive decimal value (e.g. "15.00").',
          });
        }
        createPayload.fixedAmountOff = Number(valueStr);
      }

      try {
        let promotion = await promosApi.create(createPayload);
        let coupon = null;
        if (couponCode && promotion?.id && typeof promosApi.createCoupon === 'function') {
          coupon = await promosApi.createCoupon({
            promotionId: promotion.id,
            code: couponCode,
          });
        }
        if (body.activate !== false && promotion?.id && typeof promosApi.activate === 'function') {
          promotion = await promosApi.activate(promotion.id);
        }
        eventBus.publish('commerce.promotion.created', {
          promotion_id: promotion.id,
          name: promotion.name,
          type: promotionType,
          coupon_code: coupon?.code || couponCode || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, promotion, coupon });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const promoLifecycleMatch = pathname.match(
      /^\/api\/commerce\/promotions\/([^/]+)\/(activate|deactivate)$/,
    );
    if (method === 'POST' && promoLifecycleMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const promosApi = getPromotionsApi(commerce);
      if (!promosApi) {
        return sendJson(res, 503, { error: 'Promotions engine unavailable' });
      }
      if (!checkCommerceWriteGuards(res)) return;
      const promotionId = decodeURIComponent(promoLifecycleMatch[1]);
      const action = promoLifecycleMatch[2];
      try {
        const promotion =
          action === 'activate'
            ? await promosApi.activate(promotionId)
            : await promosApi.deactivate(promotionId);
        eventBus.publish(
          `commerce.promotion.${action === 'activate' ? 'activated' : 'deactivated'}`,
          {
            promotion_id: promotionId,
            name: promotion?.name || null,
            actor: auth.principal.name,
          },
        );
        return sendJson(res, 200, { success: true, promotion });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/gift-cards') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const gcApi = getGiftCardsApi(commerce);
      if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const giftCards = await safeCommerceList(() => gcApi.list({ limit, offset: 0 }));
      return sendJson(res, 200, {
        giftCards: giftCards.slice(0, limit),
        total: giftCards.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/gift-cards') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const gcApi = getGiftCardsApi(commerce);
      if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const amountStr = String(body.initialBalance ?? body.amount ?? '').trim();
      if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
        return sendJson(res, 400, {
          error: 'A positive decimal initialBalance (e.g. "50.00") is required.',
        });
      }
      if (
        !checkSpendCap(res, amountStr, store.getOperatorPolicy().maxGiftCardAmount, 'Gift card')
      ) {
        return;
      }
      const currency =
        typeof body.currency === 'string' && body.currency.trim()
          ? body.currency.trim().toUpperCase()
          : 'USD';
      const createInput = {
        initialBalance: amountStr,
        currency,
      };
      if (typeof body.code === 'string' && body.code.trim()) {
        createInput.code = body.code.trim().toUpperCase();
      }
      if (typeof body.recipientEmail === 'string' && body.recipientEmail.trim()) {
        createInput.recipientEmail = body.recipientEmail.trim();
      }
      if (typeof body.message === 'string' && body.message.trim()) {
        createInput.message = body.message.trim();
      }
      try {
        const giftCard = await gcApi.create(createInput);
        eventBus.publish('commerce.gift_card.created', {
          gift_card_id: giftCard.id,
          code: giftCard.code || null,
          initial_balance: amountStr,
          currency,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, giftCard });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const giftCardDisableMatch = pathname.match(/^\/api\/commerce\/gift-cards\/([^/]+)\/disable$/);
    if (method === 'POST' && giftCardDisableMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const gcApi = getGiftCardsApi(commerce);
      if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const id = decodeURIComponent(giftCardDisableMatch[1]);
      try {
        const giftCard = await gcApi.disable(id);
        eventBus.publish('commerce.gift_card.disabled', {
          gift_card_id: id,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, giftCard });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/store-credits') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const scApi = getStoreCreditsApi(commerce);
      if (!scApi) return sendJson(res, 503, { error: 'Store credit engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const credits = await safeCommerceList(() => scApi.list({ limit, offset: 0 }));
      return sendJson(res, 200, {
        credits: credits.slice(0, limit),
        total: credits.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/store-credits') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const scApi = getStoreCreditsApi(commerce);
      if (!scApi) return sendJson(res, 503, { error: 'Store credit engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
      const amountStr = String(body.amount ?? '').trim();
      if (!customerId || !/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
        return sendJson(res, 400, {
          error: 'customerId and a positive decimal amount (e.g. "25.00") are required.',
        });
      }
      if (
        !checkSpendCap(
          res,
          amountStr,
          store.getOperatorPolicy().maxStoreCreditAmount,
          'Store credit',
        )
      ) {
        return;
      }
      const validReasons = new Set([
        'return',
        'loyalty',
        'compensation',
        'promotion',
        'manual',
        'gift_card',
      ]);
      const reason = validReasons.has(String(body.reason || '').toLowerCase())
        ? String(body.reason).toLowerCase()
        : 'manual';
      const currency =
        typeof body.currency === 'string' && body.currency.trim()
          ? body.currency.trim().toUpperCase()
          : 'USD';
      try {
        const credit = await scApi.create({
          customerId,
          amount: amountStr,
          currency,
          reason,
          ...(typeof body.note === 'string' && body.note.trim() ? { note: body.note.trim() } : {}),
        });
        eventBus.publish('commerce.store_credit.issued', {
          credit_id: credit.id,
          customer_id: customerId,
          amount: amountStr,
          currency,
          reason,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, credit });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/subscriptions') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const subApi = getSubscriptionsApi(commerce);
      if (!subApi) return sendJson(res, 503, { error: 'Subscriptions engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [subscriptions, plans] = await Promise.all([
        safeCommerceList(() => subApi.list({})),
        safeCommerceList(() => subApi.listPlans({})),
      ]);
      return sendJson(res, 200, {
        subscriptions: subscriptions.slice(0, limit),
        plans: plans.slice(0, limit),
        total: subscriptions.length,
        allowApply,
      });
    }

    const subLifecycleMatch = pathname.match(
      /^\/api\/commerce\/subscriptions\/([^/]+)\/(pause|resume|cancel)$/,
    );
    if (method === 'POST' && subLifecycleMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const subApi = getSubscriptionsApi(commerce);
      if (!subApi) return sendJson(res, 503, { error: 'Subscriptions engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const subId = decodeURIComponent(subLifecycleMatch[1]);
      const action = subLifecycleMatch[2];
      const body = await readJsonBody(req);
      const reason =
        typeof body.reason === 'string' && body.reason.trim() ? body.reason.trim() : undefined;
      try {
        let subscription;
        if (action === 'pause') {
          subscription = await subApi.pause(subId, reason ? { reason } : {});
        } else if (action === 'resume') {
          subscription = await subApi.resume(subId);
        } else {
          subscription = await subApi.cancel(subId, {
            immediate: body.immediate === true,
            ...(reason ? { reason } : {}),
          });
        }
        eventBus.publish(
          `commerce.subscription.${action === 'pause' ? 'paused' : action === 'resume' ? 'resumed' : 'cancelled'}`,
          {
            subscription_id: subId,
            actor: auth.principal.name,
          },
        );
        return sendJson(res, 200, { success: true, subscription });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/shipments') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const shpApi = getShipmentsApi(commerce);
      if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const shipments = await safeCommerceList(() => shpApi.list());
      return sendJson(res, 200, {
        shipments: shipments.slice(0, limit),
        total: shipments.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/shipments') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const shpApi = getShipmentsApi(commerce);
      if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const orderId = typeof body.orderId === 'string' ? body.orderId.trim() : '';
      if (!orderId) {
        return sendJson(res, 400, { error: 'orderId is required.' });
      }
      let recipientName =
        typeof body.recipientName === 'string' && body.recipientName.trim()
          ? body.recipientName.trim()
          : '';
      let shippingAddress =
        typeof body.shippingAddress === 'string' && body.shippingAddress.trim()
          ? body.shippingAddress.trim()
          : '';
      if (!recipientName || !shippingAddress) {
        const order = await commerce.orders?.get?.(orderId).catch(() => null);
        if (!recipientName && order?.customerId) {
          const cust = await commerce.customers?.get?.(order.customerId).catch(() => null);
          if (cust) {
            recipientName =
              `${cust.firstName || ''} ${cust.lastName || ''}`.trim() || cust.email || '';
          }
        }
        if (!recipientName) recipientName = 'Store Customer';
        if (!shippingAddress) {
          shippingAddress =
            typeof order?.shippingAddress === 'string' && order.shippingAddress.trim()
              ? order.shippingAddress.trim()
              : 'Standard shipping address';
        }
      }
      const carrier =
        typeof body.carrier === 'string' && body.carrier.trim() ? body.carrier.trim() : 'other';
      const trackingNumber =
        typeof body.trackingNumber === 'string' && body.trackingNumber.trim()
          ? body.trackingNumber.trim()
          : undefined;
      try {
        let shipment = await shpApi.create({
          orderId,
          recipientName,
          shippingAddress,
          carrier,
          ...(trackingNumber ? { trackingNumber } : {}),
          ...(typeof body.shippingMethod === 'string' && body.shippingMethod.trim()
            ? { shippingMethod: body.shippingMethod.trim() }
            : {}),
        });
        if (body.shipNow === true && shipment?.id) {
          if (shipment.status === 'pending' && typeof shpApi.markProcessing === 'function') {
            shipment = await shpApi.markProcessing(shipment.id);
          }
          if (shipment.status === 'processing' && typeof shpApi.markReady === 'function') {
            shipment = await shpApi.markReady(shipment.id);
          }
          if (shipment.status === 'ready_to_ship' && typeof shpApi.ship === 'function') {
            shipment = await shpApi.ship(
              shipment.id,
              trackingNumber ||
                shipment.trackingNumber ||
                `TRK-${shipment.id.slice(0, 8).toUpperCase()}`,
            );
          }
        }
        if (
          emailService.getResolvedConfig().autoShippingNotice &&
          (body.shipNow === true || shipment?.trackingNumber)
        ) {
          const ord = await commerce.orders?.get?.(orderId).catch(() => null);
          const cust = ord?.customerId
            ? await commerce.customers?.get?.(ord.customerId).catch(() => null)
            : null;
          if (cust?.email) {
            const sf = store.getStorefrontConfig();
            const ordRef = ord?.orderNumber || orderId;
            const rendered = renderShipmentDispatchedEmail({
              storeName: sf.storeName || meta.serverName,
              accentColor: sf.accentColor,
              orderNumber: ordRef,
              customerName: recipientName || cust.firstName || 'Customer',
              carrier: shipment.carrier || carrier,
              trackingNumber: shipment.trackingNumber || trackingNumber || '',
              trackUrl: `${getOrigin(req)}/shop`,
            });
            await emailService
              .send({
                to: cust.email,
                subject: rendered.subject,
                html: rendered.html,
                text: rendered.text,
                template: 'shipment_dispatched',
                metadata: {
                  shipmentId: shipment.id,
                  orderId,
                  trackingNumber: shipment.trackingNumber || null,
                },
              })
              .catch(() => undefined);
          }
        }
        eventBus.publish('commerce.shipment.created', {
          shipment_id: shipment.id,
          shipment_number: shipment.shipmentNumber || null,
          order_id: orderId,
          tracking_number: shipment.trackingNumber || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, shipment });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const shipmentDeliverMatch = pathname.match(/^\/api\/commerce\/shipments\/([^/]+)\/deliver$/);
    if (method === 'POST' && shipmentDeliverMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const shpApi = getShipmentsApi(commerce);
      if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const shipmentId = decodeURIComponent(shipmentDeliverMatch[1]);
      try {
        let current = await shpApi.get(shipmentId);
        if (!current) {
          return sendJson(res, 404, { error: 'Shipment not found.' });
        }
        if (current.status === 'pending' && typeof shpApi.markProcessing === 'function') {
          current = await shpApi.markProcessing(shipmentId);
        }
        if (current.status === 'processing' && typeof shpApi.markReady === 'function') {
          current = await shpApi.markReady(shipmentId);
        }
        if (current.status === 'ready_to_ship' && typeof shpApi.ship === 'function') {
          current = await shpApi.ship(
            shipmentId,
            current.trackingNumber || `SHP-${shipmentId.slice(0, 8).toUpperCase()}`,
          );
        }
        if (current.status === 'shipped' && typeof shpApi.markInTransit === 'function') {
          current = await shpApi.markInTransit(shipmentId);
        }
        if (current.status === 'in_transit' && typeof shpApi.markOutForDelivery === 'function') {
          current = await shpApi.markOutForDelivery(shipmentId);
        }
        if (current.status !== 'delivered') {
          current =
            typeof shpApi.deliver === 'function'
              ? await shpApi.deliver(shipmentId)
              : await shpApi.markDelivered(shipmentId);
        }
        eventBus.publish('commerce.shipment.delivered', {
          shipment_id: shipmentId,
          shipment_number: current?.shipmentNumber || null,
          order_id: current?.orderId || null,
          tracking_number: current?.trackingNumber || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, shipment: current });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/analytics') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const analyticsApi = getAnalyticsApi(commerce);
      if (!analyticsApi)
        return sendJson(res, 503, { error: 'Commerce analytics engine unavailable' });
      const validPeriods = new Set([
        'today',
        'yesterday',
        'last7days',
        'last30days',
        'this_month',
        'last_month',
        'this_quarter',
        'last_quarter',
        'this_year',
        'last_year',
        'all_time',
      ]);
      const rawPeriod = String(url.searchParams.get('period') || 'last30days')
        .trim()
        .toLowerCase();
      const period = validPeriods.has(rawPeriod) ? rawPeriod : 'last30days';
      const [
        salesSummary,
        orderStatusBreakdown,
        topProducts,
        topCustomers,
        returnMetrics,
        inventoryHealth,
      ] = await Promise.all([
        safeCommerceCall(() => analyticsApi.salesSummary({ period }), null),
        safeCommerceCall(() => analyticsApi.orderStatusBreakdown({ period }), null),
        safeCommerceList(() => analyticsApi.topProducts({ period, limit: 5 })),
        safeCommerceList(() => analyticsApi.topCustomers({ period, limit: 5 })),
        safeCommerceCall(() => analyticsApi.returnMetrics({ period }), null),
        safeCommerceCall(() => analyticsApi.inventoryHealth(), null),
      ]);
      return sendJson(res, 200, {
        period,
        salesSummary: salesSummary
          ? {
              totalRevenue: String(salesSummary.totalRevenue ?? '0'),
              orderCount: Number(salesSummary.orderCount ?? 0),
              averageOrderValue: String(salesSummary.averageOrderValue ?? '0'),
              itemsSold: Number(salesSummary.itemsSold ?? 0),
              uniqueCustomers: Number(salesSummary.uniqueCustomers ?? 0),
            }
          : {
              totalRevenue: '0',
              orderCount: 0,
              averageOrderValue: '0',
              itemsSold: 0,
              uniqueCustomers: 0,
            },
        orderStatusBreakdown: orderStatusBreakdown
          ? {
              pending: Number(orderStatusBreakdown.pending ?? 0),
              confirmed: Number(orderStatusBreakdown.confirmed ?? 0),
              processing: Number(orderStatusBreakdown.processing ?? 0),
              shipped: Number(orderStatusBreakdown.shipped ?? 0),
              delivered: Number(orderStatusBreakdown.delivered ?? 0),
              cancelled: Number(orderStatusBreakdown.cancelled ?? 0),
              refunded: Number(orderStatusBreakdown.refunded ?? 0),
            }
          : {
              pending: 0,
              confirmed: 0,
              processing: 0,
              shipped: 0,
              delivered: 0,
              cancelled: 0,
              refunded: 0,
            },
        topProducts: topProducts.map((p) => ({
          sku: p.sku || '',
          name: p.name || p.sku || '',
          unitsSold: Number(p.unitsSold ?? 0),
          revenue: String(p.revenue ?? '0'),
          orderCount: Number(p.orderCount ?? 0),
        })),
        topCustomers: topCustomers.map((c) => ({
          customerId: c.customerId || '',
          name: c.name || '',
          email: c.email || '',
          orderCount: Number(c.orderCount ?? 0),
          totalSpent: String(c.totalSpent ?? '0'),
          averageOrderValue: String(c.averageOrderValue ?? '0'),
        })),
        returnMetrics: returnMetrics
          ? {
              totalReturns: Number(returnMetrics.totalReturns ?? 0),
              returnRatePercent: Number(returnMetrics.returnRatePercent ?? 0),
              totalRefunded: String(returnMetrics.totalRefunded ?? '0'),
            }
          : {
              totalReturns: 0,
              returnRatePercent: 0,
              totalRefunded: '0',
            },
        inventoryHealth: inventoryHealth
          ? {
              totalSkus: Number(inventoryHealth.totalSkus ?? 0),
              inStockSkus: Number(inventoryHealth.inStockSkus ?? 0),
              lowStockSkus: Number(inventoryHealth.lowStockSkus ?? 0),
              outOfStockSkus: Number(inventoryHealth.outOfStockSkus ?? 0),
              totalValue: String(inventoryHealth.totalValue ?? '0'),
            }
          : {
              totalSkus: 0,
              inStockSkus: 0,
              lowStockSkus: 0,
              outOfStockSkus: 0,
              totalValue: '0',
            },
        observedAt: new Date().toISOString(),
      });
    }

    if (method === 'GET' && pathname === '/api/commerce/carts') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const cartsApi = getCartsApi(commerce);
      if (!cartsApi) return sendJson(res, 503, { error: 'Carts engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [carts, abandoned] = await Promise.all([
        safeCommerceList(() => cartsApi.list()),
        safeCommerceList(() => cartsApi.getAbandoned?.()),
      ]);
      return sendJson(res, 200, {
        carts: carts.slice(0, limit),
        abandoned: abandoned.slice(0, limit),
        total: carts.length,
        abandonedCount: abandoned.length,
        allowApply,
      });
    }

    const cartLifecycleMatch = pathname.match(/^\/api\/commerce\/carts\/([^/]+)\/(cancel|expire)$/);
    if (method === 'POST' && cartLifecycleMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const cartsApi = getCartsApi(commerce);
      if (!cartsApi) return sendJson(res, 503, { error: 'Carts engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const cartId = decodeURIComponent(cartLifecycleMatch[1]);
      const action = cartLifecycleMatch[2];
      try {
        const cart =
          action === 'cancel' ? await cartsApi.cancel(cartId) : await cartsApi.expire(cartId);
        eventBus.publish(`commerce.cart.${action === 'cancel' ? 'cancelled' : 'expired'}`, {
          cart_id: cartId,
          cart_number: cart?.cartNumber || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, cart });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/invoices') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const invApi = getInvoicesApi(commerce);
      if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [invoices, overdue] = await Promise.all([
        safeCommerceList(() => invApi.list()),
        safeCommerceList(() => invApi.getOverdue?.()),
      ]);
      return sendJson(res, 200, {
        invoices: invoices.slice(0, limit),
        overdue: overdue.slice(0, limit),
        total: invoices.length,
        overdueCount: overdue.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/invoices') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const invApi = getInvoicesApi(commerce);
      if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
      const rawItems = Array.isArray(body.items) ? body.items : [];
      if (!customerId || rawItems.length === 0) {
        return sendJson(res, 400, {
          error: 'customerId and at least one invoice item are required.',
        });
      }
      const normalizedItems = [];
      for (const it of rawItems) {
        const description = typeof it?.description === 'string' ? it.description.trim() : '';
        const qtyStr = String(it?.quantity ?? '1').trim();
        const priceStr = String(it?.unitPrice ?? '').trim();
        if (
          !description ||
          !/^\d+(?:\.\d{1,4})?$/.test(qtyStr) ||
          !/[1-9]/.test(qtyStr) ||
          !/^\d+(?:\.\d{1,4})?$/.test(priceStr)
        ) {
          return sendJson(res, 400, {
            error:
              'Each invoice item requires description, positive quantity, and decimal unitPrice.',
          });
        }
        normalizedItems.push({
          description,
          quantity: qtyStr,
          unitPrice: priceStr,
          ...(typeof it?.sku === 'string' && it.sku.trim() ? { sku: it.sku.trim() } : {}),
        });
      }
      const currency =
        typeof body.currency === 'string' && body.currency.trim()
          ? body.currency.trim().toUpperCase()
          : 'USD';
      try {
        let invoice = await invApi.create({
          customerId,
          items: normalizedItems,
          currency,
          ...(typeof body.orderId === 'string' && body.orderId.trim()
            ? { orderId: body.orderId.trim() }
            : {}),
          ...(typeof body.notes === 'string' && body.notes.trim()
            ? { notes: body.notes.trim() }
            : {}),
        });
        if (body.send === true && invoice?.id && typeof invApi.send === 'function') {
          invoice = await invApi.send(invoice.id);
        }
        eventBus.publish('commerce.invoice.created', {
          invoice_id: invoice.id,
          invoice_number: invoice.invoiceNumber || null,
          customer_id: customerId,
          total: invoice.totalExact ?? invoice.total ?? null,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, invoice });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const invoiceActionMatch = pathname.match(
      /^\/api\/commerce\/invoices\/([^/]+)\/(send|record-payment|void)$/,
    );
    if (method === 'POST' && invoiceActionMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const invApi = getInvoicesApi(commerce);
      if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const invoiceId = decodeURIComponent(invoiceActionMatch[1]);
      const action = invoiceActionMatch[2];
      const body = await readJsonBody(req);
      try {
        let invoice;
        if (action === 'send') {
          invoice = await invApi.send(invoiceId);
        } else if (action === 'void') {
          invoice = await invApi.void(invoiceId);
        } else {
          const amountStr = String(body.amount ?? '').trim();
          if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
            return sendJson(res, 400, {
              error: 'A positive decimal payment amount (e.g. "120.00") is required.',
            });
          }
          invoice = await invApi.recordPayment(invoiceId, {
            amount: amountStr,
            paymentMethod:
              typeof body.paymentMethod === 'string' && body.paymentMethod.trim()
                ? body.paymentMethod.trim()
                : 'wire',
            ...(typeof body.reference === 'string' && body.reference.trim()
              ? { reference: body.reference.trim() }
              : {}),
          });
        }
        const evSuffix = action === 'send' ? 'sent' : action === 'void' ? 'voided' : 'paid';
        eventBus.publish(`commerce.invoice.${evSuffix}`, {
          invoice_id: invoiceId,
          invoice_number: invoice?.invoiceNumber || null,
          status: invoice?.status || null,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, invoice });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/reviews') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const revApi = getReviewsApi(commerce);
      if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const reviews = await safeCommerceList(() => revApi.list({ limit, offset: 0 }));
      const pendingCount = reviews.filter(
        (r) => String(r?.status || '').toLowerCase() === 'pending',
      ).length;
      return sendJson(res, 200, {
        reviews: reviews.slice(0, limit),
        pendingCount,
        total: reviews.length,
        allowApply,
      });
    }

    const reviewModerateMatch = pathname.match(/^\/api\/commerce\/reviews\/([^/]+)\/moderate$/);
    if (method === 'POST' && reviewModerateMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const revApi = getReviewsApi(commerce);
      if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const reviewId = decodeURIComponent(reviewModerateMatch[1]);
      const body = await readJsonBody(req);
      const nextStatus = String(body.status || '')
        .trim()
        .toLowerCase();
      if (!['approved', 'rejected', 'flagged', 'pending'].includes(nextStatus)) {
        return sendJson(res, 400, {
          error: 'status must be approved, rejected, flagged, or pending.',
        });
      }
      try {
        const review = await revApi.update(reviewId, { status: nextStatus });
        eventBus.publish('commerce.review.moderated', {
          review_id: reviewId,
          status: nextStatus,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, review });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const reviewDeleteMatch = pathname.match(/^\/api\/commerce\/reviews\/([^/]+)$/);
    if (method === 'DELETE' && reviewDeleteMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const revApi = getReviewsApi(commerce);
      if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const reviewId = decodeURIComponent(reviewDeleteMatch[1]);
      try {
        await revApi.delete(reviewId);
        eventBus.publish('commerce.review.deleted', {
          review_id: reviewId,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, id: reviewId });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'GET' && pathname === '/api/commerce/loyalty') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return;
      const loyApi = getLoyaltyApi(commerce);
      if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
      const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
      const [programs, accounts] = await Promise.all([
        safeCommerceList(() => loyApi.listPrograms({ limit, offset: 0 })),
        safeCommerceList(() => loyApi.listAccounts({ limit, offset: 0 })),
      ]);
      return sendJson(res, 200, {
        programs: programs.slice(0, limit),
        accounts: accounts.slice(0, limit),
        totalAccounts: accounts.length,
        allowApply,
      });
    }

    if (method === 'POST' && pathname === '/api/commerce/loyalty/programs') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const loyApi = getLoyaltyApi(commerce);
      if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const name = typeof body.name === 'string' ? body.name.trim() : '';
      const pointsPerDollar = Math.max(1, Math.floor(Number(body.pointsPerDollar ?? 10) || 10));
      if (!name) return sendJson(res, 400, { error: 'name is required.' });
      try {
        const program = await loyApi.createProgram({ name, pointsPerDollar });
        eventBus.publish('commerce.loyalty.program_created', {
          program_id: program.id,
          name: program.name,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, program });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    if (method === 'POST' && pathname === '/api/commerce/loyalty/enroll') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const loyApi = getLoyaltyApi(commerce);
      if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const body = await readJsonBody(req);
      const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
      const programId = typeof body.programId === 'string' ? body.programId.trim() : '';
      if (!customerId || !programId) {
        return sendJson(res, 400, { error: 'customerId and programId are required.' });
      }
      try {
        const account = await loyApi.enroll({ customerId, programId });
        eventBus.publish('commerce.loyalty.enrolled', {
          account_id: account.id,
          customer_id: customerId,
          program_id: programId,
          actor: auth.principal.name,
        });
        return sendJson(res, 201, { success: true, account });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }

    const loyaltyAdjustMatch = pathname.match(
      /^\/api\/commerce\/loyalty\/accounts\/([^/]+)\/adjust$/,
    );
    if (method === 'POST' && loyaltyAdjustMatch) {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return;
      const loyApi = getLoyaltyApi(commerce);
      if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
      if (!checkCommerceWriteGuards(res)) return;
      const accountId = decodeURIComponent(loyaltyAdjustMatch[1]);
      const body = await readJsonBody(req);
      const points = Math.trunc(Number(body.points ?? body.delta));
      if (!Number.isFinite(points) || points === 0) {
        return sendJson(res, 400, { error: 'Non-zero integer points delta is required.' });
      }
      const reason =
        typeof body.reason === 'string' && body.reason.trim()
          ? body.reason.trim()
          : 'Manual adjustment via iCommerce Server';
      try {
        const transaction = await loyApi.adjustPoints({
          accountId,
          points,
          transactionType: 'adjust',
          reason,
        });
        eventBus.publish('commerce.loyalty.adjusted', {
          account_id: accountId,
          points,
          reason,
          actor: auth.principal.name,
        });
        return sendJson(res, 200, { success: true, transaction });
      } catch (err) {
        return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
    }
  }

  await dispatch();
  return Boolean(res.writableEnded || res.headersSent);
}
