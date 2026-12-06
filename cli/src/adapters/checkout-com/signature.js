/**
 * Checkout.com Webhook Signature Verification
 *
 * Implements Checkout.com's HMAC-SHA256 webhook verification scheme:
 * 1. Compute HMAC-SHA256 over the raw UTF-8 request body using the webhook signature key
 * 2. Hex-encode the digest (case-insensitive comparison via decoded bytes)
 * 3. Compare with timing-safe equality against the `Cko-Signature` header
 * 4. Optionally verify the `Authorization` header shared key when configured
 */

import crypto from 'crypto';

/**
 * Compute the expected hex-encoded HMAC-SHA256 signature for a Checkout.com webhook.
 *
 * @param {string|Buffer} rawBody
 * @param {string} secret - Checkout.com webhook signature key
 * @returns {string} Lowercase hex-encoded HMAC-SHA256
 */
export function computeCheckoutComSignature(rawBody, secret) {
  return crypto
    .createHmac('sha256', secret)
    .update(rawBody, typeof rawBody === 'string' ? 'utf-8' : undefined)
    .digest('hex');
}

/**
 * Verify a Checkout.com webhook signature (`Cko-Signature` header).
 *
 * @param {string|Buffer} rawBody
 * @param {string} signatureHeader - Value of the `Cko-Signature` header
 * @param {string} secret - Checkout.com webhook signature key
 * @param {Object} [options]
 * @param {string} [options.authorizationHeader] - Incoming `Authorization` header value
 * @param {string} [options.authorizationKey] - Expected Checkout.com webhook authorization key
 * @returns {{ valid: boolean, error?: string }}
 */
export function verifyCheckoutComSignature(rawBody, signatureHeader, secret, options = {}) {
  if (
    rawBody === null ||
    rawBody === undefined ||
    (typeof rawBody !== 'string' && !Buffer.isBuffer(rawBody)) ||
    rawBody.length === 0
  ) {
    return { valid: false, error: 'Missing or invalid request body' };
  }

  if (!secret || typeof secret !== 'string') {
    return { valid: false, error: 'Missing Checkout.com webhook secret' };
  }

  if (!signatureHeader || typeof signatureHeader !== 'string') {
    return { valid: false, error: 'Missing Cko-Signature header' };
  }

  const trimmedSig = signatureHeader.trim().toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(trimmedSig)) {
    return { valid: false, error: 'Malformed Cko-Signature header' };
  }

  if (options.authorizationKey) {
    const incomingAuth = String(options.authorizationHeader || '');
    const expectedAuth = String(options.authorizationKey);
    const incomingBuf = Buffer.from(incomingAuth, 'utf-8');
    const expectedBuf = Buffer.from(expectedAuth, 'utf-8');
    if (
      incomingBuf.length !== expectedBuf.length ||
      !crypto.timingSafeEqual(incomingBuf, expectedBuf)
    ) {
      return { valid: false, error: 'Authorization header mismatch' };
    }
  }

  const expectedHex = computeCheckoutComSignature(rawBody, secret);
  const actualBuf = Buffer.from(trimmedSig, 'hex');
  const expectedBuf = Buffer.from(expectedHex, 'hex');

  if (actualBuf.length !== expectedBuf.length || !crypto.timingSafeEqual(actualBuf, expectedBuf)) {
    return { valid: false, error: 'Signature mismatch' };
  }

  return { valid: true };
}
