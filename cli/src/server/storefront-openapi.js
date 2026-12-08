/**
 * OpenAPI 3.1.0 Machine-Readable Specification Generator for the Public
 * StateSet iCommerce Headless Storefront & Customer Portal API (`/api/storefront/openapi.json`).
 *
 * Enables AI shopping agents, SDK code generators, and headless storefronts
 * (Next.js, Astro, Remix, Hydrogen, native apps) to discover and type-check
 * every public commerce endpoint automatically.
 */

export function buildStorefrontOpenApiSpec({
  storeName = 'StateSet Store',
  tagline = 'Headless & agentic commerce powered by StateSet iCommerce',
  origin = 'http://127.0.0.1:3847',
  currency = 'USD',
  version = '1.0.0',
} = {}) {
  const cleanOrigin = String(origin || '').replace(/\/+$/, '');
  return {
    openapi: '3.1.0',
    info: {
      title: `${storeName} — StateSet Storefront API`,
      version,
      description: `${tagline}. All monetary fields are exact base-10 decimal strings in ${currency} (never binary floats).`,
    },
    servers: [{ url: cleanOrigin, description: 'Storefront Server' }],
    components: {
      securitySchemes: {
        CustomerSessionHeader: {
          type: 'apiKey',
          in: 'header',
          name: 'X-Customer-Session',
          description: 'Customer session token issued by POST /api/storefront/auth/verify-code',
        },
        CustomerSessionCookie: {
          type: 'apiKey',
          in: 'cookie',
          name: 'stateset_sf_session',
        },
      },
      schemas: {
        CartLineItemInput: {
          type: 'object',
          required: ['sku', 'quantity'],
          properties: {
            sku: { type: 'string', example: 'UJI-30' },
            quantity: { type: 'integer', minimum: 1, maximum: 1000, example: 2 },
          },
        },
        DecimalAmount: {
          type: 'string',
          pattern: '^\\d+(?:\\.\\d{1,4})?$',
          description: 'Exact base-10 decimal monetary amount string',
          example: '49.99',
        },
        QuoteRequest: {
          type: 'object',
          required: ['items'],
          properties: {
            items: {
              type: 'array',
              minItems: 1,
              maxItems: 50,
              items: { $ref: '#/components/schemas/CartLineItemInput' },
            },
            couponCode: { type: 'string', nullable: true },
            giftCardCode: { type: 'string', nullable: true },
            shippingCountry: {
              type: 'string',
              description: 'ISO-2 country code (e.g. US, DE, JP)',
            },
            shippingRegion: { type: 'string', description: 'State/region code (e.g. CA, NY, ON)' },
            shippingMethod: {
              type: 'string',
              description: 'Shipping zone method ID (e.g. standard, express)',
            },
            inPerson: { type: 'boolean', default: false },
          },
        },
        CheckoutRequest: {
          type: 'object',
          required: ['email', 'firstName', 'lastName', 'items'],
          properties: {
            email: { type: 'string', format: 'email' },
            firstName: { type: 'string' },
            lastName: { type: 'string' },
            phone: { type: 'string' },
            shippingAddress: { type: 'string' },
            shippingCountry: { type: 'string' },
            shippingRegion: { type: 'string' },
            shippingMethod: { type: 'string' },
            couponCode: { type: 'string' },
            giftCardCode: { type: 'string' },
            items: {
              type: 'array',
              minItems: 1,
              maxItems: 50,
              items: { $ref: '#/components/schemas/CartLineItemInput' },
            },
          },
        },
      },
    },
    paths: {
      '/api/storefront/config': {
        get: {
          operationId: 'getStorefrontConfig',
          summary:
            'Fetch public storefront branding, currency, themes, shipping zones, and tax rules',
          responses: { 200: { description: 'Storefront public configuration' } },
        },
      },
      '/api/storefront/products': {
        get: {
          operationId: 'listStorefrontProducts',
          summary:
            'List active storefront products with exact-decimal prices, stock, media, and ratings',
          parameters: [
            { name: 'q', in: 'query', schema: { type: 'string' }, description: 'Search query' },
            { name: 'limit', in: 'query', schema: { type: 'integer', default: 100 } },
          ],
          responses: { 200: { description: 'Active product catalog' } },
        },
      },
      '/api/storefront/products/{sku}/reviews': {
        get: {
          operationId: 'listProductReviews',
          summary: 'List approved customer reviews and aggregate rating for a SKU',
          parameters: [{ name: 'sku', in: 'path', required: true, schema: { type: 'string' } }],
          responses: { 200: { description: 'Approved reviews and rating distribution' } },
        },
        post: {
          operationId: 'submitProductReview',
          summary: 'Submit a customer product review (auto-verifies purchase status)',
          parameters: [{ name: 'sku', in: 'path', required: true, schema: { type: 'string' } }],
          responses: { 201: { description: 'Review queued for moderation' } },
        },
      },
      '/api/storefront/quote': {
        post: {
          operationId: 'calculateStorefrontQuote',
          summary:
            'Calculate an exact-decimal BigInt quote with coupons, gift cards, regional tax, and shipping zones',
          requestBody: {
            required: true,
            content: {
              'application/json': { schema: { $ref: '#/components/schemas/QuoteRequest' } },
            },
          },
          responses: { 200: { description: 'Exact-decimal quote breakdown' } },
        },
      },
      '/api/storefront/checkout': {
        post: {
          operationId: 'submitStorefrontCheckout',
          summary:
            'Place an idempotent storefront order (allocates stock, redeems gift cards, awards loyalty, optionally opens Stripe Checkout)',
          parameters: [
            {
              name: 'Idempotency-Key',
              in: 'header',
              required: false,
              schema: { type: 'string' },
              description: 'Prevents duplicate orders on network retries',
            },
          ],
          requestBody: {
            required: true,
            content: {
              'application/json': { schema: { $ref: '#/components/schemas/CheckoutRequest' } },
            },
          },
          responses: {
            201: { description: 'Order created with SHA-256 verifiable receipt digest' },
            409: { description: 'Insufficient stock or Idempotency-Key payload mismatch' },
          },
        },
      },
      '/api/storefront/carts/sync': {
        post: {
          operationId: 'syncAbandonedCart',
          summary: 'Persist an active shopper bag server-side for abandoned cart recovery',
          responses: { 200: { description: 'Cart synchronized' } },
        },
      },
      '/api/storefront/carts/{cartId}/recover': {
        get: {
          operationId: 'recoverAbandonedCart',
          summary:
            'Fetch privacy-safe line items for an active saved cart to hydrate /shop checkout',
          parameters: [{ name: 'cartId', in: 'path', required: true, schema: { type: 'string' } }],
          responses: {
            200: { description: 'Non-PII cart items available for restoration' },
            404: { description: 'Cart not found or no longer active' },
          },
        },
      },
      '/api/storefront/orders/{orderNumber}': {
        get: {
          operationId: 'trackStorefrontOrder',
          summary:
            'Privacy-safe order status and shipment tracking lookup (requires matching email)',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
          ],
          responses: { 200: { description: 'Order and shipment tracking details' } },
        },
      },
      '/api/storefront/orders/{orderNumber}/receipt': {
        get: {
          operationId: 'getOrderReceipt',
          summary: 'Retrieve printable HTML or JSON verifiable SHA-256 receipt',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
            { name: 'format', in: 'query', schema: { type: 'string', enum: ['html', 'json'] } },
          ],
          responses: { 200: { description: 'Tamper-evident receipt with SHA-256 digest' } },
        },
      },
      '/api/storefront/orders/{orderNumber}/return': {
        post: {
          operationId: 'requestOrderReturn',
          summary: 'Submit a customer self-service return request',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
          ],
          responses: { 201: { description: 'Return request created and escalated to operator' } },
        },
      },
      '/api/storefront/loyalty': {
        get: {
          operationId: 'getLoyaltyBalance',
          summary: 'Look up verified customer loyalty points balance and tier',
          parameters: [
            { name: 'orderNumber', in: 'query', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
          ],
          responses: { 200: { description: 'Loyalty balance and tier' } },
        },
      },
      '/api/storefront/auth/request-code': {
        post: {
          operationId: 'requestCustomerLoginCode',
          summary: 'Send a 6-digit passwordless OTP login code via transactional email',
          responses: { 200: { description: 'One-time code dispatched' } },
        },
      },
      '/api/storefront/auth/verify-code': {
        post: {
          operationId: 'verifyCustomerLoginCode',
          summary: 'Verify a 6-digit OTP code and establish an HttpOnly customer session',
          responses: { 200: { description: 'Customer authenticated' } },
        },
      },
      '/api/storefront/account': {
        get: {
          operationId: 'getCustomerAccount',
          summary:
            'Retrieve authenticated customer orders, receipts, loyalty balance, and subscriptions',
          security: [{ CustomerSessionHeader: [] }, { CustomerSessionCookie: [] }],
          responses: { 200: { description: 'Authenticated customer account profile' } },
        },
      },
      '/api/storefront/account/subscriptions/{subscriptionId}/{action}': {
        post: {
          operationId: 'manageCustomerSubscription',
          summary: 'Self-service pause or resume an owned recurring subscription',
          security: [{ CustomerSessionHeader: [] }, { CustomerSessionCookie: [] }],
          parameters: [
            { name: 'subscriptionId', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'action',
              in: 'path',
              required: true,
              schema: { type: 'string', enum: ['pause', 'resume'] },
            },
          ],
          responses: { 200: { description: 'Subscription state updated' } },
        },
      },
      '/api/storefront/plans': {
        get: {
          operationId: 'listStorefrontSubscriptionPlans',
          summary: 'List active storefront membership and recurring subscription plans',
          responses: { 200: { description: 'Active subscription plans' } },
        },
      },
      '/api/storefront/subscriptions': {
        post: {
          operationId: 'subscribeToStorefrontPlan',
          summary:
            'Idempotently enroll a customer into an active subscription plan (manageable via Customer Account OTP portal)',
          parameters: [
            {
              name: 'Idempotency-Key',
              in: 'header',
              required: false,
              schema: { type: 'string', maxLength: 128 },
            },
          ],
          requestBody: {
            required: true,
            content: {
              'application/json': {
                schema: {
                  type: 'object',
                  required: ['planId', 'email'],
                  properties: {
                    planId: { type: 'string' },
                    email: { type: 'string', format: 'email' },
                    firstName: { type: 'string' },
                    lastName: { type: 'string' },
                  },
                },
              },
            },
          },
          responses: {
            201: { description: 'Subscription created' },
            404: { description: 'Active plan not found' },
            409: { description: 'Idempotency-Key conflict' },
          },
        },
      },
    },
  };
}
