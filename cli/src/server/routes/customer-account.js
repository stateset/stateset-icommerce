/**
 * Modular Routes: Passwordless Storefront Customer Account & Self-Service Subscriptions
 * (`/api/storefront/auth/*`, `/api/storefront/account`,
 * `/api/storefront/account/subscriptions/:id/:action`).
 */

import { renderCustomerOtpEmail } from '../email-mailer.js';

const CUSTOMER_COOKIE_NAME = 'stateset_sf_session';
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function extractCustomerSessionToken(req) {
  const headerTok = req.headers['x-customer-session'];
  if (typeof headerTok === 'string' && headerTok.trim()) {
    return headerTok.trim();
  }
  const cookieHeader = String(req.headers.cookie || '');
  for (const part of cookieHeader.split(';')) {
    const idx = part.indexOf('=');
    if (idx === -1) continue;
    const name = part.slice(0, idx).trim();
    if (name === CUSTOMER_COOKIE_NAME) {
      const raw = part.slice(idx + 1).trim();
      try {
        return decodeURIComponent(raw);
      } catch {
        return null;
      }
    }
  }
  return null;
}

function buildCustomerCookie(token, { secure = false, clear = false } = {}) {
  const parts = [
    `${CUSTOMER_COOKIE_NAME}=${clear ? '' : encodeURIComponent(token)}`,
    'Path=/',
    'HttpOnly',
    'SameSite=Lax',
    clear ? 'Max-Age=0' : 'Max-Age=604800',
  ];
  if (secure) parts.push('Secure');
  return parts.join('; ');
}

export async function handleCustomerAccountRoutes(req, res, pathname, method, ctx) {
  const {
    store,
    commerce,
    eventBus,
    emailService,
    meta,
    checkPublicStorefrontRateLimit,
    checkCommerceWriteGuards,
    readJsonBody,
    sendJson,
    safeCommerceList,
    isRequestHttps,
  } = ctx;

  if (method === 'POST' && pathname === '/api/storefront/auth/request-code') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-otp', 5, 60_000)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const emailPub = emailService.getPublicConfig();
    if (!emailPub.configured) {
      sendJson(res, 503, {
        error: 'Customer sign-in codes require transactional email to be configured.',
      });
      return true;
    }
    const body = await readJsonBody(req);
    const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
    if (!EMAIL_RE.test(email) || email.length > 160) {
      sendJson(res, 400, { error: 'A valid email address is required.' });
      return true;
    }

    const otp = store.createCustomerOtpCode(email, 10 * 60_000);
    const rendered = renderCustomerOtpEmail({
      storeName: sf.storeName || meta.serverName,
      accentColor: sf.accentColor,
      code: otp.code,
      expiresMinutes: 10,
    });
    const delivered = await emailService.send({
      to: email,
      subject: rendered.subject,
      html: rendered.html,
      text: rendered.text,
      template: 'customer_otp',
      metadata: { purpose: 'storefront_login' },
    });
    if (!delivered.sent) {
      sendJson(res, 502, {
        error: delivered.error || 'Failed to deliver verification code.',
      });
      return true;
    }
    sendJson(res, 200, {
      success: true,
      sent: true,
      expiresInSeconds: 600,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/auth/verify-code') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-otp-verify', 10, 60_000)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const body = await readJsonBody(req);
    const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
    const code =
      typeof body.code === 'string' || typeof body.code === 'number'
        ? String(body.code).trim()
        : '';
    const check = store.verifyCustomerOtpCode(email, code);
    if (!check.ok) {
      const status = check.reason === 'too_many_attempts' ? 429 : 401;
      sendJson(res, status, {
        error:
          check.reason === 'too_many_attempts'
            ? 'Too many failed verification attempts. Request a new code.'
            : check.reason === 'expired'
              ? 'Verification code expired. Request a new code.'
              : 'Invalid verification code.',
        reason: check.reason,
      });
      return true;
    }
    const session = store.createCustomerSession(check.email);
    const cookie = buildCustomerCookie(session.token, { secure: isRequestHttps(req) });
    sendJson(
      res,
      200,
      {
        success: true,
        authenticated: true,
        email: session.email,
        sessionToken: session.token,
        expiresAt: session.expiresAt,
      },
      { 'Set-Cookie': cookie },
    );
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/auth/logout') {
    const token = extractCustomerSessionToken(req);
    if (token) store.deleteCustomerSession(token);
    sendJson(
      res,
      200,
      { success: true, authenticated: false },
      { 'Set-Cookie': buildCustomerCookie('', { secure: isRequestHttps(req), clear: true }) },
    );
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/account') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const token = extractCustomerSessionToken(req);
    const session = token ? store.findCustomerSession(token) : null;
    if (!session) {
      sendJson(res, 401, { authenticated: false, error: 'Customer session required.' });
      return true;
    }

    let customer = null;
    if (typeof commerce?.customers?.getByEmail === 'function') {
      customer = await commerce.customers.getByEmail(session.email).catch(() => null);
    }
    if (!customer) {
      const allCust = await safeCommerceList(() => commerce?.customers?.list?.());
      customer =
        allCust.find(
          (c) =>
            String(c?.email || '')
              .trim()
              .toLowerCase() === session.email,
        ) || null;
    }

    const orders = [];
    let loyalty = null;
    const subscriptions = [];

    if (customer?.id) {
      const [allOrders, allShipments, programs, allSubs] = await Promise.all([
        safeCommerceList(() => commerce?.orders?.list?.({ customerId: customer.id, limit: 200 })),
        safeCommerceList(() => commerce?.shipments?.list?.({ limit: 500 })),
        safeCommerceList(() => commerce?.loyalty?.listPrograms?.()),
        safeCommerceList(() =>
          commerce?.subscriptions?.list?.({ customerId: customer.id, limit: 200 }),
        ),
      ]);

      for (const ord of allOrders) {
        if (ord?.customerId !== customer.id) continue;
        const orderRef = ord.orderNumber || ord.id;
        const shp = allShipments.find((s) => s?.orderId === ord.id) || null;
        orders.push({
          id: ord.id,
          orderNumber: orderRef,
          status: ord.status || 'pending',
          currency: ord.currency || sf.currency,
          totalAmount: String(ord.totalAmountExact ?? ord.totalAmount ?? '0.00'),
          trackingNumber: ord.trackingNumber || shp?.trackingNumber || null,
          receiptUrl: `/api/storefront/orders/${encodeURIComponent(orderRef)}/receipt?email=${encodeURIComponent(session.email)}`,
          items: Array.isArray(ord.items)
            ? ord.items.map((it) => ({
                sku: it.sku,
                name: it.name,
                quantity: it.quantity,
                unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? '0.00'),
              }))
            : [],
          createdAt: ord.createdAt || null,
        });
      }

      const activeProg =
        programs.find((p) => String(p?.status || '').toLowerCase() === 'active') || null;
      if (activeProg && typeof commerce?.loyalty?.getAccountByCustomer === 'function') {
        const acct = await commerce.loyalty
          .getAccountByCustomer(customer.id, activeProg.id)
          .catch(() => null);
        if (acct) {
          loyalty = {
            programName: activeProg.name,
            pointsBalance: Number(acct.pointsBalance || 0),
            lifetimePoints: Number(acct.lifetimePoints || 0),
            tier: acct.tier || 'bronze',
          };
        }
      }

      for (const sub of allSubs) {
        if (sub?.customerId !== customer.id) continue;
        subscriptions.push({
          id: sub.id,
          subscriptionNumber: sub.subscriptionNumber || sub.id,
          planId: sub.planId || null,
          planName: sub.planName || 'Subscription',
          status: sub.status || 'active',
          currency: sub.currency || sf.currency,
          price: String(sub.priceExact ?? sub.price ?? '0.00'),
          billingInterval: sub.billingInterval || null,
          nextBillingDate: sub.nextBillingDate || null,
        });
      }
    }

    sendJson(res, 200, {
      authenticated: true,
      email: session.email,
      expiresAt: session.expiresAt,
      customer: customer
        ? {
            id: customer.id,
            email: customer.email,
            firstName: customer.firstName || '',
            lastName: customer.lastName || '',
            phone: customer.phone || null,
          }
        : { id: null, email: session.email, firstName: '', lastName: '', phone: null },
      orders,
      loyalty,
      subscriptions,
    });
    return true;
  }

  const subActionMatch =
    /^\/api\/storefront\/account\/subscriptions\/([^/]+)\/(pause|resume)$/.exec(pathname);
  if (method === 'POST' && subActionMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!checkCommerceWriteGuards(res)) return true;
    const token = extractCustomerSessionToken(req);
    const session = token ? store.findCustomerSession(token) : null;
    if (!session) {
      sendJson(res, 401, { error: 'Customer sign-in required.' });
      return true;
    }
    const subId = decodeURIComponent(subActionMatch[1]);
    const action = subActionMatch[2];
    const allCust = await safeCommerceList(() => commerce?.customers?.list?.());
    const customer =
      allCust.find(
        (c) =>
          String(c?.email || '')
            .trim()
            .toLowerCase() === session.email,
      ) || null;
    const sub =
      typeof commerce?.subscriptions?.get === 'function'
        ? await commerce.subscriptions.get(subId).catch(() => null)
        : null;
    if (!customer || !sub || sub.customerId !== customer.id) {
      sendJson(res, 404, { error: 'Subscription not found.' });
      return true;
    }
    try {
      const updated =
        action === 'pause'
          ? await commerce.subscriptions.pause(subId, { reason: 'Customer self-service pause' })
          : await commerce.subscriptions.resume(subId);
      eventBus.publish(`commerce.subscription.${action === 'pause' ? 'paused' : 'resumed'}`, {
        subscription_id: subId,
        customer_id: customer.id,
        source: 'storefront_account',
      });
      sendJson(res, 200, { success: true, subscription: updated });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  return false;
}
