/**
 * WooCommerce REST API v3 Client
 *
 * Uses Node.js built-in fetch() — no external npm dependencies.
 * Implements page-based pagination and SSRF protection.
 * Auth: Basic Auth over HTTPS (base64 of consumerKey:consumerSecret).
 */

function isBlockedIpv4(a, b) {
  if (a === 127 || a === 10 || a === 0) return true;
  if (a === 169 && b === 254) return true;
  if (a === 172 && b >= 16 && b <= 31) return true;
  if (a === 192 && b === 168) return true;
  if (a === 100 && b >= 64 && b <= 127) return true;
  if (a >= 224) return true;
  return false;
}

/**
 * Validate a URL for SSRF prevention — block private/internal IPs and hostnames.
 * @param {string} urlString
 * @param {{ requireHttps?: boolean }} [options]
 * @returns {{ valid: boolean, error?: string }}
 */
export function validateUrl(urlString, { requireHttps = false } = {}) {
  if (!urlString || typeof urlString !== 'string') {
    return { valid: false, error: 'URL is required' };
  }

  let parsed;
  try {
    parsed = new URL(urlString);
  } catch {
    return { valid: false, error: `Invalid URL: ${urlString}` };
  }

  if (requireHttps) {
    if (parsed.protocol !== 'https:') {
      return { valid: false, error: `WooCommerce URL must use HTTPS (got ${parsed.protocol})` };
    }
  } else if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
    return { valid: false, error: `Blocked unsupported URL protocol: ${parsed.protocol}` };
  }

  if (parsed.username || parsed.password) {
    return { valid: false, error: 'URL credentials in authority are not allowed' };
  }

  const rawHost = parsed.hostname.toLowerCase();
  const hostname =
    rawHost.startsWith('[') && rawHost.endsWith(']') ? rawHost.slice(1, -1) : rawHost;

  // Block localhost variants
  if (
    hostname === 'localhost' ||
    hostname === 'localhost.localdomain' ||
    hostname === '127.0.0.1' ||
    hostname === '0.0.0.0' ||
    hostname === '::1' ||
    hostname === '::'
  ) {
    return { valid: false, error: `Blocked private hostname: ${rawHost}` };
  }

  // Block IPv4 private / loopback / link-local / CGNAT / multicast ranges
  const ipMatch = hostname.match(/^(\d+)\.(\d+)\.(\d+)\.(\d+)$/);
  if (ipMatch) {
    const [, a, b] = ipMatch.map(Number);
    if (isBlockedIpv4(a, b)) {
      return { valid: false, error: `Blocked private IP: ${hostname}` };
    }
  }

  // Block IPv6 private (fc00::/7), link-local (fe80::/10), and IPv4-mapped (::ffff:*) ranges
  if (hostname.includes(':')) {
    if (
      hostname.startsWith('fc') ||
      hostname.startsWith('fd') ||
      /^fe[89ab][0-9a-f]:/i.test(hostname) ||
      hostname.startsWith('::ffff:') ||
      hostname.startsWith('0:0:0:0:0:ffff:') ||
      hostname.startsWith('64:ff9b:') ||
      hostname.startsWith('2002:') ||
      hostname.startsWith('100::')
    ) {
      return { valid: false, error: `Blocked private IPv6 address: ${rawHost}` };
    }
  }

  // Block .local, .internal, and .localhost TLDs
  if (
    hostname.endsWith('.local') ||
    hostname.endsWith('.internal') ||
    hostname.endsWith('.localhost')
  ) {
    return { valid: false, error: `Blocked internal hostname: ${hostname}` };
  }

  return { valid: true };
}

function encodeWooId(id, label = 'ID') {
  const str = String(id ?? '').trim();
  if (!str || str.includes('/') || str.includes('\\') || str.includes('..')) {
    throw new Error(`Invalid WooCommerce ${label}: ${id}`);
  }
  return encodeURIComponent(str);
}

/**
 * Build the Basic Auth header value.
 * @param {string} consumerKey
 * @param {string} consumerSecret
 * @returns {string}
 */
export function buildBasicAuth(consumerKey, consumerSecret) {
  const credentials = `${consumerKey}:${consumerSecret}`;
  const encoded = Buffer.from(credentials, 'utf-8').toString('base64');
  return `Basic ${encoded}`;
}

/**
 * Simple rate limiter.
 */
export class RateLimiter {
  /**
   * @param {number} requestsPerSecond
   */
  constructor(requestsPerSecond = 5) {
    this.minInterval = 1000 / requestsPerSecond;
    this.lastRequest = 0;
  }

  async wait() {
    const now = Date.now();
    const elapsed = now - this.lastRequest;
    if (elapsed < this.minInterval) {
      await new Promise((resolve) => setTimeout(resolve, this.minInterval - elapsed));
    }
    this.lastRequest = Date.now();
  }
}

export class WooCommerceClient {
  /**
   * @param {Object} config
   * @param {string} config.siteUrl - e.g., "https://mystore.example.com"
   * @param {string} config.consumerKey - WooCommerce REST API consumer key
   * @param {string} config.consumerSecret - WooCommerce REST API consumer secret
   * @param {string} [config.apiVersion='wc/v3'] - API version prefix
   * @param {number} [config.requestsPerSecond=5] - Rate limit
   */
  constructor({
    siteUrl,
    consumerKey,
    consumerSecret,
    apiVersion = 'wc/v3',
    requestsPerSecond = 5,
  }) {
    if (!siteUrl) throw new Error('siteUrl is required');
    if (!consumerKey) throw new Error('consumerKey is required');
    if (!consumerSecret) throw new Error('consumerSecret is required');

    // Normalize: strip trailing slash
    const normalizedUrl = siteUrl.replace(/\/+$/, '');

    // SSRF + HTTPS validation (Basic Auth requires HTTPS)
    const urlCheck = validateUrl(normalizedUrl, { requireHttps: true });
    if (!urlCheck.valid) {
      throw new Error(`Invalid site URL: ${urlCheck.error}`);
    }

    this.baseUrl = `${normalizedUrl}/wp-json/${apiVersion}`;
    this._baseOrigin = new URL(this.baseUrl).origin;
    this._basePathPrefix = new URL(this.baseUrl).pathname;
    this.authHeader = buildBasicAuth(consumerKey, consumerSecret);
    this.headers = {
      Authorization: this.authHeader,
      'Content-Type': 'application/json',
    };
    this.rateLimiter = new RateLimiter(requestsPerSecond);
  }

  /**
   * Resolve and validate a target URL, restricting requests to this client's origin and API prefix.
   * @param {string} endpoint
   * @returns {URL}
   */
  requestUrl(endpoint) {
    const candidate =
      typeof endpoint === 'string' && /^https?:/i.test(endpoint)
        ? new URL(endpoint)
        : new URL(`${this.baseUrl}${endpoint}`);
    if (candidate.origin !== this._baseOrigin) {
      throw new Error(`Blocked cross-origin WooCommerce request: ${candidate.origin}`);
    }
    if (!candidate.pathname.startsWith(this._basePathPrefix)) {
      throw new Error(`Blocked out-of-scope WooCommerce API path: ${candidate.pathname}`);
    }
    return candidate;
  }

  /**
   * Make an authenticated GET request.
   * @param {string} endpoint - e.g., '/products'
   * @param {Object} [params] - Query parameters
   * @returns {Promise<{data: Object, headers: Headers}>}
   */
  async get(endpoint, params = {}) {
    await this.rateLimiter.wait();

    const urlObj = this.requestUrl(endpoint);
    for (const [key, value] of Object.entries(params)) {
      if (value !== null && value !== undefined) urlObj.searchParams.set(key, String(value));
    }

    const response = await fetch(urlObj.toString(), {
      method: 'GET',
      headers: this.headers,
      redirect: 'error',
      signal: AbortSignal.timeout(15_000),
    });

    if (!response.ok) {
      const body = await response.text().catch(() => '');
      throw new WooCommerceApiError(response.status, response.statusText, body);
    }

    const data = await response.json();
    return { data, headers: response.headers };
  }

  /**
   * Fetch all pages of a paginated resource using page-based pagination.
   * WooCommerce uses `page` and `per_page` query params.
   * Total pages are returned in the `X-WP-TotalPages` response header.
   *
   * @param {string} endpoint - e.g., '/products'
   * @param {Object} [params] - Query parameters
   * @returns {AsyncGenerator<Object[]>} Yields arrays of records (one per page)
   */
  async *fetchPaginated(endpoint, params = {}) {
    const perPage = params.per_page || 50;
    let page = 1;

    while (true) {
      const queryParams = { ...params, page, per_page: perPage };
      const { data, headers } = await this.get(endpoint, queryParams);

      if (!Array.isArray(data)) throw new Error('Invalid WooCommerce collection response');
      const records = data;
      if (records.length > 0) {
        yield records;
      }

      const totalPages = parseInt(headers.get('x-wp-totalpages') || '0', 10);
      if (page >= totalPages || records.length < perPage) {
        break;
      }
      page++;
    }
  }

  /**
   * Fetch customers.
   * @param {Object} [options]
   * @returns {AsyncGenerator<Object[]>}
   */
  async *getCustomers(options = {}) {
    yield* this.fetchPaginated('/customers', options);
  }

  /**
   * Fetch products.
   * @param {Object} [options]
   * @returns {AsyncGenerator<Object[]>}
   */
  async *getProducts(options = {}) {
    yield* this.fetchPaginated('/products', options);
  }

  /**
   * Fetch orders.
   * @param {Object} [options]
   * @returns {AsyncGenerator<Object[]>}
   */
  async *getOrders(options = {}) {
    yield* this.fetchPaginated('/orders', options);
  }

  /**
   * Make an authenticated POST request.
   * @param {string} endpoint - e.g., '/orders'
   * @param {Object} body - JSON body
   * @returns {Promise<{data: Object, headers: Headers}>}
   */
  async post(endpoint, body) {
    await this.rateLimiter.wait();

    const url = this.requestUrl(endpoint).toString();
    const response = await fetch(url, {
      method: 'POST',
      headers: this.headers,
      body: JSON.stringify(body),
      redirect: 'error',
      signal: AbortSignal.timeout(15_000),
    });

    if (!response.ok) {
      const text = await response.text().catch(() => '');
      throw new WooCommerceApiError(response.status, response.statusText, text);
    }

    const data = await response.json();
    return { data, headers: response.headers };
  }

  /**
   * Make an authenticated PUT request.
   * @param {string} endpoint - e.g., '/orders/123'
   * @param {Object} body - JSON body
   * @returns {Promise<{data: Object, headers: Headers}>}
   */
  async put(endpoint, body) {
    await this.rateLimiter.wait();

    const url = this.requestUrl(endpoint).toString();
    const response = await fetch(url, {
      method: 'PUT',
      headers: this.headers,
      body: JSON.stringify(body),
      redirect: 'error',
      signal: AbortSignal.timeout(15_000),
    });

    if (!response.ok) {
      const text = await response.text().catch(() => '');
      throw new WooCommerceApiError(response.status, response.statusText, text);
    }

    const data = await response.json();
    return { data, headers: response.headers };
  }

  /**
   * Make an authenticated DELETE request.
   * @param {string} endpoint - e.g., '/orders/123'
   * @param {Object} [params] - Query parameters (e.g., { force: true })
   * @returns {Promise<{data: Object, headers: Headers}>}
   */
  async delete(endpoint, params = {}) {
    await this.rateLimiter.wait();

    const urlObj = this.requestUrl(endpoint);
    for (const [key, value] of Object.entries(params)) {
      if (value !== null && value !== undefined) urlObj.searchParams.set(key, String(value));
    }

    const response = await fetch(urlObj.toString(), {
      method: 'DELETE',
      headers: this.headers,
      redirect: 'error',
      signal: AbortSignal.timeout(15_000),
    });

    if (!response.ok) {
      const text = await response.text().catch(() => '');
      throw new WooCommerceApiError(response.status, response.statusText, text);
    }

    const data = await response.json();
    return { data, headers: response.headers };
  }

  /**
   * Create an order in WooCommerce.
   * @param {Object} orderData
   * @returns {Promise<Object>}
   */
  async createOrder(orderData) {
    const { data } = await this.post('/orders', orderData);
    return data;
  }

  /**
   * Update an order's status or fields.
   * @param {number|string} orderId
   * @param {Object} updates - e.g., { status: 'completed' }
   * @returns {Promise<Object>}
   */
  async updateOrder(orderId, updates) {
    const { data } = await this.put(`/orders/${encodeWooId(orderId, 'order ID')}`, updates);
    return data;
  }

  /**
   * Add an order note (used for fulfillment tracking).
   * @param {number|string} orderId
   * @param {string} note
   * @param {boolean} [customerNote=false]
   * @returns {Promise<Object>}
   */
  async addOrderNote(orderId, note, customerNote = false) {
    const { data } = await this.post(`/orders/${encodeWooId(orderId, 'order ID')}/notes`, {
      note,
      customer_note: customerNote,
    });
    return data;
  }

  /**
   * Update product stock quantity.
   * @param {number|string} productId
   * @param {number} stockQuantity
   * @param {boolean} [manageStock=true]
   * @returns {Promise<Object>}
   */
  async updateProductStock(productId, stockQuantity, manageStock = true) {
    const { data } = await this.put(`/products/${encodeWooId(productId, 'product ID')}`, {
      manage_stock: manageStock,
      stock_quantity: stockQuantity,
    });
    return data;
  }

  /**
   * Create a refund for an order.
   * @param {number|string} orderId
   * @param {Object} refundData - { amount, reason }
   * @returns {Promise<Object>}
   */
  async createRefund(orderId, refundData) {
    const { data } = await this.post(
      `/orders/${encodeWooId(orderId, 'order ID')}/refunds`,
      refundData,
    );
    return data;
  }

  /**
   * Test connection by fetching system status.
   * @returns {Promise<boolean>}
   */
  async testConnection() {
    try {
      await this.get('/system_status');
      return true;
    } catch {
      return false;
    }
  }
}

/**
 * WooCommerce API error with status and body.
 */
export class WooCommerceApiError extends Error {
  /**
   * @param {number} status
   * @param {string} statusText
   * @param {string} body
   */
  constructor(status, statusText, body = '') {
    super(`WooCommerce API error: ${status} ${statusText}`);
    this.name = 'WooCommerceApiError';
    this.status = status;
    this.statusText = statusText;
    this.body = body;
  }
}
