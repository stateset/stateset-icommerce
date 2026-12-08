/**
 * Pairing URI builder and terminal QR code renderer for StateSet iCommerce Server.
 *
 * Generates `stateset-console://connect?server=<url>&code=<code>&name=<label>`
 * deep links for one-scan pairing from StateSet Console Mobile on iPhone/Android.
 */

import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);

/**
 * Build a `stateset-console://connect` pairing deep link.
 *
 * Only includes the short-lived one-time pairing code — never a long-lived
 * bearer token — so scanning or sharing the URI does not leak persistent secrets.
 */
export function buildPairingDeepLink({ serverUrl, code, serverName, serverId }) {
  const params = new URLSearchParams();
  params.set('server', String(serverUrl || '').replace(/\/+$/, ''));
  if (code) params.set('code', String(code));
  if (serverName) params.set('name', String(serverName));
  if (serverId) params.set('serverId', String(serverId));
  return `stateset-console://connect?${params.toString()}`;
}

/**
 * Render an ASCII/Unicode QR code string for terminal display.
 * Uses `qrcode-terminal` when installed; returns null if unavailable.
 */
export async function renderTerminalQr(text) {
  try {
    const qr = require('qrcode-terminal');
    if (qr && typeof qr.generate === 'function') {
      return await new Promise((resolve) => {
        qr.generate(text, { small: true }, (output) => {
          resolve(typeof output === 'string' ? output : null);
        });
      });
    }
  } catch {
    // qrcode-terminal is an optionalDependency; callers fall back to printing the URI.
  }
  return null;
}

/**
 * Render a standards-compliant, camera-scannable inline SVG QR code using
 * `qrcode-terminal`'s pure-JS QR matrix encoder (zero external network/CDN calls).
 *
 * Used by the `/pos` Live Customer QR Terminal (Pix, UPI, SEPA GiroCode,
 * PromptPay, PayNow) and 80mm/A4 ZATCA Phase 1 thermal receipts.
 *
 * @param {string} text
 * @param {{ size?: number, margin?: number, fg?: string, bg?: string, label?: string }} [opts]
 * @returns {string | null}
 */
export function renderQrSvg(
  text,
  { size = 220, margin = 2, fg = '#000000', bg = '#ffffff', label = 'QR Code' } = {},
) {
  const payload = String(text ?? '');
  if (!payload) return null;
  const safeFg = /^#[0-9a-fA-F]{3,6}$/.test(String(fg || '')) ? String(fg) : '#000000';
  const safeBg = /^#[0-9a-fA-F]{3,6}$/.test(String(bg || '')) ? String(bg) : '#ffffff';
  const safeSize = Math.max(64, Math.min(640, Number.parseInt(String(size), 10) || 220));
  const quiet = Math.max(0, Math.min(8, Number.parseInt(String(margin), 10) || 2));
  const safeLabel = String(label || 'QR Code')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');

  try {
    const QRCode = require('qrcode-terminal/vendor/QRCode');
    const QRErrorCorrectLevel = require('qrcode-terminal/vendor/QRCode/QRErrorCorrectLevel');
    const qr = new QRCode(-1, QRErrorCorrectLevel.M);
    qr.addData(payload);
    qr.make();
    const count = qr.getModuleCount();
    const dim = count + quiet * 2;
    const pathParts = [];
    for (let r = 0; r < count; r += 1) {
      for (let c = 0; c < count; c += 1) {
        if (qr.isDark(r, c)) {
          pathParts.push(`M${c + quiet},${r + quiet}h1v1h-1z`);
        }
      }
    }
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${safeSize}" height="${safeSize}" viewBox="0 0 ${dim} ${dim}" shape-rendering="crispEdges" role="img" aria-label="${safeLabel}"><rect width="${dim}" height="${dim}" fill="${safeBg}"/><path d="${pathParts.join('')}" fill="${safeFg}"/></svg>`;
  } catch {
    return null;
  }
}
