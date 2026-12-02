import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  buildProductJsonLd,
  buildStorefrontPoppyManifest,
  serializeJsonLd,
} from '../templates/storefront/lib/poppy.js';

describe('storefront Poppy v1.0 discovery & schema.org JSON-LD for Instinct and Meta Muse', () => {
  it('builds /.well-known/poppy.json with MCP, OpenAPI, OAuth, and Stripe Link metadata', () => {
    const manifest = buildStorefrontPoppyManifest({
      origin: 'https://store.example.com',
      env: {
        NEXT_PUBLIC_STORE_NAME: 'Obsidian Hardware',
        STATESET_MCP_PUBLIC_URL: 'https://mcp.example.com/mcp',
        STATESET_OPENAPI_PUBLIC_URL: 'https://muse.example.com/openapi.json',
        STATESET_OAUTH_ISSUER: 'https://auth.example.com',
        STATESET_STRIPE_LINK_ENABLED: 'true',
      },
    });

    assert.equal(manifest.protocol_version, '1.0');
    assert.equal(manifest.organization.name, 'Obsidian Hardware');
    assert.equal(manifest.organization.domain, 'store.example.com');
    assert.equal(manifest.web.catalog_api, 'https://store.example.com/api/products');
    assert.equal(manifest.apis.length, 2);
    assert.equal(manifest.apis[0].type, 'mcp');
    assert.equal(manifest.apis[1].type, 'openapi');
    assert.ok(manifest.extensions.stateset_trust_kernel.payment_rails.includes('stripe_link'));
  });

  it('builds XSS-safe schema.org/Product JSON-LD for personal agent browsers', () => {
    const ld = buildProductJsonLd({
      product: { name: 'Edge Kit </script>', description: 'Exact decimal hardware' },
      sku: 'EDGE-01',
      price: '49.99',
      currency: 'USD',
      slug: 'edge-kit',
      origin: 'https://store.example.com',
    });
    assert.equal(ld['@type'], 'Product');
    assert.equal(ld.offers.price, '49.99');
    const serialized = serializeJsonLd(ld);
    assert.ok(!serialized.includes('</script>'));
    assert.match(serialized, /\\u003c\/script>/);
  });
});
