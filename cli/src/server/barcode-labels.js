/**
 * Zero-Dependency Scannable Barcode SVG (Code 128B & EAN-13),
 * Printable 50x30mm Thermal / A4 Price-Tag Label Sheets, and
 * 80mm Thermal POS Refund Credit Memo Receipts for StateSet iCommerce Server.
 */

import crypto from 'node:crypto';

function escapeHtml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

// ISO/IEC 15417 Code 128 bar/space module widths (codes 0..105 = 11 modules each; stop 106 = 13 modules)
const CODE128_PATTERNS = Object.freeze([
  '212222',
  '222122',
  '222221',
  '121223',
  '121322',
  '131222',
  '122213',
  '122312',
  '132212',
  '221213',
  '221312',
  '231212',
  '112232',
  '122132',
  '122231',
  '113222',
  '123122',
  '123221',
  '223211',
  '221132',
  '221231',
  '213212',
  '223112',
  '312131',
  '311222',
  '321122',
  '321221',
  '312212',
  '322112',
  '322211',
  '212123',
  '212321',
  '232121',
  '111323',
  '131123',
  '131321',
  '112313',
  '132113',
  '132311',
  '211313',
  '231113',
  '231311',
  '112133',
  '112331',
  '132131',
  '113123',
  '113321',
  '133121',
  '313121',
  '211331',
  '231131',
  '213113',
  '213311',
  '213131',
  '311123',
  '311321',
  '331121',
  '312113',
  '312311',
  '332111',
  '314111',
  '221411',
  '431111',
  '111224',
  '111422',
  '121124',
  '121421',
  '141122',
  '141221',
  '112214',
  '112412',
  '122114',
  '122411',
  '142112',
  '142211',
  '241211',
  '221114',
  '413111',
  '241112',
  '134111',
  '111242',
  '121142',
  '121241',
  '114212',
  '124112',
  '124211',
  '411212',
  '421112',
  '421211',
  '212141',
  '214121',
  '412121',
  '111143',
  '111341',
  '131141',
  '114113',
  '114311',
  '411113',
  '411311',
  '113141',
  '114131',
  '311141',
  '411131',
  '211412',
  '211214',
  '211232',
  '2331112',
]);

// ISO/IEC 15420 EAN-13 digit encodings (L = odd parity, G = even parity, R = right side)
const EAN_L = Object.freeze([
  '0001101',
  '0011001',
  '0010011',
  '0111101',
  '0100011',
  '0110001',
  '0101111',
  '0111011',
  '0110111',
  '0001011',
]);
const EAN_G = Object.freeze([
  '0100111',
  '0110011',
  '0011011',
  '0100001',
  '0011101',
  '0111001',
  '0000101',
  '0010001',
  '0001001',
  '0010111',
]);
const EAN_R = Object.freeze([
  '1110010',
  '1100110',
  '1101100',
  '1000010',
  '1011100',
  '1001110',
  '1010000',
  '1000100',
  '1001000',
  '1110100',
]);
const EAN_FIRST_PARITY = Object.freeze([
  'LLLLLL',
  'LLGLGG',
  'LLGGLG',
  'LLGGGL',
  'LGLLGG',
  'LGGLLG',
  'LGGGLL',
  'LGLGLG',
  'LGLGGL',
  'LGGLGL',
]);

/**
 * Encode printable ASCII text (char codes 32..126) into Code 128B modules.
 * Returns { text, codes, checksum, totalModules, bars: Array<{ x, w }> }.
 */
export function encodeCode128B(rawText) {
  const text = String(rawText ?? '');
  if (!text.trim()) {
    throw new Error('Barcode text must be non-empty.');
  }
  const codes = [104]; // Start Code B
  let weightedSum = 104;
  for (let i = 0; i < text.length; i++) {
    const cc = text.charCodeAt(i);
    if (cc < 32 || cc > 126) {
      throw new Error(
        `Code 128B supports printable ASCII (32..126); invalid character at index ${i}.`,
      );
    }
    const val = cc - 32;
    codes.push(val);
    weightedSum += val * (i + 1);
  }
  const checksum = weightedSum % 103;
  codes.push(checksum);
  codes.push(106); // Stop

  const quiet = 10;
  let cursor = quiet;
  const bars = [];
  for (const code of codes) {
    const pat = CODE128_PATTERNS[code];
    for (let j = 0; j < pat.length; j++) {
      const w = Number(pat[j]);
      if (j % 2 === 0) {
        bars.push({ x: cursor, w });
      }
      cursor += w;
    }
  }
  const totalModules = cursor + quiet;
  return { text, codes, checksum, totalModules, bars };
}

/**
 * Render a scannable vector SVG Code 128B barcode.
 */
export function renderCode128Svg(
  rawText,
  { height = 44, moduleWidth = 1.6, showText = true, label = null } = {},
) {
  const encoded = encodeCode128B(rawText);
  const mw = Math.max(1, Math.min(4, Number(moduleWidth) || 1.6));
  const barH = Math.max(20, Math.min(120, Number(height) || 44));
  const totalW = Math.round(encoded.totalModules * mw * 100) / 100;
  const textH = showText ? 14 : 0;
  const totalH = barH + textH + 4;
  const rects = encoded.bars
    .map(
      (b) =>
        `<rect x="${Math.round(b.x * mw * 100) / 100}" y="2" width="${Math.round(b.w * mw * 100) / 100}" height="${barH}" fill="#000"/>`,
    )
    .join('');
  const ariaLabel = escapeHtml(label || `Code 128 barcode ${encoded.text}`);
  const textEl = showText
    ? `<text x="${Math.round((totalW / 2) * 100) / 100}" y="${barH + 14}" text-anchor="middle" font-family="ui-monospace,SFMono-Regular,Menlo,Consolas,monospace" font-size="11" fill="#0f172a">${escapeHtml(encoded.text)}</text>`
    : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalW} ${totalH}" width="${totalW}" height="${totalH}" role="img" aria-label="${ariaLabel}"><rect width="${totalW}" height="${totalH}" fill="#fff"/>${rects}${textEl}</svg>`;
}

/**
 * Compute ISO/IEC 15420 EAN-13 Mod-10 check digit for a 12-digit numeric string.
 */
export function computeEan13CheckDigit(digits12) {
  const clean = String(digits12 ?? '').trim();
  if (!/^\d{12}$/.test(clean)) {
    throw new Error('EAN-13 check digit calculation requires exactly 12 numeric digits.');
  }
  let sum = 0;
  for (let i = 0; i < 12; i++) {
    const d = Number(clean[i]);
    sum += i % 2 === 0 ? d : d * 3;
  }
  return String((10 - (sum % 10)) % 10);
}

/**
 * Render a scannable vector SVG EAN-13 barcode (accepts 12 digits or valid 13-digit EAN).
 */
export function renderEan13Svg(rawCode, { height = 46, moduleWidth = 1.6, showText = true } = {}) {
  const clean = String(rawCode ?? '').trim();
  if (!/^\d{12,13}$/.test(clean)) {
    throw new Error('EAN-13 requires 12 or 13 numeric digits.');
  }
  const base12 = clean.slice(0, 12);
  const expectedCheck = computeEan13CheckDigit(base12);
  if (clean.length === 13 && clean[12] !== expectedCheck) {
    throw new Error(`Invalid EAN-13 check digit: expected ${expectedCheck}, got ${clean[12]}.`);
  }
  const ean13 = `${base12}${expectedCheck}`;
  const parity = EAN_FIRST_PARITY[Number(ean13[0])];
  let bits = '101'; // Left guard
  for (let i = 0; i < 6; i++) {
    const d = Number(ean13[i + 1]);
    bits += parity[i] === 'L' ? EAN_L[d] : EAN_G[d];
  }
  bits += '01010'; // Center guard
  for (let i = 7; i < 13; i++) {
    bits += EAN_R[Number(ean13[i])];
  }
  bits += '101'; // Right guard

  const quiet = 10;
  const mw = Math.max(1, Math.min(4, Number(moduleWidth) || 1.6));
  const barH = Math.max(20, Math.min(120, Number(height) || 46));
  const totalW = Math.round((bits.length + quiet * 2) * mw * 100) / 100;
  const textH = showText ? 14 : 0;
  const totalH = barH + textH + 4;

  let rects = '';
  let i = 0;
  while (i < bits.length) {
    if (bits[i] === '1') {
      const start = i;
      while (i < bits.length && bits[i] === '1') i++;
      const x = Math.round((quiet + start) * mw * 100) / 100;
      const w = Math.round((i - start) * mw * 100) / 100;
      rects += `<rect x="${x}" y="2" width="${w}" height="${barH}" fill="#000"/>`;
    } else {
      i++;
    }
  }
  const textEl = showText
    ? `<text x="${Math.round((totalW / 2) * 100) / 100}" y="${barH + 14}" text-anchor="middle" font-family="ui-monospace,SFMono-Regular,Menlo,Consolas,monospace" font-size="11" fill="#0f172a">${ean13}</text>`
    : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalW} ${totalH}" width="${totalW}" height="${totalH}" role="img" aria-label="EAN-13 barcode ${ean13}"><rect width="${totalW}" height="${totalH}" fill="#fff"/>${rects}${textEl}</svg>`;
}

/**
 * Render a CSP-nonce-hardened printable sheet of 50x30mm thermal sticker labels
 * or A4 3-column shelf/product barcode labels.
 */
export function renderBarcodeLabelSheetHtml({
  storeName = 'StateSet Store',
  currency = 'USD',
  pricesIncludeTax = false,
  items = [],
  layout = 'thermal',
  accentColor = '#10b981',
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const mode = layout === 'a4' ? 'a4' : 'thermal';
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#10b981';

  const cards = [];
  for (const item of Array.isArray(items) ? items : []) {
    const sku = String(item?.sku || '').trim();
    if (!sku) continue;
    const copies = Math.max(
      1,
      Math.min(100, Number.parseInt(String(item?.quantity || 1), 10) || 1),
    );
    const barcodeValue = String(item?.barcode || sku).trim();
    let svg;
    try {
      if (/^\d{13}$/.test(barcodeValue)) {
        svg = renderEan13Svg(barcodeValue, {
          height: mode === 'thermal' ? 32 : 38,
          moduleWidth: 1.35,
        });
      } else {
        svg = renderCode128Svg(barcodeValue, {
          height: mode === 'thermal' ? 32 : 38,
          moduleWidth: 1.3,
        });
      }
    } catch {
      svg = renderCode128Svg(sku.replace(/[^\x20-\x7e]/g, '-'), {
        height: mode === 'thermal' ? 32 : 38,
        moduleWidth: 1.3,
      });
    }
    const itemCur = String(item?.currency || currency || 'USD').toUpperCase();
    const taxTag = pricesIncludeTax ? ' incl. tax' : '';
    const cardHtml = `<article class="label-card">
      <div class="label-store">${escapeHtml(storeName)}</div>
      <div class="label-name">${escapeHtml(String(item?.name || sku).slice(0, 42))}</div>
      <div class="label-price">${escapeHtml(itemCur)} ${escapeHtml(String(item?.price ?? '0.00'))}<span class="tax-tag">${taxTag}</span></div>
      <div class="label-barcode">${svg}</div>
    </article>`;
    for (let c = 0; c < copies; c++) {
      cards.push(cardHtml);
    }
  }

  const layoutCss =
    mode === 'thermal'
      ? `
    @page{size:50mm 30mm;margin:1mm}
    .grid{display:flex;flex-direction:column;gap:8px;align-items:center}
    .label-card{width:48mm;min-height:28mm;padding:2mm;border:1px dashed #cbd5e1;border-radius:3px;page-break-after:always;break-after:page}
    .label-store{font-size:7px;color:#475569;text-transform:uppercase;letter-spacing:.04em}
    .label-name{font-size:9px;font-weight:700;line-height:1.15;margin:1px 0}
    .label-price{font-size:11px;font-weight:800;margin-bottom:2px}
    .tax-tag{font-size:7px;font-weight:500;color:#475569}
  `
      : `
    @page{size:A4;margin:8mm}
    .grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:6mm;max-width:194mm;margin:0 auto}
    .label-card{padding:4mm;border:1px solid #cbd5e1;border-radius:6px;break-inside:avoid}
    .label-store{font-size:9px;color:#475569;text-transform:uppercase;letter-spacing:.04em}
    .label-name{font-size:12px;font-weight:700;line-height:1.2;margin:2px 0}
    .label-price{font-size:15px;font-weight:800;margin-bottom:4px}
    .tax-tag{font-size:9px;font-weight:500;color:#475569}
  `;

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Barcode Labels — ${escapeHtml(storeName)}</title>
  <style nonce="${nonce}">
    *{box-sizing:border-box}
    body{margin:0;padding:14px;background:#f8fafc;color:#0f172a;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}
    .toolbar{max-width:194mm;margin:0 auto 14px;display:flex;justify-content:space-between;align-items:center;gap:10px;background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:10px 14px}
    button{background:${safeAccent};color:#fff;border:0;border-radius:8px;padding:8px 14px;font-weight:600;cursor:pointer}
    .label-card{background:#fff;text-align:center;display:flex;flex-direction:column;align-items:center;justify-content:center}
    .label-barcode svg{max-width:100%;height:auto;display:block}
    ${layoutCss}
    @media print{body{background:#fff;padding:0}.toolbar{display:none}.label-card{border:0}}
  </style>
</head>
<body data-layout="${mode}" data-label-count="${cards.length}">
  <div class="toolbar">
    <strong>${escapeHtml(storeName)} · ${cards.length} Barcode Label${cards.length === 1 ? '' : 's'} (${mode === 'thermal' ? '50×30mm Thermal' : 'A4 Sheet'})</strong>
    <button id="print-labels-btn" type="button">Print Labels</button>
  </div>
  <main class="grid">${cards.join('') || '<p>No SKUs selected for label printing.</p>'}</main>
  <script nonce="${nonce}">document.getElementById('print-labels-btn').addEventListener('click',function(){window.print();});</script>
</body>
</html>`;

  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "frame-ancestors 'none'",
    "base-uri 'none'",
  ].join('; ');

  return { html, csp, count: cards.length };
}

/**
 * Render a CSP-nonce-hardened 80mm thermal or A4 POS Refund Credit Memo Receipt.
 */
export function renderPosRefundReceiptHtml({
  storeName = 'StateSet POS',
  refund,
  layout = 'thermal',
  accentColor = '#10b981',
}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const mode = layout === 'a4' ? 'a4' : 'thermal';
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#10b981';
  const itemsHtml = (Array.isArray(refund.items) ? refund.items : [])
    .map(
      (it) =>
        `<tr><td>${escapeHtml(it.name || it.sku)}<div class="sku">${escapeHtml(it.sku)}</div></td><td class="num">${escapeHtml(it.quantity)}</td></tr>`,
    )
    .join('');

  const thermalCss =
    mode === 'thermal'
      ? `
    @page{size:80mm auto;margin:2mm}
    body{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;background:#f8fafc;padding:8px}
    .sheet{max-width:76mm;padding:10px;border-radius:4px;box-shadow:none}
    h1{font-size:15px}
    .muted,th,td,.line{font-size:11px}
    .digest{font-size:9px;padding:6px}
  `
      : '';

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Refund Credit Memo ${escapeHtml(refund.orderNumber)} — ${escapeHtml(storeName)}</title>
  <style nonce="${nonce}">
    body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#f8fafc;color:#0f172a;margin:0;padding:24px}
    .sheet{max-width:600px;margin:0 auto;background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:24px}
    .head{border-bottom:2px solid ${safeAccent};padding-bottom:10px;margin-bottom:12px}
    h1{margin:0;font-size:19px}
    .muted{color:#475569;font-size:13px}
    .line{display:flex;justify-content:space-between;gap:8px;padding:4px 0;font-size:13px}
    .line.bold{font-weight:700;font-size:15px;border-top:1px dashed #cbd5e1;padding-top:8px;margin-top:8px}
    table{width:100%;border-collapse:collapse;margin:10px 0}
    th,td{padding:4px 2px;border-bottom:1px dashed #e2e8f0;text-align:left;font-size:13px}
    .num{text-align:right}
    .sku{font-family:ui-monospace,monospace;font-size:10px;color:#64748b}
    .digest{margin-top:12px;padding:8px;background:#f1f5f9;border-radius:8px;font-family:ui-monospace,monospace;font-size:10px;word-break:break-all;color:#334155}
    .actions{margin-top:14px}
    button{background:${safeAccent};color:#fff;border:0;border-radius:8px;padding:8px 14px;font-weight:600;cursor:pointer}
    ${thermalCss}
    @media print{body{background:#fff;padding:0}.sheet{border:0}.actions{display:none}}
  </style>
</head>
<body data-layout="${mode}">
  <main class="sheet">
    <div class="head">
      <h1>${escapeHtml(storeName)} — REFUND CREDIT MEMO</h1>
      <div class="muted">Refund ID: ${escapeHtml(refund.id)} · Order: ${escapeHtml(refund.orderNumber)}</div>
      <div class="muted">Method: ${escapeHtml(String(refund.refundMethod || 'cash').toUpperCase())}${refund.shiftId ? ` · Shift: ${escapeHtml(refund.shiftId)}` : ''}</div>
      <div class="muted">Issued: ${escapeHtml(refund.createdAt)} · Cashier: ${escapeHtml(refund.cashier || 'operator')}</div>
    </div>
    ${itemsHtml ? `<table><thead><tr><th>Returned Item</th><th class="num">Qty</th></tr></thead><tbody>${itemsHtml}</tbody></table>` : ''}
    <div class="line"><span>Inventory Restocked</span><span>${refund.restocked ? 'Yes' : 'No'}</span></div>
    ${refund.reason ? `<div class="line"><span>Reason</span><span>${escapeHtml(refund.reason)}</span></div>` : ''}
    <div class="line bold"><span>Total Refunded</span><span>-${escapeHtml(refund.currency)} ${escapeHtml(refund.amount)}</span></div>
    <div class="digest">Refund SHA-256 Digest: ${escapeHtml(refund.refundDigest)}</div>
    <div class="actions"><button id="print-refund-btn" type="button">${mode === 'thermal' ? 'Print 80mm Refund Receipt' : 'Print / Save PDF'}</button></div>
  </main>
  <script nonce="${nonce}">document.getElementById('print-refund-btn').addEventListener('click',function(){window.print();});</script>
</body>
</html>`;

  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "frame-ancestors 'none'",
    "base-uri 'none'",
  ].join('; ');

  return { html, csp };
}
