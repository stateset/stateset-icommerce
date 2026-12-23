/**
 * Modular Routes: Transactional Email, Automated Cart Recovery,
 * Regional Tax Rules, and Shipping Zones.
 */

import { recoverAbandonedCarts, renderTestEmail } from '../email-mailer.js';
import { REGIONAL_TAX_PRESETS, SHIPPING_ZONE_PRESETS } from '../shipping-tax.js';
import { applyRegionalProfileToStore, listRegionalProfiles } from '../regions.js';

export async function handleEmailShippingTaxRoutes(req, res, pathname, method, ctx) {
  const {
    store,
    commerce,
    eventBus,
    emailService,
    requireAuth,
    checkCommerceWriteGuards,
    readJsonBody,
    sendJson,
    parseIntParam,
    getOrigin,
  } = ctx;

  // ------------------------------------------------------------------------
  // Transactional Email & Automated Cart Recovery
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/email') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const recent = store.listEmailDeliveries({ limit: 10 });
    const recoveries = store.listCartRecoveries({ limit: 10 });
    sendJson(res, 200, {
      email: emailService.getPublicConfig(),
      recentDeliveries: recent,
      recentCartRecoveries: recoveries,
    });
    return true;
  }

  if (method === 'PUT' && pathname === '/api/server/email') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    try {
      store.updateEmailConfig(body, auth.principal.name);
      const sanitized = emailService.getPublicConfig();
      eventBus.publish('server.email.config_updated', {
        provider: sanitized.provider,
        configured: sanitized.configured,
        actor: auth.principal.name,
      });
      sendJson(res, 200, { success: true, email: sanitized });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/server/email/deliveries') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const url = new URL(req.url || '/', 'http://localhost');
    const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
    const includeHtml = url.searchParams.get('includeHtml') === 'true';
    const deliveries = store.listEmailDeliveries({ limit, includeHtml });
    sendJson(res, 200, { deliveries, total: deliveries.length });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/email/test') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const to = typeof body.to === 'string' ? body.to.trim() : '';
    if (!to) {
      sendJson(res, 400, { error: 'Recipient email ("to") is required.' });
      return true;
    }
    const sf = store.getStorefrontConfig();
    const meta = store.getServerMeta();
    const rendered = renderTestEmail({
      storeName: sf.storeName || meta.serverName,
      accentColor: sf.accentColor,
      recipientEmail: to,
    });
    try {
      const result = await emailService.send({
        to,
        subject: rendered.subject,
        html: rendered.html,
        text: rendered.text,
        template: 'test',
        metadata: { actor: auth.principal.name },
      });
      sendJson(res, result.sent ? 200 : result.skipped ? 409 : 502, {
        success: Boolean(result.sent),
        ...result,
      });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/email/recover-carts') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    if (!commerce?.carts) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const body = await readJsonBody(req);
    const apply = Boolean(body.apply);
    if (apply && typeof checkCommerceWriteGuards === 'function' && !checkCommerceWriteGuards(res)) {
      return true;
    }
    const minAgeMinutes =
      body.minAgeMinutes !== undefined ? Math.max(0, Number(body.minAgeMinutes) || 0) : 30;
    const cooldownHours =
      body.cooldownHours !== undefined ? Math.max(0, Number(body.cooldownHours) || 0) : 24;
    const sf = store.getStorefrontConfig();
    const meta = store.getServerMeta();
    const report = await recoverAbandonedCarts({
      commerce,
      store,
      mailer: emailService,
      storefrontConfig: { ...sf, storeName: sf.storeName || meta.serverName },
      baseUrl: getOrigin(req),
      minAgeMinutes,
      cooldownHours,
      apply,
      eventBus,
    });
    sendJson(res, 200, { success: true, ...report });
    return true;
  }

  // ------------------------------------------------------------------------
  // Regional Shipping Zones
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/shipping-zones') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const zones = store.listShippingZones();
    sendJson(res, 200, { zones, total: zones.length });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/shipping-zones') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    try {
      const zone = store.upsertShippingZone(body);
      eventBus.publish('server.shipping_zone.updated', {
        zone_id: zone.id,
        name: zone.name,
        countries: zone.countries,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, zone });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/shipping-zones/preset') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const presetName = String(body.preset || 'global-standard')
      .trim()
      .toLowerCase();
    const defs = SHIPPING_ZONE_PRESETS[presetName];
    if (!defs) {
      sendJson(res, 400, {
        error: `Unknown shipping preset "${presetName}". Available: ${Object.keys(SHIPPING_ZONE_PRESETS).join(', ')}.`,
      });
      return true;
    }
    const zones = defs.map((z) => store.upsertShippingZone(z));
    eventBus.publish('server.shipping_zone.preset_applied', {
      preset: presetName,
      count: zones.length,
      actor: auth.principal.name,
    });
    sendJson(res, 200, { success: true, preset: presetName, zones, count: zones.length });
    return true;
  }

  const shipZoneMatch = /^\/api\/server\/shipping-zones\/([^/]+)$/.exec(pathname);
  if (shipZoneMatch) {
    const zoneId = decodeURIComponent(shipZoneMatch[1]);
    if (method === 'PUT') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const body = await readJsonBody(req);
      try {
        const zone = store.upsertShippingZone({ ...body, id: zoneId });
        sendJson(res, 200, { success: true, zone });
      } catch (err) {
        sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
      }
      return true;
    }
    if (method === 'DELETE') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const deleted = store.deleteShippingZone(zoneId);
      sendJson(
        res,
        deleted ? 200 : 404,
        deleted
          ? { success: true, deleted: true, id: zoneId }
          : { error: 'Shipping zone not found.' },
      );
      return true;
    }
  }

  // ------------------------------------------------------------------------
  // Regional Tax Rules
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/tax-rules') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const rules = store.listTaxRules();
    sendJson(res, 200, { rules, total: rules.length });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/tax-rules') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    try {
      const rule = store.upsertTaxRule(body);
      eventBus.publish('server.tax_rule.updated', {
        rule_id: rule.id,
        country_code: rule.countryCode,
        region_code: rule.regionCode,
        rate_bps: rule.rateBps,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, rule });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/tax-rules/preset') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const presetName = String(body.preset || 'us-top-states')
      .trim()
      .toLowerCase();
    const defs = REGIONAL_TAX_PRESETS[presetName];
    if (!defs) {
      sendJson(res, 400, {
        error: `Unknown tax preset "${presetName}". Available: ${Object.keys(REGIONAL_TAX_PRESETS).join(', ')}.`,
      });
      return true;
    }
    const rules = defs.map((r) => store.upsertTaxRule(r));
    eventBus.publish('server.tax_rule.preset_applied', {
      preset: presetName,
      count: rules.length,
      actor: auth.principal.name,
    });
    sendJson(res, 200, { success: true, preset: presetName, rules, count: rules.length });
    return true;
  }

  const taxRuleMatch = /^\/api\/server\/tax-rules\/([^/]+)$/.exec(pathname);
  if (taxRuleMatch) {
    const ruleId = decodeURIComponent(taxRuleMatch[1]);
    if (method === 'DELETE') {
      const auth = requireAuth(req, res, 'admin');
      if (!auth) return true;
      const deleted = store.deleteTaxRule(ruleId);
      sendJson(
        res,
        deleted ? 200 : 404,
        deleted ? { success: true, deleted: true, id: ruleId } : { error: 'Tax rule not found.' },
      );
      return true;
    }
  }

  // ------------------------------------------------------------------------
  // Global Regional Launchpad Profiles (12 world regions)
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/regions') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const regions = listRegionalProfiles();
    sendJson(res, 200, { regions, total: regions.length });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/regions/apply') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    const regionId = String(body.region || '').trim();
    if (!regionId) {
      sendJson(res, 400, {
        error: 'region is required (e.g. dach, india, japan, latam, mena, sea).',
      });
      return true;
    }
    try {
      const result = applyRegionalProfileToStore(store, regionId, {
        actor: auth.principal.name,
        storefrontOverrides:
          body.storefrontOverrides && typeof body.storefrontOverrides === 'object'
            ? body.storefrontOverrides
            : {},
      });
      eventBus.publish('server.region.applied', {
        region: result.region.id,
        currency: result.storefront.currency,
        locale: result.storefront.locale,
        prices_include_tax: result.storefront.pricesIncludeTax,
        tax_rules_count: result.taxRulesCount,
        shipping_zones_count: result.shippingZonesCount,
        actor: auth.principal.name,
      });
      sendJson(res, 200, { success: true, ...result });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  // ------------------------------------------------------------------------
  // Back-in-Stock Alerts Admin Inspection
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/stock-alerts') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const alerts = store.listStockAlerts({ limit: 200 });
    const waitingCount = alerts.filter((a) => a.status === 'waiting').length;
    sendJson(res, 200, { alerts, total: alerts.length, waitingCount });
    return true;
  }

  // ------------------------------------------------------------------------
  // Shareable Payment Links Admin CRUD
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/server/payment-links') {
    const auth = requireAuth(req, res, 'operator');
    if (!auth) return true;
    const origin = getOrigin(req);
    const links = store.listPaymentLinks({ limit: 200 }).map((l) => ({
      ...l,
      url: `${origin}/pay/${encodeURIComponent(l.slug)}`,
    }));
    sendJson(res, 200, { paymentLinks: links, total: links.length });
    return true;
  }

  if (method === 'POST' && pathname === '/api/server/payment-links') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const body = await readJsonBody(req);
    try {
      const link = store.createPaymentLink({
        slug: body.slug ?? null,
        title: body.title,
        description: body.description ?? null,
        items: body.items,
        couponCode: body.couponCode ?? body.coupon_code ?? null,
        maxUses: body.maxUses ?? body.max_uses ?? null,
        expiresAt: body.expiresAt ?? body.expires_at ?? null,
        createdBy: auth.principal.name,
      });
      const url = `${getOrigin(req)}/pay/${encodeURIComponent(link.slug)}`;
      eventBus.publish('server.payment_link.created', {
        link_id: link.id,
        slug: link.slug,
        title: link.title,
        actor: auth.principal.name,
      });
      sendJson(res, 201, { success: true, paymentLink: { ...link, url }, url });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  const payLinkAdminMatch = /^\/api\/server\/payment-links\/([^/]+)$/.exec(pathname);
  if (payLinkAdminMatch && method === 'DELETE') {
    const auth = requireAuth(req, res, 'admin');
    if (!auth) return true;
    const idOrSlug = decodeURIComponent(payLinkAdminMatch[1]);
    const deleted = store.deletePaymentLink(idOrSlug);
    sendJson(
      res,
      deleted ? 200 : 404,
      deleted
        ? { success: true, deleted: true, id: idOrSlug }
        : { error: 'Payment link not found.' },
    );
    return true;
  }

  return false;
}
