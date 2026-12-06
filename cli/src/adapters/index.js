/**
 * Adapter Registry for StateSet Commerce
 *
 * Central registry for platform adapters. Enables discovery and instantiation
 * of adapters by platform name.
 */

export { BasePlatformAdapter } from './base-adapter.js';
export { DataImporter } from './base-importer.js';
export { IdMapStore } from './id-map-store.js';

/**
 * Registry of available platform adapters.
 * @type {Map<string, () => Promise<import('./base-adapter.js').BasePlatformAdapter>>}
 */
const adapterFactories = new Map();

const PLATFORM_ALIASES = Object.freeze({
  'checkout.com': 'checkout-com',
  checkout_com: 'checkout-com',
  checkoutcom: 'checkout-com',
});

function normalizePlatformName(platformName) {
  const key = String(platformName || '')
    .trim()
    .toLowerCase();
  return PLATFORM_ALIASES[key] || key;
}

/**
 * Register a platform adapter factory.
 * @param {string} platformName
 * @param {() => Promise<BasePlatformAdapter>} factory
 */
export function registerAdapter(platformName, factory) {
  adapterFactories.set(normalizePlatformName(platformName), factory);
}

/**
 * Get a registered adapter by platform name.
 * @param {string} platformName
 * @param {Object} config - Platform-specific configuration
 * @returns {Promise<BasePlatformAdapter>}
 */
export async function getAdapter(platformName, config = {}) {
  const normalized = normalizePlatformName(platformName);
  const factory = adapterFactories.get(normalized);
  if (!factory) {
    throw new Error(
      `No adapter registered for platform "${platformName}". Available: ${listAdapters().join(', ')}`,
    );
  }
  return factory(config);
}

/**
 * List all registered adapter platform names.
 * @returns {string[]}
 */
export function listAdapters() {
  return Array.from(adapterFactories.keys());
}

// Register built-in adapters
registerAdapter('shopify', async (config) => {
  const { ShopifyAdapter } = await import('./shopify/index.js');
  return new ShopifyAdapter(config);
});

registerAdapter('shopify-shadow', async (config) => {
  const { ShopifyShadowAdapter } = await import('./shopify-shadow/index.js');
  return new ShopifyShadowAdapter(config);
});

registerAdapter('stripe', async (config) => {
  const { StripeAdapter } = await import('./stripe/index.js');
  return new StripeAdapter(config);
});

registerAdapter('checkout-com', async (config) => {
  const { CheckoutComAdapter } = await import('./checkout-com/index.js');
  return new CheckoutComAdapter(config);
});

registerAdapter('adyen', async (config) => {
  const { AdyenAdapter } = await import('./adyen/index.js');
  return new AdyenAdapter(config);
});

registerAdapter('woocommerce', async (config) => {
  const { WooCommerceAdapter } = await import('./woocommerce/index.js');
  return new WooCommerceAdapter(config);
});
