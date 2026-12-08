/**
 * Modular Routes: Multi-Location Retail Stores, Atomic Inter-Store Stock Transfers,
 * and B2B Wholesale Portal (`/wholesale`, `/api/wholesale/*`, `/api/commerce/locations*`,
 * `/api/commerce/transfers*`).
 */

import crypto from 'node:crypto';
import {
  DEFAULT_B2B_VOLUME_TIERS,
  calculateWholesaleQuote,
  renderWholesalePortalHtml,
  renderWholesaleQuoteDocumentHtml,
} from '../b2b-wholesale.js';

export async function handleB2bLocationRoutes(req, res, pathname, method, url, ctx) {
  const {
    store,
    commerce,
    eventBus,
    meta,
    allowApply,
    authenticate,
    requireAuth,
    checkPublicStorefrontRateLimit,
    checkCommerceWriteGuards,
    listPublicStorefrontProducts,
    readJsonBody,
    sendJson,
    safeCommerceList,
    SECURITY_HEADERS,
  } = ctx;

  // --------------------------------------------------------------------------
  // Public Storefront Pickup Locations (`/api/storefront/locations`)
  // --------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/storefront/locations') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const locations = store.listStoreLocations({ pickupOnly: true }).map((loc) => ({
      id: loc.id,
      code: loc.code,
      name: loc.name,
      type: loc.type,
      address: loc.address,
      countryCode: loc.countryCode,
      currency: loc.currency,
      pickupEnabled: loc.pickupEnabled,
    }));
    sendJson(res, 200, { locations });
    return true;
  }

  // --------------------------------------------------------------------------
  // Multi-Location Retail Stores & Atomic Inter-Store Stock Transfers
  // --------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/commerce/locations') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const includeInventory = url.searchParams.get('includeInventory') === 'true';
    const locations = store
      .listStoreLocations()
      .map((loc) =>
        includeInventory
          ? { ...loc, inventory: store.listLocationInventory(loc.id)?.items || [] }
          : loc,
      );
    sendJson(res, 200, { locations });
    return true;
  }

  if (method === 'POST' && pathname === '/api/commerce/locations') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const body = await readJsonBody(req);
    const sf = store.getStorefrontConfig();
    try {
      const location = store.createStoreLocation({
        code: body.code,
        name: body.name,
        type: body.type || 'retail',
        address: body.address ?? null,
        countryCode: body.countryCode ?? sf.compliance?.sellerCountry ?? null,
        currency: body.currency || sf.currency || 'USD',
        pickupEnabled: body.pickupEnabled !== false,
      });
      eventBus.publish('commerce.location.created', {
        location_id: location.id,
        code: location.code,
        name: location.name,
        type: location.type,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, location });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const locInvMatch = pathname.match(/^\/api\/commerce\/locations\/([^/]+)\/inventory$/);
  if (locInvMatch) {
    const locRef = decodeURIComponent(locInvMatch[1]).trim();
    if (method === 'GET') {
      const auth = requireAuth(req, res, 'viewer');
      if (!auth) return true;
      const result = store.listLocationInventory(locRef);
      if (!result) {
        sendJson(res, 404, { error: `Store location not found: ${locRef}` });
        return true;
      }
      sendJson(res, 200, result);
      return true;
    }
    if (method === 'POST') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
      if (!checkCommerceWriteGuards(res)) return true;
      const body = await readJsonBody(req);
      try {
        const entry = store.setLocationInventory(locRef, {
          sku: body.sku,
          quantity: body.quantity ?? null,
          delta: body.delta ?? null,
          reorderPoint: body.reorderPoint ?? null,
        });
        eventBus.publish('commerce.location.inventory_updated', {
          location_id: entry.locationId,
          location_code: entry.locationCode,
          sku: entry.sku,
          quantity: entry.quantity,
          low_stock: entry.lowStock,
          actor: auth.principal.name,
        });
        sendJson(res, 200, { success: true, entry });
      } catch (err) {
        sendJson(res, err.statusCode || 400, {
          error: err instanceof Error ? err.message : String(err),
        });
      }
      return true;
    }
  }

  if (method === 'GET' && pathname === '/api/commerce/transfers') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const transfers = store.listStockTransfers({
      status: url.searchParams.get('status') || null,
      limit: url.searchParams.get('limit') || 50,
    });
    sendJson(res, 200, { transfers });
    return true;
  }

  if (method === 'POST' && pathname === '/api/commerce/transfers') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const body = await readJsonBody(req);
    try {
      const transfer = store.createStockTransfer({
        fromLocation: body.fromLocation ?? body.fromLocationId,
        toLocation: body.toLocation ?? body.toLocationId,
        items: body.items,
        referenceNote: body.note ?? body.referenceNote ?? null,
        actor: auth.principal.name,
      });
      eventBus.publish('commerce.transfer.dispatched', {
        transfer_id: transfer.id,
        from_location_id: transfer.fromLocationId,
        to_location_id: transfer.toLocationId,
        item_count: transfer.items.length,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, transfer });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const xfrActionMatch = pathname.match(/^\/api\/commerce\/transfers\/([^/]+)\/(receive|cancel)$/);
  if (method === 'POST' && xfrActionMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const transferId = decodeURIComponent(xfrActionMatch[1]).trim();
    const action = xfrActionMatch[2];
    try {
      const transfer =
        action === 'receive'
          ? store.receiveStockTransfer(transferId, { actor: auth.principal.name })
          : store.cancelStockTransfer(transferId, { actor: auth.principal.name });
      eventBus.publish(`commerce.transfer.${action === 'receive' ? 'received' : 'cancelled'}`, {
        transfer_id: transfer.id,
        from_location_id: transfer.fromLocationId,
        to_location_id: transfer.toLocationId,
        status: transfer.status,
        actor: auth.principal.name,
      });
      sendJson(res, 200, { success: true, transfer });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  // --------------------------------------------------------------------------
  // B2B Wholesale Portal (`/wholesale`) & Volume-Tiered Net-Terms Quotes
  // --------------------------------------------------------------------------
  if (method === 'GET' && (pathname === '/wholesale' || pathname === '/wholesale/')) {
    const sf = store.getStorefrontConfig();
    const dbTiers = store.listB2bPriceTiers();
    const tiers = dbTiers.length > 0 ? dbTiers : DEFAULT_B2B_VOLUME_TIERS;
    const { html, csp } = renderWholesalePortalHtml({
      storeName: sf.storeName || meta.serverName,
      currency: sf.currency,
      accentColor: sf.accentColor,
      tiers,
      allowApply: Boolean(allowApply && sf.enabled && sf.checkoutEnabled),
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

  if (method === 'GET' && pathname === '/api/wholesale/tiers') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const dbTiers = store.listB2bPriceTiers();
    sendJson(res, 200, {
      tiers: dbTiers.length > 0 ? dbTiers : DEFAULT_B2B_VOLUME_TIERS,
      usingDefaults: dbTiers.length === 0,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/wholesale/tiers') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const body = await readJsonBody(req);
    try {
      const tier = store.createB2bPriceTier({
        sku: body.sku ?? null,
        minQty: body.minQty,
        discountBps: body.discountBps,
        label: body.label ?? null,
      });
      sendJson(res, 201, { success: true, tier });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const tierDelMatch = pathname.match(/^\/api\/wholesale\/tiers\/([^/]+)$/);
  if (method === 'DELETE' && tierDelMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const deleted = store.deleteB2bPriceTier(decodeURIComponent(tierDelMatch[1]).trim());
    if (!deleted) {
      sendJson(res, 404, { error: 'B2B price tier not found.' });
      return true;
    }
    sendJson(res, 200, { success: true });
    return true;
  }

  async function resolveCatalogWholesaleItems(rawItems) {
    if (!Array.isArray(rawItems) || rawItems.length === 0) {
      const err = new Error('At least one { sku, quantity } item is required.');
      err.statusCode = 400;
      throw err;
    }
    const products = listPublicStorefrontProducts ? await listPublicStorefrontProducts() : [];
    const bySku = new Map();
    for (const p of products) {
      bySku.set(String(p.sku || '').toLowerCase(), p);
    }
    return rawItems.map((it) => {
      const sku = String(it?.sku || '').trim();
      const qty = Number.parseInt(String(it?.quantity ?? 0), 10);
      const found = bySku.get(sku.toLowerCase());
      if (!found) {
        const err = new Error(`Product SKU not found in active catalog: ${sku}`);
        err.statusCode = 404;
        throw err;
      }
      if (!Number.isInteger(qty) || qty <= 0) {
        const err = new Error(`Invalid quantity for SKU ${sku}.`);
        err.statusCode = 400;
        throw err;
      }
      return {
        sku: found.sku,
        name: found.name,
        quantity: qty,
        unitPrice: String(found.price),
      };
    });
  }

  if (method === 'POST' && pathname === '/api/wholesale/quote-preview') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Storefront is disabled on this server.' });
      return true;
    }
    const body = await readJsonBody(req);
    try {
      const items = await resolveCatalogWholesaleItems(body.items);
      const dbTiers = store.listB2bPriceTiers();
      const quote = calculateWholesaleQuote({
        items,
        tiers: dbTiers.length > 0 ? dbTiers : DEFAULT_B2B_VOLUME_TIERS,
        currency: sf.currency,
        taxRateBps: sf.taxRateBps,
        pricesIncludeTax: Boolean(sf.pricesIncludeTax),
        sellerCountry: sf.compliance?.sellerCountry || null,
        buyerCountry: body.buyerCountry ?? null,
        buyerTaxId: body.buyerTaxId ?? null,
        enableEuReverseCharge: sf.compliance?.enableEuReverseCharge !== false,
        paymentTerms: body.paymentTerms || 'net_30',
      });
      sendJson(res, 200, { quote });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/wholesale/quotes') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled || !sf.checkoutEnabled) {
      sendJson(res, 403, { error: 'Public wholesale quote submission is currently disabled.' });
      return true;
    }
    if (!allowApply) {
      sendJson(res, 403, {
        error: 'Server is running in preview-only mode. Restart with --apply to accept B2B quotes.',
        previewOnly: true,
      });
      return true;
    }
    if (store.getOperatorPolicy().maintenanceMode) {
      sendJson(res, 503, { error: 'Store is temporarily in maintenance mode.' });
      return true;
    }
    const body = await readJsonBody(req);
    try {
      const items = await resolveCatalogWholesaleItems(body.items);
      const dbTiers = store.listB2bPriceTiers();
      const computedQuote = calculateWholesaleQuote({
        items,
        tiers: dbTiers.length > 0 ? dbTiers : DEFAULT_B2B_VOLUME_TIERS,
        currency: sf.currency,
        taxRateBps: sf.taxRateBps,
        pricesIncludeTax: Boolean(sf.pricesIncludeTax),
        sellerCountry: sf.compliance?.sellerCountry || null,
        buyerCountry: body.buyerCountry ?? null,
        buyerTaxId: body.buyerTaxId ?? null,
        enableEuReverseCharge: sf.compliance?.enableEuReverseCharge !== false,
        paymentTerms: body.paymentTerms || 'net_30',
      });
      const quote = store.createB2bQuote({
        companyName: body.companyName,
        contactEmail: body.contactEmail,
        buyerTaxId: body.buyerTaxId ?? null,
        buyerCountry: body.buyerCountry ?? null,
        poNumber: body.poNumber ?? null,
        computedQuote,
        notes: body.notes ?? null,
      });
      const documentUrl = `/api/wholesale/quotes/${encodeURIComponent(quote.quoteNumber)}/document?email=${encodeURIComponent(quote.contactEmail)}`;
      eventBus.publish('commerce.b2b.quote_submitted', {
        quote_id: quote.id,
        quote_number: quote.quoteNumber,
        company_name: quote.companyName,
        contact_email: quote.contactEmail,
        payment_terms: quote.paymentTerms,
        total: quote.total,
        currency: quote.currency,
        quote_digest: quote.quoteDigest,
      });
      sendJson(res, 201, { success: true, quote, documentUrl });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/wholesale/quotes') {
    const auth = requireAuth(req, res, 'viewer');
    if (!auth) return true;
    const quotes = store.listB2bQuotes({
      status: url.searchParams.get('status') || null,
      limit: url.searchParams.get('limit') || 50,
    });
    sendJson(res, 200, { quotes });
    return true;
  }

  const quoteDocMatch = pathname.match(/^\/api\/wholesale\/quotes\/([^/]+)\/document$/);
  if (method === 'GET' && quoteDocMatch) {
    const ref = decodeURIComponent(quoteDocMatch[1]).trim();
    const quote = store.getB2bQuote(ref);
    const auth = authenticate ? authenticate(req) : { authenticated: false };
    if (!auth.authenticated) {
      const emailParam = String(url.searchParams.get('email') || '')
        .trim()
        .toLowerCase();
      if (!quote) {
        sendJson(res, 404, { error: 'B2B quote not found.' });
        return true;
      }
      const bufA = Buffer.from(emailParam, 'utf8');
      const bufB = Buffer.from(String(quote.contactEmail || '').toLowerCase(), 'utf8');
      if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
        sendJson(res, 404, { error: 'B2B quote not found.' });
        return true;
      }
    } else if (!quote) {
      sendJson(res, 404, { error: `B2B quote not found: ${ref}` });
      return true;
    }

    if (url.searchParams.get('format') === 'json') {
      sendJson(res, 200, { quote });
      return true;
    }
    const sf = store.getStorefrontConfig();
    const { html, csp } = renderWholesaleQuoteDocumentHtml({
      storeName: sf.storeName || meta.serverName,
      quote,
      accentColor: sf.accentColor,
      compliance: sf.compliance || null,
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

  const quoteActionMatch = pathname.match(
    /^\/api\/wholesale\/quotes\/([^/]+)\/(approve|reject|convert)$/,
  );
  if (method === 'POST' && quoteActionMatch) {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!checkCommerceWriteGuards(res)) return true;
    const ref = decodeURIComponent(quoteActionMatch[1]).trim();
    const action = quoteActionMatch[2];

    if (action === 'approve' || action === 'reject') {
      try {
        const quote = store.updateB2bQuoteStatus(
          ref,
          action === 'approve' ? 'approved' : 'rejected',
        );
        eventBus.publish(`commerce.b2b.quote_${action === 'approve' ? 'approved' : 'rejected'}`, {
          quote_id: quote.id,
          quote_number: quote.quoteNumber,
          status: quote.status,
          actor: auth.principal.name,
        });
        sendJson(res, 200, { success: true, quote });
      } catch (err) {
        sendJson(res, err.statusCode || 400, {
          error: err instanceof Error ? err.message : String(err),
        });
      }
      return true;
    }

    // 1-Click Convert Quote -> Live Exact-Decimal Commerce Order + E-Invoice link
    if (!commerce?.orders || !commerce?.customers) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const quote = store.getB2bQuote(ref);
    if (!quote) {
      sendJson(res, 404, { error: `B2B quote not found: ${ref}` });
      return true;
    }
    if (quote.status === 'converted') {
      sendJson(res, 409, {
        error: `Quote ${quote.quoteNumber} was already converted to order ${quote.convertedOrderNumber}.`,
      });
      return true;
    }
    if (quote.status === 'rejected') {
      sendJson(res, 409, { error: `Cannot convert rejected quote ${quote.quoteNumber}.` });
      return true;
    }
    try {
      let customer = null;
      if (typeof commerce.customers.getByEmail === 'function') {
        customer = await commerce.customers.getByEmail(quote.contactEmail).catch(() => null);
      }
      if (!customer) {
        const all = await safeCommerceList(() => commerce.customers.list());
        customer =
          all.find(
            (c) =>
              String(c?.email || '')
                .trim()
                .toLowerCase() === quote.contactEmail,
          ) || null;
      }
      if (!customer) {
        customer = await commerce.customers.create({
          email: quote.contactEmail,
          firstName: quote.companyName.slice(0, 60),
          lastName: 'Wholesale',
        });
      }
      const orderItems = quote.items.map((it) => ({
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
              currency: quote.currency,
            })
          : await commerce.orders.create({
              customerId: customer.id,
              items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
              currency: quote.currency,
            });
      const orderRef = order.orderNumber || order.id;
      const updatedQuote = store.markB2bQuoteConverted(quote.id, {
        orderId: order.id,
        orderNumber: orderRef,
      });

      eventBus.publish('commerce.b2b.quote_converted', {
        quote_id: quote.id,
        quote_number: quote.quoteNumber,
        order_id: order.id,
        order_number: orderRef,
        company_name: quote.companyName,
        total: quote.total,
        currency: quote.currency,
        actor: auth.principal.name,
      });
      eventBus.publish('commerce.order.created', {
        order_id: order.id,
        order_number: orderRef,
        source: 'b2b_wholesale',
        total: quote.total,
        currency: quote.currency,
        actor: auth.principal.name,
      });

      sendJson(res, 201, {
        success: true,
        quote: updatedQuote,
        order: {
          id: order.id,
          orderNumber: orderRef,
          status: order.status || 'pending',
          currency: quote.currency,
          totalAmount: String(order.totalAmountExact ?? order.totalAmount ?? quote.total),
          items: orderItems,
        },
        eInvoiceUrl: `/api/commerce/orders/${encodeURIComponent(order.id)}/e-invoice`,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  return false;
}
