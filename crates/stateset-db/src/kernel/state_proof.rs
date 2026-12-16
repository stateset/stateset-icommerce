//! Offline-verifiable CNSA 2.0 (`SHA-384`) store state root & audit proof bundles.
//!
//! Exports a compact, self-contained cryptographic commitment over a store's:
//! - Kernel audit chain head and verification status
//! - Double-entry General Ledger trial balance (debits vs. credits)
//! - Orders ledger totals by currency
//! - Inventory on-hand totals by SKU
//!
//! Third-party auditors, regulators, or counterparties can verify the resulting
//! [`VerifiableStateProof`] completely offline via [`verify_state_proof_offline`]
//! without database access.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};
use stateset_core::{CommerceError, Result};
pub use stateset_crypto::state_proof::{
    QuorumSignerSeed, QuorumTrustedKey, STATE_PROOF_ALG_ED25519, STATE_PROOF_ALG_HYBRID_LEGACY,
    STATE_PROOF_ALG_HYBRID_SHA384, STATE_PROOF_ALG_MLDSA87_LEGACY, STATE_PROOF_ALG_MLDSA87_SHA384,
    StateProofSecurityPolicy,
};

/// Schema identifier for verifiable store state proofs.
pub const STATE_PROOF_SCHEMA_VERSION: &str = "stateset.state_proof.v1";

/// Hash & canonicalization suite identifier (CNSA 2.0 SHA-384 + RFC 8785 JCS).
pub const STATE_PROOF_HASH_ALGORITHM: &str = "sha384-jcs-v1";

const LEAF_DOMAIN_SEP: &[u8] = b"stateset.state_proof.leaf.v1:";
const NODE_DOMAIN_SEP: &[u8] = b"stateset.state_proof.node.v1:";
const ATTEST_DOMAIN_SEP: &[u8] = b"stateset.state_proof.attest.v1:";

/// A single domain leaf commitment inside a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoreStateLeaf {
    /// Logical domain name (e.g., `gl_trial_balance`, `inventory_on_hand`,
    /// `kernel_audit_chain`, `orders_ledger`).
    pub domain: String,
    /// Number of domain records covered by this leaf.
    pub record_count: u64,
    /// Canonical `SHA-384` hex digest (96 lowercase hex chars) over
    /// `LEAF_DOMAIN_SEP || jcs(domain, record_count, summary)`.
    pub checksum_sha384: String,
    /// Canonical domain summary committed into `checksum_sha384`.
    pub summary: serde_json::Value,
}

/// Self-contained, offline-verifiable cryptographic state proof bundle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerifiableStateProof {
    pub schema_version: String,
    pub hash_algorithm: String,
    pub store_id: Option<String>,
    pub generated_at: DateTime<Utc>,
    pub audit_chain_head: Option<String>,
    pub audit_chain_entries: u64,
    pub audit_chain_valid: bool,
    pub leaves: Vec<StoreStateLeaf>,
    pub merkle_root_sha384: String,
}

/// Result of offline verification of a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StateProofVerification {
    pub valid: bool,
    pub expected_root: String,
    pub actual_root: String,
    pub errors: Vec<String>,
}

/// Compute the canonical `SHA-384` leaf checksum for a domain summary.
pub fn compute_leaf_checksum_sha384(
    domain: &str,
    record_count: u64,
    summary: &serde_json::Value,
) -> Result<String> {
    let canonical_payload = serde_json::json!({
        "domain": domain,
        "record_count": record_count,
        "summary": summary,
    });
    let canonical_bytes = serde_jcs::to_vec(&canonical_payload).map_err(|err| {
        CommerceError::ValidationError(format!("JCS canonicalization failed: {err}"))
    })?;
    let mut hasher = Sha384::new();
    hasher.update(LEAF_DOMAIN_SEP);
    hasher.update(&canonical_bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// Build a [`StoreStateLeaf`] with a freshly computed `SHA-384` digest.
pub fn build_state_leaf(
    domain: impl Into<String>,
    record_count: u64,
    summary: serde_json::Value,
) -> Result<StoreStateLeaf> {
    let domain = domain.into();
    let checksum_sha384 = compute_leaf_checksum_sha384(&domain, record_count, &summary)?;
    Ok(StoreStateLeaf { domain, record_count, checksum_sha384, summary })
}

/// Compute the deterministic binary `SHA-384` Merkle root over sorted domain leaves.
pub fn compute_sha384_merkle_root(leaves: &[StoreStateLeaf]) -> Result<String> {
    if leaves.is_empty() {
        let mut hasher = Sha384::new();
        hasher.update(NODE_DOMAIN_SEP);
        hasher.update(b"empty");
        return Ok(hex::encode(hasher.finalize()));
    }

    let mut level: Vec<Vec<u8>> = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let bytes = hex::decode(&leaf.checksum_sha384).map_err(|err| {
            CommerceError::ValidationError(format!(
                "invalid hex leaf digest for {}: {err}",
                leaf.domain
            ))
        })?;
        if bytes.len() != 48 {
            return Err(CommerceError::ValidationError(format!(
                "leaf {} checksum must be 48-byte SHA-384 (got {} bytes)",
                leaf.domain,
                bytes.len()
            )));
        }
        level.push(bytes);
    }

    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            let left = &pair[0];
            let right = pair.get(1).unwrap_or(left);
            let mut hasher = Sha384::new();
            hasher.update(NODE_DOMAIN_SEP);
            hasher.update(left);
            hasher.update(right);
            next.push(hasher.finalize().to_vec());
        }
        level = next;
    }

    Ok(hex::encode(&level[0]))
}

/// Assemble a [`VerifiableStateProof`] from domain leaves and audit chain metadata.
pub fn assemble_state_proof(
    store_id: Option<String>,
    audit_chain_head: Option<String>,
    audit_chain_entries: u64,
    audit_chain_valid: bool,
    mut leaves: Vec<StoreStateLeaf>,
) -> Result<VerifiableStateProof> {
    leaves.sort_by(|a, b| a.domain.cmp(&b.domain));
    let merkle_root_sha384 = compute_sha384_merkle_root(&leaves)?;
    Ok(VerifiableStateProof {
        schema_version: STATE_PROOF_SCHEMA_VERSION.to_string(),
        hash_algorithm: STATE_PROOF_HASH_ALGORITHM.to_string(),
        store_id,
        generated_at: Utc::now(),
        audit_chain_head,
        audit_chain_entries,
        audit_chain_valid,
        leaves,
        merkle_root_sha384,
    })
}

/// Verify a [`VerifiableStateProof`] completely offline without database access.
///
/// Checks:
/// 1. Schema version and CNSA 2.0 `sha384-jcs-v1` algorithm identifier.
/// 2. Kernel audit chain validity flag.
/// 3. Deterministic leaf sorting and no duplicate domains.
/// 4. Exact `SHA-384` checksum recomputation for every leaf.
/// 5. Exact double-entry GL balance (`total_debits == total_credits`) when `gl_trial_balance` leaf is present.
/// 6. Exact `SHA-384` Merkle root recomputation.
#[must_use]
pub fn verify_state_proof_offline(proof: &VerifiableStateProof) -> StateProofVerification {
    let mut errors = Vec::new();

    if proof.schema_version != STATE_PROOF_SCHEMA_VERSION {
        errors.push(format!(
            "unsupported schema_version: expected {STATE_PROOF_SCHEMA_VERSION}, got {}",
            proof.schema_version
        ));
    }
    if proof.hash_algorithm != STATE_PROOF_HASH_ALGORITHM {
        errors.push(format!(
            "unsupported hash_algorithm: expected {STATE_PROOF_HASH_ALGORITHM}, got {}",
            proof.hash_algorithm
        ));
    }
    if !proof.audit_chain_valid {
        errors.push("kernel audit chain reported invalid".to_string());
    }

    for pair in proof.leaves.windows(2) {
        if pair[0].domain >= pair[1].domain {
            errors.push(format!(
                "leaves must be strictly sorted by domain ({} >= {})",
                pair[0].domain, pair[1].domain
            ));
        }
    }

    for leaf in &proof.leaves {
        match compute_leaf_checksum_sha384(&leaf.domain, leaf.record_count, &leaf.summary) {
            Ok(recomputed) if recomputed != leaf.checksum_sha384 => {
                errors.push(format!(
                    "leaf {} checksum mismatch: expected {recomputed}, got {}",
                    leaf.domain, leaf.checksum_sha384
                ));
            }
            Err(err) => {
                errors.push(format!("leaf {} checksum error: {err}", leaf.domain));
            }
            Ok(_) => {}
        }

        if leaf.domain == "gl_trial_balance" {
            let debits_str = leaf.summary.get("total_debits").and_then(|v| v.as_str());
            let credits_str = leaf.summary.get("total_credits").and_then(|v| v.as_str());
            match (
                debits_str.and_then(|s| s.parse::<Decimal>().ok()),
                credits_str.and_then(|s| s.parse::<Decimal>().ok()),
            ) {
                (Some(debits), Some(credits)) if debits != credits => {
                    errors.push(format!(
                        "gl_trial_balance out of balance: debits {debits} != credits {credits}"
                    ));
                }
                (None, _) | (_, None) => {
                    errors.push(
                        "gl_trial_balance leaf missing valid decimal total_debits/total_credits"
                            .to_string(),
                    );
                }
                _ => {}
            }
        }
    }

    let actual_root = match compute_sha384_merkle_root(&proof.leaves) {
        Ok(root) => root,
        Err(err) => {
            errors.push(format!("merkle root computation failed: {err}"));
            String::new()
        }
    };
    if actual_root != proof.merkle_root_sha384 {
        errors.push(format!(
            "merkle root mismatch: expected {}, got {actual_root}",
            proof.merkle_root_sha384
        ));
    }

    StateProofVerification {
        valid: errors.is_empty(),
        expected_root: proof.merkle_root_sha384.clone(),
        actual_root,
        errors,
    }
}

/// Cryptographically attested wrapper around a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedStateProof {
    pub proof: VerifiableStateProof,
    pub signer_id: String,
    pub signature_algorithm: String,
    pub signature_hex: String,
    pub signed_at: DateTime<Utc>,
}

/// Compute the canonical domain-separated bytes signed by an operator/node key.
pub fn state_proof_signing_bytes(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
) -> Result<Vec<u8>> {
    let canonical = serde_jcs::to_vec(&serde_json::json!({
        "schema_version": proof.schema_version,
        "hash_algorithm": proof.hash_algorithm,
        "store_id": proof.store_id,
        "merkle_root_sha384": proof.merkle_root_sha384,
        "audit_chain_head": proof.audit_chain_head,
        "audit_chain_entries": proof.audit_chain_entries,
        "signer_id": signer_id,
        "signed_at": signed_at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
    }))
    .map_err(|err| CommerceError::ValidationError(format!("JCS canonicalization failed: {err}")))?;
    let mut out = Vec::with_capacity(ATTEST_DOMAIN_SEP.len() + canonical.len());
    out.extend_from_slice(ATTEST_DOMAIN_SEP);
    out.extend_from_slice(&canonical);
    Ok(out)
}

/// Sign a [`VerifiableStateProof`] with an Ed25519 signing key at a specified timestamp.
pub fn sign_state_proof_ed25519_at(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    signing_key: &SigningKey,
    signed_at: DateTime<Utc>,
) -> Result<SignedStateProof> {
    let signer_id = signer_id.into();
    let msg = state_proof_signing_bytes(&proof, &signer_id, signed_at)?;
    let sig = signing_key.sign(&msg);
    Ok(SignedStateProof {
        proof,
        signer_id,
        signature_algorithm: "ed25519".to_string(),
        signature_hex: hex::encode(sig.to_bytes()),
        signed_at,
    })
}

/// Sign a [`VerifiableStateProof`] with an Ed25519 signing key using the current UTC timestamp.
pub fn sign_state_proof_ed25519(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    signing_key: &SigningKey,
) -> Result<SignedStateProof> {
    sign_state_proof_ed25519_at(proof, signer_id, signing_key, Utc::now())
}

/// Derive the lowercase hex 32-byte Ed25519 verifying key from a 32-byte signing seed.
#[must_use]
pub fn ed25519_public_key_hex_from_seed(signing_key_seed: &[u8; 32]) -> String {
    let signing_key = SigningKey::from_bytes(signing_key_seed);
    hex::encode(signing_key.verifying_key().to_bytes())
}

/// Parse a 64-character hex Ed25519 32-byte signing seed.
pub fn parse_ed25519_seed_hex(seed_hex: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(seed_hex.trim()).map_err(|err| {
        CommerceError::ValidationError(format!("invalid Ed25519 signing seed hex: {err}"))
    })?;
    bytes.try_into().map_err(|_| {
        CommerceError::ValidationError(
            "Ed25519 signing seed must be exactly 32 bytes (64 hex chars)".into(),
        )
    })
}

/// Sign a [`VerifiableStateProof`] using a raw 32-byte Ed25519 signing key seed.
pub fn sign_state_proof_ed25519_from_seed(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    signing_key_seed: &[u8; 32],
) -> Result<SignedStateProof> {
    let signing_key = SigningKey::from_bytes(signing_key_seed);
    sign_state_proof_ed25519(proof, signer_id, &signing_key)
}

/// Verify a [`SignedStateProof`] completely offline using a raw 32-byte Ed25519 verifying key.
#[must_use]
pub fn verify_signed_state_proof_ed25519_bytes(
    signed: &SignedStateProof,
    verifying_key_bytes: &[u8; 32],
) -> StateProofVerification {
    match VerifyingKey::from_bytes(verifying_key_bytes) {
        Ok(verifying_key) => verify_signed_state_proof_ed25519(signed, &verifying_key),
        Err(err) => StateProofVerification {
            valid: false,
            expected_root: signed.proof.merkle_root_sha384.clone(),
            actual_root: String::new(),
            errors: vec![format!("invalid ed25519 verifying key bytes: {err}")],
        },
    }
}

/// Verify both the underlying [`VerifiableStateProof`] and its Ed25519 attestation completely offline.
#[must_use]
pub fn verify_signed_state_proof_ed25519(
    signed: &SignedStateProof,
    verifying_key: &VerifyingKey,
) -> StateProofVerification {
    let mut report = verify_state_proof_offline(&signed.proof);
    if signed.signature_algorithm != "ed25519" {
        report.errors.push(format!(
            "unsupported signature_algorithm: expected ed25519, got {}",
            signed.signature_algorithm
        ));
    } else {
        match hex::decode(&signed.signature_hex) {
            Ok(bytes) => match Signature::from_slice(&bytes) {
                Ok(sig) => match state_proof_signing_bytes(
                    &signed.proof,
                    &signed.signer_id,
                    signed.signed_at,
                ) {
                    Ok(msg) => {
                        if verifying_key.verify_strict(&msg, &sig).is_err() {
                            report.errors.push(
                                "ed25519 state proof signature verification failed".to_string(),
                            );
                        }
                    }
                    Err(err) => report.errors.push(format!("signing bytes error: {err}")),
                },
                Err(err) => report.errors.push(format!("invalid ed25519 signature bytes: {err}")),
            },
            Err(err) => report.errors.push(format!("invalid signature_hex: {err}")),
        }
    }
    report.valid = report.errors.is_empty();
    report
}

/// Single signer's Ed25519 attestation inside a [`QuorumSignedStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumStateProofSignature {
    pub signer_id: String,
    pub signature_algorithm: String,
    pub signature_hex: String,
    pub signed_at: DateTime<Utc>,
}

/// Multi-signature (M-of-N) Ed25519 quorum attestation over a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumSignedStateProof {
    pub proof: VerifiableStateProof,
    pub threshold: usize,
    pub signatures: Vec<QuorumStateProofSignature>,
}

/// Result of offline M-of-N quorum state proof verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumStateProofVerification {
    pub valid: bool,
    pub threshold: usize,
    pub valid_signers: Vec<String>,
    pub expected_root: String,
    pub actual_root: String,
    pub errors: Vec<String>,
}

/// Sign a [`VerifiableStateProof`] with multiple Ed25519 signers for M-of-N institutional quorum attestation.
pub fn sign_state_proof_quorum_ed25519(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[(&str, &SigningKey)],
) -> Result<QuorumSignedStateProof> {
    if threshold == 0 {
        return Err(CommerceError::ValidationError(
            "quorum threshold must be at least 1".to_string(),
        ));
    }
    if signers.len() < threshold {
        return Err(CommerceError::ValidationError(format!(
            "quorum threshold {threshold} exceeds provided signers ({})",
            signers.len()
        )));
    }
    let mut seen = BTreeSet::new();
    let mut signatures = Vec::with_capacity(signers.len());
    let signed_at = Utc::now();
    for (signer_id, signing_key) in signers {
        if signer_id.trim().is_empty() {
            return Err(CommerceError::ValidationError("signer_id must not be empty".to_string()));
        }
        if !seen.insert((*signer_id).to_string()) {
            return Err(CommerceError::ValidationError(format!(
                "duplicate signer_id in quorum signing: {signer_id}"
            )));
        }
        let msg = state_proof_signing_bytes(&proof, signer_id, signed_at)?;
        let sig = signing_key.sign(&msg);
        signatures.push(QuorumStateProofSignature {
            signer_id: (*signer_id).to_string(),
            signature_algorithm: "ed25519".to_string(),
            signature_hex: hex::encode(sig.to_bytes()),
            signed_at,
        });
    }
    Ok(QuorumSignedStateProof { proof, threshold, signatures })
}

/// Verify a [`QuorumSignedStateProof`] completely offline against a trusted signer registry
/// and a required M-of-N threshold.
#[must_use]
pub fn verify_quorum_signed_state_proof_ed25519(
    quorum: &QuorumSignedStateProof,
    trusted_keys: &BTreeMap<String, VerifyingKey>,
    required_threshold: usize,
) -> QuorumStateProofVerification {
    let base = verify_state_proof_offline(&quorum.proof);
    let mut errors = base.errors;
    let mut valid_signers = Vec::new();
    let mut seen_signers = BTreeSet::new();

    if required_threshold == 0 {
        errors.push("required_threshold must be at least 1".to_string());
    }
    if quorum.threshold < required_threshold {
        errors.push(format!(
            "proof threshold {} is below required threshold {required_threshold}",
            quorum.threshold
        ));
    }

    for entry in &quorum.signatures {
        if !seen_signers.insert(entry.signer_id.clone()) {
            errors.push(format!("duplicate signer attestation for {}", entry.signer_id));
            continue;
        }
        if entry.signature_algorithm != "ed25519" {
            errors.push(format!(
                "signer {} uses unsupported signature_algorithm {}",
                entry.signer_id, entry.signature_algorithm
            ));
            continue;
        }
        let Some(verifying_key) = trusted_keys.get(&entry.signer_id) else {
            continue;
        };
        let Ok(sig_bytes) = hex::decode(&entry.signature_hex) else {
            errors.push(format!("signer {} has invalid signature_hex", entry.signer_id));
            continue;
        };
        let Ok(sig) = Signature::from_slice(&sig_bytes) else {
            errors.push(format!("signer {} has invalid ed25519 signature length", entry.signer_id));
            continue;
        };
        match state_proof_signing_bytes(&quorum.proof, &entry.signer_id, entry.signed_at) {
            Ok(msg) if verifying_key.verify_strict(&msg, &sig).is_ok() => {
                valid_signers.push(entry.signer_id.clone());
            }
            Ok(_) => {
                errors.push(format!(
                    "ed25519 signature verification failed for signer {}",
                    entry.signer_id
                ));
            }
            Err(err) => {
                errors.push(format!("signing bytes error for signer {}: {err}", entry.signer_id));
            }
        }
    }

    if valid_signers.len() < required_threshold {
        errors.push(format!(
            "quorum not met: {} valid trusted signer(s) < required threshold {required_threshold}",
            valid_signers.len()
        ));
    }

    QuorumStateProofVerification {
        valid: errors.is_empty(),
        threshold: required_threshold,
        valid_signers,
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        errors,
    }
}

/// Verify a [`QuorumSignedStateProof`] completely offline using a map of
/// `signer_id -> 64-char hex Ed25519 verifying key`.
pub fn verify_quorum_signed_state_proof_ed25519_hex(
    quorum: &QuorumSignedStateProof,
    trusted_keys_hex: &BTreeMap<String, String>,
    required_threshold: usize,
) -> Result<QuorumStateProofVerification> {
    let mut trusted = BTreeMap::new();
    for (signer_id, hex_key) in trusted_keys_hex {
        let bytes = parse_ed25519_seed_hex(hex_key)?;
        let vk = VerifyingKey::from_bytes(&bytes).map_err(|err| {
            CommerceError::ValidationError(format!(
                "invalid ed25519 public key for signer {signer_id}: {err}"
            ))
        })?;
        trusted.insert(signer_id.clone(), vk);
    }
    Ok(verify_quorum_signed_state_proof_ed25519(quorum, &trusted, required_threshold))
}

/// Compute the full 48-byte CNSA 2.0 `SHA-384` digest over the canonical state proof signing bytes
/// (zero truncation — preserves full 192-bit CNSA 2.0 Level 5 security).
pub fn state_proof_sha384_digest(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
) -> Result<[u8; 48]> {
    let msg = state_proof_signing_bytes(proof, signer_id, signed_at)?;
    Ok(Sha384::digest(&msg).into())
}

/// Compute a 32-byte truncated `SHA-384` digest for legacy `mldsa87` / `ed25519+mldsa87` compatibility.
fn state_proof_pqc_digest(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
) -> Result<[u8; 32]> {
    let sha384 = state_proof_sha384_digest(proof, signer_id, signed_at)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&sha384[..32]);
    Ok(out)
}

/// Sign a [`VerifiableStateProof`] with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` over the
/// **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
pub fn sign_state_proof_mldsa87_sha384_at(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed: &[u8; 32],
    signed_at: DateTime<Utc>,
) -> Result<SignedStateProof> {
    use stateset_crypto::pqc::{
        AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_sha384_digest,
    };

    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CommerceError::ValidationError("signer_id must not be empty".to_string()));
    }
    let digest = state_proof_sha384_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!(
            "ML-DSA-87 SHA-384 state proof signing failed: {err}"
        ))
    })?;
    Ok(SignedStateProof {
        proof,
        signer_id,
        signature_algorithm: STATE_PROOF_ALG_MLDSA87_SHA384.to_string(),
        signature_hex: hex::encode(&bundle.pq_signature),
        signed_at,
    })
}

/// Sign a [`VerifiableStateProof`] with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` over the
/// **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation) at the current UTC time.
pub fn sign_state_proof_mldsa87_sha384(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed: &[u8; 32],
) -> Result<SignedStateProof> {
    sign_state_proof_mldsa87_sha384_at(proof, signer_id, mldsa87_seed, Utc::now())
}

/// Sign a [`VerifiableStateProof`] with legacy `ML-DSA-87` (32-byte truncated SHA-384).
/// Prefer [`sign_state_proof_mldsa87_sha384`] for strict CNSA 2.0 Level 5 deployments.
pub fn sign_state_proof_mldsa87(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed: &[u8; 32],
) -> Result<SignedStateProof> {
    use stateset_crypto::pqc::{AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_event_hash};

    let signer_id = signer_id.into();
    let signed_at = Utc::now();
    let digest = state_proof_pqc_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!("ML-DSA-87 state proof signing failed: {err}"))
    })?;
    Ok(SignedStateProof {
        proof,
        signer_id,
        signature_algorithm: STATE_PROOF_ALG_MLDSA87_LEGACY.to_string(),
        signature_hex: hex::encode(&bundle.pq_signature),
        signed_at,
    })
}

fn verify_mldsa87_entry(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
    signature_algorithm: &str,
    signature_hex: &str,
    mldsa87_public_key: &[u8],
) -> std::result::Result<(), String> {
    use stateset_crypto::pqc::{
        AgileSignatureBundle, AgileSigningPublicKey, SignatureAlgorithm,
        agile_verify_event_signature, agile_verify_sha384_digest,
    };

    let pq_signature =
        hex::decode(signature_hex).map_err(|err| format!("invalid signature_hex: {err}"))?;
    let bundle = AgileSignatureBundle {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_signature: None,
        pq_signature,
    };
    let public_key = AgileSigningPublicKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_public_key: None,
        pq_public_key: mldsa87_public_key.to_vec(),
    };
    match signature_algorithm {
        STATE_PROOF_ALG_MLDSA87_SHA384 => {
            let digest = state_proof_sha384_digest(proof, signer_id, signed_at)
                .map_err(|err| format!("signing digest error: {err}"))?;
            if !agile_verify_sha384_digest(&digest, &bundle, &public_key) {
                return Err("mldsa87-sha384 state proof signature verification failed".to_string());
            }
            Ok(())
        }
        STATE_PROOF_ALG_MLDSA87_LEGACY => {
            let digest = state_proof_pqc_digest(proof, signer_id, signed_at)
                .map_err(|err| format!("signing digest error: {err}"))?;
            if !agile_verify_event_signature(&digest, &bundle, &public_key) {
                return Err("mldsa87 state proof signature verification failed".to_string());
            }
            Ok(())
        }
        other => Err(format!(
            "unsupported signature_algorithm: expected mldsa87-sha384 or mldsa87, got {other}"
        )),
    }
}

/// Verify a pure CNSA 2.0 `ML-DSA-87` [`SignedStateProof`] (`mldsa87-sha384` or legacy `mldsa87`)
/// completely offline under an explicit [`StateProofSecurityPolicy`].
#[must_use]
pub fn verify_signed_state_proof_mldsa87_with_policy(
    signed: &SignedStateProof,
    mldsa87_public_key: &[u8],
    policy: StateProofSecurityPolicy,
) -> StateProofVerification {
    let mut report = verify_state_proof_offline(&signed.proof);
    if !policy.allows_algorithm(&signed.signature_algorithm) {
        report.errors.push(format!(
            "signature algorithm '{}' violates security policy {policy:?}",
            signed.signature_algorithm
        ));
    } else if let Err(msg) = verify_mldsa87_entry(
        &signed.proof,
        &signed.signer_id,
        signed.signed_at,
        &signed.signature_algorithm,
        &signed.signature_hex,
        mldsa87_public_key,
    ) {
        report.errors.push(msg);
    }
    report.valid = report.errors.is_empty();
    report
}

/// Verify a pure CNSA 2.0 `ML-DSA-87` [`SignedStateProof`] completely offline.
/// Accepts both full 48-byte `mldsa87-sha384` and legacy `mldsa87`.
#[must_use]
pub fn verify_signed_state_proof_mldsa87(
    signed: &SignedStateProof,
    mldsa87_public_key: &[u8],
) -> StateProofVerification {
    verify_signed_state_proof_mldsa87_with_policy(
        signed,
        mldsa87_public_key,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Sign a [`VerifiableStateProof`] with hybrid `ed25519+mldsa87-sha384` over the
/// **full 48-byte `SHA-384` digest** (zero truncation).
pub fn sign_state_proof_hybrid_ed25519_mldsa87_sha384_at(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed: &[u8; 32],
    mldsa87_seed: &[u8; 32],
    signed_at: DateTime<Utc>,
) -> Result<SignedStateProof> {
    use stateset_crypto::pqc::{
        AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_sha384_digest,
    };

    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CommerceError::ValidationError("signer_id must not be empty".to_string()));
    }
    let digest = state_proof_sha384_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(*ed25519_seed),
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!(
            "ed25519+mldsa87-sha384 state proof signing failed: {err}"
        ))
    })?;
    let mut combined = Vec::with_capacity(64 + bundle.pq_signature.len());
    if let Some(ed_sig) = bundle.ed25519_signature {
        combined.extend_from_slice(&ed_sig);
    }
    combined.extend_from_slice(&bundle.pq_signature);
    Ok(SignedStateProof {
        proof,
        signer_id,
        signature_algorithm: STATE_PROOF_ALG_HYBRID_SHA384.to_string(),
        signature_hex: hex::encode(combined),
        signed_at,
    })
}

/// Sign a [`VerifiableStateProof`] with hybrid `ed25519+mldsa87-sha384` over the
/// **full 48-byte `SHA-384` digest** at the current UTC time.
pub fn sign_state_proof_hybrid_ed25519_mldsa87_sha384(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed: &[u8; 32],
    mldsa87_seed: &[u8; 32],
) -> Result<SignedStateProof> {
    sign_state_proof_hybrid_ed25519_mldsa87_sha384_at(
        proof,
        signer_id,
        ed25519_seed,
        mldsa87_seed,
        Utc::now(),
    )
}

/// Sign a [`VerifiableStateProof`] with legacy hybrid `ed25519+mldsa87` (32-byte truncated SHA-384).
/// Prefer [`sign_state_proof_hybrid_ed25519_mldsa87_sha384`] for strict CNSA 2.0 Level 5 deployments.
pub fn sign_state_proof_hybrid_ed25519_mldsa87(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed: &[u8; 32],
    mldsa87_seed: &[u8; 32],
) -> Result<SignedStateProof> {
    use stateset_crypto::pqc::{AgileSigningPrivateKey, SignatureAlgorithm, agile_sign_event_hash};

    let signer_id = signer_id.into();
    let signed_at = Utc::now();
    let digest = state_proof_pqc_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(*ed25519_seed),
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key).map_err(|err| {
        CommerceError::ValidationError(format!("ed25519+mldsa87 state proof signing failed: {err}"))
    })?;
    let mut combined = Vec::with_capacity(64 + bundle.pq_signature.len());
    if let Some(ed_sig) = bundle.ed25519_signature {
        combined.extend_from_slice(&ed_sig);
    }
    combined.extend_from_slice(&bundle.pq_signature);
    Ok(SignedStateProof {
        proof,
        signer_id,
        signature_algorithm: STATE_PROOF_ALG_HYBRID_LEGACY.to_string(),
        signature_hex: hex::encode(combined),
        signed_at,
    })
}

fn verify_hybrid_entry(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
    signature_algorithm: &str,
    signature_hex: &str,
    ed25519_public_key: &[u8; 32],
    mldsa87_public_key: &[u8],
) -> std::result::Result<(), String> {
    use stateset_crypto::pqc::{
        AgileSignatureBundle, AgileSigningPublicKey, SignatureAlgorithm,
        agile_verify_event_signature, agile_verify_sha384_digest,
    };

    let combined =
        hex::decode(signature_hex).map_err(|err| format!("invalid signature_hex: {err}"))?;
    if combined.len() <= 64 {
        return Err("invalid ed25519+mldsa87 signature: expected >64 combined bytes".to_string());
    }
    let mut ed_sig = [0u8; 64];
    ed_sig.copy_from_slice(&combined[..64]);
    let pq_signature = combined[64..].to_vec();
    let bundle = AgileSignatureBundle {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_signature: Some(ed_sig),
        pq_signature,
    };
    let public_key = AgileSigningPublicKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_public_key: Some(*ed25519_public_key),
        pq_public_key: mldsa87_public_key.to_vec(),
    };
    match signature_algorithm {
        STATE_PROOF_ALG_HYBRID_SHA384 => {
            let digest = state_proof_sha384_digest(proof, signer_id, signed_at)
                .map_err(|err| format!("signing digest error: {err}"))?;
            if !agile_verify_sha384_digest(&digest, &bundle, &public_key) {
                return Err(
                    "ed25519+mldsa87-sha384 state proof signature verification failed".to_string()
                );
            }
            Ok(())
        }
        STATE_PROOF_ALG_HYBRID_LEGACY => {
            let digest = state_proof_pqc_digest(proof, signer_id, signed_at)
                .map_err(|err| format!("signing digest error: {err}"))?;
            if !agile_verify_event_signature(&digest, &bundle, &public_key) {
                return Err("ed25519+mldsa87 state proof signature verification failed".to_string());
            }
            Ok(())
        }
        other => Err(format!(
            "unsupported signature_algorithm: expected ed25519+mldsa87-sha384 or ed25519+mldsa87, got {other}"
        )),
    }
}

/// Verify a hybrid `ed25519+mldsa87-sha384` or legacy `ed25519+mldsa87` [`SignedStateProof`]
/// completely offline under an explicit [`StateProofSecurityPolicy`].
#[must_use]
pub fn verify_signed_state_proof_hybrid_ed25519_mldsa87_with_policy(
    signed: &SignedStateProof,
    ed25519_public_key: &[u8; 32],
    mldsa87_public_key: &[u8],
    policy: StateProofSecurityPolicy,
) -> StateProofVerification {
    let mut report = verify_state_proof_offline(&signed.proof);
    if !policy.allows_algorithm(&signed.signature_algorithm) {
        report.errors.push(format!(
            "signature algorithm '{}' violates security policy {policy:?}",
            signed.signature_algorithm
        ));
    } else if let Err(msg) = verify_hybrid_entry(
        &signed.proof,
        &signed.signer_id,
        signed.signed_at,
        &signed.signature_algorithm,
        &signed.signature_hex,
        ed25519_public_key,
        mldsa87_public_key,
    ) {
        report.errors.push(msg);
    }
    report.valid = report.errors.is_empty();
    report
}

/// Verify a hybrid `ed25519+mldsa87` or `ed25519+mldsa87-sha384` [`SignedStateProof`] offline.
#[must_use]
pub fn verify_signed_state_proof_hybrid_ed25519_mldsa87(
    signed: &SignedStateProof,
    ed25519_public_key: &[u8; 32],
    mldsa87_public_key: &[u8],
) -> StateProofVerification {
    verify_signed_state_proof_hybrid_ed25519_mldsa87_with_policy(
        signed,
        ed25519_public_key,
        mldsa87_public_key,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Derive the lowercase hex FIPS 204 `ML-DSA-87` verifying key from a 32-byte seed.
#[must_use]
pub fn mldsa87_public_key_hex_from_seed(mldsa87_seed: &[u8; 32]) -> String {
    hex::encode(stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(mldsa87_seed))
}

/// Verify a pure CNSA 2.0 `ML-DSA-87` [`SignedStateProof`] offline under an explicit policy.
pub fn verify_signed_state_proof_mldsa87_hex_with_policy(
    signed: &SignedStateProof,
    mldsa87_public_key_hex: &str,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification> {
    let pk_bytes = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
        CommerceError::ValidationError(format!("invalid ML-DSA-87 public key hex: {err}"))
    })?;
    Ok(verify_signed_state_proof_mldsa87_with_policy(signed, &pk_bytes, policy))
}

/// Verify a pure CNSA 2.0 `ML-DSA-87` [`SignedStateProof`] completely offline using a hex public key.
pub fn verify_signed_state_proof_mldsa87_hex(
    signed: &SignedStateProof,
    mldsa87_public_key_hex: &str,
) -> Result<StateProofVerification> {
    verify_signed_state_proof_mldsa87_hex_with_policy(
        signed,
        mldsa87_public_key_hex,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Verify a hybrid `ed25519+mldsa87(-sha384)` [`SignedStateProof`] offline under an explicit policy.
pub fn verify_signed_state_proof_hybrid_hex_with_policy(
    signed: &SignedStateProof,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification> {
    let ed_pk = parse_ed25519_seed_hex(ed25519_public_key_hex)?;
    let pq_pk = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
        CommerceError::ValidationError(format!("invalid ML-DSA-87 public key hex: {err}"))
    })?;
    Ok(verify_signed_state_proof_hybrid_ed25519_mldsa87_with_policy(signed, &ed_pk, &pq_pk, policy))
}

/// Sign a [`VerifiableStateProof`] with multiple CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signers
/// over the **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero classical assumptions).
pub fn sign_state_proof_quorum_mldsa87_sha384(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[(&str, &[u8; 32])],
) -> Result<QuorumSignedStateProof> {
    if threshold == 0 {
        return Err(CommerceError::ValidationError(
            "quorum threshold must be at least 1".to_string(),
        ));
    }
    if signers.len() < threshold {
        return Err(CommerceError::ValidationError(format!(
            "quorum threshold {threshold} exceeds provided signers ({})",
            signers.len()
        )));
    }
    let mut seen = BTreeSet::new();
    let mut signatures = Vec::with_capacity(signers.len());
    let signed_at = Utc::now();
    for (signer_id, seed) in signers {
        if signer_id.trim().is_empty() {
            return Err(CommerceError::ValidationError("signer_id must not be empty".to_string()));
        }
        if !seen.insert((*signer_id).to_string()) {
            return Err(CommerceError::ValidationError(format!(
                "duplicate signer_id in quorum signing: {signer_id}"
            )));
        }
        let signed =
            sign_state_proof_mldsa87_sha384_at(proof.clone(), *signer_id, seed, signed_at)?;
        signatures.push(QuorumStateProofSignature {
            signer_id: signed.signer_id,
            signature_algorithm: signed.signature_algorithm,
            signature_hex: signed.signature_hex,
            signed_at: signed.signed_at,
        });
    }
    Ok(QuorumSignedStateProof { proof, threshold, signatures })
}

/// Sign a [`VerifiableStateProof`] with algorithm-agile signers (Ed25519, pure `mldsa87-sha384`,
/// and/or hybrid `ed25519+mldsa87-sha384`) for `M-of-N` quorum attestation.
pub fn sign_state_proof_quorum_with_seeds(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[QuorumSignerSeed],
) -> Result<QuorumSignedStateProof> {
    if threshold == 0 {
        return Err(CommerceError::ValidationError(
            "quorum threshold must be at least 1".to_string(),
        ));
    }
    if signers.len() < threshold {
        return Err(CommerceError::ValidationError(format!(
            "quorum threshold {threshold} exceeds provided signers ({})",
            signers.len()
        )));
    }
    let mut seen = BTreeSet::new();
    let mut signatures = Vec::with_capacity(signers.len());
    let signed_at = Utc::now();
    for entry in signers {
        match entry {
            QuorumSignerSeed::Ed25519 { signer_id, seed_hex } => {
                if signer_id.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "signer_id must not be empty".to_string(),
                    ));
                }
                if !seen.insert(signer_id.clone()) {
                    return Err(CommerceError::ValidationError(format!(
                        "duplicate signer_id in quorum signing: {signer_id}"
                    )));
                }
                let seed = parse_ed25519_seed_hex(seed_hex)?;
                let sk = SigningKey::from_bytes(&seed);
                let signed =
                    sign_state_proof_ed25519_at(proof.clone(), signer_id.clone(), &sk, signed_at)?;
                signatures.push(QuorumStateProofSignature {
                    signer_id: signed.signer_id,
                    signature_algorithm: signed.signature_algorithm,
                    signature_hex: signed.signature_hex,
                    signed_at: signed.signed_at,
                });
            }
            QuorumSignerSeed::MlDsa87Sha384 { signer_id, seed_hex } => {
                if signer_id.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "signer_id must not be empty".to_string(),
                    ));
                }
                if !seen.insert(signer_id.clone()) {
                    return Err(CommerceError::ValidationError(format!(
                        "duplicate signer_id in quorum signing: {signer_id}"
                    )));
                }
                let seed = parse_ed25519_seed_hex(seed_hex)?;
                let signed = sign_state_proof_mldsa87_sha384_at(
                    proof.clone(),
                    signer_id.clone(),
                    &seed,
                    signed_at,
                )?;
                signatures.push(QuorumStateProofSignature {
                    signer_id: signed.signer_id,
                    signature_algorithm: signed.signature_algorithm,
                    signature_hex: signed.signature_hex,
                    signed_at: signed.signed_at,
                });
            }
            QuorumSignerSeed::HybridSha384 { signer_id, ed25519_seed_hex, mldsa87_seed_hex } => {
                if signer_id.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "signer_id must not be empty".to_string(),
                    ));
                }
                if !seen.insert(signer_id.clone()) {
                    return Err(CommerceError::ValidationError(format!(
                        "duplicate signer_id in quorum signing: {signer_id}"
                    )));
                }
                let ed_seed = parse_ed25519_seed_hex(ed25519_seed_hex)?;
                let pq_seed = parse_ed25519_seed_hex(mldsa87_seed_hex)?;
                let signed = sign_state_proof_hybrid_ed25519_mldsa87_sha384_at(
                    proof.clone(),
                    signer_id.clone(),
                    &ed_seed,
                    &pq_seed,
                    signed_at,
                )?;
                signatures.push(QuorumStateProofSignature {
                    signer_id: signed.signer_id,
                    signature_algorithm: signed.signature_algorithm,
                    signature_hex: signed.signature_hex,
                    signed_at: signed.signed_at,
                });
            }
        }
    }
    Ok(QuorumSignedStateProof { proof, threshold, signatures })
}

/// Verify an algorithm-agile `M-of-N` [`QuorumSignedStateProof`] completely offline
/// against a trusted key registry supporting `Ed25519`, `ML-DSA-87`, and `Ed25519+ML-DSA-87`,
/// enforcing the specified [`StateProofSecurityPolicy`].
pub fn verify_quorum_signed_state_proof_with_policy(
    quorum: &QuorumSignedStateProof,
    trusted_keys: &BTreeMap<String, QuorumTrustedKey>,
    required_threshold: usize,
    policy: StateProofSecurityPolicy,
) -> Result<QuorumStateProofVerification> {
    enum ParsedKey {
        Ed25519(VerifyingKey),
        MlDsa87(Vec<u8>),
        Hybrid([u8; 32], Vec<u8>),
    }

    let mut parsed = BTreeMap::new();
    for (signer_id, key) in trusted_keys {
        match key {
            QuorumTrustedKey::Ed25519 { public_key_hex } => {
                let bytes = parse_ed25519_seed_hex(public_key_hex)?;
                let vk = VerifyingKey::from_bytes(&bytes).map_err(|err| {
                    CommerceError::ValidationError(format!(
                        "invalid ed25519 public key for signer {signer_id}: {err}"
                    ))
                })?;
                parsed.insert(signer_id.clone(), ParsedKey::Ed25519(vk));
            }
            QuorumTrustedKey::MlDsa87 { public_key_hex } => {
                let bytes = hex::decode(public_key_hex.trim()).map_err(|err| {
                    CommerceError::ValidationError(format!(
                        "invalid ML-DSA-87 public key hex for signer {signer_id}: {err}"
                    ))
                })?;
                parsed.insert(signer_id.clone(), ParsedKey::MlDsa87(bytes));
            }
            QuorumTrustedKey::Ed25519MlDsa87 { ed25519_public_key_hex, mldsa87_public_key_hex } => {
                let ed_bytes = parse_ed25519_seed_hex(ed25519_public_key_hex)?;
                let pq_bytes = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
                    CommerceError::ValidationError(format!(
                        "invalid ML-DSA-87 public key hex for signer {signer_id}: {err}"
                    ))
                })?;
                parsed.insert(signer_id.clone(), ParsedKey::Hybrid(ed_bytes, pq_bytes));
            }
        }
    }

    let base = verify_state_proof_offline(&quorum.proof);
    let mut errors = base.errors;
    let mut valid_signers = Vec::new();
    let mut seen_signers = BTreeSet::new();

    if required_threshold == 0 {
        errors.push("required_threshold must be at least 1".to_string());
    }
    if quorum.threshold < required_threshold {
        errors.push(format!(
            "proof threshold {} is below required threshold {required_threshold}",
            quorum.threshold
        ));
    }

    for entry in &quorum.signatures {
        if !seen_signers.insert(entry.signer_id.clone()) {
            errors.push(format!("duplicate signer attestation for {}", entry.signer_id));
            continue;
        }
        if !policy.allows_algorithm(&entry.signature_algorithm) {
            errors.push(format!(
                "signer {} uses algorithm '{}' which violates security policy {policy:?}",
                entry.signer_id, entry.signature_algorithm
            ));
            continue;
        }
        let Some(trusted_key) = parsed.get(&entry.signer_id) else {
            continue;
        };
        match (trusted_key, entry.signature_algorithm.as_str()) {
            (ParsedKey::Ed25519(verifying_key), STATE_PROOF_ALG_ED25519) => {
                let Ok(sig_bytes) = hex::decode(&entry.signature_hex) else {
                    errors.push(format!("signer {} has invalid signature_hex", entry.signer_id));
                    continue;
                };
                let Ok(sig) = Signature::from_slice(&sig_bytes) else {
                    errors.push(format!(
                        "signer {} has invalid ed25519 signature length",
                        entry.signer_id
                    ));
                    continue;
                };
                match state_proof_signing_bytes(&quorum.proof, &entry.signer_id, entry.signed_at) {
                    Ok(msg) if verifying_key.verify_strict(&msg, &sig).is_ok() => {
                        valid_signers.push(entry.signer_id.clone());
                    }
                    Ok(_) => {
                        errors.push(format!(
                            "ed25519 signature verification failed for signer {}",
                            entry.signer_id
                        ));
                    }
                    Err(err) => {
                        errors.push(format!(
                            "signing bytes error for signer {}: {err}",
                            entry.signer_id
                        ));
                    }
                }
            }
            (
                ParsedKey::MlDsa87(pk_bytes),
                STATE_PROOF_ALG_MLDSA87_SHA384 | STATE_PROOF_ALG_MLDSA87_LEGACY,
            ) => match verify_mldsa87_entry(
                &quorum.proof,
                &entry.signer_id,
                entry.signed_at,
                &entry.signature_algorithm,
                &entry.signature_hex,
                pk_bytes,
            ) {
                Ok(()) => valid_signers.push(entry.signer_id.clone()),
                Err(msg) => errors.push(format!("signer {}: {msg}", entry.signer_id)),
            },
            (
                ParsedKey::Hybrid(ed_pk, pq_pk),
                STATE_PROOF_ALG_HYBRID_SHA384 | STATE_PROOF_ALG_HYBRID_LEGACY,
            ) => match verify_hybrid_entry(
                &quorum.proof,
                &entry.signer_id,
                entry.signed_at,
                &entry.signature_algorithm,
                &entry.signature_hex,
                ed_pk,
                pq_pk,
            ) {
                Ok(()) => valid_signers.push(entry.signer_id.clone()),
                Err(msg) => errors.push(format!("signer {}: {msg}", entry.signer_id)),
            },
            (_, other) => {
                errors.push(format!(
                    "signer {} algorithm '{other}' does not match trusted key type",
                    entry.signer_id
                ));
            }
        }
    }

    if valid_signers.len() < required_threshold {
        errors.push(format!(
            "quorum not met: {} valid trusted signer(s) < required threshold {required_threshold}",
            valid_signers.len()
        ));
    }

    Ok(QuorumStateProofVerification {
        valid: errors.is_empty(),
        threshold: required_threshold,
        valid_signers,
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_state_proof_verifies_and_detects_tampering() {
        let leaves = vec![
            build_state_leaf(
                "gl_trial_balance",
                4,
                serde_json::json!({ "total_debits": "250.00", "total_credits": "250.00" }),
            )
            .expect("gl leaf"),
            build_state_leaf(
                "orders_ledger",
                2,
                serde_json::json!({ "totals_by_currency": { "USD": "250.00" } }),
            )
            .expect("orders leaf"),
        ];
        let proof = assemble_state_proof(
            Some("store:prod".into()),
            Some("head-sha384".into()),
            12,
            true,
            leaves,
        )
        .expect("assemble proof");

        assert_eq!(proof.merkle_root_sha384.len(), 96);
        let verified = verify_state_proof_offline(&proof);
        assert!(verified.valid, "errors: {:?}", verified.errors);

        // Tamper with orders total and verify offline verifier catches it.
        let mut tampered = proof.clone();
        tampered.leaves[1].summary =
            serde_json::json!({ "totals_by_currency": { "USD": "999.00" } });
        let tampered_check = verify_state_proof_offline(&tampered);
        assert!(!tampered_check.valid);
        assert!(tampered_check.errors.iter().any(|e| e.contains("checksum mismatch")));

        // Tamper with GL balance and recompute checksum -> balance check still fails closed.
        let mut unbalanced = proof;
        unbalanced.leaves[0] = build_state_leaf(
            "gl_trial_balance",
            4,
            serde_json::json!({ "total_debits": "250.00", "total_credits": "200.00" }),
        )
        .expect("unbalanced");
        unbalanced.merkle_root_sha384 =
            compute_sha384_merkle_root(&unbalanced.leaves).expect("root");
        let unbalanced_check = verify_state_proof_offline(&unbalanced);
        assert!(!unbalanced_check.valid);
        assert!(unbalanced_check.errors.iter().any(|e| e.contains("out of balance")));
    }

    #[test]
    fn signed_state_proof_verifies_and_rejects_wrong_key_or_tamper() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            2,
            serde_json::json!({ "total_debits": "100.00", "total_credits": "100.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:signed-1".into()),
            Some("a".repeat(96)),
            5,
            true,
            vec![leaf],
        )
        .expect("proof");
        let signing_key = SigningKey::from_bytes(&[7u8; 32]);
        let verifying_key = signing_key.verifying_key();
        let wrong_key = SigningKey::from_bytes(&[9u8; 32]).verifying_key();

        let signed = sign_state_proof_ed25519(proof, "node:hq-1", &signing_key).expect("sign");
        assert!(verify_signed_state_proof_ed25519(&signed, &verifying_key).valid);
        assert!(!verify_signed_state_proof_ed25519(&signed, &wrong_key).valid);

        let mut tampered = signed;
        tampered.signer_id = "node:impostor".into();
        assert!(!verify_signed_state_proof_ed25519(&tampered, &verifying_key).valid);
    }

    #[test]
    fn quorum_signed_state_proof_enforces_m_of_n_threshold_and_rejects_duplicates() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            4,
            serde_json::json!({ "total_debits": "500.00", "total_credits": "500.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:treasury".into()),
            Some("b".repeat(96)),
            20,
            true,
            vec![leaf],
        )
        .expect("proof");

        let sk_cfo = SigningKey::from_bytes(&[1u8; 32]);
        let sk_ctrl = SigningKey::from_bytes(&[2u8; 32]);
        let sk_aud = SigningKey::from_bytes(&[3u8; 32]);
        let sk_rogue = SigningKey::from_bytes(&[99u8; 32]);

        let mut trusted = BTreeMap::new();
        trusted.insert("cfo@corp".to_string(), sk_cfo.verifying_key());
        trusted.insert("controller@corp".to_string(), sk_ctrl.verifying_key());
        trusted.insert("auditor@big4".to_string(), sk_aud.verifying_key());

        // 2-of-3 quorum passes
        let quorum = sign_state_proof_quorum_ed25519(
            proof.clone(),
            2,
            &[("cfo@corp", &sk_cfo), ("auditor@big4", &sk_aud)],
        )
        .expect("quorum sign");
        let ok = verify_quorum_signed_state_proof_ed25519(&quorum, &trusted, 2);
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@corp", "auditor@big4"]);

        // Requiring 3-of-3 fails
        let short = verify_quorum_signed_state_proof_ed25519(&quorum, &trusted, 3);
        assert!(!short.valid);
        assert!(short.errors.iter().any(|e| e.contains("quorum not met")));

        // Duplicate signer attack cannot satisfy 2-of-3
        let mut dup = quorum;
        dup.signatures[1] = dup.signatures[0].clone();
        let dup_check = verify_quorum_signed_state_proof_ed25519(&dup, &trusted, 2);
        assert!(!dup_check.valid);
        assert!(dup_check.errors.iter().any(|e| e.contains("duplicate signer")));

        // Untrusted rogue signer does not count toward quorum
        let rogue_quorum = sign_state_proof_quorum_ed25519(
            proof,
            2,
            &[("cfo@corp", &sk_cfo), ("rogue@evil", &sk_rogue)],
        )
        .expect("rogue quorum");
        let rogue_check = verify_quorum_signed_state_proof_ed25519(&rogue_quorum, &trusted, 2);
        assert!(!rogue_check.valid);
        assert_eq!(rogue_check.valid_signers, vec!["cfo@corp"]);
    }

    #[test]
    fn cnsa2_mldsa87_and_hybrid_state_proofs_verify_and_reject_tamper() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            2,
            serde_json::json!({ "total_debits": "750.00", "total_credits": "750.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:cnsa2-pqc".into()),
            Some("c".repeat(96)),
            15,
            true,
            vec![leaf],
        )
        .expect("proof");

        let mldsa_seed = [0x55u8; 32];
        let wrong_mldsa_seed = [0x66u8; 32];
        let mldsa_pk = stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(&mldsa_seed);
        let wrong_mldsa_pk =
            stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(&wrong_mldsa_seed);

        // 1. Pure CNSA 2.0 Level 5 ML-DSA-87
        let pqc_signed =
            sign_state_proof_mldsa87(proof.clone(), "node:cnsa2-1", &mldsa_seed).expect("pqc sign");
        assert_eq!(pqc_signed.signature_algorithm, "mldsa87");
        assert!(verify_signed_state_proof_mldsa87(&pqc_signed, &mldsa_pk).valid);
        assert!(!verify_signed_state_proof_mldsa87(&pqc_signed, &wrong_mldsa_pk).valid);

        let mut pqc_tampered = pqc_signed;
        pqc_tampered.signer_id = "node:evil".into();
        assert!(!verify_signed_state_proof_mldsa87(&pqc_tampered, &mldsa_pk).valid);

        // 2. Hybrid Ed25519 + ML-DSA-87
        let ed_seed = [0x77u8; 32];
        let ed_pk = SigningKey::from_bytes(&ed_seed).verifying_key().to_bytes();
        let wrong_ed_pk = SigningKey::from_bytes(&[0x88u8; 32]).verifying_key().to_bytes();

        let hybrid_signed =
            sign_state_proof_hybrid_ed25519_mldsa87(proof, "node:hybrid-1", &ed_seed, &mldsa_seed)
                .expect("hybrid sign");
        assert_eq!(hybrid_signed.signature_algorithm, "ed25519+mldsa87");
        assert!(
            verify_signed_state_proof_hybrid_ed25519_mldsa87(&hybrid_signed, &ed_pk, &mldsa_pk)
                .valid
        );
        // Reject if either classical OR PQC key is wrong
        assert!(
            !verify_signed_state_proof_hybrid_ed25519_mldsa87(
                &hybrid_signed,
                &wrong_ed_pk,
                &mldsa_pk
            )
            .valid
        );
        assert!(
            !verify_signed_state_proof_hybrid_ed25519_mldsa87(
                &hybrid_signed,
                &ed_pk,
                &wrong_mldsa_pk
            )
            .valid
        );
    }

    #[test]
    fn cnsa2_full_sha384_state_proofs_and_pq_quorums_enforce_strict_policy() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            4,
            serde_json::json!({ "total_debits": "1000.00", "total_credits": "1000.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:cnsa2-strict".into()),
            Some("d".repeat(96)),
            24,
            true,
            vec![leaf],
        )
        .expect("proof");

        let pq_seed_1 = [0x11u8; 32];
        let pq_seed_2 = [0x22u8; 32];
        let pq_seed_3 = [0x33u8; 32];
        let ed_seed = [0x77u8; 32];

        let pk_1_hex = mldsa87_public_key_hex_from_seed(&pq_seed_1);
        let pk_2_hex = mldsa87_public_key_hex_from_seed(&pq_seed_2);
        let pk_3_hex = mldsa87_public_key_hex_from_seed(&pq_seed_3);
        let ed_pk_hex = ed25519_public_key_hex_from_seed(&ed_seed);

        // 1. Full 48-byte SHA-384 ML-DSA-87 passes Cnsa2Strict
        let full_pqc = sign_state_proof_mldsa87_sha384(proof.clone(), "node:cnsa2-l5", &pq_seed_1)
            .expect("sign full sha384");
        assert_eq!(full_pqc.signature_algorithm, STATE_PROOF_ALG_MLDSA87_SHA384);
        assert!(
            verify_signed_state_proof_mldsa87_hex_with_policy(
                &full_pqc,
                &pk_1_hex,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("verify strict")
            .valid
        );

        // 2. Legacy 32-byte truncated ML-DSA-87 fails Cnsa2Strict
        let legacy_pqc =
            sign_state_proof_mldsa87(proof.clone(), "node:legacy", &pq_seed_1).expect("legacy");
        assert!(
            verify_signed_state_proof_mldsa87_hex_with_policy(
                &legacy_pqc,
                &pk_1_hex,
                StateProofSecurityPolicy::PostQuantumRequired
            )
            .expect("verify pq required")
            .valid
        );
        assert!(
            !verify_signed_state_proof_mldsa87_hex_with_policy(
                &legacy_pqc,
                &pk_1_hex,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("verify strict rejects legacy")
            .valid
        );

        // 3. Full 48-byte SHA-384 Hybrid passes Cnsa2Strict
        let full_hybrid = sign_state_proof_hybrid_ed25519_mldsa87_sha384(
            proof.clone(),
            "node:hybrid-l5",
            &ed_seed,
            &pq_seed_1,
        )
        .expect("sign hybrid sha384");
        assert_eq!(full_hybrid.signature_algorithm, STATE_PROOF_ALG_HYBRID_SHA384);
        assert!(
            verify_signed_state_proof_hybrid_hex_with_policy(
                &full_hybrid,
                &ed_pk_hex,
                &pk_1_hex,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("verify hybrid strict")
            .valid
        );

        // 4. Pure CNSA 2.0 Level 5 2-of-3 ML-DSA-87 quorum
        let mut trusted = BTreeMap::new();
        trusted
            .insert("cfo@corp".to_string(), QuorumTrustedKey::MlDsa87 { public_key_hex: pk_1_hex });
        trusted.insert(
            "auditor@corp".to_string(),
            QuorumTrustedKey::MlDsa87 { public_key_hex: pk_2_hex },
        );
        trusted.insert(
            "controller@corp".to_string(),
            QuorumTrustedKey::MlDsa87 { public_key_hex: pk_3_hex },
        );

        let pq_quorum = sign_state_proof_quorum_mldsa87_sha384(
            proof.clone(),
            2,
            &[("cfo@corp", &pq_seed_1), ("auditor@corp", &pq_seed_2)],
        )
        .expect("sign pq quorum");

        let ok = verify_quorum_signed_state_proof_with_policy(
            &pq_quorum,
            &trusted,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify 2-of-3 pq quorum");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@corp", "auditor@corp"]);

        // 3-of-3 fails
        let short = verify_quorum_signed_state_proof_with_policy(
            &pq_quorum,
            &trusted,
            3,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify 3-of-3");
        assert!(!short.valid);

        // Classical Ed25519 quorum is rejected under PostQuantumRequired & Cnsa2Strict
        let sk_ed = SigningKey::from_bytes(&ed_seed);
        let classical_quorum =
            sign_state_proof_quorum_ed25519(proof, 1, &[("ed@corp", &sk_ed)]).expect("ed quorum");
        let ed_trusted = BTreeMap::from([(
            "ed@corp".to_string(),
            QuorumTrustedKey::Ed25519 { public_key_hex: ed_pk_hex },
        )]);
        let rejected = verify_quorum_signed_state_proof_with_policy(
            &classical_quorum,
            &ed_trusted,
            1,
            StateProofSecurityPolicy::PostQuantumRequired,
        )
        .expect("policy rejects classical");
        assert!(!rejected.valid);
    }

    #[test]
    fn golden_quorum_mldsa87_cnsa2_vector_verifies_in_stateset_db() {
        #[derive(Deserialize)]
        struct PqQuorumVector {
            security_policy: String,
            required_threshold: usize,
            trusted_pqc_keys: BTreeMap<String, QuorumTrustedKey>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let raw = include_str!(
            "../../../../bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json"
        );
        let vec: PqQuorumVector = serde_json::from_str(raw).expect("parse golden pq quorum");
        let policy: StateProofSecurityPolicy =
            vec.security_policy.parse().expect("parse security policy");
        let ok = verify_quorum_signed_state_proof_with_policy(
            &vec.quorum_state_proof,
            &vec.trusted_pqc_keys,
            vec.required_threshold,
            policy,
        )
        .expect("verify golden 2-of-3 pq quorum");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);
    }
}
