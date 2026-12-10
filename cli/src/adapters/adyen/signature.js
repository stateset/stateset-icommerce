/**
 * Adyen Webhook HMAC-SHA256 Signature Verification
 *
 * Implements Adyen's official webhook notification HMAC specification:
 * 1. Extract the 8 canonical fields from `NotificationRequestItem`:
 *    pspReference, originalReference, merchantAccountCode, merchantReference,
 *    amount.value, amount.currency, eventCode, success
 * 2. Escape `\` as `\\` and `:` as `\:` in each field, then join with `:`
 * 3. Decode the merchant HMAC key from hex bytes
 * 4. Compute HMAC-SHA256 and encode as Base64
 * 5. Compare with timing-safe equality against `additionalData.hmacSignature`
 */

import crypto from 'crypto';

function escapeHmacPart(value) {
  if (value === null || value === undefined) return '';
  return String(value).replace(/\\/g, '\\\\').replace(/:/g, '\\:');
}

/**
 * Build Adyen's canonical colon-delimited signing string for a NotificationRequestItem.
 *
 * @param {Object} item - NotificationRequestItem (or wrapper `{ NotificationRequestItem }`)
 * @returns {string}
 */
export function buildAdyenSigningString(item) {
  const n = item?.NotificationRequestItem || item || {};
  const amountValue =
    n.amount && n.amount.value !== undefined && n.amount.value !== null
      ? String(n.amount.value)
      : '';
  const amountCurrency = n.amount?.currency || '';
  const success =
    typeof n.success === 'boolean'
      ? String(n.success)
      : n.success !== undefined && n.success !== null
        ? String(n.success)
        : '';

  const parts = [
    n.pspReference || '',
    n.originalReference || '',
    n.merchantAccountCode || '',
    n.merchantReference || '',
    amountValue,
    amountCurrency,
    n.eventCode || '',
    success,
  ];
  return parts.map(escapeHmacPart).join(':');
}

/**
 * Compute the expected Base64 HMAC-SHA256 signature for an Adyen NotificationRequestItem.
 *
 * @param {Object} item
 * @param {string} hmacKeyHex - Hex-encoded Adyen HMAC key
 * @returns {string} Base64 HMAC-SHA256 digest
 */
export function computeAdyenHmac(item, hmacKeyHex) {
  const trimmedKey = String(hmacKeyHex || '').trim();
  if (!trimmedKey || trimmedKey.length % 2 !== 0 || !/^[0-9a-fA-F]+$/.test(trimmedKey)) {
    throw new Error('Adyen HMAC key must be a valid non-empty hex string');
  }
  const keyBytes = Buffer.from(trimmedKey, 'hex');
  const signingString = buildAdyenSigningString(item);
  return crypto.createHmac('sha256', keyBytes).update(signingString, 'utf-8').digest('base64');
}

/**
 * Verify the HMAC signature on a single Adyen NotificationRequestItem.
 *
 * @param {Object} item - NotificationRequestItem (or wrapper)
 * @param {string} hmacKeyHex - Hex-encoded Adyen HMAC key
 * @returns {{ valid: boolean, error?: string }}
 */
export function verifyAdyenSignature(item, hmacKeyHex) {
  const n = item?.NotificationRequestItem || item;
  if (!n || typeof n !== 'object') {
    return { valid: false, error: 'Missing or invalid Adyen notification item' };
  }
  if (!hmacKeyHex || typeof hmacKeyHex !== 'string') {
    return { valid: false, error: 'Missing Adyen HMAC key' };
  }

  const received = n.additionalData?.hmacSignature;
  if (!received || typeof received !== 'string') {
    return { valid: false, error: 'Missing additionalData.hmacSignature in Adyen notification' };
  }

  let expected;
  try {
    expected = computeAdyenHmac(n, hmacKeyHex);
  } catch (err) {
    return { valid: false, error: err.message };
  }

  const expectedBuf = Buffer.from(expected, 'utf-8');
  const receivedBuf = Buffer.from(received.trim(), 'utf-8');
  if (expectedBuf.length !== receivedBuf.length) {
    return { valid: false, error: 'Adyen HMAC signature mismatch' };
  }
  if (!crypto.timingSafeEqual(expectedBuf, receivedBuf)) {
    return { valid: false, error: 'Adyen HMAC signature mismatch' };
  }
  return { valid: true };
}

/**
 * Verify all `notificationItems` inside a raw Adyen webhook JSON body (or a single item).
 * Every item in the batch must carry a valid HMAC signature (fail-closed).
 *
 * @param {string|Buffer|Object} rawBodyOrPayload
 * @param {string} hmacKeyHex
 * @returns {{ valid: boolean, error?: string, itemCount?: number }}
 */
export function verifyAdyenWebhookPayload(rawBodyOrPayload, hmacKeyHex) {
  if (!hmacKeyHex || typeof hmacKeyHex !== 'string') {
    return { valid: false, error: 'Missing Adyen HMAC key' };
  }

  let payload = rawBodyOrPayload;
  if (Buffer.isBuffer(payload)) {
    payload = payload.toString('utf-8');
  }
  if (typeof payload === 'string') {
    if (!payload.trim()) {
      return { valid: false, error: 'Empty Adyen webhook body' };
    }
    try {
      payload = JSON.parse(payload);
    } catch {
      return { valid: false, error: 'Invalid JSON in Adyen webhook body' };
    }
  }

  if (!payload || typeof payload !== 'object') {
    return { valid: false, error: 'Invalid Adyen webhook payload' };
  }

  if (Array.isArray(payload.notificationItems)) {
    if (payload.notificationItems.length === 0) {
      return { valid: false, error: 'Adyen webhook notificationItems is empty' };
    }
    for (let i = 0; i < payload.notificationItems.length; i += 1) {
      const check = verifyAdyenSignature(payload.notificationItems[i], hmacKeyHex);
      if (!check.valid) {
        return { valid: false, error: `Item ${i}: ${check.error}` };
      }
    }
    return { valid: true, itemCount: payload.notificationItems.length };
  }

  const single = verifyAdyenSignature(payload, hmacKeyHex);
  return single.valid ? { valid: true, itemCount: 1 } : single;
}
