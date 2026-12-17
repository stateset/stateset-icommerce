/**
 * SQLite Outbox for Local Event Capture (VES v1.0)
 *
 * Implements the outbox pattern for CLI agents:
 * 1. Apply mutations locally in a single atomic transaction
 * 2. Append events to the outbox with VES v1.0 signing
 * 3. Later push events to the remote sequencer
 *
 * VES v1.0 Features:
 * - Ed25519 agent signatures
 * - VES-ENC-1 encrypted payloads (optional)
 * - Dual-hash binding (payload_plain_hash + payload_cipher_hash)
 */

import crypto from 'crypto';
import {
  canonicalizeJson,
  computePayloadPlainHash,
  computeEventSigningHash,
  signEventHash,
  signEventHashAgile,
  signEventHashHybrid,
  signEventHashStrict,
  encryptPayload,
  encryptPayloadAgile,
  encryptPayloadHybrid,
  encryptPayloadStrict,
  bufferToHex,
  hexToBuffer,
  ZERO_HASH,
} from './crypto.js';
import { getKeyManager } from './keys.js';
import {
  KEY_ALGORITHM_ED25519_ML_DSA_87,
  KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S,
  KEY_ALGORITHM_ML_DSA_87,
  KEY_ALGORITHM_SLH_DSA_SHA2_128S,
  SECURITY_PROFILE_HYBRID,
  SECURITY_PROFILE_LEGACY,
  SECURITY_PROFILE_PQC_STRICT,
  SECURITY_PROFILE_CNSA2,
  SIGNATURE_SCHEME_ED25519_ML_DSA_65,
  SIGNATURE_SCHEME_ED25519_ML_DSA_87,
  SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S,
  SIGNATURE_SCHEME_ML_DSA_65,
  SIGNATURE_SCHEME_ML_DSA_87,
  SIGNATURE_SCHEME_SLH_DSA_SHA2_128S,
  resolveSecurityProfile,
  profileMetricLabel,
} from './pqc.js';
import { getRotationPolicyManager } from './rotation-policy.js';

/**
 * Reasons that describe a failure to OBTAIN a key rather than a finding about
 * the event. Nothing is learned about the event itself when resolution fails
 * this way: the sequencer was unreachable, or this agent is not configured to
 * verify a directory at all.
 *
 * @type {ReadonlyArray<string>}
 */
export const KEY_ACQUISITION_REASONS = Object.freeze([
  'key_unresolved',
  'sequencer_key_not_configured',
]);

/**
 * Would replacing `existingReason` with `nextReason` throw away what we know?
 *
 * Both quarantine writers go through this, so the two paths cannot drift. The
 * rule: a key-acquisition failure never overwrites a finding about the event.
 * While the sequencer is unreachable EVERY event resolves as `key_unresolved`,
 * so without this an outage rewrites `signature_invalid`,
 * `directory_untrusted`, `peer_key_conflict` and `key_revoked` down to the
 * benign-outage reason — erasing the security signal the quarantine table
 * exists to preserve, on the background sync timer as well as on
 * `sync doctor --promote`.
 *
 * Deliberately still allowed: any real finding may replace anything (including
 * `directory_untrusted`, which is a live attack signal, replacing
 * `signature_invalid`), and one acquisition failure may replace another —
 * learning that a key cannot be obtained because of a missing local config
 * line is worth recording.
 *
 * @param {string|null|undefined} existingReason - the stored reason, if any
 * @param {string} nextReason - the reason about to be written
 * @returns {boolean}
 */
export function isQuarantineReasonDowngrade(existingReason, nextReason) {
  if (!existingReason || existingReason === nextReason) return false;
  return (
    KEY_ACQUISITION_REASONS.includes(nextReason) &&
    !KEY_ACQUISITION_REASONS.includes(existingReason)
  );
}

/**
 * Every reason a pulled event can be quarantined under. This is the whole list:
 * `sync doctor` renders it, the docs table explains it, and nothing else may
 * appear in `_ves_quarantined_events.reason`.
 *
 * - `signature_invalid` — payload integrity or the author signature did not
 *   verify. A forgery, malformed content, or a corrupted envelope.
 * - `security_profile_mismatch` — signature or encryption material violates the
 *   operator's configured profile, independent of cryptographic validity.
 * - `scope_mismatch` — event tenant/store differs from operator configuration.
 * - `event_identity_conflict` — promotion would replace a verified event ID or sequence.
 * - `key_unresolved` — the key could not be obtained: the sequencer was
 *   unreachable past `peerKeyMaxStaleSeconds`, or the agent's directory has no
 *   such `key_id` (commonly: the peer pushed before registering its key).
 * - `key_outside_validity_window` — the key exists but was not valid at the
 *   event's `createdAt`.
 * - `key_revoked` — the key was revoked at or before the event's `createdAt`.
 * - `peer_key_conflict` — the directory presented a different public key for an
 *   already-pinned `(agent_id, key_id)`. A sequencer swapping key material.
 * - `sequencer_key_not_configured` — `sequencerPublicKey` is not set locally, so
 *   no directory can be verified and nothing can be stored. A local
 *   misconfiguration, not a peer or sequencer fault.
 * - `directory_untrusted` — the key directory response was refused: unsigned,
 *   bad signature, for a different agent or tenant, too stale, or (gRPC) never
 *   cryptographically attested at all.
 *
 * @type {ReadonlyArray<string>}
 */
export const QUARANTINE_REASONS = Object.freeze([
  'signature_invalid',
  'security_profile_mismatch',
  'scope_mismatch',
  'event_identity_conflict',
  'key_unresolved',
  'key_outside_validity_window',
  'key_revoked',
  'peer_key_conflict',
  'sequencer_key_not_configured',
  'directory_untrusted',
]);

/**
 * @typedef {Object} OutboxEvent
 * @property {number} localSeq - Local sequence number
 * @property {string} eventId - UUID of the event
 * @property {string|null} commandId - Idempotency key
 * @property {string} tenantId - Tenant UUID
 * @property {string} storeId - Store UUID
 * @property {string} entityType - Entity type (order, customer, etc.)
 * @property {string} entityId - Entity identifier
 * @property {string} eventType - Event type (order.created, etc.)
 * @property {Object} payload - Event payload (plaintext)
 * @property {number} vesVersion - VES protocol version (1)
 * @property {number} payloadKind - 0=plaintext, 1=encrypted
 * @property {Object|null} payloadEncrypted - Encrypted payload structure (VES-ENC-1)
 * @property {string} payloadPlainHash - SHA-256 of plaintext payload (hex)
 * @property {string} payloadCipherHash - SHA-256 of ciphertext or zero hash (hex)
 * @property {number} agentKeyId - Key ID used to sign
 * @property {string} agentSignature - Ed25519 signature (hex)
 * @property {number} [agentSignatureScheme] - PQ or hybrid signature scheme
 * @property {Object|null} [agentSignatureBundle] - Structured signature bundle
 * @property {number|null} baseVersion - Optimistic concurrency version
 * @property {string} sourceAgent - Agent UUID that created the event
 * @property {Date} createdAt - When event was created
 * @property {string} createdAtRaw - Exact signed timestamp; use for wire encoding and AAD
 * @property {'pending'|'synced'|'failed'|'rejected'} syncStatus - Sync state
 * @property {number|null} remoteSequence - Sequence from sequencer
 * @property {Date|null} syncedAt - When synced
 * @property {string|null} rejectionReason - Why rejected
 * @property {number} retryCount - Number of retry attempts
 * @property {string|null} lastError - Last error message
 */

/**
 * @typedef {Object} OutboxStats
 * @property {number} total - Total events
 * @property {number} pending - Pending sync
 * @property {number} synced - Successfully synced
 * @property {number} failed - Failed attempts
 * @property {number} rejected - Rejected by sequencer
 * @property {Date|null} oldestPending - Oldest pending event
 * @property {Date|null} lastSynced - Most recent sync
 */

/**
 * @typedef {Object} SyncState
 * @property {string} agentId - This agent's UUID
 * @property {string|null} tenantId - Tenant UUID
 * @property {string|null} storeId - Store UUID
 * @property {number} lastPushedSequence - Last sequence pushed
 * @property {number} lastPulledSequence - Next inclusive REST pull cursor
 * @property {number} headSequence - Known remote head
 * @property {Date|null} lastSyncAt - Last recorded sync timestamp, or null when unknown
 * @property {Date|null} lastPullAt - Last committed nonempty receive batch, or null when unknown
 */

const OUTBOX_SCHEMA = `
-- VES v1.0 Outbox table for pending events
CREATE TABLE IF NOT EXISTS _ves_outbox (
    local_seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT UNIQUE NOT NULL,
    command_id TEXT,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    event_type TEXT NOT NULL,

    -- VES v1.0 payload fields
    ves_version INTEGER NOT NULL DEFAULT 1,
    payload TEXT NOT NULL,
    payload_kind INTEGER NOT NULL DEFAULT 0,
    payload_encrypted TEXT,
    payload_plain_hash TEXT NOT NULL,
    payload_cipher_hash TEXT NOT NULL,

    -- VES v1.0 signature fields
    agent_key_id INTEGER NOT NULL,
    agent_signature TEXT NOT NULL,
    agent_signature_scheme INTEGER NOT NULL DEFAULT 0,
    agent_signature_bundle TEXT,

    -- Metadata
    base_version INTEGER,
    source_agent TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),

    -- Sync tracking
    sync_status TEXT DEFAULT 'pending',
    remote_sequence INTEGER,
    synced_at TEXT,
    rejection_reason TEXT,
    retry_count INTEGER DEFAULT 0,
    last_error TEXT,

    CHECK(json_valid(payload)),
    CHECK(sync_status IN ('pending', 'synced', 'failed', 'rejected')),
    CHECK(payload_kind IN (0, 1)),
    CHECK(ves_version >= 1),
    CHECK((payload_kind = 0 AND payload_encrypted IS NULL) OR (payload_kind = 1 AND payload_encrypted IS NOT NULL))
);

-- Index for finding pending events
CREATE INDEX IF NOT EXISTS idx_ves_outbox_pending
    ON _ves_outbox (sync_status) WHERE sync_status = 'pending';

-- Index for entity history
CREATE INDEX IF NOT EXISTS idx_ves_outbox_entity
    ON _ves_outbox (tenant_id, store_id, entity_type, entity_id);

-- Index for command deduplication
CREATE INDEX IF NOT EXISTS idx_ves_outbox_command
    ON _ves_outbox (command_id) WHERE command_id IS NOT NULL;

-- VES Sync State table
CREATE TABLE IF NOT EXISTS _ves_sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- VES Entity Versions for optimistic concurrency
CREATE TABLE IF NOT EXISTS _ves_entity_versions (
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (tenant_id, store_id, entity_type, entity_id)
);

-- VES v1.0 Pulled Events cache (events from remote)
CREATE TABLE IF NOT EXISTS _ves_pulled_events (
    sequence_number INTEGER PRIMARY KEY,
    event_id TEXT UNIQUE NOT NULL,
    command_id TEXT,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    event_type TEXT NOT NULL,

    -- VES v1.0 payload fields
    ves_version INTEGER NOT NULL DEFAULT 1,
    payload TEXT NOT NULL,
    payload_kind INTEGER NOT NULL DEFAULT 0,
    payload_encrypted TEXT,
    payload_plain_hash TEXT NOT NULL,
    payload_cipher_hash TEXT NOT NULL,

    -- VES v1.0 signature fields
    agent_key_id INTEGER NOT NULL,
    agent_signature TEXT NOT NULL,
    agent_signature_scheme INTEGER NOT NULL DEFAULT 0,
    agent_signature_bundle TEXT,

    -- Metadata
    base_version INTEGER,
    created_at TEXT NOT NULL,
    sequenced_at TEXT NOT NULL,
    pulled_at TEXT NOT NULL DEFAULT (datetime('now')),
    source_agent TEXT NOT NULL,

    CHECK(json_valid(payload)),
    CHECK(payload_kind IN (0, 1))
);

-- VES v1.0 Quarantined Events (events that failed verification on receive)
CREATE TABLE IF NOT EXISTS _ves_quarantined_events (
    event_id TEXT PRIMARY KEY,
    sequence_number INTEGER NOT NULL,
    command_id TEXT,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    event_type TEXT NOT NULL,

    ves_version INTEGER NOT NULL DEFAULT 1,
    payload TEXT NOT NULL,
    payload_kind INTEGER NOT NULL DEFAULT 0,
    payload_encrypted TEXT,
    payload_plain_hash TEXT NOT NULL,
    payload_cipher_hash TEXT NOT NULL,

    agent_key_id INTEGER NOT NULL,
    agent_signature TEXT NOT NULL,
    agent_signature_scheme INTEGER NOT NULL DEFAULT 0,
    agent_signature_bundle TEXT,

    base_version INTEGER,
    created_at TEXT NOT NULL,
    sequenced_at TEXT NOT NULL,
    source_agent TEXT NOT NULL,

    reason TEXT NOT NULL,
    quarantined_at TEXT NOT NULL DEFAULT (datetime('now')),

    CHECK(json_valid(payload))
);

CREATE INDEX IF NOT EXISTS idx_ves_quarantined_source
    ON _ves_quarantined_events (source_agent, reason);

-- Records that cannot fit either normal receive table must remain recoverable.
-- Do not impose envelope NOT NULL constraints on this diagnostic journal.
CREATE TABLE IF NOT EXISTS _ves_receive_failures (
    sequence_number INTEGER PRIMARY KEY,
    event_id TEXT,
    record_json TEXT NOT NULL CHECK(json_valid(record_json)),
    stage TEXT NOT NULL CHECK(stage IN ('verified', 'quarantine')),
    reason TEXT,
    error TEXT NOT NULL,
    retained_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- VES v1.0 Peer Key cache (signing keys fetched from other agents' key directories)
CREATE TABLE IF NOT EXISTS _ves_peer_keys (
    agent_id TEXT NOT NULL,
    key_id INTEGER NOT NULL,
    algorithm TEXT NOT NULL,
    public_key TEXT NOT NULL,
    public_key_bundle TEXT,
    valid_from TEXT,
    valid_to TEXT,
    revoked_at TEXT,
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (agent_id, key_id)
);

-- VES v1.0 Peer Key pins (trust-on-first-use pinning)
CREATE TABLE IF NOT EXISTS _ves_peer_key_pins (
    agent_id TEXT NOT NULL,
    key_id INTEGER NOT NULL,
    public_key TEXT NOT NULL,
    pinned_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (agent_id, key_id)
);

-- Dual-family PQ hard-finality checkpoints (VES_PQ_FINALITY_SHA384_V1)
CREATE TABLE IF NOT EXISTS _ves_pq_finality_checkpoints (
    epoch INTEGER PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    start_sequence INTEGER NOT NULL,
    end_sequence INTEGER NOT NULL,
    checkpoint_sha384 TEXT UNIQUE NOT NULL,
    previous_checkpoint_sha384 TEXT,
    verified_witnesses_json TEXT NOT NULL CHECK(json_valid(verified_witnesses_json)),
    verified_families_json TEXT NOT NULL CHECK(json_valid(verified_families_json)),
    checkpoint_json TEXT NOT NULL CHECK(json_valid(checkpoint_json)),
    verified_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Initialize default sync state
INSERT OR IGNORE INTO _ves_sync_state (key, value, updated_at) VALUES
    ('last_pushed_sequence', '0', datetime('now')),
    ('last_pulled_sequence', '0', datetime('now')),
    ('head_sequence', '0', datetime('now')),
    ('finalized_epoch', '', datetime('now')),
    ('finalized_sequence', '0', datetime('now'));
`;

/**
 * SQLite Outbox for local event capture and sync tracking (VES v1.0)
 */
export class Outbox {
  /**
   * @param {import('better-sqlite3').Database} db - SQLite database instance
   * @param {Object} [options] - Configuration options
   * @param {string} [options.configDir='.stateset'] - Config directory for keys
   * @param {import('./keys.js').AgentKeyManager} [options.keyManager] - Key manager instance
   */
  constructor(db, options = {}) {
    this.db = db;
    this.configDir = options.configDir || '.stateset';
    this.securityProfile = resolveSecurityProfile(
      options.securityProfile ?? SECURITY_PROFILE_LEGACY,
    );
    this.keyManager =
      options.keyManager ||
      getKeyManager(this.configDir, { securityProfile: this.securityProfile });
    this._initialized = false;
    /** @type {{ legacy: number, hybrid: number, 'pqc-strict': number }} */
    this._signatureProfileCounts = { legacy: 0, hybrid: 0, 'pqc-strict': 0, 'cnsa-2.0': 0 };
    /** @type {{ legacy: number, hybrid: number, 'pqc-strict': number }} */
    this._encryptionProfileCounts = { legacy: 0, hybrid: 0, 'pqc-strict': 0, 'cnsa-2.0': 0 };
  }

  /**
   * Return a snapshot of PQC profile usage counters.
   * @returns {{ signatures: { legacy: number, hybrid: number, 'pqc-strict': number }, encryptions: { legacy: number, hybrid: number, 'pqc-strict': number } }}
   */
  get pqcMetrics() {
    return {
      signatures: { ...this._signatureProfileCounts },
      encryptions: { ...this._encryptionProfileCounts },
    };
  }

  /**
   * Record key usage and check if rotation is due (non-blocking).
   * @private
   * @param {string} agentId
   * @param {'signing'|'encryption'} keyType
   * @param {number} keyId
   * @param {Object} keyData
   */
  async _recordKeyUsageAndCheckRotation(agentId, keyType, keyId, keyData) {
    try {
      const pm = getRotationPolicyManager(this.configDir);
      await pm.recordUsage(agentId, keyType, keyId);
      const { shouldRotate, reason } = await pm.shouldRotate(agentId, keyId, keyType, keyData);
      if (shouldRotate) {
        this._lastRotationWarning = {
          agentId,
          keyType,
          keyId,
          reason,
          at: new Date().toISOString(),
        };
      }
    } catch {
      // Rotation tracking is best-effort; don't block event signing
    }
  }

  /**
   * Return the last rotation warning, if any.
   * @returns {{ agentId: string, keyType: string, keyId: number, reason: string, at: string } | null}
   */
  get rotationWarning() {
    return this._lastRotationWarning ?? null;
  }

  _ensureColumn(tableName, columnName, columnDefinition) {
    const columns = this.db.prepare(`PRAGMA table_info(${tableName})`).all();
    if (columns.some((column) => column.name === columnName)) {
      return;
    }
    this.db.exec(`ALTER TABLE ${tableName} ADD COLUMN ${columnDefinition}`);
  }

  /**
   * Initialize the outbox schema
   */
  initialize() {
    if (this._initialized) return;

    // Execute schema statements one by one
    const statements = OUTBOX_SCHEMA.split(';')
      .map((s) => s.trim())
      .filter((s) => s.length > 0);

    for (const stmt of statements) {
      this.db.exec(stmt);
    }

    this._ensureColumn(
      '_ves_outbox',
      'agent_signature_scheme',
      'agent_signature_scheme INTEGER NOT NULL DEFAULT 0',
    );
    this._ensureColumn('_ves_outbox', 'agent_signature_bundle', 'agent_signature_bundle TEXT');
    this._ensureColumn(
      '_ves_pulled_events',
      'agent_signature_scheme',
      'agent_signature_scheme INTEGER NOT NULL DEFAULT 0',
    );
    this._ensureColumn(
      '_ves_pulled_events',
      'agent_signature_bundle',
      'agent_signature_bundle TEXT',
    );

    this._initialized = true;
  }

  /**
   * Compute VES v1.0 payload plain hash
   * @param {Object} payload
   * @returns {Buffer} 32-byte hash
   */
  computePayloadPlainHashBuffer(payload) {
    return computePayloadPlainHash(payload);
  }

  /**
   * Compute SHA-256 hash of payload (legacy, returns hex)
   * @param {Object} payload
   * @returns {string} Hex-encoded hash
   * @deprecated Use computePayloadPlainHashBuffer for VES v1.0
   */
  computePayloadHash(payload) {
    return bufferToHex(computePayloadPlainHash(payload));
  }

  /**
   * Generate a new UUID v4
   * @returns {string}
   */
  generateEventId() {
    return crypto.randomUUID();
  }

  /**
   * Normalize a hybrid recipient key bundle from CLI/runtime input.
   * @private
   * @param {Object | null | undefined} bundle
   * @returns {{x25519PublicKey: Buffer, mlKem768PublicKey: Buffer} | null}
   */
  _normalizeRecipientPublicKeyBundle(bundle) {
    if (!bundle || typeof bundle !== 'object') {
      return null;
    }

    const x25519PublicKey = bundle.x25519PublicKey ?? bundle.x25519_public_key ?? null;
    const mlKem768PublicKey = bundle.mlKem768PublicKey ?? bundle.ml_kem_768_public_key ?? null;
    const pqEncryptionPublicKey =
      bundle.pqEncryptionPublicKey ??
      bundle.pq_encryption_public_key ??
      bundle.mlKem1024PublicKey ??
      bundle.ml_kem_1024_public_key ??
      null;
    if (!mlKem768PublicKey && !pqEncryptionPublicKey) {
      return null;
    }

    const toBinary = (value) => {
      if (Buffer.isBuffer(value)) {
        return value;
      }
      if (value instanceof Uint8Array) {
        return Buffer.from(value);
      }
      if (typeof value === 'string' && value.startsWith('0x')) {
        return hexToBuffer(value);
      }
      return Buffer.from(value);
    };

    return {
      x25519PublicKey: x25519PublicKey ? toBinary(x25519PublicKey) : null,
      mlKem768PublicKey: mlKem768PublicKey ? toBinary(mlKem768PublicKey) : null,
      pqEncryptionPublicKey: pqEncryptionPublicKey ? toBinary(pqEncryptionPublicKey) : null,
    };
  }

  /**
   * Encrypt a payload for the active security profile.
   * @private
   * @param {Object} payload
   * @param {Object} aadParams
   * @param {Object} signingKey
   * @param {Object} options
   * @returns {{
   *   payloadKind: number,
   *   payloadEncrypted: Object | null,
   *   payloadPlainHash: Buffer,
   *   payloadCipherHash: Buffer,
   * }}
   */
  _encryptPayloadForProfile(payload, aadParams, signingKey, options) {
    let payloadKind = 0;
    let payloadEncrypted = null;
    let payloadPlainHash = aadParams.payloadPlainHash;
    let payloadCipherHash = ZERO_HASH;

    if (!options.encrypt) {
      return { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash };
    }

    const encLabel = profileMetricLabel(this.securityProfile);
    this._encryptionProfileCounts[encLabel] = (this._encryptionProfileCounts[encLabel] ?? 0) + 1;

    const recipientKid = Number(options.recipientKeyId ?? signingKey.keyId);

    if (this.securityProfile === SECURITY_PROFILE_CNSA2) {
      // CNSA 2.0 wraps the payload key with ML-KEM-1024 and HKDF-SHA384 and
      // nothing else. A recipient without an ML-KEM-1024 key, or a native
      // binding without that wrap, is an error: there is no X25519 or
      // HKDF-SHA256 fallback under this profile.
      const recipientBundle =
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKeyBundle) ||
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKey);
      if (!recipientBundle?.pqEncryptionPublicKey) {
        throw new Error(
          'cnsa-2.0 payload encryption requires recipientPublicKeyBundle with an ML-KEM-1024 pqEncryptionPublicKey',
        );
      }
      const encrypted = encryptPayloadAgile(
        payload,
        aadParams,
        [
          {
            kid: recipientKid,
            algorithm: 'mlkem1024',
            pqPublicKey: recipientBundle.pqEncryptionPublicKey,
          },
        ],
        { cnsa2: true },
      );
      return {
        payloadKind: 1,
        payloadEncrypted: encrypted.payloadEncrypted,
        payloadPlainHash: encrypted.payloadPlainHash,
        payloadCipherHash: encrypted.payloadCipherHash,
      };
    }

    if (this.securityProfile === SECURITY_PROFILE_HYBRID) {
      const recipientBundle =
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKeyBundle) ||
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKey);
      if (
        !recipientBundle?.x25519PublicKey ||
        (!recipientBundle.mlKem768PublicKey && !recipientBundle.pqEncryptionPublicKey)
      ) {
        throw new Error(
          'Hybrid payload encryption requires recipientPublicKeyBundle with x25519PublicKey and mlKem768PublicKey (or pqEncryptionPublicKey)',
        );
      }

      const encrypted = recipientBundle.pqEncryptionPublicKey
        ? encryptPayloadAgile(payload, aadParams, [
            {
              kid: recipientKid,
              algorithm: 'x25519+mlkem1024',
              x25519PublicKey: recipientBundle.x25519PublicKey,
              pqPublicKey: recipientBundle.pqEncryptionPublicKey,
            },
          ])
        : encryptPayloadHybrid(payload, aadParams, [
            {
              kid: recipientKid,
              x25519PublicKey: recipientBundle.x25519PublicKey,
              mlKem768PublicKey: recipientBundle.mlKem768PublicKey,
            },
          ]);

      payloadKind = 1;
      payloadEncrypted = encrypted.payloadEncrypted;
      payloadPlainHash = encrypted.payloadPlainHash;
      payloadCipherHash = encrypted.payloadCipherHash;
      return { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash };
    }

    if (this.securityProfile === SECURITY_PROFILE_PQC_STRICT) {
      const recipientBundle =
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKeyBundle) ||
        this._normalizeRecipientPublicKeyBundle(options.recipientPublicKey);
      if (!recipientBundle?.mlKem768PublicKey && !recipientBundle?.pqEncryptionPublicKey) {
        throw new Error(
          'pqc-strict payload encryption requires recipientPublicKeyBundle with mlKem768PublicKey (or pqEncryptionPublicKey)',
        );
      }

      const encrypted = recipientBundle.pqEncryptionPublicKey
        ? encryptPayloadAgile(payload, aadParams, [
            {
              kid: recipientKid,
              algorithm: 'mlkem1024',
              pqPublicKey: recipientBundle.pqEncryptionPublicKey,
            },
          ])
        : encryptPayloadStrict(payload, aadParams, [
            {
              kid: recipientKid,
              mlKem768PublicKey: recipientBundle.mlKem768PublicKey,
            },
          ]);

      payloadKind = 1;
      payloadEncrypted = encrypted.payloadEncrypted;
      payloadPlainHash = encrypted.payloadPlainHash;
      payloadCipherHash = encrypted.payloadCipherHash;
      return { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash };
    }

    if (!options.recipientPublicKey) {
      throw new Error('Payload encryption requires recipientPublicKey');
    }

    const recipientPublicKey =
      typeof options.recipientPublicKey === 'string' && options.recipientPublicKey.startsWith('0x')
        ? hexToBuffer(options.recipientPublicKey)
        : options.recipientPublicKey;

    const encrypted = encryptPayload(payload, aadParams, [
      { kid: recipientKid, publicKey: recipientPublicKey },
    ]);

    payloadKind = 1;
    payloadEncrypted = encrypted.payloadEncrypted;
    payloadPlainHash = encrypted.payloadPlainHash;
    payloadCipherHash = encrypted.payloadCipherHash;
    return { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash };
  }

  /**
   * Sign an event hash for the active security profile.
   * @private
   * @param {Buffer} eventSigningHash
   * @param {Object} signingKey
   * @returns {{agentSignature: Buffer, agentSignatureScheme: number, agentSignatureBundle: Object | null}}
   */
  _signEventForProfile(eventSigningHash, signingKey) {
    const label = profileMetricLabel(this.securityProfile);
    this._signatureProfileCounts[label] = (this._signatureProfileCounts[label] ?? 0) + 1;

    if (this.securityProfile === SECURITY_PROFILE_HYBRID) {
      if (!signingKey.privateKeyBundle) {
        throw new Error('Hybrid signing requires a privateKeyBundle');
      }

      if (signingKey.keyAlgorithm === KEY_ALGORITHM_ED25519_ML_DSA_87) {
        const bundle = signEventHashAgile(
          'ed25519+mldsa87',
          eventSigningHash,
          signingKey.privateKeyBundle,
        );
        return {
          agentSignature: bundle.ed25519Signature,
          agentSignatureScheme: SIGNATURE_SCHEME_ED25519_ML_DSA_87,
          agentSignatureBundle: {
            ed25519Signature: bufferToHex(bundle.ed25519Signature),
            pqSignature: bufferToHex(bundle.pqSignature),
          },
        };
      }

      if (signingKey.keyAlgorithm === KEY_ALGORITHM_ED25519_SLH_DSA_SHA2_128S) {
        const bundle = signEventHashAgile(
          'ed25519+slh-dsa-sha2-128s',
          eventSigningHash,
          signingKey.privateKeyBundle,
        );
        return {
          agentSignature: bundle.ed25519Signature,
          agentSignatureScheme: SIGNATURE_SCHEME_ED25519_SLH_DSA_SHA2_128S,
          agentSignatureBundle: {
            ed25519Signature: bufferToHex(bundle.ed25519Signature),
            pqSignature: bufferToHex(bundle.pqSignature),
          },
        };
      }

      const bundle = signEventHashHybrid(eventSigningHash, signingKey.privateKeyBundle);
      return {
        agentSignature: bundle.ed25519Signature,
        agentSignatureScheme: SIGNATURE_SCHEME_ED25519_ML_DSA_65,
        agentSignatureBundle: {
          ed25519Signature: bufferToHex(bundle.ed25519Signature),
          mlDsa65Signature: bufferToHex(bundle.mlDsa65Signature),
        },
      };
    }

    if (this.securityProfile === SECURITY_PROFILE_CNSA2) {
      if (signingKey.keyAlgorithm === KEY_ALGORITHM_ML_DSA_87) {
        if (!signingKey.privateKeyBundle?.pqSeed) {
          throw new Error('cnsa-2.0 signing requires an ML-DSA-87 privateKeyBundle with pqSeed');
        }
        const bundle = signEventHashAgile('mldsa87', eventSigningHash, signingKey.privateKeyBundle);
        // The legacy signature field is for Ed25519 only. A CNSA 2.0 event
        // has no classical signature, so the field is left empty and the
        // ML-DSA-87 signature travels in the bundle.
        return {
          agentSignature: Buffer.alloc(0),
          agentSignatureScheme: SIGNATURE_SCHEME_ML_DSA_87,
          agentSignatureBundle: {
            pqSignature: bufferToHex(bundle.pqSignature),
          },
        };
      }

      // Never fall through to a classical signature under cnsa-2.0. That
      // includes the Ed25519 + ML-DSA-87 hybrid: EdDSA is not a CNSA
      // algorithm and the sequencer's cnsa-2.0 profile refuses it.
      throw new Error(
        'cnsa-2.0 profile requires an ML-DSA-87 signing key with no Ed25519 component (KEY_ALGORITHM_ML_DSA_87)',
      );
    }

    if (this.securityProfile === SECURITY_PROFILE_PQC_STRICT) {
      if (signingKey.keyAlgorithm === KEY_ALGORITHM_ML_DSA_87) {
        if (!signingKey.privateKeyBundle?.pqSeed) {
          throw new Error('pqc-strict ML-DSA-87 signing requires a privateKeyBundle with pqSeed');
        }
        const bundle = signEventHashAgile('mldsa87', eventSigningHash, signingKey.privateKeyBundle);
        return {
          agentSignature: bundle.pqSignature,
          agentSignatureScheme: SIGNATURE_SCHEME_ML_DSA_87,
          agentSignatureBundle: {
            pqSignature: bufferToHex(bundle.pqSignature),
          },
        };
      }

      if (signingKey.keyAlgorithm === KEY_ALGORITHM_SLH_DSA_SHA2_128S) {
        if (!signingKey.privateKeyBundle?.pqSeed) {
          throw new Error(
            'pqc-strict SLH-DSA-SHA2-128s signing requires a privateKeyBundle with pqSeed',
          );
        }
        const bundle = signEventHashAgile(
          'slh-dsa-sha2-128s',
          eventSigningHash,
          signingKey.privateKeyBundle,
        );
        return {
          agentSignature: bundle.pqSignature,
          agentSignatureScheme: SIGNATURE_SCHEME_SLH_DSA_SHA2_128S,
          agentSignatureBundle: {
            pqSignature: bufferToHex(bundle.pqSignature),
          },
        };
      }

      if (!signingKey.privateKeyBundle?.mlDsa65Seed) {
        throw new Error('pqc-strict signing requires a privateKeyBundle with mlDsa65Seed');
      }

      const mlDsa65Signature = signEventHashStrict(eventSigningHash, signingKey.privateKeyBundle);
      return {
        agentSignature: mlDsa65Signature,
        agentSignatureScheme: SIGNATURE_SCHEME_ML_DSA_65,
        agentSignatureBundle: {
          mlDsa65Signature: bufferToHex(mlDsa65Signature),
        },
      };
    }

    return {
      agentSignature: signEventHash(eventSigningHash, signingKey.privateKey),
      agentSignatureScheme: 0,
      agentSignatureBundle: null,
    };
  }

  /**
   * Append an event to the outbox with VES v1.0 signing
   * @param {Object} event - Event to append
   * @param {string} event.tenantId
   * @param {string} event.storeId
   * @param {string} event.entityType
   * @param {string} event.entityId
   * @param {string} event.eventType
   * @param {Object} event.payload
   * @param {string} event.sourceAgent
   * @param {string} [event.eventId] - Optional, generated if not provided
   * @param {string} [event.commandId] - Optional idempotency key
   * @param {number} [event.baseVersion] - Optional version for OCC
   * @param {string} [event.createdAt] - Optional ISO 8601 timestamp, used verbatim; generated if not provided
   * @param {Object} [options] - VES v1.0 options
   * @param {boolean} [options.encrypt=false] - Whether to encrypt payload
   * @param {Buffer} [options.recipientPublicKey] - X25519 public key for encryption
   * @param {Object} [options.recipientPublicKeyBundle] - Hybrid recipient public key bundle
   * @param {number} [options.recipientKeyId] - Recipient key identifier
   * @param {number} [options.vesVersion=1] - VES protocol version
   * @returns {Promise<number>} Local sequence number
   */
  async append(event, options = {}) {
    this.initialize();

    const vesVersion = options.vesVersion || 1;
    const eventId = event.eventId || this.generateEventId();
    // A caller that derives events from a durable record (e.g. a
    // kernel_outbox row) supplies its own timestamp, used verbatim, so a
    // replay reproduces the same signing preimage and signature.
    const createdAt = event.createdAt || new Date().toISOString();

    // Get signing key for agent
    const signingKey = await this.keyManager.getCurrentSigningKey(event.sourceAgent);
    if (!signingKey) {
      throw new Error(
        `No signing key found for agent ${event.sourceAgent}. Generate keys first with 'stateset-sync keys:generate'`,
      );
    }

    // Compute plaintext hash
    const initialPayloadPlainHash = computePayloadPlainHash(event.payload);
    const payloadJson = JSON.stringify(event.payload);

    // Handle encryption if requested
    if (options.encrypt) {
      if (!(await this.keyManager.getCurrentEncryptionKey(event.sourceAgent))) {
        throw new Error(`No encryption key found for agent ${event.sourceAgent}`);
      }
    }

    const { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash } =
      this._encryptPayloadForProfile(
        event.payload,
        {
          vesVersion,
          eventId,
          tenantId: event.tenantId,
          storeId: event.storeId,
          entityType: event.entityType,
          entityId: event.entityId,
          eventType: event.eventType,
          sourceAgentId: event.sourceAgent,
          agentKeyId: signingKey.keyId,
          createdAt,
          payloadPlainHash: initialPayloadPlainHash,
        },
        signingKey,
        options,
      );

    // Compute event signing hash per VES v1.0
    const eventSigningHash = computeEventSigningHash({
      vesVersion,
      tenantId: event.tenantId,
      storeId: event.storeId,
      eventId,
      sourceAgentId: event.sourceAgent,
      agentKeyId: signingKey.keyId,
      entityType: event.entityType,
      entityId: event.entityId,
      eventType: event.eventType,
      createdAt,
      payloadKind,
      payloadPlainHash,
      payloadCipherHash,
    });

    // Debug: log signing hash
    if (process.env.VES_DEBUG) {
      console.debug('[VES] Event signing:', {
        eventId,
        tenantId: event.tenantId,
        storeId: event.storeId,
        sourceAgentId: event.sourceAgent,
        agentKeyId: signingKey.keyId,
        entityType: event.entityType,
        entityId: event.entityId,
        eventType: event.eventType,
        createdAt,
        payloadKind,
        payloadPlainHash: bufferToHex(payloadPlainHash),
        payloadCipherHash: bufferToHex(payloadCipherHash),
        signingHash: bufferToHex(eventSigningHash),
      });
    }

    const { agentSignature, agentSignatureScheme, agentSignatureBundle } =
      this._signEventForProfile(eventSigningHash, signingKey);

    // Record key usage for rotation tracking (non-blocking)
    this._recordKeyUsageAndCheckRotation(
      event.sourceAgent,
      'signing',
      signingKey.keyId,
      signingKey,
    );

    const stmt = this.db.prepare(`
      INSERT INTO _ves_outbox (
        event_id, command_id, tenant_id, store_id,
        entity_type, entity_id, event_type,
        ves_version, payload, payload_kind, payload_encrypted,
        payload_plain_hash, payload_cipher_hash,
        agent_key_id, agent_signature, agent_signature_scheme, agent_signature_bundle,
        base_version, source_agent, created_at
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    `);

    const result = stmt.run(
      eventId,
      event.commandId || null,
      event.tenantId,
      event.storeId,
      event.entityType,
      event.entityId,
      event.eventType,
      vesVersion,
      payloadJson,
      payloadKind,
      payloadEncrypted ? JSON.stringify(payloadEncrypted) : null,
      bufferToHex(payloadPlainHash),
      bufferToHex(payloadCipherHash),
      signingKey.keyId,
      bufferToHex(agentSignature),
      agentSignatureScheme,
      agentSignatureBundle ? JSON.stringify(agentSignatureBundle) : null,
      event.baseVersion || null,
      event.sourceAgent,
      createdAt,
    );

    return result.lastInsertRowid;
  }

  /**
   * Append multiple events atomically with VES v1.0 signing
   * @param {Array<Object>} events
   * @param {string} [events[].createdAt] - Optional ISO 8601 timestamp, used verbatim; generated per-event if not provided
   * @param {Object} [options] - VES v1.0 options (applied to all events)
   * @param {boolean} [options.encrypt=false] - Whether to encrypt payloads
   * @param {Buffer} [options.recipientPublicKey] - X25519 public key for encryption
   * @param {Object} [options.recipientPublicKeyBundle] - Hybrid recipient public key bundle
   * @param {number} [options.recipientKeyId] - Recipient key identifier
   * @param {number} [options.vesVersion=1] - VES protocol version
   * @returns {Promise<Array<number>>} Local sequence numbers
   */
  async appendBatch(events, options = {}) {
    this.initialize();

    const vesVersion = options.vesVersion || 1;
    // Default timestamp shared across events that don't supply their own,
    // matching the existing single-batch-clock behaviour.
    const defaultCreatedAt = new Date().toISOString();

    // Pre-fetch signing keys for all unique agents
    const agentIds = [...new Set(events.map((e) => e.sourceAgent))];
    const signingKeys = new Map();

    for (const agentId of agentIds) {
      const signingKey = await this.keyManager.getCurrentSigningKey(agentId);
      if (!signingKey) {
        throw new Error(`No signing key found for agent ${agentId}`);
      }
      signingKeys.set(agentId, signingKey);

      if (options.encrypt) {
        if (!(await this.keyManager.getCurrentEncryptionKey(agentId))) {
          throw new Error(`No encryption key found for agent ${agentId}`);
        }
      }
    }

    const stmt = this.db.prepare(`
      INSERT INTO _ves_outbox (
        event_id, command_id, tenant_id, store_id,
        entity_type, entity_id, event_type,
        ves_version, payload, payload_kind, payload_encrypted,
        payload_plain_hash, payload_cipher_hash,
        agent_key_id, agent_signature, agent_signature_scheme, agent_signature_bundle,
        base_version, source_agent, created_at
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    `);

    const results = [];

    const transaction = this.db.transaction(() => {
      for (const event of events) {
        const eventId = event.eventId || this.generateEventId();
        // A caller-supplied createdAt is used verbatim so a replay
        // reproduces the same signing preimage and signature.
        const createdAt = event.createdAt || defaultCreatedAt;
        const signingKey = signingKeys.get(event.sourceAgent);

        // Compute plaintext hash
        const initialPayloadPlainHash = computePayloadPlainHash(event.payload);
        const payloadJson = JSON.stringify(event.payload);

        const { payloadKind, payloadEncrypted, payloadPlainHash, payloadCipherHash } =
          this._encryptPayloadForProfile(
            event.payload,
            {
              vesVersion,
              eventId,
              tenantId: event.tenantId,
              storeId: event.storeId,
              entityType: event.entityType,
              entityId: event.entityId,
              eventType: event.eventType,
              sourceAgentId: event.sourceAgent,
              agentKeyId: signingKey.keyId,
              createdAt,
              payloadPlainHash: initialPayloadPlainHash,
            },
            signingKey,
            options,
          );

        // Compute event signing hash
        const eventSigningHash = computeEventSigningHash({
          vesVersion,
          tenantId: event.tenantId,
          storeId: event.storeId,
          eventId,
          sourceAgentId: event.sourceAgent,
          agentKeyId: signingKey.keyId,
          entityType: event.entityType,
          entityId: event.entityId,
          eventType: event.eventType,
          createdAt,
          payloadKind,
          payloadPlainHash,
          payloadCipherHash,
        });

        const { agentSignature, agentSignatureScheme, agentSignatureBundle } =
          this._signEventForProfile(eventSigningHash, signingKey);

        const result = stmt.run(
          eventId,
          event.commandId || null,
          event.tenantId,
          event.storeId,
          event.entityType,
          event.entityId,
          event.eventType,
          vesVersion,
          payloadJson,
          payloadKind,
          payloadEncrypted ? JSON.stringify(payloadEncrypted) : null,
          bufferToHex(payloadPlainHash),
          bufferToHex(payloadCipherHash),
          signingKey.keyId,
          bufferToHex(agentSignature),
          agentSignatureScheme,
          agentSignatureBundle ? JSON.stringify(agentSignatureBundle) : null,
          event.baseVersion || null,
          event.sourceAgent,
          createdAt,
        );

        results.push(result.lastInsertRowid);
      }
    });

    transaction();
    return results;
  }

  /**
   * Get pending events (not yet synced)
   * @param {number} [limit=100] - Maximum events to return
   * @returns {Array<OutboxEvent>}
   */
  getPending(limit = 100) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_outbox
      WHERE sync_status = 'pending'
      ORDER BY local_seq ASC
      LIMIT ?
    `);

    const rows = stmt.all(limit);
    return rows.map(this._rowToEvent);
  }

  /**
   * Get event by event ID
   * @param {string} eventId
   * @returns {OutboxEvent|null}
   */
  getByEventId(eventId) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_outbox WHERE event_id = ?
    `);

    const row = stmt.get(eventId);
    return row ? this._rowToEvent(row, 'outbox') : null;
  }

  /**
   * Get events by entity
   * @param {string} entityType
   * @param {string} entityId
   * @returns {Array<OutboxEvent>}
   */
  getByEntityId(entityType, entityId) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_outbox
      WHERE entity_type = ? AND entity_id = ?
      ORDER BY local_seq ASC
    `);

    const rows = stmt.all(entityType, entityId);
    return rows.map((row) => this._rowToEvent(row, 'outbox'));
  }

  /**
   * Get pulled events from remote storage.
   * @param {number} [limit=1000] - Maximum events to return
   * @returns {Array<OutboxEvent>}
   */
  getPulledEvents(limit = 1000) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_pulled_events
      ORDER BY sequence_number DESC
      LIMIT ?
    `);

    const rows = stmt.all(limit);
    return rows.map((row) => this._rowToEvent(row, 'pulled'));
  }

  /**
   * Get pulled events for a specific entity from remote storage.
   * @param {string} entityType
   * @param {string} entityId
   * @param {number} [limit=1000]
   * @returns {Array<OutboxEvent>}
   */
  getPulledEventsByEntity(entityType, entityId, limit = 1000) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_pulled_events
      WHERE entity_type = ? AND entity_id = ?
      ORDER BY sequence_number ASC
      LIMIT ?
    `);

    const rows = stmt.all(entityType, entityId, limit);
    return rows.map((row) => this._rowToEvent(row, 'pulled'));
  }

  /**
   * Get a pulled event by event ID.
   * @param {string} eventId
   * @returns {OutboxEvent|null}
   */
  getPulledEventByEventId(eventId) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_pulled_events WHERE event_id = ?
    `);

    const row = stmt.get(eventId);
    return row ? this._rowToEvent(row, 'pulled') : null;
  }

  /**
   * Get a pulled event by sequence number.
   * @param {number} sequenceNumber
   * @returns {OutboxEvent|null}
   */
  getPulledEventBySequence(sequenceNumber) {
    this.initialize();

    const stmt = this.db.prepare(`
      SELECT * FROM _ves_pulled_events WHERE sequence_number = ?
    `);

    const row = stmt.get(sequenceNumber);
    return row ? this._rowToEvent(row, 'pulled') : null;
  }

  /**
   * Find a stored sync event in the outbox or pulled-event store.
   * @param {Object} params
   * @param {string} [params.eventId]
   * @param {number} [params.sequenceNumber]
   * @param {'auto'|'outbox'|'pulled'} [params.source='auto']
   * @returns {OutboxEvent|null}
   */
  findStoredEvent({ eventId, sequenceNumber, source = 'auto' }) {
    this.initialize();

    if (sequenceNumber !== undefined && sequenceNumber !== null) {
      return this.getPulledEventBySequence(sequenceNumber);
    }

    if (!eventId) {
      return null;
    }

    if (source === 'outbox') {
      return this.getByEventId(eventId);
    }

    if (source === 'pulled') {
      return this.getPulledEventByEventId(eventId);
    }

    return this.getByEventId(eventId) || this.getPulledEventByEventId(eventId);
  }

  /**
   * Mark events as synced
   * @param {Array<{localSeq: number, remoteSeq: number}>} acks
   */
  markSynced(acks) {
    this.initialize();

    const stmt = this.db.prepare(`
      UPDATE _ves_outbox
      SET sync_status = 'synced',
          remote_sequence = ?,
          rejection_reason = NULL,
          last_error = NULL,
          synced_at = datetime('now')
      WHERE local_seq = ?
    `);

    const transaction = this.db.transaction(() => {
      for (const { localSeq, remoteSeq } of acks) {
        stmt.run(remoteSeq, localSeq);
      }
    });

    transaction();
  }

  /**
   * Mark event as failed (retriable)
   * @param {number} localSeq
   * @param {string} error
   */
  markFailed(localSeq, error) {
    this.initialize();

    const stmt = this.db.prepare(`
      UPDATE _ves_outbox
      SET sync_status = 'failed',
          retry_count = retry_count + 1,
          last_error = ?
      WHERE local_seq = ?
    `);

    stmt.run(error, localSeq);
  }

  /**
   * Mark event as rejected (not retriable)
   * @param {number} localSeq
   * @param {string} reason
   */
  markRejected(localSeq, reason) {
    this.initialize();

    const stmt = this.db.prepare(`
      UPDATE _ves_outbox
      SET sync_status = 'rejected',
          rejection_reason = ?
      WHERE local_seq = ?
    `);

    stmt.run(reason, localSeq);
  }

  /**
   * Reset failed events to pending for retry
   * @returns {number} Number of events reset
   */
  retryFailed() {
    this.initialize();

    const stmt = this.db.prepare(`
      UPDATE _ves_outbox
      SET sync_status = 'pending'
      WHERE sync_status = 'failed'
    `);

    const result = stmt.run();
    return result.changes;
  }

  /**
   * Get outbox statistics
   * @returns {OutboxStats}
   */
  getStats() {
    this.initialize();

    const counts = this.db
      .prepare(
        `
      SELECT
        COUNT(*) as total,
        SUM(CASE WHEN sync_status = 'pending' THEN 1 ELSE 0 END) as pending,
        SUM(CASE WHEN sync_status = 'synced' THEN 1 ELSE 0 END) as synced,
        SUM(CASE WHEN sync_status = 'failed' THEN 1 ELSE 0 END) as failed,
        SUM(CASE WHEN sync_status = 'rejected' THEN 1 ELSE 0 END) as rejected
      FROM _ves_outbox
    `,
      )
      .get();

    const oldestPending = this.db
      .prepare(
        `
      SELECT created_at FROM _ves_outbox
      WHERE sync_status = 'pending'
      ORDER BY local_seq ASC
      LIMIT 1
    `,
      )
      .get();

    const lastSynced = this.db
      .prepare(
        `
      SELECT synced_at FROM _ves_outbox
      WHERE sync_status = 'synced'
      ORDER BY synced_at DESC
      LIMIT 1
    `,
      )
      .get();

    return {
      total: counts.total,
      pending: counts.pending ?? 0,
      synced: counts.synced ?? 0,
      failed: counts.failed ?? 0,
      rejected: counts.rejected ?? 0,
      oldestPending: oldestPending ? new Date(oldestPending.created_at) : null,
      lastSynced: lastSynced ? new Date(lastSynced.synced_at) : null,
    };
  }

  /**
   * Get count of pending events
   * @returns {number}
   */
  getPendingCount() {
    this.initialize();

    const result = this.db
      .prepare(
        `
      SELECT COUNT(*) as count FROM _ves_outbox WHERE sync_status = 'pending'
    `,
      )
      .get();

    return result.count;
  }

  /**
   * Prune old synced events
   * @param {number} olderThanDays
   * @returns {number} Number of events pruned
   */
  pruneOldEvents(olderThanDays) {
    this.initialize();

    const stmt = this.db.prepare(`
      DELETE FROM _ves_outbox
      WHERE sync_status = 'synced'
        AND synced_at < datetime('now', '-' || ? || ' days')
    `);

    const result = stmt.run(olderThanDays);
    return result.changes;
  }

  /**
   * Get sync state
   * @returns {SyncState}
   */
  getSyncState() {
    this.initialize();

    const getState = (key) => {
      const row = this.db.prepare('SELECT value FROM _ves_sync_state WHERE key = ?').get(key);
      return row ? row.value : null;
    };

    return {
      agentId: getState('agent_id') || crypto.randomUUID(),
      tenantId: getState('tenant_id'),
      storeId: getState('store_id'),
      lastPushedSequence: parseInt(getState('last_pushed_sequence') || '0', 10),
      lastPulledSequence: parseInt(getState('last_pulled_sequence') || '0', 10),
      headSequence: parseInt(getState('head_sequence') || '0', 10),
      lastSyncAt: getState('last_sync_at') ? new Date(getState('last_sync_at')) : null,
      lastPullAt: getState('last_pull_at') ? new Date(getState('last_pull_at')) : null,
    };
  }

  /**
   * Update sync state
   * @param {Partial<SyncState>} state
   */
  updateSyncState(state) {
    this.initialize();

    const stmt = this.db.prepare(`
      INSERT INTO _ves_sync_state (key, value, updated_at)
      VALUES (?, ?, datetime('now'))
      ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')
    `);

    const transaction = this.db.transaction(() => {
      if (state.agentId !== undefined) {
        stmt.run('agent_id', state.agentId);
      }
      if (state.tenantId !== undefined) {
        stmt.run('tenant_id', state.tenantId);
      }
      if (state.storeId !== undefined) {
        stmt.run('store_id', state.storeId);
      }
      if (state.lastPushedSequence !== undefined) {
        stmt.run('last_pushed_sequence', state.lastPushedSequence.toString());
      }
      if (state.lastPulledSequence !== undefined) {
        stmt.run('last_pulled_sequence', state.lastPulledSequence.toString());
      }
      if (state.headSequence !== undefined) {
        stmt.run('head_sequence', state.headSequence.toString());
      }
      if (state.lastSyncAt !== undefined) {
        stmt.run('last_sync_at', state.lastSyncAt.toISOString());
      }
      if (state.lastPullAt !== undefined) {
        stmt.run('last_pull_at', state.lastPullAt.toISOString());
      }
    });

    transaction();
  }

  /**
   * Store a pulled event from remote (VES v1.0).
   *
   * CALLERS MUST VERIFY THE AUTHOR SIGNATURE FIRST — see
   * `SyncEngine._persistVerified` in `sync/engine.js`, which resolves the
   * author's key through `PeerKeyDirectory` and calls
   * `client.verifyEventSignature` before it gets here. This method performs no
   * cryptographic verification. The property the receive path exists to hold is
   * that nothing unverified reaches `_ves_pulled_events`, and it is enforced at
   * the call sites, not here; an unverified write through this method breaks it
   * silently, for every reader, with no trace. Unverified events belong in
   * `storeQuarantinedEvents`.
   *
   * (No callers in `src`/`bin` — `storePulledEvents` is the batch path the
   * engine uses. Kept for single-record use, under the same obligation.)
   *
   * @param {Object} event - Sequenced event from remote, already verified
   */
  storePulledEvent(event) {
    this.storePulledEvents([event]);
  }

  /**
   * Store multiple pulled events (VES v1.0).
   *
   * CALLERS MUST VERIFY THE AUTHOR SIGNATURE FIRST — see
   * `SyncEngine._persistVerified` in `sync/engine.js`, which resolves the
   * author's key through `PeerKeyDirectory` and calls
   * `client.verifyEventSignature` before it gets here. This method performs no
   * cryptographic verification. The property the receive path exists to hold is
   * that nothing unverified reaches `_ves_pulled_events`, and it is enforced at
   * the call sites, not here; an unverified write through this method breaks it
   * silently, for every reader, with no trace. Unverified events belong in
   * `storeQuarantinedEvents`.
   *
   * Exact replays preserve the first row; conflicting identities throw
   * VES_EVENT_CONFLICT and roll back the batch. JSON fields compare canonically.
   * @param {Array<Object>} events - Sequenced events from remote, already verified
   */
  storePulledEvents(events) {
    this.initialize();

    const jsonColumns = new Set(['payload', 'payload_encrypted', 'agent_signature_bundle']);
    const lookup = this.db.prepare(
      'SELECT * FROM _ves_pulled_events WHERE sequence_number = ? OR event_id = ?',
    );
    let insert;
    const transaction = this.db.transaction(() => {
      for (const event of events) {
        if (!Number.isSafeInteger(event.sequenceNumber) || event.sequenceNumber < 0) {
          throw new Error('Received sequence number must be a nonnegative safe integer');
        }
        const row = {
          sequence_number: event.sequenceNumber,
          event_id: event.eventId,
          command_id: event.commandId || null,
          tenant_id: event.tenantId,
          store_id: event.storeId,
          entity_type: event.entityType,
          entity_id: event.entityId,
          event_type: event.eventType,
          ves_version: event.vesVersion || 1,
          payload: canonicalizeJson(event.payload),
          payload_kind: event.payloadKind || 0,
          payload_encrypted: event.payloadEncrypted
            ? canonicalizeJson(event.payloadEncrypted)
            : null,
          payload_plain_hash: event.payloadPlainHash,
          payload_cipher_hash: event.payloadCipherHash,
          agent_key_id: event.agentKeyId,
          agent_signature: event.agentSignature,
          agent_signature_scheme: event.agentSignatureScheme || 0,
          agent_signature_bundle: event.agentSignatureBundle
            ? canonicalizeJson(event.agentSignatureBundle)
            : null,
          base_version: event.baseVersion || null,
          created_at: event.createdAt,
          sequenced_at: event.sequencedAt,
          source_agent: event.sourceAgent,
        };
        const existing = lookup.all(event.sequenceNumber, event.eventId);
        if (existing.length) {
          const identical =
            existing.length === 1 &&
            Object.entries(row).every(([column, value]) => {
              const stored = existing[0][column];
              return (
                (jsonColumns.has(column) && stored !== null
                  ? canonicalizeJson(JSON.parse(stored))
                  : stored) === value
              );
            });
          if (!identical) {
            const error = new Error(
              'Received event conflicts with an immutable event ID or sequence',
            );
            error.code = 'VES_EVENT_CONFLICT';
            throw error;
          }
          continue; // Exact replay: keep the first receipt and pulled_at unchanged.
        }
        const columns = Object.keys(row);
        insert ??= this.db.prepare(
          `INSERT INTO _ves_pulled_events (${columns.join(', ')})
          VALUES (${columns.map(() => '?').join(', ')})`,
        );
        insert.run(...Object.values(row));
      }
    });
    transaction.immediate();
  }

  /**
   * Store events that failed verification. These are never returned by
   * getPulledEvents, so application reads cannot see unverified state.
   * @param {Array<Object>} events
   * @param {string} reason - one of {@link QUARANTINE_REASONS}
   */
  storeQuarantinedEvents(events, reason) {
    this.initialize();

    const stmt = this.db.prepare(`
      INSERT OR REPLACE INTO _ves_quarantined_events (
        event_id, sequence_number, command_id, tenant_id, store_id,
        entity_type, entity_id, event_type,
        ves_version, payload, payload_kind, payload_encrypted,
        payload_plain_hash, payload_cipher_hash,
        agent_key_id, agent_signature, agent_signature_scheme, agent_signature_bundle,
        base_version, created_at, sequenced_at, source_agent, reason
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    `);

    const transaction = this.db.transaction(() => {
      for (const event of events) {
        stmt.run(
          event.eventId,
          event.sequenceNumber,
          event.commandId || null,
          event.tenantId,
          event.storeId,
          event.entityType,
          event.entityId,
          event.eventType,
          event.vesVersion || 1,
          JSON.stringify(event.payload),
          event.payloadKind || 0,
          event.payloadEncrypted ? JSON.stringify(event.payloadEncrypted) : null,
          event.payloadPlainHash,
          event.payloadCipherHash,
          event.agentKeyId,
          event.agentSignature,
          event.agentSignatureScheme || 0,
          event.agentSignatureBundle ? JSON.stringify(event.agentSignatureBundle) : null,
          event.baseVersion ?? null,
          event.createdAt,
          event.sequencedAt,
          event.sourceAgent,
          reason,
        );
      }
    });

    transaction();
  }

  /**
   * Count quarantined events per reason.
   *
   * This is the honest count: `getQuarantinedEvents()` returns at most `limit`
   * rows, so counting its result saturates silently — 50,000 quarantined
   * events reported as exactly 1,000, which is the kind of fabricated number
   * this receive path exists to stop producing.
   *
   * @returns {Array<{reason: string, count: number}>}
   */
  getQuarantinedCountsByReason() {
    this.initialize();
    return this.db
      .prepare(
        `SELECT reason, COUNT(*) AS count FROM _ves_quarantined_events
         GROUP BY reason ORDER BY reason ASC`,
      )
      .all()
      .map((row) => ({ reason: row.reason, count: row.count }));
  }

  /**
   * Replace the stored reason for a quarantined event.
   *
   * The stored reason is the CURRENT diagnosis, and the newest one is what an
   * operator must act on: a `key_unresolved` that later re-verifies as
   * `signature_invalid` is a forgery, not a directory outage. `pull()` gets
   * this for free from `INSERT OR REPLACE`; anything that re-verifies in place
   * has to say so explicitly.
   *
   * @param {string} eventId
   * @param {string} reason - one of {@link QUARANTINE_REASONS}
   */
  updateQuarantineReason(eventId, reason) {
    this.initialize();
    this.db
      .prepare('UPDATE _ves_quarantined_events SET reason = ? WHERE event_id = ?')
      .run(reason, eventId);
  }

  /**
   * Get quarantined events. These must never be returned by getPulledEvents.
   * @param {number} [limit]
   * @param {number} [offset] - rows to skip, for paging through more than `limit`
   * @returns {Array<Object>}
   */
  getQuarantinedEvents(limit = 1000, offset = 0) {
    this.initialize();
    return this.db
      .prepare(
        `SELECT * FROM _ves_quarantined_events
         ORDER BY sequence_number ASC LIMIT ? OFFSET ?`,
      )
      .all(limit, offset)
      .map((row) => ({
        eventId: row.event_id,
        sequenceNumber: row.sequence_number,
        commandId: row.command_id,
        tenantId: row.tenant_id,
        storeId: row.store_id,
        entityType: row.entity_type,
        entityId: row.entity_id,
        eventType: row.event_type,
        vesVersion: row.ves_version,
        payload: JSON.parse(row.payload),
        payloadKind: row.payload_kind,
        payloadEncrypted: row.payload_encrypted ? JSON.parse(row.payload_encrypted) : null,
        payloadPlainHash: row.payload_plain_hash,
        payloadCipherHash: row.payload_cipher_hash,
        agentKeyId: row.agent_key_id,
        agentSignature: row.agent_signature,
        agentSignatureScheme: row.agent_signature_scheme,
        agentSignatureBundle: row.agent_signature_bundle
          ? JSON.parse(row.agent_signature_bundle)
          : null,
        baseVersion: row.base_version,
        createdAt: row.created_at,
        sequencedAt: row.sequenced_at,
        sourceAgent: row.source_agent,
        reason: row.reason,
        quarantinedAt: row.quarantined_at,
      }));
  }

  /** Retain a normalized receive record that the normal tables refused. */
  storeReceiveFailure(record, stage, reason, error) {
    this.initialize();
    if (!Number.isSafeInteger(record.sequenceNumber) || record.sequenceNumber < 0) {
      throw new Error('Cannot retain receive failure with an invalid sequence number');
    }
    this.db
      .prepare(
        `
      INSERT INTO _ves_receive_failures
        (sequence_number, event_id, record_json, stage, reason, error)
      VALUES (?, ?, ?, ?, ?, ?)
      ON CONFLICT(sequence_number) DO UPDATE SET
        event_id = excluded.event_id, record_json = excluded.record_json,
        stage = excluded.stage, reason = excluded.reason, error = excluded.error,
        retained_at = datetime('now')
      WHERE _ves_receive_failures.reason IS NOT 'event_identity_conflict'
    `,
      )
      .run(
        record.sequenceNumber,
        record.eventId ?? null,
        JSON.stringify(record),
        stage,
        reason,
        error,
      );
  }

  getReceiveFailures(limit = 100) {
    this.initialize();
    if (!Number.isSafeInteger(limit) || limit < 1 || limit > 10000) {
      throw new Error('Receive failure limit must be between 1 and 10000');
    }
    return this.db
      .prepare('SELECT * FROM _ves_receive_failures ORDER BY sequence_number LIMIT ?')
      .all(limit)
      .map((row) => ({ ...row, record: JSON.parse(row.record_json) }));
  }

  getReceiveFailureSummary() {
    this.initialize();
    return this.db
      .prepare(
        `
      SELECT COUNT(*) AS count, MIN(sequence_number) AS oldestSequence
      FROM _ves_receive_failures
    `,
      )
      .get();
  }

  /** Aggregate receive diagnostics without reading sensitive event payloads. */
  getReceiveSummary() {
    this.initialize();
    const verified = this.db
      .prepare('SELECT COUNT(*) AS count, MAX(sequence_number) AS head FROM _ves_pulled_events')
      .get();
    const quarantineReasons = this.getQuarantinedCountsByReason();
    return {
      verified: verified.count,
      verifiedHead: verified.head,
      quarantined: quarantineReasons.reduce((sum, entry) => sum + entry.count, 0),
      quarantineReasons,
      failures: this.getReceiveFailureSummary(),
    };
  }

  deleteReceiveFailure(sequenceNumber) {
    this.initialize();
    this.db
      .prepare(
        "DELETE FROM _ves_receive_failures WHERE sequence_number = ? AND reason IS NOT 'event_identity_conflict'",
      )
      .run(sequenceNumber);
  }

  /**
   * The reason one event is currently quarantined under, or null if it is not.
   *
   * Read before re-quarantining so an outage cannot overwrite a finding — see
   * {@link isQuarantineReasonDowngrade}.
   *
   * @param {string} eventId
   * @returns {string|null}
   */
  getQuarantineReason(eventId) {
    this.initialize();
    const row = this.db
      .prepare('SELECT reason FROM _ves_quarantined_events WHERE event_id = ?')
      .get(eventId);
    return row ? row.reason : null;
  }

  /**
   * Remove a quarantined event, typically after it has been promoted or discarded.
   * @param {string} eventId
   */
  deleteQuarantinedEvent(eventId) {
    this.initialize();
    this.db.prepare('DELETE FROM _ves_quarantined_events WHERE event_id = ?').run(eventId);
  }

  /**
   * Get cached signing keys for a peer agent.
   * @param {string} agentId
   * @returns {Array<Object>}
   */
  getPeerKeys(agentId) {
    this.initialize();
    return this.db
      .prepare('SELECT * FROM _ves_peer_keys WHERE agent_id = ? ORDER BY key_id ASC')
      .all(agentId)
      .map((row) => ({
        keyId: row.key_id,
        algorithm: row.algorithm,
        publicKey: row.public_key,
        publicKeyBundle: row.public_key_bundle ? JSON.parse(row.public_key_bundle) : null,
        validFrom: row.valid_from,
        validTo: row.valid_to,
        revokedAt: row.revoked_at,
        fetchedAt: row.fetched_at,
      }));
  }

  /**
   * Upsert cached signing keys for a peer agent.
   * @param {string} agentId
   * @param {Array<Object>} keys
   * @param {string} fetchedAt - ISO timestamp
   */
  upsertPeerKeys(agentId, keys, fetchedAt) {
    this.initialize();
    const stmt = this.db.prepare(`
      INSERT OR REPLACE INTO _ves_peer_keys (
        agent_id, key_id, algorithm, public_key, public_key_bundle,
        valid_from, valid_to, revoked_at, fetched_at
      ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
    `);
    const transaction = this.db.transaction(() => {
      for (const key of keys) {
        stmt.run(
          agentId,
          key.keyId,
          key.algorithm,
          key.publicKey,
          key.publicKeyBundle ? JSON.stringify(key.publicKeyBundle) : null,
          key.validFrom || null,
          key.validTo || null,
          key.revokedAt || null,
          fetchedAt,
        );
      }
    });
    transaction();
  }

  /**
   * Get a trust-on-first-use pin for a peer agent's key.
   * @param {string} agentId
   * @param {number} keyId
   * @returns {{publicKey: string, pinnedAt: string}|null}
   */
  getPeerKeyPin(agentId, keyId) {
    this.initialize();
    const row = this.db
      .prepare(
        'SELECT public_key, pinned_at FROM _ves_peer_key_pins WHERE agent_id = ? AND key_id = ?',
      )
      .get(agentId, keyId);
    return row ? { publicKey: row.public_key, pinnedAt: row.pinned_at } : null;
  }

  /**
   * Pin a peer agent's key (trust-on-first-use). No-op if already pinned.
   * @param {string} agentId
   * @param {number} keyId
   * @param {string} publicKey
   */
  pinPeerKey(agentId, keyId, publicKey) {
    this.initialize();
    this.db
      .prepare(
        'INSERT OR IGNORE INTO _ves_peer_key_pins (agent_id, key_id, public_key) VALUES (?, ?, ?)',
      )
      .run(agentId, keyId, publicKey);
  }

  /**
   * List every pinned peer key (trust-on-first-use).
   * @returns {Array<{agentId: string, keyId: number, publicKey: string, pinnedAt: string}>}
   */
  getPeerKeyPins() {
    this.initialize();
    return this.db
      .prepare(
        'SELECT agent_id, key_id, public_key, pinned_at FROM _ves_peer_key_pins ORDER BY agent_id, key_id',
      )
      .all()
      .map((row) => ({
        agentId: row.agent_id,
        keyId: row.key_id,
        publicKey: row.public_key,
        pinnedAt: row.pinned_at,
      }));
  }

  /**
   * Get entity version for optimistic concurrency
   * @param {string} tenantId
   * @param {string} storeId
   * @param {string} entityType
   * @param {string} entityId
   * @returns {number|null}
   */
  getEntityVersion(tenantId, storeId, entityType, entityId) {
    this.initialize();

    const row = this.db
      .prepare(
        `
      SELECT version FROM _ves_entity_versions
      WHERE tenant_id = ? AND store_id = ? AND entity_type = ? AND entity_id = ?
    `,
      )
      .get(tenantId, storeId, entityType, entityId);

    return row ? row.version : null;
  }

  /**
   * Update entity version
   * @param {string} tenantId
   * @param {string} storeId
   * @param {string} entityType
   * @param {string} entityId
   * @param {number} newVersion
   */
  updateEntityVersion(tenantId, storeId, entityType, entityId, newVersion) {
    this.initialize();

    const stmt = this.db.prepare(`
      INSERT INTO _ves_entity_versions (tenant_id, store_id, entity_type, entity_id, version, updated_at)
      VALUES (?, ?, ?, ?, ?, datetime('now'))
      ON CONFLICT(tenant_id, store_id, entity_type, entity_id)
      DO UPDATE SET version = excluded.version, updated_at = datetime('now')
    `);

    stmt.run(tenantId, storeId, entityType, entityId, newVersion);
  }

  /**
   * Durably record a verified dual-family PQ hard-finality checkpoint
   * (`VES_PQ_FINALITY_SHA384_V1`), enforcing strict epoch monotonicity,
   * SHA-384 chain continuity, and equivocation protection inside a transaction.
   *
   * @param {{
   *   checkpoint: Object,
   *   checkpointSha384: string,
   *   verifiedWitnesses: string[],
   *   verifiedFamilies: string[],
   * }} record
   */
  recordPqFinalityCheckpoint(record) {
    this.initialize();
    const cp = record.checkpoint;
    const epoch = Number(cp.epoch);
    const tenantId = String(cp.tenant_id ?? cp.tenantId);
    const storeId = String(cp.store_id ?? cp.storeId);
    const startSequence = Number(cp.start_sequence ?? cp.startSequence);
    const endSequence = Number(cp.end_sequence ?? cp.endSequence);
    const checkpointSha384 = String(record.checkpointSha384).toLowerCase();
    const previousRaw = cp.previous_checkpoint_sha384 ?? cp.previousCheckpointSha384 ?? null;
    const previousSha384 = previousRaw ? String(previousRaw).toLowerCase() : null;

    return this.db.transaction(() => {
      const existingAtEpoch = this.db
        .prepare('SELECT * FROM _ves_pq_finality_checkpoints WHERE epoch = ?')
        .get(epoch);
      if (existingAtEpoch) {
        if (String(existingAtEpoch.checkpoint_sha384).toLowerCase() === checkpointSha384) {
          return this._rowToPqFinality(existingAtEpoch);
        }
        throw new Error(
          `PQ finality equivocation detected at epoch ${epoch}: stored ${existingAtEpoch.checkpoint_sha384} != incoming ${checkpointSha384}`,
        );
      }

      const latest = this.db
        .prepare('SELECT * FROM _ves_pq_finality_checkpoints ORDER BY epoch DESC LIMIT 1')
        .get();
      if (latest) {
        if (tenantId !== latest.tenant_id || storeId !== latest.store_id) {
          throw new Error(
            `PQ finality scope mismatch: expected (${latest.tenant_id}, ${latest.store_id}), got (${tenantId}, ${storeId})`,
          );
        }
        if (epoch <= latest.epoch) {
          throw new Error(
            `PQ finality epoch must strictly advance: incoming ${epoch} <= latest ${latest.epoch}`,
          );
        }
        if (startSequence <= latest.end_sequence) {
          throw new Error(
            `PQ finality sequence range overlaps prior finalized epoch: start ${startSequence} <= latest end ${latest.end_sequence}`,
          );
        }
        const expectedPrev = String(latest.checkpoint_sha384).toLowerCase();
        if (!previousSha384 || previousSha384 !== expectedPrev) {
          throw new Error(
            `PQ finality chain mismatch at epoch ${epoch}: expected previous_checkpoint_sha384=${expectedPrev}, got ${previousSha384 ?? 'null'}`,
          );
        }
      } else if (previousSha384) {
        throw new Error(
          `Initial PQ finality epoch ${epoch} must not reference a missing previous_checkpoint_sha384`,
        );
      }

      this.db
        .prepare(
          `INSERT INTO _ves_pq_finality_checkpoints (
            epoch, tenant_id, store_id, start_sequence, end_sequence,
            checkpoint_sha384, previous_checkpoint_sha384,
            verified_witnesses_json, verified_families_json, checkpoint_json, verified_at
          ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, datetime('now'))`,
        )
        .run(
          epoch,
          tenantId,
          storeId,
          startSequence,
          endSequence,
          checkpointSha384,
          previousSha384,
          JSON.stringify(record.verifiedWitnesses ?? []),
          JSON.stringify(record.verifiedFamilies ?? []),
          JSON.stringify(cp),
        );

      const upsertState = this.db.prepare(`
        INSERT INTO _ves_sync_state (key, value, updated_at) VALUES (?, ?, datetime('now'))
        ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')
      `);
      upsertState.run('finalized_epoch', String(epoch));
      upsertState.run('finalized_sequence', String(endSequence));

      const inserted = this.db
        .prepare('SELECT * FROM _ves_pq_finality_checkpoints WHERE epoch = ?')
        .get(epoch);
      return this._rowToPqFinality(inserted);
    })();
  }

  /**
   * List all durably anchored PQ hard-finality checkpoints ordered by epoch ascending.
   */
  getPqFinalityCheckpoints() {
    this.initialize();
    const rows = this.db
      .prepare('SELECT * FROM _ves_pq_finality_checkpoints ORDER BY epoch ASC')
      .all();
    return rows.map((row) => this._rowToPqFinality(row));
  }

  /**
   * Return the highest-epoch durably anchored PQ hard-finality checkpoint, or null.
   */
  getLatestPqFinalityCheckpoint() {
    this.initialize();
    const row = this.db
      .prepare('SELECT * FROM _ves_pq_finality_checkpoints ORDER BY epoch DESC LIMIT 1')
      .get();
    return row ? this._rowToPqFinality(row) : null;
  }

  /**
   * Return true iff `sequence` is covered by a durably anchored dual-family PQ finality checkpoint.
   * @param {number} sequence
   * @returns {boolean}
   */
  isSequencePqFinalized(sequence) {
    if (!Number.isInteger(sequence) || sequence < 1) return false;
    const latest = this.getLatestPqFinalityCheckpoint();
    return Boolean(latest && sequence <= latest.endSequence);
  }

  /**
   * Convert a `_ves_pq_finality_checkpoints` row into a camelCase record.
   * @private
   */
  _rowToPqFinality(row) {
    return {
      epoch: row.epoch,
      tenantId: row.tenant_id,
      storeId: row.store_id,
      startSequence: row.start_sequence,
      endSequence: row.end_sequence,
      checkpointSha384: row.checkpoint_sha384,
      previousCheckpointSha384: row.previous_checkpoint_sha384 ?? null,
      verifiedWitnesses: JSON.parse(row.verified_witnesses_json),
      verifiedFamilies: JSON.parse(row.verified_families_json),
      checkpoint: JSON.parse(row.checkpoint_json),
      verifiedAt: row.verified_at,
    };
  }

  /**
   * Convert database row to OutboxEvent
   * @private
   */
  _rowToEvent(row, source = 'outbox') {
    return {
      source,
      localSeq: row.local_seq,
      sequenceNumber: row.sequence_number ?? null,
      eventId: row.event_id,
      commandId: row.command_id,
      tenantId: row.tenant_id,
      storeId: row.store_id,
      entityType: row.entity_type,
      entityId: row.entity_id,
      eventType: row.event_type,
      payload: JSON.parse(row.payload),
      // VES v1.0 fields
      vesVersion: row.ves_version,
      payloadKind: row.payload_kind,
      payloadEncrypted: row.payload_encrypted ? JSON.parse(row.payload_encrypted) : null,
      payloadPlainHash: row.payload_plain_hash,
      payloadCipherHash: row.payload_cipher_hash,
      agentKeyId: row.agent_key_id,
      agentSignature: row.agent_signature,
      agentSignatureScheme: row.agent_signature_scheme ?? 0,
      agentSignatureBundle: row.agent_signature_bundle
        ? JSON.parse(row.agent_signature_bundle)
        : null,
      // Metadata
      baseVersion: row.base_version,
      sourceAgent: row.source_agent,
      // Signed timestamps are byte-sensitive; Date is retained for display compatibility.
      createdAtRaw: row.created_at,
      createdAt: row.created_at ? new Date(row.created_at) : null,
      sequencedAt: row.sequenced_at ? new Date(row.sequenced_at) : null,
      // Sync tracking
      syncStatus: row.sync_status ?? null,
      remoteSequence: row.remote_sequence,
      syncedAt: row.synced_at ? new Date(row.synced_at) : null,
      rejectionReason: row.rejection_reason ?? null,
      retryCount: row.retry_count ?? 0,
      lastError: row.last_error ?? null,
    };
  }
}

/**
 * Create an Outbox instance with VES v1.0 support
 * @param {import('better-sqlite3').Database} db
 * @param {Object} [options] - Configuration options
 * @param {string} [options.configDir='.stateset'] - Config directory for keys
 * @param {import('./keys.js').AgentKeyManager} [options.keyManager] - Key manager instance
 * @param {'legacy' | 'hybrid' | 'pqc-strict'} [options.securityProfile='legacy'] - PQ migration profile
 * @returns {Outbox}
 */
export function createOutbox(db, options = {}) {
  const outbox = new Outbox(db, options);
  outbox.initialize();
  return outbox;
}
