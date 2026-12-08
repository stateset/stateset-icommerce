/**
 * Shopify & Generic CSV Importer for StateSet iCommerce Server.
 *
 * Zero-dependency RFC-4180 CSV parser + preview-first importer for
 * `products` (catalog + variants + inventory) and `customers`.
 * Supports direct Shopify exports (`products_export.csv`, `customers_export.csv`)
 * as well as simple merchant spreadsheets.
 */

export const MAX_CSV_BYTES = 2 * 1024 * 1024;
export const MAX_CSV_ROWS = 2000;

/**
 * Parse RFC-4180 CSV text (including UTF-8 BOM, CRLF/LF, and quoted multiline fields).
 *
 * @param {string} rawText
 * @param {{ maxBytes?: number, maxRows?: number }} [opts]
 * @returns {{ headers: string[], rows: Array<{ rowNumber: number, data: Record<string, string> }> }}
 */
export function parseCsvText(rawText, opts = {}) {
  if (typeof rawText !== 'string' || !rawText.trim()) {
    throw new Error('CSV content is empty.');
  }
  const maxBytes = opts.maxBytes ?? MAX_CSV_BYTES;
  const maxRows = opts.maxRows ?? MAX_CSV_ROWS;
  if (Buffer.byteLength(rawText, 'utf8') > maxBytes) {
    throw new Error(`CSV payload exceeds maximum size of ${maxBytes} bytes.`);
  }

  const text = rawText.startsWith('\uFEFF') ? rawText.slice(1) : rawText;
  /** @type {string[][]} */
  const records = [];
  /** @type {string[]} */
  let fields = [];
  let current = '';
  let inQuotes = false;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (i + 1 < text.length && text[i + 1] === '"') {
          current += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        current += ch;
      }
    } else if (ch === '"' && current.length === 0) {
      inQuotes = true;
    } else if (ch === ',') {
      fields.push(current);
      current = '';
    } else if (ch === '\r' || ch === '\n') {
      if (ch === '\r' && i + 1 < text.length && text[i + 1] === '\n') {
        i++;
      }
      fields.push(current);
      current = '';
      if (fields.length > 1 || fields[0].trim() !== '') {
        records.push(fields);
        if (records.length > maxRows + 1) {
          throw new Error(`CSV exceeds maximum row limit of ${maxRows} rows per import.`);
        }
      }
      fields = [];
    } else {
      current += ch;
    }
  }

  if (inQuotes) {
    throw new Error('Malformed CSV: unclosed quoted field.');
  }
  if (fields.length > 0 || current.length > 0) {
    fields.push(current);
    if (fields.length > 1 || fields[0].trim() !== '') {
      records.push(fields);
    }
  }

  if (records.length < 2) {
    throw new Error('CSV must include a header row and at least one data row.');
  }

  const headers = records[0].map((h) => h.trim());
  const rows = [];
  for (let r = 1; r < records.length; r++) {
    const values = records[r];
    /** @type {Record<string, string>} */
    const data = {};
    for (let c = 0; c < headers.length; c++) {
      const key = headers[c];
      if (key) {
        data[key] = (values[c] ?? '').trim();
      }
    }
    rows.push({ rowNumber: r + 1, data });
  }

  return { headers, rows };
}

/**
 * Strip simple HTML tags from Shopify `Body (HTML)` into clean plain text.
 *
 * @param {string} html
 * @returns {string}
 */
export function stripHtmlToText(html) {
  if (!html || typeof html !== 'string') return '';
  return html
    .replace(/<(?:br|\/p|\/div|\/li|\/h[1-6])\s*\/?>/gi, ' ')
    .replace(/<[^>]+>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&nbsp;/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/**
 * Normalize a price string into an exact non-negative decimal string (no floats).
 *
 * @param {string} raw
 * @returns {string | null}
 */
export function normalizePriceString(raw) {
  if (raw === null || raw === undefined) return null;
  let cleaned = String(raw).trim();
  if (!cleaned) return null;
  // Remove leading/trailing currency symbols or ISO codes like USD / EUR / R$ / ¥ / ₩
  cleaned = cleaned
    .replace(/^(?:R\$|S\$|A\$|HK\$|NT\$|[$€£¥₹₩CHF\s])+/i, '')
    .replace(
      /\s*(?:USD|EUR|GBP|JPY|KRW|CNY|SGD|INR|BRL|MXN|SAR|AED|ZAR|NGN|KES|CAD|AUD|NZD|CHF|KWD)$/i,
      '',
    )
    .trim();
  // European / LATAM comma decimal format (e.g. "1.299,99" or "19,99" -> "1299.99" / "19.99")
  if (/^\d{1,3}(?:\.\d{3})+,\d{1,4}$/.test(cleaned)) {
    cleaned = cleaned.replace(/\./g, '').replace(',', '.');
  } else if (/^\d+,\d{1,4}$/.test(cleaned)) {
    cleaned = cleaned.replace(',', '.');
  } else if (/^\d{1,3}(?:,\d{3})+(?:\.\d+)?$/.test(cleaned)) {
    // US/UK/Asia thousands separators (e.g. 1,299.99 -> 1299.99)
    cleaned = cleaned.replace(/,/g, '');
  }
  if (!/^\d+(?:\.\d{1,6})?$/.test(cleaned)) {
    return null;
  }
  return cleaned;
}

/**
 * Generate a clean deterministic SKU slug when a Shopify row leaves Variant SKU blank.
 *
 * @param {string} seed
 * @param {number} index
 * @returns {string}
 */
function deriveFallbackSku(seed, index) {
  const base = String(seed || 'ITEM')
    .toUpperCase()
    .replace(/[^A-Z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 28);
  return `${base || 'ITEM'}-${index}`;
}

/**
 * Look up a column value case-insensitively across candidate header names.
 *
 * @param {Record<string, string>} data
 * @param {string[]} names
 * @returns {string}
 */
function pickCol(data, names) {
  for (const name of names) {
    if (Object.prototype.hasOwnProperty.call(data, name) && data[name] !== '') {
      return data[name];
    }
  }
  const lowerMap = new Map();
  for (const [k, v] of Object.entries(data)) {
    lowerMap.set(k.toLowerCase(), v);
  }
  for (const name of names) {
    const found = lowerMap.get(name.toLowerCase());
    if (found !== undefined && found !== '') return found;
  }
  return '';
}

/**
 * Detect whether a CSV is a Shopify, WooCommerce, Shopee, Cafe24, Nuvemshop/Tiendanube,
 * or generic spreadsheet export.
 *
 * @param {string[]} headers
 * @param {'products' | 'customers'} entity
 * @returns {'shopify' | 'woocommerce' | 'shopee' | 'cafe24' | 'nuvemshop' | 'generic'}
 */
export function detectCsvFormat(headers, entity) {
  const set = new Set(headers.map((h) => h.toLowerCase()));
  if (entity === 'products') {
    if (
      set.has('handle') &&
      (set.has('variant price') || set.has('variant sku') || set.has('body (html)'))
    ) {
      return 'shopify';
    }
    if (set.has('regular price') && (set.has('sku') || set.has('name') || set.has('in stock?'))) {
      return 'woocommerce';
    }
    if (set.has('상품명') && (set.has('판매가') || set.has('자체 상품코드'))) {
      return 'cafe24';
    }
    if (
      (set.has('identificador de url') || set.has('identificador de url')) &&
      (set.has('preço') || set.has('precio') || set.has('nome') || set.has('nombre'))
    ) {
      return 'nuvemshop';
    }
    if (set.has('product name') && (set.has('parent sku') || set.has('variation name'))) {
      return 'shopee';
    }
    return 'generic';
  }
  if (
    set.has('accepts email marketing') ||
    set.has('accepts marketing') ||
    (set.has('first name') && set.has('last name') && set.has('email'))
  ) {
    return 'shopify';
  }
  return 'generic';
}

/**
 * Parse a Shopify or generic products CSV into normalized products with variants & stock.
 *
 * @param {string} csvText
 * @param {{ format?: 'auto' | 'shopify' | 'generic' }} [opts]
 */
export function parseProductsCsv(csvText, opts = {}) {
  const { headers, rows } = parseCsvText(csvText);
  const requestedFormat = opts.format || 'auto';
  const format =
    requestedFormat === 'auto' ? detectCsvFormat(headers, 'products') : requestedFormat;

  /** @type {Array<{ row: number, field: string, message: string }>} */
  const errors = [];

  if (format === 'shopify') {
    /** @type {Map<string, { handle: string, name: string, description: string, status: 'active' | 'draft' | 'archived', variants: Array<{ sku: string, name: string, price: string, stock: number | null }> }>} */
    const grouped = new Map();

    for (const { rowNumber, data } of rows) {
      const handle = pickCol(data, ['Handle', 'handle']);
      if (!handle) {
        errors.push({ row: rowNumber, field: 'Handle', message: 'Missing product Handle.' });
        continue;
      }

      if (!grouped.has(handle)) {
        const title = pickCol(data, ['Title', 'title']) || handle;
        const bodyHtml = pickCol(data, ['Body (HTML)', 'body_html', 'Description', 'description']);
        const rawStatus = pickCol(data, ['Status', 'status']).toLowerCase();
        const published = pickCol(data, ['Published', 'published']).toLowerCase();
        /** @type {'active' | 'draft' | 'archived'} */
        let status = 'active';
        if (rawStatus === 'draft' || published === 'false') status = 'draft';
        else if (rawStatus === 'archived') status = 'archived';

        grouped.set(handle, {
          handle,
          name: title,
          description: stripHtmlToText(bodyHtml),
          category: pickCol(data, ['Type', 'Product Category', 'Category', 'category']) || null,
          status,
          imageUrl: pickCol(data, ['Image Src', 'image_src', 'Image URL', 'image_url']) || null,
          imageAlt: pickCol(data, ['Image Alt Text', 'image_alt']) || null,
          variants: [],
        });
      }

      const product = grouped.get(handle);
      if (!product) continue;

      const rowImg =
        pickCol(data, ['Variant Image', 'Image Src', 'image_src', 'image_url']) || null;
      const rowAlt = pickCol(data, ['Image Alt Text', 'image_alt']) || null;
      if (!product.imageUrl && rowImg) {
        product.imageUrl = rowImg;
        if (rowAlt) product.imageAlt = rowAlt;
      }

      const rawSku = pickCol(data, ['Variant SKU', 'SKU', 'sku']);
      const rawPrice = pickCol(data, ['Variant Price', 'Price', 'price']);
      const optParts = [
        pickCol(data, ['Option1 Value']),
        pickCol(data, ['Option2 Value']),
        pickCol(data, ['Option3 Value']),
      ].filter((v) => v && v.toLowerCase() !== 'default title');
      const explicitVariantTitle = pickCol(data, ['Variant Title']);

      // Skip Shopify gallery image continuation rows (blank variant fields after >= 1 variant)
      if (
        product.variants.length > 0 &&
        !rawSku &&
        !rawPrice &&
        optParts.length === 0 &&
        !explicitVariantTitle
      ) {
        continue;
      }

      const price = normalizePriceString(rawPrice);
      if (price === null) {
        errors.push({
          row: rowNumber,
          field: 'Variant Price',
          message: `Invalid or missing price "${rawPrice}" for handle "${handle}".`,
        });
        continue;
      }

      const rawStock = pickCol(data, [
        'Variant Inventory Qty',
        'Inventory Quantity',
        'Stock',
        'Quantity',
      ]);
      /** @type {number | null} */
      let stock = null;
      if (rawStock !== '') {
        if (!/^-?\d+$/.test(rawStock)) {
          errors.push({
            row: rowNumber,
            field: 'Variant Inventory Qty',
            message: `Invalid integer stock quantity "${rawStock}".`,
          });
          continue;
        }
        stock = Math.max(0, Number.parseInt(rawStock, 10));
      }

      const sku = rawSku || deriveFallbackSku(handle, product.variants.length + 1);
      const variantLabel =
        optParts.length > 0
          ? `${product.name} — ${optParts.join(' / ')}`
          : explicitVariantTitle || product.name;

      product.variants.push({
        sku,
        name: variantLabel,
        price,
        stock,
        imageUrl: rowImg || product.imageUrl || null,
        imageAlt: rowAlt || product.imageAlt || product.name,
      });
    }

    const products = Array.from(grouped.values()).filter((p) => p.variants.length > 0);
    return { format, products, errors, totalRows: rows.length };
  }

  // Global platform flat/single-row CSVs: WooCommerce, Shopee, Cafe24, Nuvemshop/Tiendanube, and Generic
  const products = [];
  for (const { rowNumber, data } of rows) {
    const name = pickCol(data, [
      'name',
      'Name',
      'title',
      'Title',
      'product',
      'product_name',
      'Product Name',
      '상품명',
      'Nome',
      'Nombre',
    ]);
    const rawSku = pickCol(data, [
      'sku',
      'SKU',
      'variant_sku',
      'Variant SKU',
      'Parent SKU',
      '자체 상품코드',
      'Código (SKU)',
      'Código',
      'code',
    ]);
    const rawPrice = pickCol(data, [
      'Sale price',
      'Regular price',
      'price',
      'unit_price',
      'amount',
      'Price',
      '판매가',
      'Preço',
      'Precio',
    ]);
    const description = stripHtmlToText(
      pickCol(data, [
        'Short description',
        'description',
        'desc',
        'body',
        'Description',
        '상품요약설명',
        'Descrição',
        'Descripción',
      ]),
    );
    const rawStock = pickCol(data, [
      'Stock',
      'stock',
      'quantity',
      'qty',
      'inventory',
      'initial_quantity',
      '재고수량',
      'Estoque',
    ]);
    const rawStatus = pickCol(data, [
      'status',
      'Status',
      'Published',
      'active',
      'Exibir na loja',
    ]).toLowerCase();

    if (!name && !rawSku) {
      errors.push({ row: rowNumber, field: 'name', message: 'Row requires at least name or sku.' });
      continue;
    }

    const price = normalizePriceString(rawPrice);
    if (price === null) {
      errors.push({
        row: rowNumber,
        field: 'price',
        message: `Invalid or missing price "${rawPrice}".`,
      });
      continue;
    }

    /** @type {number | null} */
    let stock = null;
    if (rawStock !== '') {
      if (!/^-?\d+$/.test(rawStock)) {
        errors.push({
          row: rowNumber,
          field: 'stock',
          message: `Invalid integer stock "${rawStock}".`,
        });
        continue;
      }
      stock = Math.max(0, Number.parseInt(rawStock, 10));
    }

    /** @type {'active' | 'draft' | 'archived'} */
    let status = 'active';
    if (
      rawStatus === 'draft' ||
      rawStatus === 'false' ||
      rawStatus === '0' ||
      rawStatus === 'não' ||
      rawStatus === 'no'
    ) {
      status = 'draft';
    } else if (rawStatus === 'archived') {
      status = 'archived';
    }

    const resolvedName = name || rawSku;
    const sku = rawSku || deriveFallbackSku(resolvedName, rowNumber - 1);
    const rawImages = pickCol(data, ['Images', 'image_url', 'image', 'imageUrl', 'Image Src']);
    const imageUrl = rawImages ? rawImages.split(',')[0].trim() : null;
    const imageAlt = pickCol(data, ['image_alt', 'imageAlt', 'Image Alt Text']) || resolvedName;
    const rawCategory = pickCol(data, [
      'Categories',
      'category',
      'Category',
      'type',
      'Type',
      'collection',
      '상품분류',
      'Categorias',
      'Categorías',
    ]);
    const category = rawCategory ? rawCategory.split(/[,>]/)[0].trim() || null : null;
    products.push({
      handle: sku.toLowerCase(),
      name: resolvedName,
      description,
      category,
      status,
      imageUrl,
      imageAlt,
      variants: [{ sku, name: resolvedName, price, stock, imageUrl, imageAlt }],
    });
  }

  return { format, products, errors, totalRows: rows.length };
}

/**
 * Parse a Shopify or generic customers CSV.
 *
 * @param {string} csvText
 * @param {{ format?: 'auto' | 'shopify' | 'generic' }} [opts]
 */
export function parseCustomersCsv(csvText, opts = {}) {
  const { headers, rows } = parseCsvText(csvText);
  const requestedFormat = opts.format || 'auto';
  const format =
    requestedFormat === 'auto' ? detectCsvFormat(headers, 'customers') : requestedFormat;

  /** @type {Array<{ row: number, field: string, message: string }>} */
  const errors = [];
  /** @type {Array<{ email: string, firstName: string, lastName: string, phone: string | null }>} */
  const customers = [];
  const seenEmails = new Set();

  for (const { rowNumber, data } of rows) {
    const email = pickCol(data, ['Email', 'email', 'email_address', 'Email Address']).toLowerCase();
    if (!email || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      errors.push({
        row: rowNumber,
        field: 'email',
        message: `Invalid or missing email "${email}".`,
      });
      continue;
    }
    if (seenEmails.has(email)) {
      continue;
    }
    seenEmails.add(email);

    let firstName = pickCol(data, ['First Name', 'first_name', 'firstName']);
    let lastName = pickCol(data, ['Last Name', 'last_name', 'lastName']);
    if (!firstName && !lastName) {
      const fullName = pickCol(data, ['Name', 'name', 'Full Name', 'full_name']);
      if (fullName) {
        const parts = fullName.split(/\s+/);
        firstName = parts[0] || '';
        lastName = parts.slice(1).join(' ') || '';
      }
    }
    if (!firstName) {
      firstName = email.split('@')[0] || 'Customer';
    }
    if (!lastName) {
      lastName = '-';
    }

    const phone =
      pickCol(data, ['Phone', 'phone', 'Default Address Phone', 'phone_number']) || null;
    customers.push({ email, firstName, lastName, phone });
  }

  return { format, customers, errors, totalRows: rows.length };
}

/**
 * Execute (or preview) a CSV import against an attached StateSet Commerce instance.
 * Preview-first by default (`apply: false`).
 *
 * @param {any} commerce
 * @param {{
 *   entity: 'products' | 'customers',
 *   csv: string,
 *   format?: 'auto' | 'shopify' | 'generic',
 *   apply?: boolean,
 *   onConflict?: 'skip' | 'update',
 * }} params
 */
export async function importCsvIntoCommerce(commerce, params) {
  if (!commerce) {
    throw new Error('Commerce store is not attached.');
  }
  const entity = params.entity;
  if (entity !== 'products' && entity !== 'customers') {
    throw new Error('entity must be "products" or "customers".');
  }
  const onConflict = params.onConflict === 'update' ? 'update' : 'skip';
  const apply = Boolean(params.apply);
  const onProductMedia = typeof params.onProductMedia === 'function' ? params.onProductMedia : null;
  const onProductCategory =
    typeof params.onProductCategory === 'function' ? params.onProductCategory : null;
  const formatOpt =
    params.format === 'shopify' || params.format === 'generic' ? params.format : 'auto';

  if (entity === 'products') {
    const parsed = parseProductsCsv(params.csv, { format: formatOpt });
    let wouldCreate = 0;
    let wouldUpdate = 0;
    let wouldSkip = 0;
    let created = 0;
    let updated = 0;
    let skipped = 0;
    /** @type {string[]} */
    const createdIds = [];
    const errors = [...parsed.errors];
    const sample = [];

    for (const product of parsed.products) {
      // Check if any variant SKU already exists in the catalog
      let existingVariant = null;
      if (typeof commerce.products?.getVariantBySku === 'function') {
        for (const variant of product.variants) {
          existingVariant = await commerce.products.getVariantBySku(variant.sku).catch(() => null);
          if (existingVariant) break;
        }
      }

      if (sample.length < 10) {
        sample.push({
          name: product.name,
          status: product.status,
          variants: product.variants.map((v) => ({
            sku: v.sku,
            price: v.price,
            stock: v.stock,
          })),
          action: existingVariant ? (onConflict === 'update' ? 'update' : 'skip') : 'create',
        });
      }

      if (!apply) {
        if (existingVariant) {
          if (onConflict === 'update') wouldUpdate++;
          else wouldSkip++;
        } else {
          wouldCreate++;
        }
        continue;
      }

      if (existingVariant) {
        if (onConflict === 'skip') {
          skipped++;
          continue;
        }
        // onConflict === 'update': synchronize tracked inventory levels and product media for existing SKUs
        let syncedAny = false;
        for (const variant of product.variants) {
          if (onProductCategory && product.category) {
            try {
              onProductCategory(variant.sku, product.category);
              syncedAny = true;
            } catch {
              // Ignore invalid category metadata.
            }
          }
          if (onProductMedia && variant.imageUrl) {
            try {
              onProductMedia(variant.sku, {
                imageUrl: variant.imageUrl,
                altText: variant.imageAlt || variant.name,
              });
              syncedAny = true;
            } catch {
              // Ignore invalid media URLs during bulk CSV import.
            }
          }
          if (variant.stock === null) continue;
          try {
            const current = await commerce.inventory?.getStock?.(variant.sku).catch(() => null);
            if (!current) {
              await commerce.inventory?.createItem?.({
                sku: variant.sku,
                name: variant.name,
                initialQuantity: variant.stock,
              });
              syncedAny = true;
            } else {
              const currentOnHand = Number.parseInt(String(current.totalOnHand ?? '0'), 10);
              const delta = variant.stock - (Number.isFinite(currentOnHand) ? currentOnHand : 0);
              if (delta !== 0 && typeof commerce.inventory?.adjust === 'function') {
                await commerce.inventory.adjust(variant.sku, delta, 'CSV import stock sync');
              }
              syncedAny = true;
            }
          } catch (err) {
            errors.push({
              row: 0,
              field: variant.sku,
              message: err instanceof Error ? err.message : String(err),
            });
          }
        }
        if (syncedAny) updated++;
        else skipped++;
        continue;
      }

      try {
        let createdProd = await commerce.products.create({
          name: product.name,
          ...(product.description ? { description: product.description } : {}),
          variants: product.variants.map((v) => ({
            sku: v.sku,
            name: v.name,
            price: Number(v.price),
          })),
        });
        if (product.status === 'active' && typeof commerce.products.activate === 'function') {
          createdProd = await commerce.products.activate(createdProd.id);
        }
        for (const variant of product.variants) {
          if (variant.stock !== null && typeof commerce.inventory?.createItem === 'function') {
            const existingStock = await commerce.inventory
              .getStock?.(variant.sku)
              .catch(() => null);
            if (!existingStock) {
              await commerce.inventory
                .createItem({
                  sku: variant.sku,
                  name: variant.name,
                  initialQuantity: variant.stock,
                })
                .catch(() => undefined);
            }
          }
          if (onProductCategory && product.category) {
            try {
              onProductCategory(variant.sku, product.category);
            } catch {
              // Ignore invalid category metadata.
            }
          }
          if (onProductMedia && variant.imageUrl) {
            try {
              onProductMedia(variant.sku, {
                imageUrl: variant.imageUrl,
                altText: variant.imageAlt || variant.name,
              });
            } catch {
              // Ignore invalid media URLs during bulk CSV import.
            }
          }
        }
        created++;
        if (createdIds.length < 50 && createdProd?.id) {
          createdIds.push(createdProd.id);
        }
      } catch (err) {
        errors.push({
          row: 0,
          field: product.variants[0]?.sku || product.name,
          message: err instanceof Error ? err.message : String(err),
        });
      }
    }

    return {
      dryRun: !apply,
      applied: apply,
      entity,
      format: parsed.format,
      onConflict,
      summary: {
        totalRows: parsed.totalRows,
        parsed: parsed.products.length,
        ...(apply ? { created, updated, skipped } : { wouldCreate, wouldUpdate, wouldSkip }),
        errors: errors.length,
      },
      sample,
      ...(apply ? { createdIds } : {}),
      errors: errors.slice(0, 50),
    };
  }

  // Customers import
  const parsed = parseCustomersCsv(params.csv, { format: formatOpt });
  const existingList =
    typeof commerce.customers?.list === 'function'
      ? await commerce.customers.list().catch(() => [])
      : [];
  const existingEmails = new Set(
    (Array.isArray(existingList) ? existingList : [])
      .map((c) =>
        String(c?.email || '')
          .trim()
          .toLowerCase(),
      )
      .filter(Boolean),
  );

  let wouldCreate = 0;
  let wouldSkip = 0;
  let created = 0;
  let skipped = 0;
  /** @type {string[]} */
  const createdIds = [];
  const errors = [...parsed.errors];
  const sample = [];

  for (const cust of parsed.customers) {
    const exists = existingEmails.has(cust.email);
    if (sample.length < 10) {
      sample.push({
        email: cust.email,
        firstName: cust.firstName,
        lastName: cust.lastName,
        action: exists ? 'skip' : 'create',
      });
    }

    if (!apply) {
      if (exists) wouldSkip++;
      else wouldCreate++;
      continue;
    }

    if (exists) {
      skipped++;
      continue;
    }

    try {
      const createdCust = await commerce.customers.create({
        email: cust.email,
        firstName: cust.firstName,
        lastName: cust.lastName,
        ...(cust.phone ? { phone: cust.phone } : {}),
      });
      existingEmails.add(cust.email);
      created++;
      if (createdIds.length < 50 && createdCust?.id) {
        createdIds.push(createdCust.id);
      }
    } catch (err) {
      errors.push({
        row: 0,
        field: cust.email,
        message: err instanceof Error ? err.message : String(err),
      });
    }
  }

  return {
    dryRun: !apply,
    applied: apply,
    entity,
    format: parsed.format,
    onConflict,
    summary: {
      totalRows: parsed.totalRows,
      parsed: parsed.customers.length,
      ...(apply ? { created, updated: 0, skipped } : { wouldCreate, wouldUpdate: 0, wouldSkip }),
      errors: errors.length,
    },
    sample,
    ...(apply ? { createdIds } : {}),
    errors: errors.slice(0, 50),
  };
}
