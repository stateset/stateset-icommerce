/**
 * Shopify CSV Export Parser
 *
 * Parses Shopify's CSV export format using Node.js built-in readline.
 * Handles quoted fields, multi-row product variants, and streaming batches.
 * No external dependencies.
 */

import { createReadStream } from 'fs';

// ---------------------------------------------------------------------------
// RFC 4180 CSV parser (single-line & streaming multiline quoted records)
// ---------------------------------------------------------------------------

/**
 * Parse a single CSV line respecting quoted fields.
 * @param {string} line
 * @returns {string[]}
 */
export function parseCsvLine(line) {
  const cleaned = line.startsWith('\uFEFF') ? line.slice(1) : line;
  const fields = [];
  let current = '';
  let inQuotes = false;
  let i = 0;

  while (i < cleaned.length) {
    const ch = cleaned[i];

    if (inQuotes) {
      if (ch === '"') {
        if (i + 1 < cleaned.length && cleaned[i + 1] === '"') {
          current += '"';
          i += 2;
        } else {
          inQuotes = false;
          i++;
        }
      } else {
        current += ch;
        i++;
      }
    } else {
      if (ch === '"') {
        inQuotes = true;
        i++;
      } else if (ch === ',') {
        fields.push(current);
        current = '';
        i++;
      } else {
        current += ch;
        i++;
      }
    }
  }

  fields.push(current);
  return fields;
}

/**
 * Stream RFC 4180 CSV rows from a UTF-8 file, stripping an optional leading BOM
 * and preserving newlines inside quoted fields (such as Shopify Body (HTML)).
 *
 * @param {string} filePath
 * @returns {AsyncGenerator<string[]>}
 */
async function* streamCsvRows(filePath, strict) {
  const stream = filePath?.[Symbol.asyncIterator]
    ? filePath
    : createReadStream(filePath, { encoding: 'utf-8' });
  let firstChunk = true;
  let fields = [];
  let current = '';
  let inQuotes = false;
  let pendingQuote = false;
  let pendingCr = false;

  for await (let chunk of stream) {
    if (firstChunk) {
      if (chunk.startsWith('\uFEFF')) chunk = chunk.slice(1);
      firstChunk = false;
    }

    for (let i = 0; i < chunk.length; i++) {
      const ch = chunk[i];

      if (pendingCr) {
        pendingCr = false;
        if (ch === '\n') continue;
      }

      if (pendingQuote) {
        pendingQuote = false;
        if (ch === '"') {
          current += '"';
          continue;
        }
        // Previous quote closed the quoted field; fall through to unquoted handling
        inQuotes = false;
      }

      if (inQuotes) {
        if (ch === '"') {
          pendingQuote = true;
        } else {
          current += ch;
        }
      } else {
        if (ch === '"' && current.length === 0) {
          inQuotes = true;
        } else if (ch === ',') {
          fields.push(current);
          current = '';
        } else if (ch === '\r' || ch === '\n') {
          if (ch === '\r') pendingCr = true;
          fields.push(current);
          current = '';
          if (fields.length > 1 || fields[0] !== '') {
            yield fields;
          }
          fields = [];
        } else {
          current += ch;
        }
      }
    }
  }

  if (pendingQuote) {
    inQuotes = false;
  }
  if (inQuotes && strict) throw new Error('Unterminated CSV value');

  if (fields.length > 0 || current.length > 0) {
    fields.push(current);
    if (fields.length > 1 || fields[0] !== '') {
      yield fields;
    }
  }
}

/**
 * Parse a CSV file into an array of objects (header row → keys).
 * Yields batches for memory efficiency.
 *
 * @param {string} filePath
 * @param {number} [batchSize=50]
 * @returns {AsyncGenerator<{records: Object[], page: number, hasMore: boolean}>}
 */
export async function* parseCsvFile(filePath, batchSize = 50, { strict = false } = {}) {
  let headers = null;
  let batch = [];
  let page = 0;

  for await (const values of streamCsvRows(filePath, strict)) {
    if (!headers) {
      headers = values;
      if (
        strict &&
        (new Set(headers).size !== headers.length ||
          headers.some((h) => !h || ['constructor', 'prototype', '__proto__'].includes(h)))
      )
        throw new Error('Missing or duplicate CSV field name');
      continue;
    }
    if (strict && values.length !== headers.length)
      throw new Error('CSV row does not match its header');

    const record = {};
    for (let i = 0; i < headers.length; i++) {
      record[headers[i]] = values[i] || '';
    }
    batch.push(record);

    if (batch.length >= batchSize) {
      page++;
      yield { records: batch, page, hasMore: true };
      batch = [];
    }
  }

  if (batch.length > 0) {
    page++;
    yield { records: batch, page, hasMore: false };
  }
}

// ---------------------------------------------------------------------------
// Shopify-specific CSV parsers
// ---------------------------------------------------------------------------

/**
 * Parse a Shopify customer CSV export.
 * Shopify customer CSV columns: First Name, Last Name, Email, Phone, Accepts Marketing, Tags, Note
 *
 * @param {string} filePath
 * @param {number} [batchSize=50]
 * @returns {AsyncGenerator<{records: Object[], page: number, hasMore: boolean}>}
 */
export async function* parseCustomerCsv(filePath, batchSize = 50) {
  for await (const batch of parseCsvFile(filePath, batchSize)) {
    const records = batch.records.map((row) => ({
      id: row['Id'] || row['id'] || row['Customer ID'] || row['Customer Id'] || null,
      email: row['Email'] || row['email'] || '',
      first_name: row['First Name'] || row['first_name'] || '',
      last_name: row['Last Name'] || row['last_name'] || '',
      phone: row['Phone'] || row['phone'] || null,
      state: 'enabled',
      accepts_marketing:
        (row['Accepts Marketing'] || row['accepts_marketing'] || '').toLowerCase() === 'yes' ||
        (row['Accepts Marketing'] || row['accepts_marketing'] || '').toLowerCase() === 'true',
      tags: row['Tags'] || row['tags'] || '',
      note: row['Note'] || row['note'] || '',
    }));
    yield { records, page: batch.page, hasMore: batch.hasMore };
  }
}

/**
 * Parse a Shopify product CSV export.
 * Products with multiple variants span multiple rows (grouped by Handle).
 *
 * @param {string} filePath
 * @param {number} [batchSize=50]
 * @returns {AsyncGenerator<{records: Object[], page: number, hasMore: boolean}>}
 */
export async function* parseProductCsv(filePath, batchSize = 50) {
  const products = new Map();
  let page = 0;
  let batch = [];

  for await (const csvBatch of parseCsvFile(filePath, 1000)) {
    for (const row of csvBatch.records) {
      const handle = row['Handle'] || row['handle'] || '';
      if (!handle) continue;

      if (!products.has(handle)) {
        products.set(handle, {
          id: row['Id'] || row['id'] || handle,
          title: row['Title'] || row['title'] || '',
          body_html: row['Body (HTML)'] || row['body_html'] || '',
          handle,
          status: (row['Status'] || row['status'] || 'active').toLowerCase(),
          product_type: row['Type'] || row['product_type'] || '',
          vendor: row['Vendor'] || row['vendor'] || '',
          tags: row['Tags'] || row['tags'] || '',
          variants: [],
        });
      }

      const product = products.get(handle);
      const sku = (row['Variant SKU'] || row['sku'] || '').trim();
      const price = (row['Variant Price'] || row['price'] || '').trim();
      const optionParts = [row['Option1 Value'], row['Option2 Value'], row['Option3 Value']]
        .map((v) => (v || '').trim())
        .filter(Boolean);
      const explicitTitle = (row['Variant Title'] || '').trim();
      const variantId = (row['Variant Id'] || row['variant_id'] || '').trim() || null;

      // Shopify exports extra product gallery images as continuation rows with
      // the same Handle + Image Src/Position but blank variant fields. Skip them
      // once the product already has at least one variant so we never create
      // phantom $0 variants with blank SKUs.
      const isImageOnlyContinuation =
        product.variants.length > 0 &&
        !sku &&
        !price &&
        optionParts.length === 0 &&
        !explicitTitle &&
        !variantId;
      if (isImageOnlyContinuation) {
        continue;
      }

      const variantTitle =
        optionParts.length > 0 ? optionParts.join(' / ') : explicitTitle || 'Default';
      product.variants.push({
        id: variantId,
        title: variantTitle,
        sku,
        price: price || '0',
        compare_at_price: row['Variant Compare At Price'] || null,
        weight: row['Variant Grams'] || null,
        weight_unit: 'g',
        barcode: row['Variant Barcode'] || null,
        inventory_item_id: null,
        ...(row['Variant Inventory Qty'] !== undefined && row['Variant Inventory Qty'] !== ''
          ? {
              inventory_quantity: row['Variant Inventory Qty'],
              // Shopify leaves the tracker blank for variants it does not track.
              inventory_management: row['Variant Inventory Tracker'] || null,
            }
          : {}),
      });
    }
  }

  // Yield products in batches
  for (const product of products.values()) {
    batch.push(product);

    if (batch.length >= batchSize) {
      page++;
      yield { records: batch, page, hasMore: true };
      batch = [];
    }
  }

  if (batch.length > 0) {
    page++;
    yield { records: batch, page, hasMore: false };
  }
}

/**
 * Parse a Shopify order CSV export.
 *
 * @param {string} filePath
 * @param {number} [batchSize=50]
 * @returns {AsyncGenerator<{records: Object[], page: number, hasMore: boolean}>}
 */
export async function* parseOrderCsv(filePath, batchSize = 50) {
  const orders = new Map();
  let page = 0;
  let batch = [];

  for await (const csvBatch of parseCsvFile(filePath, 1000)) {
    for (const row of csvBatch.records) {
      const orderName = row['Name'] || row['name'] || '';
      if (!orderName) continue;

      if (!orders.has(orderName)) {
        orders.set(orderName, {
          id: row['Id'] || row['id'] || orderName,
          order_number: orderName.replace(/^#/, ''),
          email: row['Email'] || '',
          customer: { id: row['Customer Id'] || null },
          created_at: row['Created at'] || null,
          cancelled_at: row['Cancelled at'] || null,
          financial_status: (row['Financial Status'] || 'pending').toLowerCase(),
          fulfillment_status: (row['Fulfillment Status'] || '').toLowerCase() || null,
          currency: row['Currency'] || 'USD',
          total_price: row['Total'] || '0',
          shipping_address: {
            address1: row['Shipping Address1'] || row['Shipping Street'] || '',
            address2: row['Shipping Address2'] || '',
            city: row['Shipping City'] || '',
            province: row['Shipping Province'] || '',
            zip: row['Shipping Zip'] || '',
            country: row['Shipping Country'] || '',
          },
          line_items: [],
        });
      }

      const order = orders.get(orderName);
      if (row['Lineitem name'] || row['lineitem_name']) {
        order.line_items.push({
          id: row['Lineitem Id'] || null,
          name: row['Lineitem name'] || row['lineitem_name'] || '',
          sku: row['Lineitem sku'] || row['lineitem_sku'] || '',
          quantity: parseInt(row['Lineitem quantity'] || row['lineitem_quantity'] || '1', 10),
          price: row['Lineitem price'] || row['lineitem_price'] || '0',
          variant_id: row['Lineitem variant_id'] || null,
          // A line Shopify has already shipped has nothing left to fulfil.
          ...(String(row['Lineitem fulfillment status'] || '').toLowerCase() === 'fulfilled'
            ? { fulfillable_quantity: 0 }
            : {}),
          product_id: row['Lineitem product_id'] || null,
        });
      }
    }
  }

  // Yield orders in batches
  for (const order of orders.values()) {
    batch.push(order);

    if (batch.length >= batchSize) {
      page++;
      yield { records: batch, page, hasMore: true };
      batch = [];
    }
  }

  if (batch.length > 0) {
    page++;
    yield { records: batch, page, hasMore: false };
  }
}
