/**
 * Zero-SaaS Global Local Payment Rails & Statutory Compliance Engine
 * for StateSet iCommerce Server.
 *
 * Implements standards-compliant, zero-intermediary payment payloads and
 * regional tax/e-invoicing artifacts in pure JavaScript (zero external deps):
 *
 * Local QR & Bank Payment Rails (0% SaaS fees):
 * - Brazil Pix (Banco Central EMVCo BR Code with CRC-16/CCITT-FALSE)
 * - India UPI (NPCI `upi://pay` URI/QR)
 * - Europe & DACH SEPA Instant / GiroCode (EPC069-12 QR)
 * - Thailand PromptPay (EMVCo CRC-16 QR)
 * - Singapore PayNow (EMVCo CRC-16 QR)
 * - Cash on Delivery (`cod`) & DACH/B2B Open Invoice (`net_invoice` / Kauf auf Rechnung)
 *
 * Statutory Compliance & E-Invoicing:
 * - Saudi Arabia ZATCA Phase 1 TLV Base64 QR code
 * - India GST CGST+SGST (intra-state) vs IGST (inter-state) exact BigInt split
 * - EU Cross-Border B2B Reverse Charge (0% VAT) eligibility
 * - EN 16931 / UBL 2.1 / XRechnung XML E-Invoice generator
 */

import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';

export const EU_MEMBER_STATES = Object.freeze(
  new Set([
    'AT',
    'BE',
    'BG',
    'HR',
    'CY',
    'CZ',
    'DK',
    'EE',
    'FI',
    'FR',
    'DE',
    'GR',
    'EL',
    'HU',
    'IE',
    'IT',
    'LV',
    'LT',
    'LU',
    'MT',
    'NL',
    'PL',
    'PT',
    'RO',
    'SK',
    'SI',
    'ES',
    'SE',
  ]),
);

export const ZERO_SAAS_PAYMENT_METHODS = Object.freeze([
  'invoice',
  'stripe_checkout',
  'cod',
  'net_invoice',
  'pix_qr',
  'upi_qr',
  'sepa_qr',
  'promptpay_qr',
  'paynow_qr',
]);

/**
 * Compute standard EMVCo CRC-16/CCITT-FALSE checksum (poly 0x1021, init 0xFFFF).
 * Returned as uppercase 4-char hex string.
 *
 * @param {string} input
 * @returns {string}
 */
export function crc16CcittFalse(input) {
  const bytes = Buffer.from(String(input || ''), 'utf8');
  let crc = 0xffff;
  for (const byte of bytes) {
    crc ^= byte << 8;
    for (let bit = 0; bit < 8; bit += 1) {
      if ((crc & 0x8000) !== 0) {
        crc = ((crc << 1) ^ 0x1021) & 0xffff;
      } else {
        crc = (crc << 1) & 0xffff;
      }
    }
  }
  return crc.toString(16).toUpperCase().padStart(4, '0');
}

function emvField(id, value) {
  const str = String(value ?? '');
  const len = Buffer.byteLength(str, 'utf8');
  return `${id}${String(len).padStart(2, '0')}${str}`;
}

function stripDiacriticsAscii(str, maxLen) {
  return String(str || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^A-Za-z0-9 .\-/]/g, '')
    .trim()
    .slice(0, maxLen);
}

/**
 * Build a standards-compliant Banco Central do Brasil Pix EMVCo BR Code payload.
 *
 * @param {{
 *   pixKey: string,
 *   merchantName: string,
 *   merchantCity?: string,
 *   amount?: string | null,
 *   txid?: string | null,
 * }} params
 */
export function buildPixBrCodePayload({
  pixKey,
  merchantName,
  merchantCity = 'SAO PAULO',
  amount = null,
  txid = '***',
}) {
  const cleanKey = String(pixKey || '').trim();
  if (!cleanKey) throw new Error('pixKey is required to generate a Pix BR Code.');
  const cleanName = stripDiacriticsAscii(merchantName || 'StateSet Store', 25) || 'StateSet Store';
  const cleanCity = stripDiacriticsAscii(merchantCity || 'SAO PAULO', 15) || 'SAO PAULO';
  const cleanTxid =
    String(txid || '***')
      .replace(/[^A-Za-z0-9*]/g, '')
      .slice(0, 25) || '***';

  const merchantAccount = emvField('00', 'br.gov.bcb.pix') + emvField('01', cleanKey.slice(0, 77));
  const parts = [
    emvField('00', '01'), // Payload Format Indicator
    emvField('26', merchantAccount),
    emvField('52', '0000'), // Merchant Category Code
    emvField('53', '986'), // BRL ISO-4217 numeric
  ];
  if (amount !== null && amount !== undefined && String(amount).trim() !== '') {
    const scaled = parseDecimalToScaled(String(amount), 'pixAmount');
    if (scaled > 0n) {
      parts.push(emvField('54', formatScaledDecimal(scaled, 2)));
    }
  }
  parts.push(emvField('58', 'BR'));
  parts.push(emvField('59', cleanName));
  parts.push(emvField('60', cleanCity));
  parts.push(emvField('62', emvField('05', cleanTxid)));

  const unsigned = `${parts.join('')}6304`;
  return `${unsigned}${crc16CcittFalse(unsigned)}`;
}

/**
 * Build a standards-compliant NPCI India UPI deep-link / QR payload (`upi://pay?...`).
 *
 * @param {{
 *   vpa: string,
 *   payeeName: string,
 *   amount?: string | null,
 *   currency?: string,
 *   transactionRef?: string | null,
 *   note?: string | null,
 * }} params
 */
export function buildUpiPaymentUri({
  vpa,
  payeeName,
  amount = null,
  currency = 'INR',
  transactionRef = null,
  note = null,
}) {
  const cleanVpa = String(vpa || '').trim();
  if (!cleanVpa || !cleanVpa.includes('@')) {
    throw new Error('A valid UPI VPA (e.g. merchant@upi) is required.');
  }
  const params = new URLSearchParams();
  params.set('pa', cleanVpa);
  params.set(
    'pn',
    String(payeeName || 'StateSet Store')
      .trim()
      .slice(0, 80),
  );
  if (amount !== null && amount !== undefined && String(amount).trim() !== '') {
    const scaled = parseDecimalToScaled(String(amount), 'upiAmount');
    if (scaled > 0n) {
      params.set('am', formatScaledDecimal(scaled, 2));
    }
  }
  params.set(
    'cu',
    String(currency || 'INR')
      .trim()
      .toUpperCase(),
  );
  if (transactionRef) {
    params.set('tr', String(transactionRef).trim().slice(0, 35));
  }
  if (note) {
    params.set('tn', String(note).trim().slice(0, 80));
  }
  return `upi://pay?${params.toString()}`;
}

/**
 * Build a European Payments Council EPC069-12 SEPA Credit Transfer QR payload
 * (GiroCode / SEPA QR used across Germany, Austria, Switzerland, Netherlands, France, EU).
 *
 * @param {{
 *   beneficiaryName: string,
 *   iban: string,
 *   bic?: string | null,
 *   amount?: string | null,
 *   currency?: string,
 *   reference?: string | null,
 * }} params
 */
export function buildSepaEpcQrPayload({
  beneficiaryName,
  iban,
  bic = '',
  amount = null,
  currency = 'EUR',
  reference = '',
}) {
  const cleanIban = String(iban || '')
    .replace(/\s+/g, '')
    .toUpperCase();
  if (!/^[A-Z]{2}\d{2}[A-Z0-9]{11,30}$/.test(cleanIban)) {
    throw new Error('A valid IBAN is required for SEPA EPC QR generation.');
  }
  const cleanName = String(beneficiaryName || 'StateSet Store')
    .trim()
    .slice(0, 70);
  const cleanBic = String(bic || '')
    .replace(/\s+/g, '')
    .toUpperCase()
    .slice(0, 11);
  const cur = String(currency || 'EUR')
    .trim()
    .toUpperCase();
  let amtLine = '';
  if (amount !== null && amount !== undefined && String(amount).trim() !== '') {
    const scaled = parseDecimalToScaled(String(amount), 'sepaAmount');
    if (scaled > 0n) {
      amtLine = `${cur}${formatScaledDecimal(scaled, 2)}`;
    }
  }
  const cleanRef = String(reference || '')
    .trim()
    .slice(0, 140);
  return ['BCD', '002', '1', 'SCT', cleanBic, cleanName, cleanIban, amtLine, '', '', cleanRef].join(
    '\n',
  );
}

/**
 * Build a Thailand PromptPay EMVCo QR payload (Bot/ITMX standard).
 *
 * @param {{ target: string, amount?: string | null }} params
 */
export function buildPromptPayQrPayload({ target, amount = null }) {
  const digits = String(target || '').replace(/[^0-9]/g, '');
  if (digits.length < 9 || digits.length > 15) {
    throw new Error('PromptPay target must be a Thai mobile number or 13-digit Tax/National ID.');
  }
  let subTag = '02'; // National / Tax ID (13 digits)
  let formattedTarget = digits;
  if (digits.length === 10 && digits.startsWith('0')) {
    subTag = '01'; // Mobile phone formatted as 0066 + 9 digits
    formattedTarget = `0066${digits.slice(1)}`;
  } else if (digits.length === 11 && digits.startsWith('66')) {
    subTag = '01';
    formattedTarget = `00${digits}`;
  }
  const merchantInfo = emvField('00', 'A000000677010111') + emvField(subTag, formattedTarget);
  const parts = [
    emvField('00', '01'),
    emvField('01', amount ? '12' : '11'),
    emvField('29', merchantInfo),
    emvField('53', '764'), // THB
    emvField('58', 'TH'),
  ];
  if (amount !== null && amount !== undefined && String(amount).trim() !== '') {
    const scaled = parseDecimalToScaled(String(amount), 'promptPayAmount');
    if (scaled > 0n) {
      parts.push(emvField('54', formatScaledDecimal(scaled, 2)));
    }
  }
  const unsigned = `${parts.join('')}6304`;
  return `${unsigned}${crc16CcittFalse(unsigned)}`;
}

/**
 * Build a Singapore PayNow EMVCo QR payload (ABS SGQR standard).
 *
 * @param {{ uen: string, merchantName: string, amount?: string | null, reference?: string | null }} params
 */
export function buildPayNowQrPayload({ uen, merchantName, amount = null, reference = null }) {
  const cleanUen = String(uen || '')
    .trim()
    .toUpperCase();
  if (!cleanUen || cleanUen.length < 5) {
    throw new Error('Singapore PayNow UEN is required.');
  }
  const cleanName = stripDiacriticsAscii(merchantName || 'StateSet Store', 25) || 'StateSet Store';
  const proxyInfo =
    emvField('00', 'SG.PAYNOW') +
    emvField('01', '2') + // 2 = Company UEN
    emvField('02', cleanUen.slice(0, 20)) +
    emvField('03', '0'); // Amount not editable
  const parts = [
    emvField('00', '01'),
    emvField('01', '12'),
    emvField('26', proxyInfo),
    emvField('52', '0000'),
    emvField('53', '702'), // SGD
  ];
  if (amount !== null && amount !== undefined && String(amount).trim() !== '') {
    const scaled = parseDecimalToScaled(String(amount), 'payNowAmount');
    if (scaled > 0n) {
      parts.push(emvField('54', formatScaledDecimal(scaled, 2)));
    }
  }
  parts.push(emvField('58', 'SG'));
  parts.push(emvField('59', cleanName));
  parts.push(emvField('60', 'Singapore'));
  if (reference) {
    parts.push(emvField('62', emvField('01', String(reference).trim().slice(0, 25))));
  }
  const unsigned = `${parts.join('')}6304`;
  return `${unsigned}${crc16CcittFalse(unsigned)}`;
}

/**
 * Compute a standards-compliant Saudi Arabia ZATCA Phase 1 TLV Base64 QR string.
 * Tags 1..5: Seller Name, VAT Registration Number, ISO Timestamp, Invoice Total (incl. VAT), VAT Total.
 *
 * @param {{
 *   sellerName: string,
 *   vatNumber: string,
 *   timestampIso: string,
 *   totalWithVat: string,
 *   vatTotal: string,
 * }} params
 * @returns {string}
 */
export function buildZatcaPhase1TlvBase64({
  sellerName,
  vatNumber,
  timestampIso,
  totalWithVat,
  vatTotal,
}) {
  const fields = [
    [1, String(sellerName || 'StateSet Store').trim()],
    [2, String(vatNumber || '').trim()],
    [3, String(timestampIso || new Date().toISOString()).trim()],
    [4, String(totalWithVat || '0.00').trim()],
    [5, String(vatTotal || '0.00').trim()],
  ];
  const chunks = [];
  for (const [tag, value] of fields) {
    const valBuf = Buffer.from(value, 'utf8');
    if (valBuf.length > 255) {
      throw new Error(`ZATCA TLV tag ${tag} exceeds 255 UTF-8 bytes.`);
    }
    chunks.push(Buffer.from([tag, valBuf.length]), valBuf);
  }
  return Buffer.concat(chunks).toString('base64');
}

/**
 * Pure-BigInt exact split of India GST into intra-state CGST + SGST or inter-state IGST.
 * Guarantees `cgst + sgst === totalTax` even on odd paise amounts.
 *
 * @param {{
 *   taxAmount: string,
 *   rateBps: number,
 *   sellerState?: string | null,
 *   buyerState?: string | null,
 *   currency?: string,
 * }} params
 */
export function computeIndiaGstBreakdown({
  taxAmount,
  rateBps = 1800,
  sellerState = null,
  buyerState = null,
  currency = 'INR',
}) {
  const decimals = currencyMinorDecimals(currency);
  const taxScaled = parseDecimalToScaled(String(taxAmount || '0'), 'indiaGstTax');
  const sState = String(sellerState || '')
    .trim()
    .toUpperCase();
  const bState = String(buyerState || '')
    .trim()
    .toUpperCase();
  const intraState = Boolean(sState && bState && sState === bState);

  if (!intraState) {
    return {
      mode: 'inter_state',
      igstRateBps: rateBps,
      igstAmount: formatScaledDecimal(taxScaled, decimals),
      cgstRateBps: 0,
      cgstAmount: formatScaledDecimal(0n, decimals),
      sgstRateBps: 0,
      sgstAmount: formatScaledDecimal(0n, decimals),
    };
  }

  // Convert to exact minor units first so odd paise sum identically to taxAmount
  const minor = BigInt(formatScaledDecimal(taxScaled, decimals).replace('.', ''));
  const cgstMinor = minor / 2n;
  const sgstMinor = minor - cgstMinor;
  const factor = 10n ** BigInt(4 - decimals);
  const halfBps = Math.floor(rateBps / 2);

  return {
    mode: 'intra_state',
    igstRateBps: 0,
    igstAmount: formatScaledDecimal(0n, decimals),
    cgstRateBps: halfBps,
    cgstAmount: formatScaledDecimal(cgstMinor * factor, decimals),
    sgstRateBps: rateBps - halfBps,
    sgstAmount: formatScaledDecimal(sgstMinor * factor, decimals),
  };
}

/**
 * Check if a cross-border EU B2B transaction qualifies for 0% VAT Reverse Charge.
 *
 * @param {{ sellerCountry?: string | null, buyerCountry?: string | null, buyerTaxId?: string | null }} params
 */
export function isEuReverseChargeEligible({ sellerCountry, buyerCountry, buyerTaxId }) {
  const seller = String(sellerCountry || '')
    .trim()
    .toUpperCase();
  const buyer = String(buyerCountry || '')
    .trim()
    .toUpperCase();
  const vat = String(buyerTaxId || '')
    .replace(/\s+/g, '')
    .toUpperCase();
  if (!seller || !buyer || !vat) return false;
  if (seller === buyer) return false;
  if (!EU_MEMBER_STATES.has(seller) || !EU_MEMBER_STATES.has(buyer)) return false;
  // EU VAT ID must start with a 2-letter EU country prefix (EL allowed for GR) + 4..12 alphanumerics
  const vatPrefix = vat.slice(0, 2);
  const expectedPrefix = buyer === 'GR' ? 'EL' : buyer;
  if (vatPrefix !== buyer && vatPrefix !== expectedPrefix) return false;
  return /^[A-Z]{2}[A-Z0-9]{4,12}$/.test(vat);
}

/**
 * Build a zero-SaaS checkout payment instruction payload for COD, Net Invoice (Kauf auf Rechnung),
 * or local bank QR standards (Pix, UPI, SEPA EPC, PromptPay, PayNow).
 */
export function buildZeroSaasPaymentInstruction({
  paymentMethod,
  amountDue,
  currency,
  orderRef,
  storeName,
  bankPaymentConfig = {},
  invoiceTermsDays = 14,
}) {
  const method = String(paymentMethod || 'invoice')
    .trim()
    .toLowerCase();
  const cfg = bankPaymentConfig && typeof bankPaymentConfig === 'object' ? bankPaymentConfig : {};

  if (method === 'cod') {
    return {
      provider: 'cod',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload: null,
      instructions: `Cash on Delivery: collect ${currency} ${amountDue} upon delivery for order ${orderRef}.`,
    };
  }

  if (method === 'net_invoice') {
    const days = Math.max(
      1,
      Math.min(180, Number.parseInt(String(invoiceTermsDays || 14), 10) || 14),
    );
    const dueDate = new Date(Date.now() + days * 24 * 60 * 60 * 1000).toISOString().slice(0, 10);
    const sepQr = cfg.sepaIban
      ? buildSepaEpcQrPayload({
          beneficiaryName: storeName,
          iban: cfg.sepaIban,
          bic: cfg.sepaBic || '',
          amount: amountDue,
          currency,
          reference: orderRef,
        })
      : null;
    return {
      provider: 'net_invoice',
      amountDue,
      currency,
      termsDays: days,
      dueDate,
      checkoutUrl: null,
      sessionId: null,
      qrPayload: sepQr,
      instructions: `Open Invoice (Kauf auf Rechnung): please remit ${currency} ${amountDue} by ${dueDate} referencing ${orderRef}.`,
    };
  }

  if (method === 'pix_qr') {
    if (!cfg.pixKey) {
      throw new Error('Pix QR payment requires storefront bankPaymentConfig.pixKey.');
    }
    const qrPayload = buildPixBrCodePayload({
      pixKey: cfg.pixKey,
      merchantName: storeName,
      merchantCity: cfg.merchantCity || 'SAO PAULO',
      amount: amountDue,
      txid: orderRef,
    });
    return {
      provider: 'pix_qr',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload,
      instructions: `Scan or copy this Pix EMVCo BR Code in your Brazilian banking app to pay ${currency} ${amountDue}.`,
    };
  }

  if (method === 'upi_qr') {
    if (!cfg.upiVpa) {
      throw new Error('UPI QR payment requires storefront bankPaymentConfig.upiVpa.');
    }
    const qrPayload = buildUpiPaymentUri({
      vpa: cfg.upiVpa,
      payeeName: storeName,
      amount: amountDue,
      currency,
      transactionRef: orderRef,
      note: `Order ${orderRef}`,
    });
    return {
      provider: 'upi_qr',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload,
      instructions: `Scan or open this UPI payment link in GPay, PhonePe, Paytm, or BHIM to pay ${currency} ${amountDue}.`,
    };
  }

  if (method === 'sepa_qr') {
    if (!cfg.sepaIban) {
      throw new Error('SEPA EPC QR payment requires storefront bankPaymentConfig.sepaIban.');
    }
    const qrPayload = buildSepaEpcQrPayload({
      beneficiaryName: storeName,
      iban: cfg.sepaIban,
      bic: cfg.sepaBic || '',
      amount: amountDue,
      currency,
      reference: orderRef,
    });
    return {
      provider: 'sepa_qr',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload,
      instructions: `Scan this SEPA EPC GiroCode in your European banking app (IBAN ${cfg.sepaIban}) with reference ${orderRef}.`,
    };
  }

  if (method === 'promptpay_qr') {
    if (!cfg.promptPayTarget) {
      throw new Error(
        'PromptPay QR payment requires storefront bankPaymentConfig.promptPayTarget.',
      );
    }
    const qrPayload = buildPromptPayQrPayload({
      target: cfg.promptPayTarget,
      amount: amountDue,
    });
    return {
      provider: 'promptpay_qr',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload,
      instructions: `Scan this Thai PromptPay QR code in your banking app to pay ${currency} ${amountDue}.`,
    };
  }

  if (method === 'paynow_qr') {
    if (!cfg.payNowUen) {
      throw new Error('PayNow QR payment requires storefront bankPaymentConfig.payNowUen.');
    }
    const qrPayload = buildPayNowQrPayload({
      uen: cfg.payNowUen,
      merchantName: storeName,
      amount: amountDue,
      reference: orderRef,
    });
    return {
      provider: 'paynow_qr',
      amountDue,
      currency,
      checkoutUrl: null,
      sessionId: null,
      qrPayload,
      instructions: `Scan this Singapore PayNow QR (UEN ${cfg.payNowUen}) with reference ${orderRef}.`,
    };
  }

  return {
    provider: 'invoice',
    amountDue,
    currency,
    checkoutUrl: null,
    sessionId: null,
    qrPayload: null,
  };
}

function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

/**
 * Render an EN 16931 / UBL 2.1 / XRechnung-compatible XML e-invoice document
 * for cross-border EU, DACH (Germany/Austria/Switzerland), and global B2B compliance.
 */
export function renderUbl21EInvoiceXml({
  storeName,
  sellerTaxId = null,
  sellerCountry = 'DE',
  order,
  customer = null,
  buyerTaxId = null,
  taxRateBps = 0,
  pricesIncludeTax = true,
  receiptDigest = null,
}) {
  const orderRef = String(order.orderNumber || order.id || 'INV-0');
  const issueDate = String(order.createdAt || new Date().toISOString()).slice(0, 10);
  const currency = String(order.currency || 'EUR')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(currency);
  const totalScaled = parseDecimalToScaled(
    String(order.totalAmountExact ?? order.totalAmount ?? '0'),
    'invoiceTotal',
  );
  const bps = Math.max(0, Math.min(5000, Number.parseInt(String(taxRateBps || 0), 10) || 0));
  const taxScaled =
    bps > 0
      ? pricesIncludeTax
        ? (totalScaled * BigInt(bps) + (10_000n + BigInt(bps)) / 2n) / (10_000n + BigInt(bps))
        : (totalScaled * BigInt(bps) + 5_000n) / 10_000n
      : 0n;
  const taxExclusiveScaled = pricesIncludeTax ? totalScaled - taxScaled : totalScaled;
  const taxInclusiveScaled = pricesIncludeTax ? totalScaled : totalScaled + taxScaled;
  const taxPctStr = (bps / 100).toFixed(2);
  const taxCatCode = bps > 0 ? 'S' : 'Z';
  const buyerName = customer
    ? `${customer.firstName || ''} ${customer.lastName || ''}`.trim() ||
      customer.email ||
      'Customer'
    : 'Customer';

  const items = Array.isArray(order.items) ? order.items : [];
  const linesXml = items
    .map((it, idx) => {
      const qty = Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1);
      const unitScaled = parseDecimalToScaled(
        String(it.unitPriceExact ?? it.unitPrice ?? '0'),
        'unitPrice',
      );
      const lineScaled = unitScaled * BigInt(qty);
      return `  <cac:InvoiceLine>
    <cbc:ID>${idx + 1}</cbc:ID>
    <cbc:InvoicedQuantity unitCode="C62">${qty}</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(lineScaled, decimals)}</cbc:LineExtensionAmount>
    <cac:Item>
      <cbc:Name>${escapeXml(it.name || it.sku || 'Item')}</cbc:Name>
      <cac:SellersItemIdentification><cbc:ID>${escapeXml(it.sku || '')}</cbc:ID></cac:SellersItemIdentification>
      <cac:ClassifiedTaxCategory>
        <cbc:ID>${taxCatCode}</cbc:ID>
        <cbc:Percent>${taxPctStr}</cbc:Percent>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:ClassifiedTaxCategory>
    </cac:Item>
    <cac:Price>
      <cbc:PriceAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(unitScaled, decimals)}</cbc:PriceAmount>
    </cac:Price>
  </cac:InvoiceLine>`;
    })
    .join('\n');

  return `<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
         xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
         xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID>
  <cbc:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</cbc:ProfileID>
  <cbc:ID>${escapeXml(orderRef)}</cbc:ID>
  <cbc:IssueDate>${escapeXml(issueDate)}</cbc:IssueDate>
  <cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>
  ${receiptDigest ? `<cbc:Note>StateSet Receipt Digest: ${escapeXml(receiptDigest)}</cbc:Note>` : ''}
  <cbc:DocumentCurrencyCode>${escapeXml(currency)}</cbc:DocumentCurrencyCode>
  <cac:AccountingSupplierParty>
    <cac:Party>
      <cac:PartyName><cbc:Name>${escapeXml(storeName || 'StateSet Store')}</cbc:Name></cac:PartyName>
      <cac:PostalAddress><cac:Country><cbc:IdentificationCode>${escapeXml(String(sellerCountry || 'DE').toUpperCase())}</cbc:IdentificationCode></cac:Country></cac:PostalAddress>
      ${sellerTaxId ? `<cac:PartyTaxScheme><cbc:CompanyID>${escapeXml(sellerTaxId)}</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>` : ''}
    </cac:Party>
  </cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty>
    <cac:Party>
      <cac:PartyName><cbc:Name>${escapeXml(buyerName)}</cbc:Name></cac:PartyName>
      ${buyerTaxId ? `<cac:PartyTaxScheme><cbc:CompanyID>${escapeXml(buyerTaxId)}</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>` : ''}
    </cac:Party>
  </cac:AccountingCustomerParty>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxScaled, decimals)}</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxExclusiveScaled, decimals)}</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxScaled, decimals)}</cbc:TaxAmount>
      <cac:TaxCategory>
        <cbc:ID>${taxCatCode}</cbc:ID>
        <cbc:Percent>${taxPctStr}</cbc:Percent>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxExclusiveScaled, decimals)}</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxExclusiveScaled, decimals)}</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxInclusiveScaled, decimals)}</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="${escapeXml(currency)}">${formatScaledDecimal(taxInclusiveScaled, decimals)}</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
${linesXml}
</Invoice>
`;
}
