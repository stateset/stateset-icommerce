/**
 * Sequencer REST Client (VES v1.0)
 *
 * Client for communicating with the stateset-sequencer service.
 * Supports VES v1.0 signed events and encrypted payloads.
 */

import { createHash } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import { verifyPayloadIntegrity } from './payload-integrity.js';
import { assertOutgoingScope } from './receive-scope.js';
import { validatePullRequest, validatePullPage } from './pull-page.js';
import { DEFAULT_REQUEST_TIMEOUT_MS } from './config.js';
import {
  canonicalizeJson,
  computeEventSigningHash,
  verifyEventSignature,
  verifyEventSignatureAgile,
  verifyEventSignatureHybrid,
  verifyEventSignatureStrict,
  computeLeafHash,
  computeNodeHash,
  hexToBuffer,
  DOMAIN,
} from './crypto.js';
import {
  KEY_WRAP_SCHEME_X25519_HKDF_SHA256,
  SIGNATURE_SCHEME_ED25519_ML_DSA_65,
  SIGNATURE_SCHEME_ED25519_ML_DSA_87,
  SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S,
  SIGNATURE_SCHEME_ML_DSA_65,
  SIGNATURE_SCHEME_ML_DSA_87,
  SIGNATURE_SCHEME_SLH_DSA_SHA2_128S,
  assertEventMatchesSecurityProfile,
  assertKeyRegistrationMatchesSecurityProfile,
  assertReceiptMatchesSecurityProfile,
  assertSecureTransportForProfile,
  isSecureSequencerProtocol,
  resolveSecurityProfile,
} from './pqc.js';

const AGILE_SCHEME_TO_ALGORITHM = {
  [SIGNATURE_SCHEME_ML_DSA_87]: 'mldsa87',
  [SIGNATURE_SCHEME_ED25519_ML_DSA_87]: 'ed25519+mldsa87',
  [SIGNATURE_SCHEME_SLH_DSA_SHA2_128S]: 'slh-dsa-sha2-128s',
  [SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S]: 'ed25519+slh-dsa-sha2-128s',
};

/**
 * @typedef {Object} EventEnvelope
 * @property {string} eventId - UUID
 * @property {string} [commandId] - Idempotency key
 * @property {string} tenantId - Tenant UUID
 * @property {string} storeId - Store UUID
 * @property {string} entityType - Entity type
 * @property {string} entityId - Entity ID
 * @property {string} eventType - Event type
 * @property {Object} payload - Event payload (plaintext)
 * @property {number} vesVersion - VES protocol version (1)
 * @property {number} payloadKind - 0=plaintext, 1=encrypted
 * @property {Object} [payloadEncrypted] - Encrypted payload (VES-ENC-1)
 * @property {string} payloadPlainHash - SHA-256 of plaintext (hex)
 * @property {string} payloadCipherHash - SHA-256 of ciphertext or zero hash (hex)
 * @property {number} agentKeyId - Key ID used for signing
 * @property {string} agentSignature - Ed25519 signature (hex)
 * @property {number} [agentSignatureScheme] - PQ or hybrid signature scheme identifier
 * @property {Object} [agentSignatureBundle] - PQ or hybrid signature bundle
 * @property {number} [baseVersion] - OCC version
 * @property {string} createdAt - ISO timestamp
 * @property {string} sourceAgent - Agent UUID
 */

/**
 * @typedef {Object} SequencedEvent
 * @property {EventEnvelope} envelope
 * @property {number} sequenceNumber
 * @property {string} sequencedAt
 * @property {string} [receiptHash] - Sequencer receipt hash
 */

/**
 * @typedef {Object} IngestReceipt
 * @property {string} batchId
 * @property {number} eventsAccepted
 * @property {number} eventsRejected
 * @property {number} [sequenceStart]
 * @property {number} [sequenceEnd]
 * @property {number} headSequence
 * @property {Array<{eventId: string, reason: string}>} rejections
 */

/**
 * @typedef {Object} SyncState
 * @property {string} tenantId
 * @property {string} storeId
 * @property {number} headSequence
 * @property {string} [stateRoot]
 * @property {string} [lastCommitmentId]
 */

/**
 * @typedef {Object} BatchCommitment
 * @property {string} batchId
 * @property {string} merkleRoot
 * @property {number} startSequence
 * @property {number} endSequence
 * @property {number} eventCount
 * @property {string} committedAt
 */

/**
 * @typedef {Object} InclusionProof
 * @property {string} merkleRoot
 * @property {number} leafIndex
 * @property {string[]} proofHashes
 * @property {number} leafCount
 */

/**
 * REST client for the sequencer (fallback when gRPC not available)
 */

/**
 * Build a key-directory failure carrying a machine-readable `code`.
 *
 * The code is what `PeerKeyDirectory` turns into a quarantine reason, so an
 * operator reading `sync doctor` is pointed at the actual cause. Without it
 * every failure here — an unset `sequencerPublicKey`, an unreachable
 * sequencer, a forged signature, a replayed stale directory — collapsed into
 * `key_unresolved`, which names the sequencer's key registry as the suspect
 * even when the real fault is a missing line in the local config.
 *
 * @param {string} message
 * @param {'sequencer_key_not_configured'|'directory_untrusted'} code
 * @returns {Error}
 */
function keyDirectoryError(message, code) {
  const error = new Error(message);
  error.code = code;
  return error;
}

const ALLOWED_SEQUENCER_PROTOCOLS = new Set(['grpc:', 'grpcs:', 'http:', 'https:']);

function parseSequencerUrl(url) {
  if (typeof url !== 'string' || !url.trim()) {
    throw new Error('Sequencer URL must be a non-empty string');
  }

  const parsed = new URL(url.trim());
  if (!ALLOWED_SEQUENCER_PROTOCOLS.has(parsed.protocol)) {
    throw new Error(`Unsupported sequencer protocol: ${parsed.protocol}`);
  }
  if (!parsed.hostname) {
    throw new Error('Sequencer URL must include a host');
  }
  return parsed;
}

function toSnakeCaseSignatureBundle(bundle) {
  if (!bundle) {
    return null;
  }

  const out = {
    ed25519_signature: bundle.ed25519Signature ?? bundle.ed25519_signature ?? null,
    ml_dsa_65_signature: bundle.mlDsa65Signature ?? bundle.ml_dsa_65_signature ?? null,
  };
  const pqSignature = bundle.pqSignature ?? bundle.pq_signature ?? null;
  if (pqSignature !== null) {
    out.pq_signature = pqSignature;
  }
  return out;
}

// The sequencer returns stored signature material as a JSON array of bytes.
// Everything downstream (profile checks, verification) reads hex strings.
function wireBytesToHex(value) {
  if (!Array.isArray(value)) {
    return value;
  }
  if (!value.every((byte) => Number.isInteger(byte) && byte >= 0 && byte <= 255)) {
    throw new Error('Sequencer returned malformed signature bytes');
  }
  return `0x${Buffer.from(value).toString('hex')}`;
}

const PQ_ONLY_SIGNATURE_SCHEMES = new Set([
  SIGNATURE_SCHEME_ML_DSA_65,
  SIGNATURE_SCHEME_ML_DSA_87,
  SIGNATURE_SCHEME_SLH_DSA_SHA2_128S,
]);

// A post-quantum-only event has no Ed25519 signature. The sequencer stores a
// fixed-width field, so it comes back as 64 zero bytes; read that as empty
// rather than as Ed25519 material. Any other value is left for the profile
// check to refuse.
function legacySignatureFromWire(signature, scheme) {
  if (
    PQ_ONLY_SIGNATURE_SCHEMES.has(Number(scheme)) &&
    typeof signature === 'string' &&
    /^(?:0x)?(?:00){64}$/.test(signature)
  ) {
    return '0x';
  }
  return signature;
}

function fromSnakeCaseSignatureBundle(bundle) {
  if (!bundle) {
    return null;
  }

  const out = {
    ed25519Signature: wireBytesToHex(bundle.ed25519_signature ?? bundle.ed25519Signature ?? null),
    mlDsa65Signature: wireBytesToHex(bundle.ml_dsa_65_signature ?? bundle.mlDsa65Signature ?? null),
  };
  const pqSignature = wireBytesToHex(bundle.pq_signature ?? bundle.pqSignature ?? null);
  if (pqSignature !== null) {
    out.pqSignature = pqSignature;
  }
  return out;
}

function toCamelCasePublicKeyBundle(bundle) {
  if (!bundle) {
    return null;
  }

  const out = {
    ed25519PublicKey: bundle.ed25519PublicKey ?? bundle.ed25519_public_key ?? null,
    mlDsa65PublicKey: bundle.mlDsa65PublicKey ?? bundle.ml_dsa_65_public_key ?? null,
    x25519PublicKey: bundle.x25519PublicKey ?? bundle.x25519_public_key ?? null,
    mlKem768PublicKey: bundle.mlKem768PublicKey ?? bundle.ml_kem_768_public_key ?? null,
  };
  const pqSigningPublicKey = bundle.pqSigningPublicKey ?? bundle.pq_signing_public_key ?? null;
  const pqEncryptionPublicKey =
    bundle.pqEncryptionPublicKey ?? bundle.pq_encryption_public_key ?? null;
  if (pqSigningPublicKey !== null) {
    out.pqSigningPublicKey = pqSigningPublicKey;
  }
  if (pqEncryptionPublicKey !== null) {
    out.pqEncryptionPublicKey = pqEncryptionPublicKey;
  }
  return out;
}

function normalizeVerificationPublicKeyBundle(publicKey) {
  if (
    !publicKey ||
    Buffer.isBuffer(publicKey) ||
    publicKey instanceof Uint8Array ||
    typeof publicKey === 'string'
  ) {
    return null;
  }

  const out = {
    ed25519PublicKey:
      publicKey.ed25519PublicKey ?? publicKey.ed25519_public_key ?? publicKey.publicKey ?? null,
    mlDsa65PublicKey: publicKey.mlDsa65PublicKey ?? publicKey.ml_dsa_65_public_key ?? null,
  };
  const pqSigningPublicKey =
    publicKey.pqSigningPublicKey ??
    publicKey.pq_signing_public_key ??
    publicKey.mlDsa87PublicKey ??
    publicKey.ml_dsa_87_public_key ??
    null;
  if (pqSigningPublicKey !== null) {
    out.pqSigningPublicKey = pqSigningPublicKey;
  }
  return out;
}

function toCamelCaseProofOfPossessionBundle(bundle) {
  if (!bundle) {
    return null;
  }

  const out = {
    ed25519Pop: bundle.ed25519Pop ?? bundle.ed25519_pop ?? null,
    mlDsa65Pop: bundle.mlDsa65Pop ?? bundle.ml_dsa_65_pop ?? null,
  };
  const pqPop = bundle.pqPop ?? bundle.pq_pop ?? null;
  if (pqPop !== null) {
    out.pqPop = pqPop;
  }
  return out;
}

function toSnakeCaseKeyWrapParams(params) {
  if (!params) {
    return null;
  }

  return {
    scheme: Number(params.scheme ?? params.wrapScheme ?? params.wrap_scheme ?? 0),
    kdf: params.kdf ?? null,
    aead: params.aead ?? null,
  };
}

function fromSnakeCaseKeyWrapParams(params) {
  if (!params) {
    return null;
  }

  return {
    scheme: Number(params.scheme ?? params.wrapScheme ?? params.wrap_scheme ?? 0),
    kdf: params.kdf ?? null,
    aead: params.aead ?? null,
  };
}

function toSnakeCaseRecipientWrap(wrap) {
  if (!wrap) {
    return null;
  }

  const wrappedKey =
    wrap.wrappedKey ?? wrap.wrapped_key ?? wrap.wrapped_key_b64u ?? wrap.ct_b64u ?? null;

  const out = {
    recipient_kid: Number(wrap.recipientKid ?? wrap.recipient_kid ?? 0),
    wrap_scheme: Number(wrap.wrapScheme ?? wrap.wrap_scheme ?? 0),
    x25519_enc_b64u: wrap.x25519Enc ?? wrap.x25519_enc ?? wrap.x25519_enc_b64u ?? null,
    ml_kem_ciphertext_b64u:
      wrap.mlKemCiphertext ??
      wrap.ml_kem_ciphertext ??
      wrap.ml_kem_ciphertext_b64u ??
      wrap.mlkem_ct_b64u ??
      null,
    wrap_nonce_b64u: wrap.wrapNonce ?? wrap.wrap_nonce ?? wrap.wrap_nonce_b64u ?? null,
    wrapped_key_b64u: wrappedKey,
  };
  const pqKemCiphertext =
    wrap.pqKemCiphertext ??
    wrap.pq_kem_ciphertext ??
    wrap.pq_kem_ciphertext_b64u ??
    wrap.pq_kem_ct_b64u ??
    null;
  if (pqKemCiphertext !== null) {
    out.pq_kem_ciphertext_b64u = pqKemCiphertext;
  }
  return out;
}

function fromSnakeCaseRecipientWrap(wrap) {
  if (!wrap) {
    return null;
  }

  const wrappedKey =
    wrap.wrapped_key_b64u ?? wrap.wrappedKey ?? wrap.wrapped_key ?? wrap.ct_b64u ?? null;

  const out = {
    recipientKid: Number(wrap.recipient_kid ?? wrap.recipientKid ?? 0),
    wrapScheme: Number(wrap.wrap_scheme ?? wrap.wrapScheme ?? 0),
    x25519Enc: wrap.x25519_enc_b64u ?? wrap.x25519Enc ?? wrap.x25519_enc ?? null,
    mlKemCiphertext:
      wrap.ml_kem_ciphertext_b64u ??
      wrap.mlKemCiphertext ??
      wrap.ml_kem_ciphertext ??
      wrap.mlkem_ct_b64u ??
      null,
    wrapNonce: wrap.wrap_nonce_b64u ?? wrap.wrapNonce ?? wrap.wrap_nonce ?? null,
    wrappedKey,
  };
  const pqKemCiphertext =
    wrap.pq_kem_ciphertext_b64u ??
    wrap.pqKemCiphertext ??
    wrap.pq_kem_ciphertext ??
    wrap.pq_kem_ct_b64u ??
    null;
  if (pqKemCiphertext !== null) {
    out.pqKemCiphertext = pqKemCiphertext;
  }
  return out;
}

function toSnakeCaseRecipientWraps(recipientWraps) {
  if (!Array.isArray(recipientWraps)) {
    return null;
  }

  return recipientWraps.map((wrap) => toSnakeCaseRecipientWrap(wrap)).filter(Boolean);
}

function fromSnakeCaseRecipientWraps(recipientWraps) {
  if (!Array.isArray(recipientWraps)) {
    return null;
  }

  return recipientWraps.map((wrap) => fromSnakeCaseRecipientWrap(wrap)).filter(Boolean);
}

function deriveKeyWrapParams(payloadEncrypted) {
  if (!Array.isArray(payloadEncrypted?.recipients) || payloadEncrypted.recipients.length === 0) {
    return null;
  }

  return {
    scheme: KEY_WRAP_SCHEME_X25519_HKDF_SHA256,
    kdf: payloadEncrypted.hpke?.kdf ?? 'HKDF-SHA256',
    aead: payloadEncrypted.hpke?.aead ?? payloadEncrypted.aead ?? 'AES-256-GCM',
  };
}

function deriveRecipientWrapsFromLegacyRecipients(payloadEncrypted) {
  if (!Array.isArray(payloadEncrypted?.recipients)) {
    return null;
  }

  return payloadEncrypted.recipients.map((recipient) => ({
    recipient_kid: Number(recipient.recipient_kid ?? recipient.recipientKid ?? 0),
    wrap_scheme: KEY_WRAP_SCHEME_X25519_HKDF_SHA256,
    x25519_enc_b64u: recipient.enc_b64u ?? recipient.encB64u ?? null,
    ml_kem_ciphertext_b64u: null,
    wrap_nonce_b64u: null,
    wrapped_key_b64u:
      recipient.wrapped_key_b64u ?? recipient.wrappedKeyB64u ?? recipient.ct_b64u ?? null,
  }));
}

function normalizePayloadEncryptedForWire(payloadEncrypted) {
  if (!payloadEncrypted) {
    return null;
  }

  const normalized = { ...payloadEncrypted };
  const keyWrapParams =
    toSnakeCaseKeyWrapParams(payloadEncrypted.keyWrapParams ?? payloadEncrypted.key_wrap_params) ??
    deriveKeyWrapParams(payloadEncrypted);
  const recipientWraps =
    toSnakeCaseRecipientWraps(
      payloadEncrypted.recipientWraps ?? payloadEncrypted.recipient_wraps,
    ) ?? deriveRecipientWrapsFromLegacyRecipients(payloadEncrypted);

  if (keyWrapParams) {
    normalized.key_wrap_params = keyWrapParams;
  }
  if (recipientWraps) {
    normalized.recipient_wraps = recipientWraps;
  }

  return normalized;
}

function normalizePayloadEncryptedFromWire(payloadEncrypted) {
  if (!payloadEncrypted) {
    return null;
  }

  const normalized = { ...payloadEncrypted };
  if (payloadEncrypted.key_wrap_params) {
    normalized.keyWrapParams = fromSnakeCaseKeyWrapParams(payloadEncrypted.key_wrap_params);
  }
  if (payloadEncrypted.recipient_wraps) {
    normalized.recipientWraps = fromSnakeCaseRecipientWraps(payloadEncrypted.recipient_wraps);
  }
  return normalized;
}

export class SequencerClient {
  /**
   * @param {import('./config.js').SyncConfig} config
   */
  constructor(config) {
    this.config = config;
    this._connected = false;
    this._lifecycle = new AbortController();
    this.requestTimeoutMs =
      config.requestTimeoutMs ?? config.sync?.requestTimeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;
    if (
      !Number.isInteger(this.requestTimeoutMs) ||
      this.requestTimeoutMs < 1 ||
      this.requestTimeoutMs > 2147483647
    ) {
      throw new Error('requestTimeoutMs must be an integer between 1 and 2147483647');
    }
    this.securityProfile = resolveSecurityProfile(
      config.securityProfile ?? config.sync?.securityProfile,
    );

    // Parse URL to determine REST endpoint
    const url = parseSequencerUrl(config.sequencerUrl);
    assertSecureTransportForProfile(
      this.securityProfile,
      isSecureSequencerProtocol(url.protocol),
      `Sequencer URL ${config.sequencerUrl}`,
      config.allowInsecureTransport === true || config.sequencer?.insecure === true,
    );
    if (url.protocol === 'grpc:' || url.protocol === 'grpcs:') {
      // Convert gRPC URL to REST
      const restProtocol = url.protocol === 'grpcs:' ? 'https:' : 'http:';
      this.baseUrl = `${restProtocol}//${url.host}`;
    } else {
      this.baseUrl = config.sequencerUrl.replace(/\/$/, '');
    }
  }

  /**
   * Get authentication headers
   * @returns {Object}
   */
  _getHeaders() {
    const headers = {
      'Content-Type': 'application/json',
    };

    const creds = this.config.getCredentials();
    if (creds.apiKey) {
      // API keys with ss_ prefix go in x-api-key header;
      // otherwise fall back to Authorization Bearer
      if (creds.apiKey.startsWith('ss_')) {
        headers['x-api-key'] = creds.apiKey;
      } else {
        headers['Authorization'] = `Bearer ${creds.apiKey}`;
      }
    } else if (creds.jwt) {
      headers['Authorization'] = `Bearer ${creds.jwt}`;
    }

    return headers;
  }

  /**
   * Make an HTTP request
   * @param {string} method
   * @param {string} path
   * @param {Object} [body]
   * @returns {Promise<Object>}
   */
  async _request(method, path, body) {
    const lifecycle = this._lifecycle.signal;
    lifecycle.throwIfAborted();
    const url = `${this.baseUrl}${path}`;
    const options = {
      method,
      headers: this._getHeaders(),
    };

    if (body) {
      options.body = JSON.stringify(body);
    }

    const controller = new AbortController();
    const cancel = () => controller.abort(lifecycle.reason);
    lifecycle.addEventListener('abort', cancel, { once: true });
    options.signal = controller.signal;
    const timeout = setTimeout(() => {
      const error = new Error(`Sequencer request timed out after ${this.requestTimeoutMs}ms`);
      error.code = 'SEQUENCER_TIMEOUT';
      controller.abort(error);
    }, this.requestTimeoutMs);
    try {
      const response = await fetch(url, options);
      if (!response.ok) {
        const text = await response.text();
        throw new Error(`Sequencer request failed: ${response.status} ${text}`);
      }
      // Await consumption here so the deadline covers a stalled response body.
      return await response.json();
    } catch (error) {
      if (controller.signal.aborted) throw controller.signal.reason;
      throw error;
    } finally {
      clearTimeout(timeout);
      lifecycle.removeEventListener('abort', cancel);
    }
  }

  /**
   * Connect to the sequencer (verify connectivity)
   * @returns {Promise<void>}
   */
  async connect() {
    if (this._lifecycle.signal.aborted) this._lifecycle = new AbortController();
    const lifecycle = this._lifecycle;
    try {
      await this._request('GET', '/health');
      lifecycle.signal.throwIfAborted();
      this._connected = true;
    } catch (error) {
      if (this._lifecycle === lifecycle) this._connected = false;
      const failure = new Error(`Failed to connect to sequencer: ${error.message}`, {
        cause: error,
      });
      if (error.code) failure.code = error.code;
      throw failure;
    }
  }

  /**
   * Disconnect from the sequencer
   * @returns {Promise<void>}
   */
  async disconnect() {
    this._connected = false;
    const error = new Error('Sequencer client disconnected');
    error.code = 'SEQUENCER_DISCONNECTED';
    this._lifecycle.abort(error);
  }

  /**
   * Check if connected
   * @returns {boolean}
   */
  isConnected() {
    return this._connected;
  }

  /**
   * Push a batch of VES v1.0 events to the sequencer
   * @param {Object} batch
   * @param {string} batch.agentId
   * @param {Array<EventEnvelope>} batch.events
   * @returns {Promise<IngestReceipt>}
   */
  async push(batch) {
    assertOutgoingScope(batch.events, this.config);
    for (const event of batch.events) {
      assertEventMatchesSecurityProfile(event, this.securityProfile);
    }

    // Build VES v1.0 request
    // Top-level uses camelCase (VesIngestRequest), event envelope uses snake_case (VesEventEnvelope)
    const payload = {
      agentId: batch.agentId,
      events: batch.events.map((e) => ({
        // Core event fields (snake_case for VesEventEnvelope)
        event_id: e.eventId,
        command_id: e.commandId || null,
        tenant_id: e.tenantId,
        store_id: e.storeId,
        entity_type: e.entityType,
        entity_id: e.entityId,
        event_type: e.eventType,
        // VES v1.0 payload fields
        ves_version: e.vesVersion || 1,
        payload: e.payloadKind === 0 ? e.payload : null,
        payload_kind: e.payloadKind || 0,
        payload_encrypted: normalizePayloadEncryptedForWire(e.payloadEncrypted),
        payload_plain_hash: e.payloadPlainHash,
        payload_cipher_hash: e.payloadCipherHash,
        // VES v1.0 signature fields
        agent_key_id: e.agentKeyId,
        agent_signature: e.agentSignature,
        agent_signature_scheme: e.agentSignatureScheme || 0,
        agent_signature_bundle: toSnakeCaseSignatureBundle(e.agentSignatureBundle),
        source_agent_id: e.sourceAgent,
        // Metadata
        base_version: e.baseVersion || null,
        created_at: e.createdAt,
      })),
    };

    // Use VES v1.0 endpoint with signature verification
    const response = await this._request('POST', '/api/v1/ves/events/ingest', payload);

    return {
      batchId: response.batchId,
      eventsAccepted: response.eventsAccepted,
      eventsRejected: response.eventsRejected || 0,
      sequenceStart: response.sequenceStart,
      sequenceEnd: response.sequenceEnd,
      headSequence: response.headSequence,
      rejections: response.rejections || [],
      receipts: response.receipts || [],
    };
  }

  /**
   * Push with automatic retry
   * @param {Object} batch
   * @param {number} [maxRetries]
   * @returns {Promise<IngestReceipt>}
   */
  async pushWithRetry(batch, maxRetries) {
    // Capture this connection generation: reconnect must not revive old work.
    const lifecycle = this._lifecycle.signal;
    lifecycle.throwIfAborted();
    // Configuration mistakes cannot be repaired by network retries.
    assertOutgoingScope(batch.events, this.config);
    const { retryPolicy } = this.config;
    const max = maxRetries ?? retryPolicy.maxRetries;
    if (!Number.isSafeInteger(max) || max < 0) {
      throw new Error('maxRetries must be a safe nonnegative integer');
    }
    for (const key of ['baseDelay', 'maxDelay']) {
      if (
        !Number.isInteger(retryPolicy[key]) ||
        retryPolicy[key] < 0 ||
        retryPolicy[key] > 2147483647
      ) {
        throw new Error(`${key} must be an integer between 0 and 2147483647`);
      }
    }
    let lastError;

    for (let attempt = 0; attempt <= max; attempt++) {
      lifecycle.throwIfAborted();
      try {
        return await this.push(batch);
      } catch (error) {
        lifecycle.throwIfAborted();
        lastError = error;

        if (attempt < max) {
          const backoff = Math.min(
            retryPolicy.baseDelay * Math.pow(2, Math.min(attempt, 31)),
            retryPolicy.maxDelay,
          );
          try {
            await delay(backoff, undefined, { signal: lifecycle });
          } catch (error) {
            lifecycle.throwIfAborted();
            throw error;
          }
        }
      }
    }

    throw lastError;
  }

  /**
   * Pull VES v1.0 events from the sequencer
   * @param {number} fromSequence - Start sequence number
   * @param {number} [limit=100] - Max events to pull
   * @returns {Promise<{events: SequencedEvent[], nextSequence: number, hasMore: boolean, headSequence: number}>}
   */
  async pull(fromSequence, limit = 100) {
    validatePullRequest(fromSequence, limit);
    const params = new URLSearchParams({
      tenant_id: this.config.tenantId,
      store_id: this.config.storeId,
      from: fromSequence.toString(),
      limit: limit.toString(),
    });

    // Events pushed through /api/v1/ves/events/ingest are read back from the
    // VES log. /api/v1/events is the sequencer's separate legacy log and never
    // contains them.
    const response = await this._request('GET', `/api/v1/ves/events?${params}`);

    const events = (response.events || []).map((e) => ({
      envelope: {
        // Core event fields
        eventId: e.envelope.event_id,
        commandId: e.envelope.command_id,
        tenantId: e.envelope.tenant_id,
        storeId: e.envelope.store_id,
        entityType: e.envelope.entity_type,
        entityId: e.envelope.entity_id,
        eventType: e.envelope.event_type,
        // VES v1.0 payload fields
        payload: e.envelope.payload,
        vesVersion: e.envelope.ves_version || 1,
        payloadKind: e.envelope.payload_kind || 0,
        payloadEncrypted: normalizePayloadEncryptedFromWire(e.envelope.payload_encrypted),
        // Backwards compat: use payload_hash if payload_plain_hash not present
        payloadPlainHash: e.envelope.payload_plain_hash || e.envelope.payload_hash,
        payloadCipherHash:
          e.envelope.payload_cipher_hash ||
          '0000000000000000000000000000000000000000000000000000000000000000',
        // VES v1.0 signature fields (may be null for legacy events)
        agentKeyId: e.envelope.agent_key_id || 0,
        agentSignature: legacySignatureFromWire(
          e.envelope.agent_signature ||
            '0000000000000000000000000000000000000000000000000000000000000000',
          e.envelope.agent_signature_scheme,
        ),
        agentSignatureScheme: e.envelope.agent_signature_scheme || 0,
        agentSignatureBundle: fromSnakeCaseSignatureBundle(e.envelope.agent_signature_bundle),
        // Metadata
        baseVersion: e.envelope.base_version,
        createdAt: e.envelope.created_at,
        sourceAgent: e.envelope.source_agent ?? e.envelope.source_agent_id,
      },
      sequenceNumber: e.envelope.sequence_number,
      sequencedAt: e.sequenced_at ?? e.envelope.sequenced_at,
      receiptHash: e.receipt_hash,
      receiptSignatureScheme: e.receipt_signature_scheme || 0,
      receiptSignatureBundle: fromSnakeCaseSignatureBundle(e.receipt_signature_bundle),
    }));

    const maxSeq =
      events.length > 0 ? Math.max(...events.map((e) => e.sequenceNumber)) : fromSequence;

    const page = {
      events,
      nextSequence: events.length ? maxSeq + 1 : fromSequence,
      hasMore: response.has_more ?? events.length === limit,
      headSequence:
        response.head_sequence ?? (events.length ? maxSeq : Math.max(0, fromSequence - 1)),
    };
    if (Array.isArray(response.pq_finality_checkpoints)) {
      page.pqFinalityCheckpoints = response.pq_finality_checkpoints;
    } else if (response.pq_finality_checkpoint) {
      page.pqFinalityCheckpoints = [response.pq_finality_checkpoint];
    }
    validatePullPage(page, fromSequence, limit);
    return page;
  }

  /**
   * Pull events as async iterator
   * @param {number} fromSequence
   * @returns {AsyncIterable<SequencedEvent>}
   */
  async *pullStream(fromSequence) {
    const lifecycle = this._lifecycle.signal;
    let cursor = fromSequence;
    let hasMore = true;

    while (hasMore) {
      lifecycle.throwIfAborted();
      const result = await this.pull(cursor, 100);

      for (const event of result.events) {
        lifecycle.throwIfAborted();
        yield event;
      }

      cursor = result.nextSequence;
      hasMore = result.hasMore;
    }
  }

  /**
   * Get the current head sequence
   * @returns {Promise<SyncState>}
   */
  async getHead() {
    const params = new URLSearchParams({
      tenant_id: this.config.tenantId,
      store_id: this.config.storeId,
    });

    const response = await this._request('GET', `/api/v1/head?${params}`);
    if (!Number.isSafeInteger(response?.head_sequence) || response.head_sequence < 0) {
      throw new Error('Invalid remote head: expected a safe nonnegative sequence number');
    }

    return {
      tenantId: this.config.tenantId,
      storeId: this.config.storeId,
      headSequence: response.head_sequence,
      stateRoot: response.state_root,
      lastCommitmentId: response.latest_commitment?.batch_id,
      pqFinalityCheckpoint: response.pq_finality_checkpoint || null,
    };
  }

  /**
   * Fetch dual-family post-quantum hard-finality checkpoints (`VES_PQ_FINALITY_SHA384_V1`)
   * published by the sequencer after `fromEpoch`.
   *
   * Returns an empty array if the remote sequencer does not expose the endpoint (404/405/501).
   *
   * @param {{ fromEpoch?: number, limit?: number }} [options]
   * @returns {Promise<Array<Object>>}
   */
  async getPqFinalityCheckpoints(options = {}) {
    const fromEpoch =
      Number.isInteger(options.fromEpoch) && options.fromEpoch >= 0 ? options.fromEpoch : 0;
    const limit = Number.isInteger(options.limit) && options.limit > 0 ? options.limit : 100;
    const params = new URLSearchParams({
      tenant_id: this.config.tenantId,
      store_id: this.config.storeId,
      after_epoch: fromEpoch.toString(),
      limit: limit.toString(),
    });
    try {
      const response = await this._request('GET', `/api/v1/ves/pq-finality/checkpoints?${params}`);
      if (Array.isArray(response)) return response;
      if (Array.isArray(response?.checkpoints)) return response.checkpoints;
      return [];
    } catch (error) {
      const msg = String(error?.message || '');
      if (msg.includes('404') || msg.includes('405') || msg.includes('501')) {
        return [];
      }
      throw error;
    }
  }

  /**
   * Get a batch commitment
   * @param {string} batchId
   * @returns {Promise<BatchCommitment|null>}
   */
  async getCommitment(batchId) {
    try {
      const response = await this._request('GET', `/api/v1/commitments/${batchId}`);

      return {
        batchId: response.batch_id,
        merkleRoot: response.merkle_root,
        startSequence: response.start_sequence,
        endSequence: response.end_sequence,
        eventCount: response.event_count,
        committedAt: response.committed_at,
      };
    } catch (error) {
      if (error.message.includes('404')) {
        return null;
      }
      throw error;
    }
  }

  /**
   * Get entity event history (VES v1.0)
   * @param {string} entityType
   * @param {string} entityId
   * @returns {Promise<SequencedEvent[]>}
   */
  async getEntityHistory(entityType, entityId) {
    const params = new URLSearchParams({
      tenant_id: this.config.tenantId,
      store_id: this.config.storeId,
    });

    const response = await this._request(
      'GET',
      `/api/v1/entities/${entityType}/${entityId}?${params}`,
    );

    return (response.events || []).map((e) => ({
      envelope: {
        // Core event fields
        eventId: e.event_id,
        commandId: e.command_id,
        tenantId: e.tenant_id,
        storeId: e.store_id,
        entityType: e.entity_type,
        entityId: e.entity_id,
        eventType: e.event_type,
        // VES v1.0 payload fields
        payload: e.payload,
        vesVersion: e.ves_version || 1,
        payloadKind: e.payload_kind || 0,
        payloadEncrypted: normalizePayloadEncryptedFromWire(e.payload_encrypted),
        payloadPlainHash: e.payload_plain_hash,
        payloadCipherHash: e.payload_cipher_hash,
        // VES v1.0 signature fields
        agentKeyId: e.agent_key_id,
        agentSignature: e.agent_signature,
        // Metadata
        baseVersion: e.base_version,
        createdAt: e.created_at,
        sourceAgent: e.source_agent,
      },
      sequenceNumber: e.sequence_number,
      sequencedAt: e.sequenced_at,
      receiptHash: e.receipt_hash,
    }));
  }

  /**
   * Verify VES v1.0 inclusion proof (client-side verification)
   * Uses domain-separated hashing per VES v1.0 Section 11
   * @param {EventEnvelope} envelope - The event envelope
   * @param {InclusionProof} proof
   * @param {string} expectedRoot - Expected merkle root (hex)
   * @returns {boolean}
   */
  verifyInclusion(envelope, proof, expectedRoot) {
    // Reconstruct the event signing hash (same computation as verifyEventSignature).
    // payloadKind MUST be bound here: it is part of the canonical event signing
    // preimage (computeEventSigningHash hashes u32BE(payloadKind)). Omitting it
    // silently defaults to 0 (plaintext), letting an inclusion proof built for an
    // encrypted envelope (payloadKind=1) verify as plaintext and vice versa.
    const eventSigningHash = computeEventSigningHash({
      vesVersion: envelope.vesVersion || 1,
      tenantId: envelope.tenantId,
      storeId: envelope.storeId,
      eventId: envelope.eventId,
      commandId: envelope.commandId || null,
      sourceAgentId: envelope.sourceAgent,
      agentKeyId: envelope.agentKeyId,
      entityType: envelope.entityType,
      entityId: envelope.entityId,
      eventType: envelope.eventType,
      payloadKind: envelope.payloadKind || 0,
      baseVersion: envelope.baseVersion || null,
      createdAt: envelope.createdAt,
      payloadPlainHash: hexToBuffer(envelope.payloadPlainHash),
      payloadCipherHash: hexToBuffer(envelope.payloadCipherHash),
    });

    // Compute VES v1.0 leaf hash with the correct parameter shape
    let hash = computeLeafHash({
      tenantId: envelope.tenantId,
      storeId: envelope.storeId,
      sequenceNumber: envelope.sequenceNumber ?? proof.leafIndex,
      eventSigningHash,
      agentSignature: hexToBuffer(envelope.agentSignature),
    });

    // Walk up the proof using VES v1.0 node hashing
    for (let i = 0; i < proof.proofHashes.length; i++) {
      const sibling = Buffer.from(proof.proofHashes[i], 'hex');
      const isLeftSibling = (proof.leafIndex >> i) & 1;

      if (isLeftSibling) {
        hash = computeNodeHash(sibling, hash);
      } else {
        hash = computeNodeHash(hash, sibling);
      }
    }

    return hash.toString('hex') === expectedRoot;
  }

  /**
   * Verify event signature (VES v1.0)
   * @param {EventEnvelope} envelope - The event envelope
   * @param {Buffer|string|Object} publicKey - Agent Ed25519 key or hybrid public-key bundle
   * @returns {boolean}
   */
  verifyEventSignature(envelope, publicKey) {
    if (!verifyPayloadIntegrity(envelope)) return false;
    // Reconstruct the signing hash. payloadKind is part of the canonical signing
    // preimage and MUST be bound so an encrypted envelope cannot verify under the
    // plaintext signing hash (or vice versa).
    const eventSigningHash = computeEventSigningHash({
      vesVersion: envelope.vesVersion || 1,
      tenantId: envelope.tenantId,
      storeId: envelope.storeId,
      eventId: envelope.eventId,
      commandId: envelope.commandId || null,
      sourceAgentId: envelope.sourceAgent,
      agentKeyId: envelope.agentKeyId,
      entityType: envelope.entityType,
      entityId: envelope.entityId,
      eventType: envelope.eventType,
      payloadKind: envelope.payloadKind || 0,
      baseVersion: envelope.baseVersion || null,
      createdAt: envelope.createdAt,
      payloadPlainHash: hexToBuffer(envelope.payloadPlainHash),
      payloadCipherHash: hexToBuffer(envelope.payloadCipherHash),
    });

    const publicKeyBundle = normalizeVerificationPublicKeyBundle(publicKey);
    const signatureBundle = envelope.agentSignatureBundle || null;

    const scheme = Number(envelope.agentSignatureScheme ?? 0);
    if (scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_65) {
      if (
        !signatureBundle ||
        !publicKeyBundle?.ed25519PublicKey ||
        !publicKeyBundle?.mlDsa65PublicKey
      )
        return false;
      try {
        return verifyEventSignatureHybrid(eventSigningHash, signatureBundle, publicKeyBundle);
      } catch {
        return false;
      }
    }
    if (scheme === SIGNATURE_SCHEME_ML_DSA_65) {
      if (!signatureBundle?.mlDsa65Signature || !publicKeyBundle?.mlDsa65PublicKey) return false;
      try {
        return verifyEventSignatureStrict(
          eventSigningHash,
          signatureBundle.mlDsa65Signature,
          publicKeyBundle,
        );
      } catch {
        return false;
      }
    }
    const agileAlg = AGILE_SCHEME_TO_ALGORITHM[scheme];
    if (agileAlg) {
      if (!signatureBundle || !publicKeyBundle) return false;
      try {
        return verifyEventSignatureAgile(
          agileAlg,
          eventSigningHash,
          signatureBundle,
          publicKeyBundle,
        );
      } catch {
        return false;
      }
    }
    // Only explicitly classical or legacy-unspecified events use Ed25519.
    // Missing PQ material, verifier errors, and unknown schemes never downgrade.
    if (scheme !== 0 && scheme !== 1) return false;
    const signatureHex = envelope.agentSignature || signatureBundle?.ed25519Signature || null;
    if (!signatureHex) {
      return false;
    }
    const ed25519PublicKey = publicKeyBundle?.ed25519PublicKey ?? publicKey;
    if (!ed25519PublicKey) {
      return false;
    }
    const signature = hexToBuffer(signatureHex);
    return verifyEventSignature(
      eventSigningHash,
      signature,
      typeof ed25519PublicKey === 'string' ? hexToBuffer(ed25519PublicKey) : ed25519PublicKey,
    );
  }

  /**
   * Verify a receipt signature against a known sequencer public key.
   *
   * Supports legacy (Ed25519), hybrid (Ed25519 + ML-DSA-65), and
   * PQC-strict (ML-DSA-65) receipt signatures per VES-RECEIPT-2.
   *
   * @param {Object} receipt - Receipt or sequenced event with receipt fields.
   * @param {Buffer|string} receipt.receiptHash - 32-byte receipt hash.
   * @param {number} [receipt.receiptSignatureScheme] - Signature scheme identifier.
   * @param {Object} [receipt.receiptSignatureBundle] - Signature bundle.
   * @param {Buffer|string|Object} sequencerPublicKey - Sequencer public key or bundle.
   * @returns {boolean} True if the receipt signature is valid.
   */
  verifyReceiptSignature(receipt, sequencerPublicKey) {
    const receiptHash =
      typeof receipt.receiptHash === 'string'
        ? hexToBuffer(receipt.receiptHash)
        : receipt.receiptHash;
    if (!receiptHash || receiptHash.length !== 32) {
      return false;
    }

    const scheme = Number(receipt.receiptSignatureScheme || 0);
    const bundle = receipt.receiptSignatureBundle || null;

    // Validate receipt matches the active security profile (informational)
    try {
      assertReceiptMatchesSecurityProfile(
        { signatureScheme: scheme, signatureBundle: bundle },
        this.securityProfile,
      );
    } catch {
      // Profile mismatch — still attempt verification but log
      // istanbul ignore next
      if (typeof console !== 'undefined' && console.debug) {
        console.debug('[sync-client] Receipt profile mismatch for current security profile');
      }
    }

    const publicKeyBundle = normalizeVerificationPublicKeyBundle(sequencerPublicKey);

    // PQC-strict: ML-DSA-65 only
    if (scheme === SIGNATURE_SCHEME_ML_DSA_65) {
      if (!bundle?.mlDsa65Signature || !publicKeyBundle?.mlDsa65PublicKey) {
        return false;
      }
      try {
        return verifyEventSignatureStrict(
          receiptHash,
          typeof bundle.mlDsa65Signature === 'string'
            ? hexToBuffer(bundle.mlDsa65Signature)
            : bundle.mlDsa65Signature,
          publicKeyBundle,
        );
      } catch {
        return false;
      }
    }

    // Hybrid: Ed25519 + ML-DSA-65
    if (scheme === SIGNATURE_SCHEME_ED25519_ML_DSA_65) {
      if (!bundle || !publicKeyBundle?.ed25519PublicKey || !publicKeyBundle?.mlDsa65PublicKey) {
        return false;
      }
      try {
        return verifyEventSignatureHybrid(receiptHash, bundle, publicKeyBundle);
      } catch {
        return false;
      }
    }

    // Agile Level 5 (ML-DSA-87) or hash-based (SLH-DSA-SHA2-128s) receipts
    const agileReceiptAlg = AGILE_SCHEME_TO_ALGORITHM[scheme];
    if (agileReceiptAlg) {
      if (!bundle || !publicKeyBundle) return false;
      try {
        return verifyEventSignatureAgile(agileReceiptAlg, receiptHash, bundle, publicKeyBundle);
      } catch {
        return false;
      }
    }

    // Only explicitly classical or legacy-unspecified receipts use Ed25519;
    // missing PQ material or unknown schemes never silently downgrade.
    if (scheme !== 0 && scheme !== 1) {
      return false;
    }

    // Legacy: Ed25519
    const sigHex = bundle?.ed25519Signature || receipt.receiptSignature;
    const ed25519Pk = publicKeyBundle?.ed25519PublicKey ?? sequencerPublicKey;
    if (!sigHex || !ed25519Pk) {
      return false;
    }
    return verifyEventSignature(
      receiptHash,
      typeof sigHex === 'string' ? hexToBuffer(sigHex) : sigHex,
      typeof ed25519Pk === 'string' ? hexToBuffer(ed25519Pk) : ed25519Pk,
    );
  }

  /**
   * Register agent public key with the sequencer
   * @param {Object} keyRegistration
   * @param {string} keyRegistration.agentId - Agent UUID
   * @param {number} keyRegistration.keyId - Key ID
   * @param {string} keyRegistration.publicKey - Ed25519 public key (hex)
   * @param {number} [keyRegistration.keyType] - Signing or encryption key type
   * @param {number} [keyRegistration.keyAlgorithm] - Concrete key algorithm or hybrid bundle
   * @param {Object} [keyRegistration.publicKeyBundle] - PQ or hybrid key bundle
   * @param {string} [keyRegistration.validFrom] - Validity start (ISO)
   * @param {string} [keyRegistration.validTo] - Validity end (ISO)
   * @returns {Promise<{success: boolean}>}
   */
  async registerAgentKey(keyRegistration) {
    assertKeyRegistrationMatchesSecurityProfile(keyRegistration, this.securityProfile);

    // RegisterAgentKeyRequest and its nested bundles use serde camelCase.
    // Event envelopes use a different, snake_case wire format.
    const payload = {
      tenantId: this.config.tenantId,
      agentId: keyRegistration.agentId,
      keyId: keyRegistration.keyId,
      keyType: keyRegistration.keyType,
      keyAlgorithm: keyRegistration.keyAlgorithm,
      publicKey: keyRegistration.publicKey,
      publicKeyBundle: toCamelCasePublicKeyBundle(keyRegistration.publicKeyBundle),
      validFrom: keyRegistration.validFrom,
      validTo: keyRegistration.validTo,
      proofOfPossession: keyRegistration.proofOfPossession,
      proofOfPossessionBundle: toCamelCaseProofOfPossessionBundle(
        keyRegistration.proofOfPossessionBundle,
      ),
    };

    const response = await this._request('POST', '/api/v1/agents/keys', payload);
    return { success: response.success !== false };
  }

  /**
   * Fetch an agent's signed key directory.
   *
   * The response carries a sequencer signature over the whole body. An invalid
   * signature is a hard refusal — that is a MITM, not a bad key. A validly
   * signed but stale directory is also refused: signatures don't expire on
   * their own, so a captured response could otherwise be replayed forever to
   * hide a key revocation. So is a validly signed directory for a different
   * agent or tenant: a signature says who wrote the body, not which request it
   * answers.
   *
   * Failures carry a `code` (`sequencer_key_not_configured` or
   * `directory_untrusted`) that `PeerKeyDirectory` maps to a quarantine reason.
   *
   * @param {string} agentId
   * @returns {Promise<{agentId: string, tenantId: string, keys: Array<Object>, signedAt: string}>}
   */
  async getAgentSigningKeys(agentId) {
    const params = new URLSearchParams({ tenant_id: this.config.tenantId });
    const response = await this._request('GET', `/api/v1/agents/${agentId}/signing-keys?${params}`);

    const sequencerPublicKey =
      this.config.sequencerPublicKeyBundle ??
      this.config.sequencerPublicKey ??
      this.config.sequencer?.publicKey;
    if (!sequencerPublicKey) {
      throw keyDirectoryError(
        'sequencerPublicKey is not configured, so the key directory signature cannot be verified. ' +
          'Set it with "stateset-sync init --sequencer-public-key <hex>" or ' +
          '"stateset-sync config set sequencer-public-key <hex>"; without it the receive path ' +
          'can verify nothing and every pulled event quarantines.',
        'sequencer_key_not_configured',
      );
    }

    const { directorySignature, directorySignatureScheme, directorySignatureBundle, ...body } =
      response;
    const dirScheme = Number(directorySignatureScheme ?? 0);
    if (!directorySignature && !directorySignatureBundle) {
      throw keyDirectoryError(
        'Key directory signature invalid: response is unsigned',
        'directory_untrusted',
      );
    }

    const preimage = Buffer.concat([DOMAIN.KEYDIR, Buffer.from(canonicalizeJson(body))]);
    const hash = createHash('sha256').update(preimage).digest();
    const publicKeyBundle = normalizeVerificationPublicKeyBundle(sequencerPublicKey);

    let valid = false;
    if (dirScheme === SIGNATURE_SCHEME_ED25519_ML_DSA_65) {
      if (
        directorySignatureBundle &&
        publicKeyBundle?.ed25519PublicKey &&
        publicKeyBundle?.mlDsa65PublicKey
      ) {
        try {
          valid = verifyEventSignatureHybrid(hash, directorySignatureBundle, publicKeyBundle);
        } catch {
          valid = false;
        }
      }
    } else if (dirScheme === SIGNATURE_SCHEME_ML_DSA_65) {
      if (directorySignatureBundle?.mlDsa65Signature && publicKeyBundle?.mlDsa65PublicKey) {
        try {
          valid = verifyEventSignatureStrict(
            hash,
            typeof directorySignatureBundle.mlDsa65Signature === 'string'
              ? hexToBuffer(directorySignatureBundle.mlDsa65Signature)
              : directorySignatureBundle.mlDsa65Signature,
            publicKeyBundle,
          );
        } catch {
          valid = false;
        }
      }
    } else if (AGILE_SCHEME_TO_ALGORITHM[dirScheme]) {
      if (directorySignatureBundle && publicKeyBundle) {
        try {
          valid = verifyEventSignatureAgile(
            AGILE_SCHEME_TO_ALGORITHM[dirScheme],
            hash,
            directorySignatureBundle,
            publicKeyBundle,
          );
        } catch {
          valid = false;
        }
      }
    } else if (dirScheme === 0 || dirScheme === 1) {
      const ed25519Pk = publicKeyBundle?.ed25519PublicKey ?? sequencerPublicKey;
      const sigValue = directorySignature ?? directorySignatureBundle?.ed25519Signature;
      if (sigValue && ed25519Pk) {
        valid = verifyEventSignature(
          hash,
          typeof sigValue === 'string' ? hexToBuffer(sigValue) : sigValue,
          typeof ed25519Pk === 'string' ? hexToBuffer(ed25519Pk) : ed25519Pk,
        );
      }
    }
    // Unknown/unsupported PQ directory signature schemes never silently downgrade to Ed25519.
    if (!valid) {
      throw keyDirectoryError('Key directory signature invalid', 'directory_untrusted');
    }

    // A signature proves the sequencer wrote this body; it does not prove the
    // body answers THIS request. A validly signed directory for agent B,
    // replayed in response to a request for agent A, would otherwise bind B's
    // keys under A — after which events claiming to be from A but signed by B
    // verify. The threat model includes a lying sequencer, so the response is
    // bound to the agent and tenant it was requested for. A response that omits
    // either field is refused for the same reason: an unbound directory is
    // replayable against every agent.
    if (body.agentId !== agentId) {
      throw keyDirectoryError(
        `Key directory is for agent ${body.agentId ?? '(unset)'}, not the requested ${agentId}`,
        'directory_untrusted',
      );
    }
    if (body.tenantId !== this.config.tenantId) {
      throw keyDirectoryError(
        `Key directory is for tenant ${body.tenantId ?? '(unset)'}, not the configured ${this.config.tenantId}`,
        'directory_untrusted',
      );
    }

    const maxStaleSeconds = this.config.peerKeyMaxStaleSeconds ?? 86400;
    const clockSkewToleranceSeconds = 300;
    const signedAtMs = Date.parse(body.signedAt);
    if (Number.isNaN(signedAtMs)) {
      throw keyDirectoryError(
        'Key directory too old: signedAt is missing or invalid',
        'directory_untrusted',
      );
    }
    const ageSeconds = (Date.now() - signedAtMs) / 1000;
    if (ageSeconds > maxStaleSeconds) {
      throw keyDirectoryError('Key directory too old', 'directory_untrusted');
    }
    if (ageSeconds < -clockSkewToleranceSeconds) {
      throw keyDirectoryError(
        'Key directory too old: signedAt is in the future',
        'directory_untrusted',
      );
    }

    return body;
  }
}

/**
 * Create a sequencer client
 * @param {import('./config.js').SyncConfig} config
 * @returns {SequencerClient}
 */
export function createSequencerClient(config) {
  return new SequencerClient(config);
}
