//! Durable event records emitted atomically with commerce mutations.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha384};
use stateset_core::{CommandEnvelope, CommerceError, Result};
use stateset_crypto::state_proof::StateProofSecurityPolicy;
use uuid::Uuid;

/// Event waiting for reliable publication to downstream consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelOutboxEvent {
    pub id: Uuid,
    pub event_type: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub payload: Value,
    pub command_id: Option<Uuid>,
    pub idempotency_key: Option<String>,
    pub principal_type: Option<String>,
    pub principal_id: Option<String>,
    pub correlation_id: Option<Uuid>,
    pub causation_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
    pub attempts: u32,
    pub last_error: Option<String>,
    /// Opaque token for this claim, including a worker label and random nonce.
    /// Pass the returned value to settlement APIs; a worker label alone is insufficient.
    pub lease_owner: Option<String>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub next_attempt_at: Option<DateTime<Utc>>,
    pub dead_lettered_at: Option<DateTime<Utc>>,
    /// Which tier produced this fact: `governed` (a kernel command, with
    /// policy, budget and a sealed receipt) or `recorded` (an ordinary
    /// mutation, fact only).
    pub tier: String,
}

/// A fact emitted by an ordinary mutation, carrying no governance metadata.
#[derive(Debug, Clone)]
pub struct RecordedFact<'a> {
    pub event_type: &'a str,
    pub aggregate_type: &'a str,
    pub aggregate_id: &'a str,
    pub payload: Value,
}

/// Durable idempotency record containing a serialized execution receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelReceiptRecord {
    pub command_id: Uuid,
    pub idempotency_key: String,
    pub command_type: String,
    pub contract_version: String,
    /// SHA-256 of the semantic request fields bound to the idempotency key.
    pub request_hash: String,
    pub status: String,
    pub receipt: Value,
    pub created_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
}

/// Operational snapshot of durable event delivery state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelOutboxHealth {
    pub ready: u64,
    pub leased: u64,
    pub delayed: u64,
    pub dead_lettered: u64,
    pub published: u64,
}

/// Summary of one outbox delivery relay batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxRelayOutcome {
    pub claimed: usize,
    pub published: usize,
    pub retried: usize,
    pub dead_lettered: usize,
}

/// Compute a bounded exponential retry delay (`base_seconds * 2^attempts`)
/// clamped to `max_seconds`, never overflowing or exceeding `i32::MAX`.
#[must_use]
pub const fn exponential_backoff_seconds(
    attempts: u32,
    base_seconds: u32,
    max_seconds: u32,
) -> u32 {
    let cap = if max_seconds > i32::MAX as u32 { i32::MAX as u32 } else { max_seconds };
    let base = if base_seconds > cap { cap } else { base_seconds };
    if base == 0 || cap == 0 {
        return 0;
    }
    let shift = if attempts >= 31 { 31 } else { attempts };
    let multiplier = 1_u64 << shift;
    let scaled = (base as u64).saturating_mul(multiplier);
    if scaled >= cap as u64 { cap } else { scaled as u32 }
}

/// Backend-neutral consumer and operator API for the durable `kernel_outbox`.
///
/// Both SQLite (`SqliteKernelOutboxRepository`) and PostgreSQL
/// (`PgKernelOutboxRepository`) implement this trait so relay workers,
/// `Commerce::outbox()`, and HTTP operator endpoints run identically on either
/// backend.
pub trait KernelOutboxRepository: Send + Sync {
    /// Return unpublished, non-dead-lettered events ready for delivery.
    fn pending(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>>;

    /// Atomically claim deliverable events with a lease owned by a fresh opaque
    /// `lease_owner` token.
    fn claim_pending(
        &self,
        worker_id: &str,
        limit: u32,
        lease_seconds: u32,
    ) -> Result<Vec<KernelOutboxEvent>>;

    /// Acknowledge a leased event using its returned `lease_owner` token.
    fn mark_published_by(&self, id: Uuid, lease_token: &str) -> Result<bool>;

    /// Release a failed lease, schedule a backoff retry, or dead-letter after
    /// `max_attempts`.
    fn record_failure_by(
        &self,
        id: Uuid,
        lease_token: &str,
        error: &str,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> Result<bool>;

    /// Inspect dead-lettered events in deterministic order.
    fn dead_letters(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>>;

    /// Return a dead-lettered event to the ready queue.
    fn redrive_dead_letter(&self, id: Uuid, reset_attempts: bool) -> Result<bool>;

    /// Count ready, leased, delayed, dead-lettered, and published events.
    fn delivery_health(&self) -> Result<KernelOutboxHealth>;

    /// Acknowledge an unleased, never-scheduled event.
    fn mark_published(&self, id: Uuid) -> Result<()>;

    /// Record failure for an unleased, never-scheduled event.
    fn record_failure(&self, id: Uuid, error: &str) -> Result<()>;
}

/// Result of independently recomputing the append-only receipt audit chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAuditVerification {
    pub valid: bool,
    pub entries: u64,
    pub head_hash: Option<String>,
    pub first_invalid_sequence: Option<i64>,
}

/// Portable audit-chain checkpoint intended for publication outside the
/// commerce database (transparency log, object store, ledger, or notarizer).
/// Keeping this document externally makes later database rewrites detectable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAuditCheckpoint {
    pub contract_version: String,
    pub algorithm: String,
    pub entries: u64,
    pub head_hash: Option<String>,
    pub generated_at: DateTime<Utc>,
    /// SHA-256/JCS digest of every preceding checkpoint field.
    pub checkpoint_hash: String,
}

/// One exported row of the append-only receipt audit chain.
///
/// `receipt` is the sealed-chain copy: the execution receipt with its
/// `audit_hash` field set to `null`, exactly as stored in
/// `kernel_receipt_audit_log` and hashed by the chain computation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAuditBundleEntry {
    pub sequence: i64,
    pub request_hash: String,
    pub previous_audit_hash: Option<String>,
    pub audit_hash: String,
    pub receipt: Value,
}

/// Portable, database-free export of the full receipt audit chain plus a
/// checkpoint binding its length and head. Verify with
/// [`verify_audit_bundle`]; see `docs/src/trust-kernel.md` for the frozen
/// v1 contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAuditBundle {
    pub contract_version: String,
    pub algorithm: String,
    pub entries: Vec<KernelAuditBundleEntry>,
    pub checkpoint: KernelAuditCheckpoint,
}

/// Assemble a bundle from ordered audit entries and a verification of the
/// same chain. Refuses to bundle an invalid chain.
pub(crate) fn build_audit_bundle(
    entries: Vec<KernelAuditBundleEntry>,
    verification: &KernelAuditVerification,
) -> std::result::Result<KernelAuditBundle, String> {
    let checkpoint = build_audit_checkpoint(verification)?;
    if checkpoint.entries != u64::try_from(entries.len()).unwrap_or(u64::MAX) {
        return Err("audit bundle entries do not match the verified chain length".into());
    }
    Ok(KernelAuditBundle {
        contract_version: "1.0".into(),
        algorithm: "sha256-jcs-v1".into(),
        entries,
        checkpoint,
    })
}

/// Verify an exported audit bundle without any database access.
///
/// Pure and deterministic: the same bundle always yields the same verdict.
/// Unsupported contract versions or algorithms are a validation error,
/// never a `valid` result. Any alteration, reordering, duplication,
/// truncation, extension, or checkpoint substitution yields
/// `valid: false`. Sequences must strictly increase; gaps are legal (a
/// rolled-back append may consume a sequence value).
pub fn verify_audit_bundle(bundle: &KernelAuditBundle) -> Result<KernelAuditVerification> {
    if bundle.contract_version != "1.0" || bundle.algorithm != "sha256-jcs-v1" {
        return Err(CommerceError::ValidationError(format!(
            "unsupported audit bundle contract {} / algorithm {}",
            bundle.contract_version, bundle.algorithm
        )));
    }
    let mut previous: Option<String> = None;
    let mut last_sequence: Option<i64> = None;
    let mut entries = 0_u64;
    for entry in &bundle.entries {
        entries += 1;
        let computed = receipt_audit_hash(previous.as_deref(), &entry.request_hash, &entry.receipt)
            .map_err(CommerceError::DatabaseError)?;
        if last_sequence.is_some_and(|last| entry.sequence <= last)
            || entry.previous_audit_hash != previous
            || entry.audit_hash != computed
        {
            return Ok(KernelAuditVerification {
                valid: false,
                entries,
                head_hash: previous,
                first_invalid_sequence: Some(entry.sequence),
            });
        }
        last_sequence = Some(entry.sequence);
        previous = Some(entry.audit_hash.clone());
    }
    let checkpoint = &bundle.checkpoint;
    let checkpoint_hash_valid =
        audit_checkpoint_hash_is_valid(checkpoint).map_err(CommerceError::ValidationError)?;
    if checkpoint.contract_version != bundle.contract_version
        || checkpoint.algorithm != bundle.algorithm
        || !checkpoint_hash_valid
        || checkpoint.entries != entries
        || checkpoint.head_hash != previous
    {
        return Ok(KernelAuditVerification {
            valid: false,
            entries,
            head_hash: previous,
            first_invalid_sequence: Some(last_sequence.unwrap_or(0)),
        });
    }
    Ok(KernelAuditVerification {
        valid: true,
        entries,
        head_hash: previous,
        first_invalid_sequence: None,
    })
}

/// A verified dual-family post-quantum hard finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`)
/// durably anchored in `kernel_pq_finality_checkpoints`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchoredPqFinalityCheckpoint {
    pub epoch: u64,
    pub tenant_id: String,
    pub store_id: String,
    pub start_sequence: u64,
    pub end_sequence: u64,
    pub merkle_root_sha384: String,
    pub previous_checkpoint_sha384: Option<String>,
    pub checkpoint_sha384: String,
    pub quorum_threshold: u32,
    pub require_dual_family: bool,
    pub verified_witnesses: Vec<String>,
    pub verified_families: Vec<String>,
    pub checkpoint_json: Value,
    pub anchored_at: DateTime<Utc>,
}

/// Outcome of anchoring a dual-family PQ hard finality checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqFinalityAnchorResult {
    pub record: AnchoredPqFinalityCheckpoint,
    /// `true` when the identical checkpoint for this epoch was already durably anchored.
    pub idempotent_replay: bool,
}

/// Pure backend-neutral continuity & equivocation check used identically by
/// SQLite and PostgreSQL transactions before inserting into
/// `kernel_pq_finality_checkpoints`.
///
/// Returns `Ok(Some(existing))` for an exact idempotent replay, `Ok(None)` when
/// the caller should insert `candidate`, or `Err(CommerceError::Conflict(_))`
/// on equivocation, scope mismatch, epoch regression, sequence regression, or
/// broken `previous_checkpoint_sha384` link.
pub(crate) fn validate_pq_finality_anchor(
    candidate: &AnchoredPqFinalityCheckpoint,
    existing_same_epoch: Option<AnchoredPqFinalityCheckpoint>,
    latest: Option<&AnchoredPqFinalityCheckpoint>,
) -> Result<Option<AnchoredPqFinalityCheckpoint>> {
    if let Some(existing) = existing_same_epoch {
        if existing.checkpoint_sha384.eq_ignore_ascii_case(&candidate.checkpoint_sha384)
            && existing.tenant_id == candidate.tenant_id
            && existing.store_id == candidate.store_id
            && existing.start_sequence == candidate.start_sequence
            && existing.end_sequence == candidate.end_sequence
        {
            return Ok(Some(existing));
        }
        return Err(CommerceError::Conflict(format!(
            "PQ finality equivocation detected at epoch {}: anchored digest {} conflicts with {}",
            candidate.epoch, existing.checkpoint_sha384, candidate.checkpoint_sha384
        )));
    }

    if let Some(prev) = latest {
        if candidate.tenant_id != prev.tenant_id || candidate.store_id != prev.store_id {
            return Err(CommerceError::Conflict(format!(
                "PQ finality scope mismatch: anchored ({}, {}), got ({}, {})",
                prev.tenant_id, prev.store_id, candidate.tenant_id, candidate.store_id
            )));
        }
        if candidate.epoch <= prev.epoch {
            return Err(CommerceError::Conflict(format!(
                "PQ finality epoch regression: latest anchored epoch is {}, got {}",
                prev.epoch, candidate.epoch
            )));
        }
        if candidate.start_sequence <= prev.end_sequence {
            return Err(CommerceError::Conflict(format!(
                "PQ finality sequence regression: latest anchored end_sequence is {}, got start_sequence {}",
                prev.end_sequence, candidate.start_sequence
            )));
        }
        let expected_prev = prev.checkpoint_sha384.as_str();
        let actual_prev = candidate.previous_checkpoint_sha384.as_deref().unwrap_or_default();
        if !actual_prev.eq_ignore_ascii_case(expected_prev) {
            return Err(CommerceError::Conflict(format!(
                "PQ finality chain mismatch at epoch {}: expected previous_checkpoint_sha384 {}, got {}",
                candidate.epoch,
                expected_prev,
                if actual_prev.is_empty() { "null" } else { actual_prev }
            )));
        }
    }

    Ok(None)
}

/// An audit checkpoint carrying an Ed25519 signature by its operator.
///
/// The unsigned checkpoint proves internal consistency. This wrapper also
/// proves origin: who sealed this history, under which key. Verification
/// never trusts signer identity taken from the wrapper alone; the key,
/// its signer binding, validity window, and revocation state all come
/// from the operator-owned registry passed to
/// [`verify_signed_checkpoint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedKernelAuditCheckpoint {
    pub checkpoint: KernelAuditCheckpoint,
    pub signer_id: String,
    pub key_id: String,
    pub algorithm: String,
    /// Lowercase hex Ed25519 signature over the checkpoint signing hash.
    pub signature: String,
}

/// Operator-owned identity and lifecycle of a checkpoint verification key.
/// Rotation overlap is supported by registering multiple live keys for the
/// same signer under different key ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointKey {
    pub signer_id: String,
    pub public_key: [u8; 32],
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    /// Revocation is immediate, including checkpoints signed before it.
    pub revoked: bool,
}

/// Serializable form of one checkpoint verification key.
///
/// Public keys are lowercase hex in registry documents so an operator can
/// publish, diff, and pin the same registry across Rust, `JavaScript`, and
/// external implementations without language-specific byte-array encodings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointKeyRecord {
    pub signer_id: String,
    pub public_key_hex: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked: bool,
}

/// Portable operator-owned registry of checkpoint verification keys.
///
/// The document itself is not trusted. Its value is distribution: a verifier
/// obtains and pins it through its own operator channel, then uses it with
/// [`verify_signed_checkpoint`]. Rotation is represented by multiple key ids
/// for the same signer. Revocation is represented by publishing a new
/// registry version with `revoked: true`; this format does not define a
/// hosted discovery or transparency service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointKeyRegistry {
    pub version: String,
    pub keys: BTreeMap<String, CheckpointKeyRecord>,
}

impl CheckpointKeyRegistry {
    /// Convert the portable registry into verification keys.
    ///
    /// Fails closed on unsupported versions, blank key or signer ids,
    /// malformed public keys, and inverted validity windows.
    pub fn trusted_keys(&self) -> Result<BTreeMap<String, CheckpointKey>> {
        if self.version != "1.0" {
            return Err(CommerceError::ValidationError(format!(
                "unsupported checkpoint key registry version {}",
                self.version
            )));
        }
        let mut trusted = BTreeMap::new();
        for (key_id, record) in &self.keys {
            if key_id.trim().is_empty() || record.signer_id.trim().is_empty() {
                return Err(CommerceError::ValidationError(
                    "checkpoint key registry contains a blank key or signer id".into(),
                ));
            }
            if record.valid_from > record.valid_until {
                return Err(CommerceError::ValidationError(format!(
                    "checkpoint key {key_id} has an inverted validity window"
                )));
            }
            let public_key_bytes = hex::decode(&record.public_key_hex).map_err(|error| {
                CommerceError::ValidationError(format!(
                    "checkpoint key {key_id} has invalid public_key_hex: {error}"
                ))
            })?;
            let public_key = <[u8; 32]>::try_from(public_key_bytes.as_slice()).map_err(|_| {
                CommerceError::ValidationError(format!(
                    "checkpoint key {key_id} public_key_hex must decode to 32 bytes"
                ))
            })?;
            // Reject byte strings that are not Ed25519 points at load time,
            // rather than carrying an unusable key into verification.
            ed25519_dalek::VerifyingKey::from_bytes(&public_key).map_err(|error| {
                CommerceError::ValidationError(format!(
                    "checkpoint key {key_id} is not a valid Ed25519 public key: {error}"
                ))
            })?;
            trusted.insert(
                key_id.clone(),
                CheckpointKey {
                    signer_id: record.signer_id.clone(),
                    public_key,
                    valid_from: record.valid_from,
                    valid_until: record.valid_until,
                    revoked: record.revoked,
                },
            );
        }
        Ok(trusted)
    }

    /// Verify a signed checkpoint against this registry.
    #[must_use]
    pub fn verify(
        &self,
        signed: &SignedKernelAuditCheckpoint,
        required_signer: &str,
        now: DateTime<Utc>,
    ) -> bool {
        self.trusted_keys()
            .is_ok_and(|keys| verify_signed_checkpoint(signed, &keys, required_signer, now))
    }
}

/// Parse a portable checkpoint key registry from JSON.
pub fn parse_checkpoint_key_registry(raw: &str) -> Result<CheckpointKeyRegistry> {
    let registry: CheckpointKeyRegistry = serde_json::from_str(raw)
        .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
    registry.trusted_keys()?;
    Ok(registry)
}

/// Canonical digest signed for a checkpoint: SHA-256 over the JCS encoding
/// of the full checkpoint, including its `checkpoint_hash`.
pub fn checkpoint_signing_hash(
    checkpoint: &KernelAuditCheckpoint,
) -> std::result::Result<[u8; 32], String> {
    let canonical = serde_jcs::to_vec(checkpoint).map_err(|error| error.to_string())?;
    Ok(Sha256::digest(canonical).into())
}

/// Canonical CNSA 2.0 digest signed for a post-quantum checkpoint: full 48-byte
/// `SHA-384` over the JCS encoding of the checkpoint (zero truncation).
pub fn checkpoint_signing_hash_sha384(
    checkpoint: &KernelAuditCheckpoint,
) -> std::result::Result<[u8; 48], String> {
    let canonical = serde_jcs::to_vec(checkpoint).map_err(|error| error.to_string())?;
    Ok(Sha384::digest(canonical).into())
}

/// Classical Ed25519 checkpoint algorithm identifier.
pub const CHECKPOINT_ALG_ED25519: &str = "ed25519";
/// CNSA 2.0 Level 5 pure FIPS 204 `ML-DSA-87` checkpoint algorithm over full 48-byte `SHA-384`.
pub const CHECKPOINT_ALG_MLDSA87_SHA384: &str = "mldsa87-sha384";
/// CNSA 2.0 Level 5 hybrid `Ed25519 + ML-DSA-87` checkpoint algorithm over full 48-byte `SHA-384`.
pub const CHECKPOINT_ALG_HYBRID_SHA384: &str = "ed25519+mldsa87-sha384";

/// Verification key material for a post-quantum or classical checkpoint signing key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointVerificationKey {
    /// Classical Ed25519 verifying key.
    Ed25519([u8; 32]),
    /// Pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` verifying key bytes.
    MlDsa87(Vec<u8>),
    /// Hybrid classical `Ed25519` + post-quantum `ML-DSA-87` verifying key pair.
    Ed25519MlDsa87 { ed25519: [u8; 32], mldsa87: Vec<u8> },
}

/// Algorithm-agile operator-owned checkpoint verification key with validity window & revocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PqcCheckpointKey {
    pub signer_id: String,
    pub key: CheckpointVerificationKey,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked: bool,
}

/// Serializable algorithm-agile checkpoint key record for portable JSON registries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqcCheckpointKeyRecord {
    pub signer_id: String,
    pub algorithm: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ed25519_public_key_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mldsa87_public_key_hex: Option<String>,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked: bool,
}

/// Portable operator-owned registry of post-quantum, hybrid, and classical checkpoint keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqcCheckpointKeyRegistry {
    pub version: String,
    pub keys: BTreeMap<String, PqcCheckpointKeyRecord>,
}

impl PqcCheckpointKeyRegistry {
    /// Validate and parse every key record into strongly typed verification keys.
    pub fn trusted_keys(&self) -> Result<BTreeMap<String, PqcCheckpointKey>> {
        if self.version != "2.0" && self.version != "1.0" {
            return Err(CommerceError::ValidationError(format!(
                "unsupported PQC checkpoint key registry version {}",
                self.version
            )));
        }
        let mut trusted = BTreeMap::new();
        for (key_id, record) in &self.keys {
            if key_id.trim().is_empty() || record.signer_id.trim().is_empty() {
                return Err(CommerceError::ValidationError(
                    "checkpoint key registry contains a blank key or signer id".into(),
                ));
            }
            if record.valid_from > record.valid_until {
                return Err(CommerceError::ValidationError(format!(
                    "checkpoint key {key_id} has an inverted validity window"
                )));
            }
            let key = match record.algorithm.as_str() {
                CHECKPOINT_ALG_ED25519 => {
                    let hex_str = record.ed25519_public_key_hex.as_deref().ok_or_else(|| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} missing ed25519_public_key_hex"
                        ))
                    })?;
                    let bytes = hex::decode(hex_str.trim()).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid ed25519_public_key_hex: {error}"
                        ))
                    })?;
                    let arr = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} ed25519 key must be 32 bytes"
                        ))
                    })?;
                    ed25519_dalek::VerifyingKey::from_bytes(&arr).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid Ed25519 public key: {error}"
                        ))
                    })?;
                    CheckpointVerificationKey::Ed25519(arr)
                }
                CHECKPOINT_ALG_MLDSA87_SHA384 | "mldsa87" => {
                    let hex_str = record.mldsa87_public_key_hex.as_deref().ok_or_else(|| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} missing mldsa87_public_key_hex"
                        ))
                    })?;
                    let bytes = hex::decode(hex_str.trim()).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid mldsa87_public_key_hex: {error}"
                        ))
                    })?;
                    if bytes.len() != stateset_crypto::pqc::ML_DSA_87_PUBLIC_KEY_LEN {
                        return Err(CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} ML-DSA-87 public key must be {} bytes (got {})",
                            stateset_crypto::pqc::ML_DSA_87_PUBLIC_KEY_LEN,
                            bytes.len()
                        )));
                    }
                    CheckpointVerificationKey::MlDsa87(bytes)
                }
                CHECKPOINT_ALG_HYBRID_SHA384 | "ed25519+mldsa87" => {
                    let ed_hex = record.ed25519_public_key_hex.as_deref().ok_or_else(|| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} missing ed25519_public_key_hex"
                        ))
                    })?;
                    let ed_bytes = hex::decode(ed_hex.trim()).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid ed25519_public_key_hex: {error}"
                        ))
                    })?;
                    let ed_arr = <[u8; 32]>::try_from(ed_bytes.as_slice()).map_err(|_| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} ed25519 key must be 32 bytes"
                        ))
                    })?;
                    ed25519_dalek::VerifyingKey::from_bytes(&ed_arr).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid Ed25519 public key: {error}"
                        ))
                    })?;
                    let pq_hex = record.mldsa87_public_key_hex.as_deref().ok_or_else(|| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} missing mldsa87_public_key_hex"
                        ))
                    })?;
                    let pq_bytes = hex::decode(pq_hex.trim()).map_err(|error| {
                        CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} invalid mldsa87_public_key_hex: {error}"
                        ))
                    })?;
                    if pq_bytes.len() != stateset_crypto::pqc::ML_DSA_87_PUBLIC_KEY_LEN {
                        return Err(CommerceError::ValidationError(format!(
                            "checkpoint key {key_id} ML-DSA-87 public key must be {} bytes (got {})",
                            stateset_crypto::pqc::ML_DSA_87_PUBLIC_KEY_LEN,
                            pq_bytes.len()
                        )));
                    }
                    CheckpointVerificationKey::Ed25519MlDsa87 { ed25519: ed_arr, mldsa87: pq_bytes }
                }
                other => {
                    return Err(CommerceError::ValidationError(format!(
                        "checkpoint key {key_id} has unsupported algorithm '{other}'"
                    )));
                }
            };
            trusted.insert(
                key_id.clone(),
                PqcCheckpointKey {
                    signer_id: record.signer_id.clone(),
                    key,
                    valid_from: record.valid_from,
                    valid_until: record.valid_until,
                    revoked: record.revoked,
                },
            );
        }
        Ok(trusted)
    }

    /// Verify a signed checkpoint against this registry under an explicit security policy.
    #[must_use]
    pub fn verify(
        &self,
        signed: &SignedKernelAuditCheckpoint,
        required_signer: &str,
        now: DateTime<Utc>,
        policy: StateProofSecurityPolicy,
    ) -> bool {
        self.trusted_keys().is_ok_and(|keys| {
            verify_signed_checkpoint_pqc(signed, &keys, required_signer, now, policy)
        })
    }
}

/// Parse a portable algorithm-agile PQC checkpoint key registry from JSON.
pub fn parse_pqc_checkpoint_key_registry(raw: &str) -> Result<PqcCheckpointKeyRegistry> {
    let registry: PqcCheckpointKeyRegistry = serde_json::from_str(raw)
        .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
    registry.trusted_keys()?;
    Ok(registry)
}

/// Sign a kernel audit checkpoint with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`
/// over the **full 48-byte `SHA-384` checkpoint digest** (`mldsa87-sha384`).
pub fn sign_checkpoint_mldsa87_sha384(
    checkpoint: KernelAuditCheckpoint,
    signer_id: impl Into<String>,
    key_id: impl Into<String>,
    mldsa87_seed: &[u8; 32],
) -> Result<SignedKernelAuditCheckpoint> {
    use stateset_crypto::pqc::{
        AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_sha384_digest,
    };

    if !audit_checkpoint_hash_is_valid(&checkpoint).map_err(CommerceError::ValidationError)? {
        return Err(CommerceError::ValidationError(
            "refusing to sign a checkpoint whose hash is invalid".into(),
        ));
    }
    let digest =
        checkpoint_signing_hash_sha384(&checkpoint).map_err(CommerceError::ValidationError)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!("ML-DSA-87 checkpoint signing failed: {err}"))
    })?;
    Ok(SignedKernelAuditCheckpoint {
        checkpoint,
        signer_id: signer_id.into(),
        key_id: key_id.into(),
        algorithm: CHECKPOINT_ALG_MLDSA87_SHA384.into(),
        signature: hex::encode(&bundle.pq_signature),
    })
}

/// Sign a kernel audit checkpoint with hybrid classical `Ed25519` + post-quantum `ML-DSA-87`
/// over the **full 48-byte `SHA-384` checkpoint digest** (`ed25519+mldsa87-sha384`).
pub fn sign_checkpoint_hybrid_sha384(
    checkpoint: KernelAuditCheckpoint,
    signer_id: impl Into<String>,
    key_id: impl Into<String>,
    ed25519_seed: &[u8; 32],
    mldsa87_seed: &[u8; 32],
) -> Result<SignedKernelAuditCheckpoint> {
    use stateset_crypto::pqc::{
        AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_sha384_digest,
    };

    if !audit_checkpoint_hash_is_valid(&checkpoint).map_err(CommerceError::ValidationError)? {
        return Err(CommerceError::ValidationError(
            "refusing to sign a checkpoint whose hash is invalid".into(),
        ));
    }
    let digest =
        checkpoint_signing_hash_sha384(&checkpoint).map_err(CommerceError::ValidationError)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(*ed25519_seed),
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!(
            "ed25519+mldsa87-sha384 checkpoint signing failed: {err}"
        ))
    })?;
    let mut combined = Vec::with_capacity(64 + bundle.pq_signature.len());
    if let Some(ed_sig) = bundle.ed25519_signature {
        combined.extend_from_slice(&ed_sig);
    }
    combined.extend_from_slice(&bundle.pq_signature);
    Ok(SignedKernelAuditCheckpoint {
        checkpoint,
        signer_id: signer_id.into(),
        key_id: key_id.into(),
        algorithm: CHECKPOINT_ALG_HYBRID_SHA384.into(),
        signature: hex::encode(combined),
    })
}

/// Verify an algorithm-agile signed checkpoint (`ed25519`, `mldsa87-sha384`, or
/// `ed25519+mldsa87-sha384`) against an operator-owned key registry under an explicit
/// [`StateProofSecurityPolicy`]. Fails closed on every anomaly.
#[must_use]
pub fn verify_signed_checkpoint_pqc(
    signed: &SignedKernelAuditCheckpoint,
    trusted_keys: &BTreeMap<String, PqcCheckpointKey>,
    required_signer: &str,
    now: DateTime<Utc>,
    policy: StateProofSecurityPolicy,
) -> bool {
    use stateset_crypto::pqc::{
        AgileSignatureBundle, AgileSigningPublicKey, SignatureAlgorithm, agile_verify_sha384_digest,
    };

    if !policy.allows_algorithm(&signed.algorithm)
        || required_signer.trim().is_empty()
        || signed.signer_id != required_signer
        || signed.checkpoint.generated_at > now
    {
        return false;
    }
    let Some(entry) = trusted_keys.get(&signed.key_id) else {
        return false;
    };
    let generated = signed.checkpoint.generated_at;
    if entry.revoked
        || entry.signer_id != signed.signer_id
        || generated < entry.valid_from
        || generated > entry.valid_until
        || now > entry.valid_until
    {
        return false;
    }
    if !audit_checkpoint_hash_is_valid(&signed.checkpoint).unwrap_or(false) {
        return false;
    }
    let Ok(sig_bytes) = hex::decode(&signed.signature) else {
        return false;
    };

    match (signed.algorithm.as_str(), &entry.key) {
        (CHECKPOINT_ALG_ED25519, CheckpointVerificationKey::Ed25519(pk)) => {
            let Ok(hash) = checkpoint_signing_hash(&signed.checkpoint) else {
                return false;
            };
            let Ok(sig_arr) = <[u8; 64]>::try_from(sig_bytes.as_slice()) else {
                return false;
            };
            ed25519_dalek::VerifyingKey::from_bytes(pk).is_ok_and(|vk| {
                vk.verify_strict(&hash, &ed25519_dalek::Signature::from_bytes(&sig_arr)).is_ok()
            })
        }
        (CHECKPOINT_ALG_MLDSA87_SHA384, CheckpointVerificationKey::MlDsa87(pq_pk)) => {
            let Ok(digest) = checkpoint_signing_hash_sha384(&signed.checkpoint) else {
                return false;
            };
            let bundle = AgileSignatureBundle {
                algorithm: SignatureAlgorithm::MlDsa87,
                ed25519_signature: None,
                pq_signature: sig_bytes,
            };
            let public_key = AgileSigningPublicKey {
                algorithm: SignatureAlgorithm::MlDsa87,
                ed25519_public_key: None,
                pq_public_key: pq_pk.clone(),
            };
            agile_verify_sha384_digest(&digest, &bundle, &public_key)
        }
        (
            CHECKPOINT_ALG_HYBRID_SHA384,
            CheckpointVerificationKey::Ed25519MlDsa87 { ed25519, mldsa87 },
        ) => {
            if sig_bytes.len() <= 64 {
                return false;
            }
            let Ok(digest) = checkpoint_signing_hash_sha384(&signed.checkpoint) else {
                return false;
            };
            let mut ed_sig = [0u8; 64];
            ed_sig.copy_from_slice(&sig_bytes[..64]);
            let bundle = AgileSignatureBundle {
                algorithm: SignatureAlgorithm::Ed25519MlDsa87,
                ed25519_signature: Some(ed_sig),
                pq_signature: sig_bytes[64..].to_vec(),
            };
            let public_key = AgileSigningPublicKey {
                algorithm: SignatureAlgorithm::Ed25519MlDsa87,
                ed25519_public_key: Some(*ed25519),
                pq_public_key: mldsa87.clone(),
            };
            agile_verify_sha384_digest(&digest, &bundle, &public_key)
        }
        _ => false,
    }
}

/// Sign a checkpoint with an operator Ed25519 seed. Refuses checkpoints
/// whose own hash does not recompute.
pub fn sign_checkpoint(
    checkpoint: KernelAuditCheckpoint,
    signer_id: impl Into<String>,
    key_id: impl Into<String>,
    private_key: &[u8; 32],
) -> Result<SignedKernelAuditCheckpoint> {
    if !audit_checkpoint_hash_is_valid(&checkpoint).map_err(CommerceError::ValidationError)? {
        return Err(CommerceError::ValidationError(
            "refusing to sign a checkpoint whose hash is invalid".into(),
        ));
    }
    let hash = checkpoint_signing_hash(&checkpoint).map_err(CommerceError::ValidationError)?;
    let signature =
        ed25519_dalek::Signer::sign(&ed25519_dalek::SigningKey::from_bytes(private_key), &hash);
    Ok(SignedKernelAuditCheckpoint {
        checkpoint,
        signer_id: signer_id.into(),
        key_id: key_id.into(),
        algorithm: "ed25519".into(),
        signature: hex::encode(signature.to_bytes()),
    })
}

/// Verify a signed checkpoint against an operator-owned key registry.
///
/// Fails closed on every anomaly: unknown key, signer mismatch, wrong
/// required signer, revoked or out-of-window key, invalid checkpoint hash,
/// malformed signature, or signature mismatch. Key validity is judged at
/// the checkpoint's `generated_at` and must also hold at `now` unless the
/// caller passes `now` equal to `generated_at` for archival checks; this
/// mirrors the receipt rule that keys remain valid at verification time.
#[must_use]
pub fn verify_signed_checkpoint(
    signed: &SignedKernelAuditCheckpoint,
    trusted_keys: &BTreeMap<String, CheckpointKey>,
    required_signer: &str,
    now: DateTime<Utc>,
) -> bool {
    if signed.algorithm != "ed25519"
        || required_signer.trim().is_empty()
        || signed.signer_id != required_signer
        || signed.checkpoint.generated_at > now
    {
        return false;
    }
    let Some(key) = trusted_keys.get(&signed.key_id) else {
        return false;
    };
    let generated = signed.checkpoint.generated_at;
    if key.revoked
        || key.signer_id != signed.signer_id
        || generated < key.valid_from
        || generated > key.valid_until
        || now > key.valid_until
    {
        return false;
    }
    if !audit_checkpoint_hash_is_valid(&signed.checkpoint).unwrap_or(false) {
        return false;
    }
    let Ok(hash) = checkpoint_signing_hash(&signed.checkpoint) else {
        return false;
    };
    let Ok(signature_bytes) = hex::decode(&signed.signature) else {
        return false;
    };
    let Ok(signature_bytes) = <[u8; 64]>::try_from(signature_bytes.as_slice()) else {
        return false;
    };
    ed25519_dalek::VerifyingKey::from_bytes(&key.public_key).is_ok_and(|verifying_key| {
        verifying_key
            .verify_strict(&hash, &ed25519_dalek::Signature::from_bytes(&signature_bytes))
            .is_ok()
    })
}

pub(crate) fn build_audit_checkpoint(
    verification: &KernelAuditVerification,
) -> std::result::Result<KernelAuditCheckpoint, String> {
    if !verification.valid {
        return Err("cannot checkpoint an invalid kernel audit chain".into());
    }
    let generated_at = Utc::now();
    let preimage = serde_json::json!({
        "contract_version": "1.0",
        "algorithm": "sha256-jcs-v1",
        "entries": verification.entries,
        "head_hash": verification.head_hash,
        "generated_at": generated_at,
    });
    let canonical = serde_jcs::to_vec(&preimage).map_err(|error| error.to_string())?;
    Ok(KernelAuditCheckpoint {
        contract_version: "1.0".into(),
        algorithm: "sha256-jcs-v1".into(),
        entries: verification.entries,
        head_hash: verification.head_hash.clone(),
        generated_at,
        checkpoint_hash: format!("{:x}", Sha256::digest(canonical)),
    })
}

pub(crate) fn audit_checkpoint_hash_is_valid(
    checkpoint: &KernelAuditCheckpoint,
) -> std::result::Result<bool, String> {
    let preimage = serde_json::json!({
        "contract_version": checkpoint.contract_version,
        "algorithm": checkpoint.algorithm,
        "entries": checkpoint.entries,
        "head_hash": checkpoint.head_hash,
        "generated_at": checkpoint.generated_at,
    });
    let canonical = serde_jcs::to_vec(&preimage).map_err(|error| error.to_string())?;
    Ok(checkpoint.checkpoint_hash == format!("{:x}", Sha256::digest(canonical)))
}

pub(crate) fn receipt_audit_hash(
    previous_audit_hash: Option<&str>,
    request_hash: &str,
    receipt: &Value,
) -> std::result::Result<String, String> {
    let preimage = serde_json::json!({
        "algorithm": "sha256-jcs-v1",
        "previous_audit_hash": previous_audit_hash,
        "request_hash": request_hash,
        "receipt": receipt,
    });
    let canonical = serde_jcs::to_vec(&preimage).map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(canonical)))
}

/// Canonical hash of the semantic intent bound to a durable idempotency key.
/// Invocation identity, tracing, issue time, and preview/apply posture are
/// deliberately excluded so a fresh invocation can promote an authorized
/// preview. Authority evidence is included so it cannot be replaced or have
/// its validity window extended under an existing retry key.
pub(crate) fn semantic_request_hash<C: Serialize, T: Serialize>(
    command: &CommandEnvelope<C>,
    payload: &T,
) -> Result<String> {
    let mut capabilities = command.principal.capabilities.clone();
    capabilities.sort();
    capabilities.dedup();
    let mut value = serde_json::json!({
        "contract_version": command.contract_version,
        "command_type": command.command_type,
        "principal": {
            "id": command.principal.id,
            "kind": command.principal.kind,
            "tenant_id": command.principal.tenant_id,
            "delegated_by": command.principal.delegated_by,
            "capabilities": capabilities,
        },
        "store_id": command.store_id,
        "expected_version": command.expected_version,
        "policy_version": command.policy_version,
        "approval": command.approval,
        "authority": command.authority,
        "deadline": command.deadline,
        "payload": payload,
    });
    if let serde_json::Value::Object(fields) = &mut value {
        if let Some(mandate) = &command.mandate {
            fields.insert(
                "mandate".into(),
                serde_json::to_value(mandate)
                    .map_err(|error| CommerceError::ValidationError(error.to_string()))?,
            );
        }
        if let Some(commitment) = &command.commitment {
            fields.insert(
                "commitment".into(),
                serde_json::to_value(commitment)
                    .map_err(|error| CommerceError::ValidationError(error.to_string()))?,
            );
        }
    }
    let canonical = serde_jcs::to_vec(&value)
        .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
    Ok(format!("{:x}", Sha256::digest(canonical)))
}

impl KernelOutboxEvent {
    /// Build an event for a repository mutation. Kernel-aware executors can
    /// additionally attach command, principal, and causal context.
    #[must_use]
    pub fn domain(
        event_type: impl Into<String>,
        aggregate_type: impl Into<String>,
        aggregate_id: impl Into<String>,
        payload: Value,
        idempotency_key: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            event_type: event_type.into(),
            aggregate_type: aggregate_type.into(),
            aggregate_id: aggregate_id.into(),
            payload,
            command_id: None,
            idempotency_key,
            principal_type: None,
            principal_id: None,
            correlation_id: None,
            causation_id: None,
            created_at: Utc::now(),
            published_at: None,
            attempts: 0,
            last_error: None,
            lease_owner: None,
            lease_expires_at: None,
            next_attempt_at: None,
            dead_lettered_at: None,
            tier: "governed".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stateset_core::{AuthorityEvidence, ExecutionMode, KernelPrincipal, PrincipalKind};

    #[test]
    fn semantic_request_hash_binds_authority_but_not_retry_invocation_metadata() {
        let now = Utc::now();
        let mut command = CommandEnvelope::preview(
            "payments.create",
            "semantic-authority-1",
            KernelPrincipal {
                id: "agent:checkout".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:one".into()),
                delegated_by: Some("user:operator".into()),
                capabilities: vec!["payments.create".into(), "payments.create".into()],
            },
            serde_json::json!({"amount": "12.34", "currency": "USD"}),
        );
        command.store_id = Some("store:one".into());
        command.policy_version = Some("policy:one".into());
        command.authority = Some(AuthorityEvidence {
            issuer: "user:operator".into(),
            key_id: "authority-key-1".into(),
            issued_at: now,
            expires_at: now + chrono::Duration::minutes(5),
            signature: "ab".repeat(64),
        });
        let baseline = semantic_request_hash(&command, &command.payload).expect("baseline hash");

        let mut changed = command.clone();
        changed.authority.as_mut().expect("authority").expires_at += chrono::Duration::minutes(5);
        assert_ne!(
            semantic_request_hash(&changed, &changed.payload).expect("expiry hash"),
            baseline
        );
        let mut changed = command.clone();
        changed.authority.as_mut().expect("authority").signature = "cd".repeat(64);
        assert_ne!(
            semantic_request_hash(&changed, &changed.payload).expect("signature hash"),
            baseline
        );

        let mut retry = command;
        retry.command_id = Uuid::new_v4();
        retry.issued_at += chrono::Duration::seconds(1);
        retry.trace_id = Some("new-retry-trace".into());
        retry.mode = ExecutionMode::Apply;
        assert_eq!(semantic_request_hash(&retry, &retry.payload).expect("retry hash"), baseline);
    }

    fn bundle_entry(
        sequence: i64,
        previous: Option<String>,
        request_hash: &str,
        status: &str,
    ) -> KernelAuditBundleEntry {
        let receipt = serde_json::json!({
            "receipt_id": Uuid::new_v4(),
            "status": status,
            "audit_hash": null,
        });
        let audit_hash =
            receipt_audit_hash(previous.as_deref(), request_hash, &receipt).expect("hash");
        KernelAuditBundleEntry {
            sequence,
            request_hash: request_hash.into(),
            previous_audit_hash: previous,
            audit_hash,
            receipt,
        }
    }

    fn sealed_bundle() -> KernelAuditBundle {
        // Sequence gap (1, 3) is legal: a rolled-back append may consume 2.
        let first = bundle_entry(1, None, "req-1", "succeeded");
        let second = bundle_entry(3, Some(first.audit_hash.clone()), "req-2", "succeeded");
        let verification = KernelAuditVerification {
            valid: true,
            entries: 2,
            head_hash: Some(second.audit_hash.clone()),
            first_invalid_sequence: None,
        };
        build_audit_bundle(vec![first, second], &verification).expect("bundle")
    }

    #[test]
    fn audit_bundle_verifies_offline_and_rejects_tampering() {
        let bundle = sealed_bundle();
        let verified = verify_audit_bundle(&bundle).expect("verify bundle");
        assert!(verified.valid);
        assert_eq!(verified.entries, 2);
        assert_eq!(verified.head_hash.as_deref(), Some(bundle.entries[1].audit_hash.as_str()));

        let mut edited = bundle.clone();
        edited.entries[0].receipt["status"] = Value::String("rejected".into());
        let rejected = verify_audit_bundle(&edited).expect("edited receipt");
        assert!(!rejected.valid);
        assert_eq!(rejected.first_invalid_sequence, Some(1));

        let mut reordered = bundle.clone();
        reordered.entries.reverse();
        assert!(!verify_audit_bundle(&reordered).expect("reordered").valid);

        let mut duplicated = bundle.clone();
        duplicated.entries.push(duplicated.entries[1].clone());
        assert!(!verify_audit_bundle(&duplicated).expect("duplicated").valid);

        let mut truncated = bundle.clone();
        truncated.entries.pop();
        assert!(!verify_audit_bundle(&truncated).expect("truncated").valid);

        let mut wrong_checkpoint = bundle.clone();
        wrong_checkpoint.checkpoint.entries = 1;
        assert!(!verify_audit_bundle(&wrong_checkpoint).expect("wrong checkpoint").valid);

        let mut unsupported = bundle;
        unsupported.contract_version = "9.9".into();
        assert!(verify_audit_bundle(&unsupported).is_err());
    }

    #[test]
    fn empty_audit_bundle_verifies_only_with_empty_checkpoint() {
        let verification = KernelAuditVerification {
            valid: true,
            entries: 0,
            head_hash: None,
            first_invalid_sequence: None,
        };
        let bundle = build_audit_bundle(vec![], &verification).expect("empty bundle");
        assert!(verify_audit_bundle(&bundle).expect("verify empty").valid);

        let mut headed = bundle;
        headed.checkpoint.head_hash = Some("00".repeat(32));
        assert!(!verify_audit_bundle(&headed).expect("headed empty").valid);
    }

    #[test]
    fn audit_bundle_matches_cross_language_conformance_vectors() {
        // The vectors are the byte-level contract external implementers
        // build against. The Rust verifier is one consumer among many:
        // if this test needs the vectors regenerated, every other
        // implementation would break too. See docs/src/trust-kernel.md.
        let raw = include_str!("../../../bindings/test-vectors/audit-bundle-v1.json");
        let doc: Value = serde_json::from_str(raw).expect("vectors parse");
        let cases = doc["cases"].as_array().expect("cases array");
        assert!(cases.len() >= 7, "vector file must keep its cases");
        for case in cases {
            let id = case["id"].as_str().expect("case id");
            let bundle: KernelAuditBundle =
                serde_json::from_value(case["bundle"].clone()).expect(id);
            match case["expected"].as_str().expect("expected") {
                "valid" => {
                    let v = verify_audit_bundle(&bundle).expect(id);
                    assert!(v.valid, "case {id} must verify valid: {v:?}");
                }
                "invalid" => {
                    let v = verify_audit_bundle(&bundle).expect(id);
                    assert!(!v.valid, "case {id} must verify invalid");
                    if let Some(seq) = case["first_invalid_sequence"].as_i64() {
                        assert_eq!(v.first_invalid_sequence, Some(seq), "case {id}");
                    }
                }
                "error" => assert!(verify_audit_bundle(&bundle).is_err(), "case {id} must error"),
                other => panic!("case {id}: unknown expected {other}"),
            }
        }
    }

    #[test]
    fn signed_checkpoint_matches_cross_language_conformance_vectors() {
        use std::collections::BTreeMap;

        fn parse_time(case: &Value, field: &str) -> chrono::DateTime<chrono::Utc> {
            case[field].as_str().expect(field).parse().expect(field)
        }

        let raw = include_str!("../../../bindings/test-vectors/audit-bundle-v1.json");
        let doc: Value = serde_json::from_str(raw).expect("vectors parse");
        let section = &doc["signed_checkpoint"];
        let seed_hex = section["test_only_private_seed_hex"].as_str().expect("test seed");
        let seed_bytes = hex::decode(seed_hex).expect("seed hex");
        let seed = <[u8; 32]>::try_from(seed_bytes.as_slice()).expect("seed length");
        let cases = section["cases"].as_array().expect("signed cases array");
        assert!(cases.len() >= 6, "signed vector file must keep its cases");

        // The reference signer must reproduce the independently generated
        // signature byte-for-byte before any verifier cases are trusted.
        let valid = cases.iter().find(|case| case["id"] == "valid").expect("valid case");
        let signed: SignedKernelAuditCheckpoint =
            serde_json::from_value(valid["signed_checkpoint"].clone()).expect("signed checkpoint");
        assert_eq!(
            hex::encode(checkpoint_signing_hash(&signed.checkpoint).expect("signing hash")),
            section["signing_hash_hex"].as_str().expect("signing hash")
        );
        let reproduced = sign_checkpoint(
            signed.checkpoint.clone(),
            signed.signer_id.clone(),
            signed.key_id.clone(),
            &seed,
        )
        .expect("reproduce signature");
        assert_eq!(reproduced, signed);

        for case in cases {
            let id = case["id"].as_str().expect("case id");
            let signed: SignedKernelAuditCheckpoint =
                serde_json::from_value(case["signed_checkpoint"].clone()).expect(id);
            let mut registry = BTreeMap::new();
            for (key_id, value) in case["registry"].as_object().expect("registry") {
                let public_key_bytes =
                    hex::decode(value["public_key_hex"].as_str().expect("public key"))
                        .expect("public key hex");
                registry.insert(
                    key_id.clone(),
                    CheckpointKey {
                        signer_id: value["signer_id"].as_str().expect("signer").into(),
                        public_key: <[u8; 32]>::try_from(public_key_bytes.as_slice())
                            .expect("public key length"),
                        valid_from: parse_time(value, "valid_from"),
                        valid_until: parse_time(value, "valid_until"),
                        revoked: value["revoked"].as_bool().expect("revoked"),
                    },
                );
            }
            let verified = verify_signed_checkpoint(
                &signed,
                &registry,
                case["required_signer"].as_str().expect("required signer"),
                parse_time(case, "verify_at"),
            );
            match case["expected"].as_str().expect("expected") {
                "valid" => assert!(verified, "case {id} must verify valid"),
                "invalid" => assert!(!verified, "case {id} must verify invalid"),
                other => panic!("case {id}: unknown expected {other}"),
            }
        }
    }

    #[test]
    fn checkpoint_key_registry_json_loads_and_fails_closed() {
        let raw = include_str!("../../../bindings/test-vectors/audit-bundle-v1.json");
        let doc: Value = serde_json::from_str(raw).expect("vectors parse");
        let valid = doc["signed_checkpoint"]["cases"]
            .as_array()
            .expect("signed cases")
            .iter()
            .find(|case| case["id"] == "valid")
            .expect("valid signed case");
        let file = serde_json::json!({
            "version": "1.0",
            "keys": valid["registry"].clone(),
        });
        let registry = parse_checkpoint_key_registry(&file.to_string()).expect("parse registry");
        let signed: SignedKernelAuditCheckpoint =
            serde_json::from_value(valid["signed_checkpoint"].clone()).expect("signed checkpoint");
        let verify_at: chrono::DateTime<chrono::Utc> =
            valid["verify_at"].as_str().expect("verify_at").parse().expect("verify_at");
        assert!(registry.verify(&signed, "operator:test-vector", verify_at));

        let mut unsupported = file.clone();
        unsupported["version"] = Value::String("9.9".into());
        assert!(parse_checkpoint_key_registry(&unsupported.to_string()).is_err());

        let mut malformed = file.clone();
        malformed["keys"]["test-vector-key-1"]["public_key_hex"] = Value::String("not-hex".into());
        assert!(parse_checkpoint_key_registry(&malformed.to_string()).is_err());

        let mut inverted = file;
        inverted["keys"]["test-vector-key-1"]["valid_until"] =
            Value::String("2024-01-01T00:00:00Z".into());
        assert!(parse_checkpoint_key_registry(&inverted.to_string()).is_err());
    }

    #[test]
    fn signed_checkpoint_proves_origin_and_fails_closed() {
        use std::collections::BTreeMap;
        let bundle = sealed_bundle();
        let (private_key, public_key) = stateset_crypto::sign::generate_keypair();
        let signed = sign_checkpoint(bundle.checkpoint, "operator:acme", "key-1", &private_key)
            .expect("sign checkpoint");
        let now = Utc::now();
        let registry = BTreeMap::from([(
            "key-1".to_string(),
            CheckpointKey {
                signer_id: "operator:acme".into(),
                public_key,
                valid_from: now - chrono::Duration::hours(1),
                valid_until: now + chrono::Duration::hours(1),
                revoked: false,
            },
        )]);
        assert!(verify_signed_checkpoint(&signed, &registry, "operator:acme", now));

        assert!(!verify_signed_checkpoint(&signed, &registry, "operator:other", now));
        assert!(!verify_signed_checkpoint(&signed, &BTreeMap::new(), "operator:acme", now));

        let mut revoked = registry.clone();
        revoked.get_mut("key-1").expect("key").revoked = true;
        assert!(!verify_signed_checkpoint(&signed, &revoked, "operator:acme", now));

        let mut expired = registry.clone();
        expired.get_mut("key-1").expect("key").valid_until = now - chrono::Duration::minutes(1);
        assert!(!verify_signed_checkpoint(&signed, &expired, "operator:acme", now));

        let mut edited = signed.clone();
        edited.checkpoint.entries = 99;
        assert!(!verify_signed_checkpoint(&edited, &registry, "operator:acme", now));

        let mut forged = signed;
        forged.signature = "00".repeat(64);
        assert!(!verify_signed_checkpoint(&forged, &registry, "operator:acme", now));
    }

    #[test]
    fn pqc_mldsa87_and_hybrid_checkpoints_enforce_strict_cnsa2_policy() {
        let bundle = sealed_bundle();
        let pq_seed = [0x55u8; 32];
        let ed_seed = [0x77u8; 32];
        let pq_pk = stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(&pq_seed);
        let ed_pk = ed25519_dalek::SigningKey::from_bytes(&ed_seed).verifying_key().to_bytes();

        let now = Utc::now();
        let pq_signed = sign_checkpoint_mldsa87_sha384(
            bundle.checkpoint.clone(),
            "operator:cnsa2",
            "pq-key-1",
            &pq_seed,
        )
        .expect("sign pq checkpoint");
        assert_eq!(pq_signed.algorithm, CHECKPOINT_ALG_MLDSA87_SHA384);

        let hybrid_signed = sign_checkpoint_hybrid_sha384(
            bundle.checkpoint.clone(),
            "operator:cnsa2",
            "hyb-key-1",
            &ed_seed,
            &pq_seed,
        )
        .expect("sign hybrid checkpoint");
        assert_eq!(hybrid_signed.algorithm, CHECKPOINT_ALG_HYBRID_SHA384);

        let ed_signed = sign_checkpoint(bundle.checkpoint, "operator:cnsa2", "ed-key-1", &ed_seed)
            .expect("sign ed checkpoint");

        let registry = PqcCheckpointKeyRegistry {
            version: "2.0".into(),
            keys: BTreeMap::from([
                (
                    "pq-key-1".into(),
                    PqcCheckpointKeyRecord {
                        signer_id: "operator:cnsa2".into(),
                        algorithm: CHECKPOINT_ALG_MLDSA87_SHA384.into(),
                        ed25519_public_key_hex: None,
                        mldsa87_public_key_hex: Some(hex::encode(&pq_pk)),
                        valid_from: now - chrono::Duration::hours(1),
                        valid_until: now + chrono::Duration::hours(1),
                        revoked: false,
                    },
                ),
                (
                    "hyb-key-1".into(),
                    PqcCheckpointKeyRecord {
                        signer_id: "operator:cnsa2".into(),
                        algorithm: CHECKPOINT_ALG_HYBRID_SHA384.into(),
                        ed25519_public_key_hex: Some(hex::encode(ed_pk)),
                        mldsa87_public_key_hex: Some(hex::encode(&pq_pk)),
                        valid_from: now - chrono::Duration::hours(1),
                        valid_until: now + chrono::Duration::hours(1),
                        revoked: false,
                    },
                ),
                (
                    "ed-key-1".into(),
                    PqcCheckpointKeyRecord {
                        signer_id: "operator:cnsa2".into(),
                        algorithm: CHECKPOINT_ALG_ED25519.into(),
                        ed25519_public_key_hex: Some(hex::encode(ed_pk)),
                        mldsa87_public_key_hex: None,
                        valid_from: now - chrono::Duration::hours(1),
                        valid_until: now + chrono::Duration::hours(1),
                        revoked: false,
                    },
                ),
            ]),
        };

        assert!(registry.verify(
            &pq_signed,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::Cnsa2Strict
        ));
        assert!(registry.verify(
            &hybrid_signed,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::Cnsa2Strict
        ));
        // Classical Ed25519 passes LegacyCompatible but FAILS Cnsa2Strict & PostQuantumRequired
        assert!(registry.verify(
            &ed_signed,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::LegacyCompatible
        ));
        assert!(!registry.verify(
            &ed_signed,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::Cnsa2Strict
        ));

        // Revocation fails closed
        let mut revoked_registry = registry.clone();
        revoked_registry.keys.get_mut("pq-key-1").expect("key").revoked = true;
        assert!(!revoked_registry.verify(
            &pq_signed,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::Cnsa2Strict
        ));

        // Tampering checkpoint entries fails closed
        let mut tampered = pq_signed;
        tampered.checkpoint.entries = 999;
        assert!(!registry.verify(
            &tampered,
            "operator:cnsa2",
            now,
            StateProofSecurityPolicy::Cnsa2Strict
        ));
    }
}
