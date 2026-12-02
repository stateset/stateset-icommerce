/**
 * Personal Agent Protocol (Poppy v1.0) discovery manifest & structured
 * `schema.org/Product` JSON-LD helpers for StateSet storefronts.
 *
 * Enables personal AI agents (Meta Muse, Instinct, etc.) to discover this
 * storefront's catalog, Streamable HTTP MCP / OpenAPI endpoints, payment rails
 * (Stripe Link, USDC/x402), and Trust Kernel guarantees cleanly.
 */

export function buildStorefrontPoppyManifest({ origin, env = process.env } = {}) {
  const resolvedOrigin = origin || env.NEXT_PUBLIC_SITE_URL || 'http://localhost:3000';
  const base = new URL(resolvedOrigin);
  const storeName = env.NEXT_PUBLIC_STORE_NAME || 'StateSet Storefront';
  const mcpUrl = env.STATESET_MCP_PUBLIC_URL || null;
  const openApiUrl = env.STATESET_OPENAPI_PUBLIC_URL || null;
  const oauthIssuer = env.STATESET_OAUTH_ISSUER || null;
  const stripeLinkEnabled = env.STATESET_STRIPE_LINK_ENABLED === 'true';

  const apis = [];
  if (mcpUrl) {
    apis.push({
      id: 'stateset-mcp',
      type: 'mcp',
      transport: 'streamable-http',
      protocol_revision: '2026-07-28',
      url: new URL(mcpUrl).toString(),
      auth: oauthIssuer ? 'oauth2' : 'bearer',
      read_only: true,
    });
  }
  if (openApiUrl) {
    apis.push({
      id: 'stateset-openapi',
      type: 'openapi',
      url: new URL(openApiUrl).toString(),
      auth: oauthIssuer ? 'oauth2' : 'bearer',
      read_only: true,
    });
  }

  const paymentRails = ['stripe_card'];
  if (stripeLinkEnabled) paymentRails.push('stripe_link');
  if (env.NEXT_PUBLIC_USDC_RECIPIENT_ADDRESS) paymentRails.push('usdc_x402');

  return {
    protocol_version: '1.0',
    organization: {
      name: storeName,
      domain: base.hostname,
    },
    auth: {
      signed_out_supported: true,
      dpop_supported: true,
      methods: oauthIssuer ? ['oauth2', 'bearer'] : ['bearer'],
      ...(oauthIssuer ? { issuer: new URL(oauthIssuer).origin } : {}),
      scopes: ['poppy:read'],
      scope_hints: {
        'poppy:read': 'Browse products, inspect exact-decimal pricing and stock, and prepare guest checkout.',
      },
    },
    web: {
      storefront_url: base.origin,
      catalog_api: `${base.origin}/api/products`,
      checkout_url: `${base.origin}/checkout`,
      structured_data: 'schema.org/Product',
    },
    apis,
    extensions: {
      stateset_trust_kernel: {
        writes_preview_by_default: true,
        money_precision: 'decimal-128',
        audit_contract: 'sha256-jcs-v1',
        payment_rails: paymentRails,
      },
    },
  };
}

export function buildProductJsonLd({ product, sku, price, currency = 'USD', slug, origin }) {
  const numericPrice =
    typeof price === 'string' || typeof price === 'number' ? String(price) : undefined;
  return {
    '@context': 'https://schema.org',
    '@type': 'Product',
    name: product.name,
    description: product.description || undefined,
    sku,
    ...(origin && slug ? { url: `${origin.replace(/\/$/, '')}/products/${slug}` } : {}),
    ...(numericPrice
      ? {
          offers: {
            '@type': 'Offer',
            price: numericPrice,
            priceCurrency: currency,
            availability: 'https://schema.org/InStock',
          },
        }
      : {}),
  };
}

export function serializeJsonLd(data) {
  return JSON.stringify(data).replace(/</g, '\\u003c');
}
