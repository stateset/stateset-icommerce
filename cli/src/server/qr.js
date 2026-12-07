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
