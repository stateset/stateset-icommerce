//! Offline CNSA 2.0 (`SHA-384` + `RFC 8785 JCS`) store state proof
//! verification and signing for WebAssembly (browsers, Cloudflare Workers,
//! Deno, Bun, and Node.js).
//!
//! 100% wire-compatible with proofs exported by `stateset-embedded`,
//! `stateset-http` (`GET /api/v1/kernel/state-proof`), and all 8 native SDKs
//! (Rust, Node, Python, Go, Swift, .NET, Java, Kotlin).
//!
//! Supports:
//! - Unsigned CNSA 2.0 `SHA-384` Merkle root + domain leaf + GL balance verification
//! - Classical `Ed25519` signed state proofs
//! - Post-quantum CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signed state proofs
//! - Hybrid `ed25519+mldsa87` signed state proofs
//! - Institutional `M-of-N` Ed25519 quorum state proofs

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};
use stateset_crypto::pqc::{
    AgileSignatureBundle, AgileSigningPrivateKey, AgileSigningPublicKey, SignatureAlgorithm,
    agile_sign_event_hash, agile_verify_event_signature, test_vector_ml_dsa_87_public_key,
};
use wasm_bindgen::prelude::*;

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
    pub domain: String,
    pub record_count: u64,
    pub checksum_sha384: String,
    pub summary: serde_json::Value,
}

/// Input leaf descriptor used when constructing a fresh proof from JS/WASM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreStateLeafInput {
    pub domain: String,
    pub record_count: u64,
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

/// Result of offline verification of a [`VerifiableStateProof`] or [`SignedStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StateProofVerification {
    pub valid: bool,
    pub expected_root: String,
    pub actual_root: String,
    pub errors: Vec<String>,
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

/// Signer entry for WASM quorum signing (`{ signer_id, seed_hex }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuorumSignerSeedInput {
    pub signer_id: String,
    pub seed_hex: String,
}

fn to_js_json_value<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    value.serialize(&serializer).map_err(|e| JsError::new(&format!("JS serialization failed: {e}")))
}

fn parse_32_byte_hex(raw_hex: &str, label: &str) -> Result<[u8; 32], String> {
    let bytes = hex::decode(raw_hex.trim()).map_err(|err| format!("invalid {label} hex: {err}"))?;
    bytes.try_into().map_err(|_| format!("{label} must be exactly 32 bytes (64 hex chars)"))
}

/// Compute the canonical `SHA-384` leaf checksum for a domain summary.
pub fn compute_leaf_checksum_sha384(
    domain: &str,
    record_count: u64,
    summary: &serde_json::Value,
) -> Result<String, String> {
    let canonical_payload = serde_json::json!({
        "domain": domain,
        "record_count": record_count,
        "summary": summary,
    });
    let canonical_bytes = serde_jcs::to_vec(&canonical_payload)
        .map_err(|err| format!("JCS canonicalization failed: {err}"))?;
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
) -> Result<StoreStateLeaf, String> {
    let domain = domain.into();
    let checksum_sha384 = compute_leaf_checksum_sha384(&domain, record_count, &summary)?;
    Ok(StoreStateLeaf { domain, record_count, checksum_sha384, summary })
}

/// Compute the deterministic binary `SHA-384` Merkle root over domain leaves.
pub fn compute_sha384_merkle_root(leaves: &[StoreStateLeaf]) -> Result<String, String> {
    if leaves.is_empty() {
        let mut hasher = Sha384::new();
        hasher.update(NODE_DOMAIN_SEP);
        hasher.update(b"empty");
        return Ok(hex::encode(hasher.finalize()));
    }

    let mut level: Vec<Vec<u8>> = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let bytes = hex::decode(&leaf.checksum_sha384)
            .map_err(|err| format!("invalid hex leaf digest for {}: {err}", leaf.domain))?;
        if bytes.len() != 48 {
            return Err(format!(
                "leaf {} checksum must be 48-byte SHA-384 (got {} bytes)",
                leaf.domain,
                bytes.len()
            ));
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
) -> Result<VerifiableStateProof, String> {
    leaves.sort_by(|a, b| a.domain.cmp(&b.domain));
    for pair in leaves.windows(2) {
        if pair[0].domain == pair[1].domain {
            return Err(format!("duplicate domain leaf: {}", pair[0].domain));
        }
    }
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

/// Compute the canonical domain-separated bytes signed by an operator/node key.
pub fn state_proof_signing_bytes(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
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
    .map_err(|err| format!("JCS canonicalization failed: {err}"))?;
    let mut out = Vec::with_capacity(ATTEST_DOMAIN_SEP.len() + canonical.len());
    out.extend_from_slice(ATTEST_DOMAIN_SEP);
    out.extend_from_slice(&canonical);
    Ok(out)
}

fn state_proof_pqc_digest(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: DateTime<Utc>,
) -> Result<[u8; 32], String> {
    let msg = state_proof_signing_bytes(proof, signer_id, signed_at)?;
    let sha384 = Sha384::digest(&msg);
    let mut out = [0u8; 32];
    out.copy_from_slice(&sha384[..32]);
    Ok(out)
}

/// Sign a [`VerifiableStateProof`] with Ed25519 using a 64-char hex 32-byte seed.
pub fn sign_state_proof_ed25519_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    seed_hex: &str,
) -> Result<(String, SignedStateProof), String> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err("signer_id must not be empty".to_string());
    }
    let seed = parse_32_byte_hex(seed_hex, "Ed25519 signing seed")?;
    let signing_key = SigningKey::from_bytes(&seed);
    let public_key_hex = hex::encode(signing_key.verifying_key().to_bytes());
    let signed_at = Utc::now();
    let msg = state_proof_signing_bytes(&proof, &signer_id, signed_at)?;
    let sig = signing_key.sign(&msg);
    Ok((
        public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: "ed25519".to_string(),
            signature_hex: hex::encode(sig.to_bytes()),
            signed_at,
        },
    ))
}

/// Verify an Ed25519 [`SignedStateProof`] completely offline using a 64-char hex public key.
pub fn verify_signed_state_proof_ed25519_hex(
    signed: &SignedStateProof,
    public_key_hex: &str,
) -> Result<StateProofVerification, String> {
    let pk_bytes = parse_32_byte_hex(public_key_hex, "Ed25519 public key")?;
    let verifying_key = VerifyingKey::from_bytes(&pk_bytes)
        .map_err(|err| format!("invalid Ed25519 verifying key bytes: {err}"))?;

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
                        if verifying_key.verify(&msg, &sig).is_err() {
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
    Ok(report)
}

/// Sign a [`VerifiableStateProof`] with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`.
pub fn sign_state_proof_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed_hex: &str,
) -> Result<(String, SignedStateProof), String> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err("signer_id must not be empty".to_string());
    }
    let seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&seed));
    let signed_at = Utc::now();
    let digest = state_proof_pqc_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key)
        .map_err(|err| format!("ML-DSA-87 state proof signing failed: {err}"))?;
    Ok((
        public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: "mldsa87".to_string(),
            signature_hex: hex::encode(&bundle.pq_signature),
            signed_at,
        },
    ))
}

/// Verify a pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` [`SignedStateProof`] completely offline.
pub fn verify_signed_state_proof_mldsa87_hex(
    signed: &SignedStateProof,
    mldsa87_public_key_hex: &str,
) -> Result<StateProofVerification, String> {
    let pk_bytes = hex::decode(mldsa87_public_key_hex.trim())
        .map_err(|err| format!("invalid ML-DSA-87 public key hex: {err}"))?;

    let mut report = verify_state_proof_offline(&signed.proof);
    if signed.signature_algorithm != "mldsa87" {
        report.errors.push(format!(
            "unsupported signature_algorithm: expected mldsa87, got {}",
            signed.signature_algorithm
        ));
    } else {
        match (
            hex::decode(&signed.signature_hex),
            state_proof_pqc_digest(&signed.proof, &signed.signer_id, signed.signed_at),
        ) {
            (Ok(pq_signature), Ok(digest)) => {
                let bundle = AgileSignatureBundle {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_signature: None,
                    pq_signature,
                };
                let public_key = AgileSigningPublicKey {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_public_key: None,
                    pq_public_key: pk_bytes,
                };
                if !agile_verify_event_signature(&digest, &bundle, &public_key) {
                    report
                        .errors
                        .push("mldsa87 state proof signature verification failed".to_string());
                }
            }
            (Err(err), _) => report.errors.push(format!("invalid signature_hex: {err}")),
            (_, Err(err)) => report.errors.push(format!("signing digest error: {err}")),
        }
    }
    report.valid = report.errors.is_empty();
    Ok(report)
}

/// Sign a [`VerifiableStateProof`] with hybrid classical Ed25519 + post-quantum ML-DSA-87.
pub fn sign_state_proof_hybrid_ed25519_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<(String, String, SignedStateProof), String> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err("signer_id must not be empty".to_string());
    }
    let ed_seed = parse_32_byte_hex(ed25519_seed_hex, "Ed25519 signing seed")?;
    let pq_seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let ed_public_key_hex =
        hex::encode(SigningKey::from_bytes(&ed_seed).verifying_key().to_bytes());
    let pq_public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&pq_seed));

    let signed_at = Utc::now();
    let digest = state_proof_pqc_digest(&proof, &signer_id, signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(ed_seed),
        pq_seed: pq_seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key)
        .map_err(|err| format!("ed25519+mldsa87 state proof signing failed: {err}"))?;
    let mut combined = Vec::with_capacity(64 + bundle.pq_signature.len());
    if let Some(ed_sig) = bundle.ed25519_signature {
        combined.extend_from_slice(&ed_sig);
    }
    combined.extend_from_slice(&bundle.pq_signature);

    Ok((
        ed_public_key_hex,
        pq_public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: "ed25519+mldsa87".to_string(),
            signature_hex: hex::encode(combined),
            signed_at,
        },
    ))
}

/// Verify a hybrid `ed25519+mldsa87` [`SignedStateProof`] completely offline.
pub fn verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
    signed: &SignedStateProof,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
) -> Result<StateProofVerification, String> {
    let ed_pk = parse_32_byte_hex(ed25519_public_key_hex, "Ed25519 public key")?;
    let pq_pk = hex::decode(mldsa87_public_key_hex.trim())
        .map_err(|err| format!("invalid ML-DSA-87 public key hex: {err}"))?;

    let mut report = verify_state_proof_offline(&signed.proof);
    if signed.signature_algorithm != "ed25519+mldsa87" {
        report.errors.push(format!(
            "unsupported signature_algorithm: expected ed25519+mldsa87, got {}",
            signed.signature_algorithm
        ));
    } else {
        match (
            hex::decode(&signed.signature_hex),
            state_proof_pqc_digest(&signed.proof, &signed.signer_id, signed.signed_at),
        ) {
            (Ok(combined), Ok(digest)) if combined.len() > 64 => {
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
                    ed25519_public_key: Some(ed_pk),
                    pq_public_key: pq_pk,
                };
                if !agile_verify_event_signature(&digest, &bundle, &public_key) {
                    report.errors.push(
                        "ed25519+mldsa87 state proof signature verification failed".to_string(),
                    );
                }
            }
            (Ok(_), Ok(_)) => report
                .errors
                .push("invalid ed25519+mldsa87 signature: expected >64 combined bytes".to_string()),
            (Err(err), _) => report.errors.push(format!("invalid signature_hex: {err}")),
            (_, Err(err)) => report.errors.push(format!("signing digest error: {err}")),
        }
    }
    report.valid = report.errors.is_empty();
    Ok(report)
}

/// Sign a [`VerifiableStateProof`] with multiple Ed25519 signers for M-of-N quorum attestation.
pub fn sign_state_proof_quorum_ed25519_hex(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[QuorumSignerSeedInput],
) -> Result<QuorumSignedStateProof, String> {
    if threshold == 0 {
        return Err("quorum threshold must be at least 1".to_string());
    }
    if signers.len() < threshold {
        return Err(format!(
            "quorum threshold {threshold} exceeds provided signers ({})",
            signers.len()
        ));
    }
    let mut seen = BTreeSet::new();
    let mut signatures = Vec::with_capacity(signers.len());
    let signed_at = Utc::now();
    for entry in signers {
        if entry.signer_id.trim().is_empty() {
            return Err("signer_id must not be empty".to_string());
        }
        if !seen.insert(entry.signer_id.clone()) {
            return Err(format!("duplicate signer_id in quorum signing: {}", entry.signer_id));
        }
        let seed = parse_32_byte_hex(&entry.seed_hex, "Ed25519 signing seed")?;
        let signing_key = SigningKey::from_bytes(&seed);
        let msg = state_proof_signing_bytes(&proof, &entry.signer_id, signed_at)?;
        let sig = signing_key.sign(&msg);
        signatures.push(QuorumStateProofSignature {
            signer_id: entry.signer_id.clone(),
            signature_algorithm: "ed25519".to_string(),
            signature_hex: hex::encode(sig.to_bytes()),
            signed_at,
        });
    }
    Ok(QuorumSignedStateProof { proof, threshold, signatures })
}

/// Verify an M-of-N Ed25519 [`QuorumSignedStateProof`] completely offline.
pub fn verify_quorum_signed_state_proof_ed25519_hex(
    quorum: &QuorumSignedStateProof,
    trusted_keys_hex: &BTreeMap<String, String>,
    required_threshold: usize,
) -> Result<QuorumStateProofVerification, String> {
    let mut trusted = BTreeMap::new();
    for (signer_id, hex_key) in trusted_keys_hex {
        let bytes = parse_32_byte_hex(hex_key, "Ed25519 public key")?;
        let vk = VerifyingKey::from_bytes(&bytes)
            .map_err(|err| format!("invalid ed25519 public key for signer {signer_id}: {err}"))?;
        trusted.insert(signer_id.clone(), vk);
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
        if entry.signature_algorithm != "ed25519" {
            errors.push(format!(
                "signer {} uses unsupported signature_algorithm {}",
                entry.signer_id, entry.signature_algorithm
            ));
            continue;
        }
        let Some(verifying_key) = trusted.get(&entry.signer_id) else {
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
            Ok(msg) if verifying_key.verify(&msg, &sig).is_ok() => {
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

    Ok(QuorumStateProofVerification {
        valid: errors.is_empty(),
        threshold: required_threshold,
        valid_signers,
        expected_root: base.expected_root,
        actual_root: base.actual_root,
        errors,
    })
}

// ============================================================================
// WASM / JS Exports
// ============================================================================

/// Verify an unsigned CNSA 2.0 (`SHA-384`) store state proof JSON completely offline.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifyStateProof)]
pub fn verify_state_proof_js(proof_json: &str) -> Result<JsValue, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let report = verify_state_proof_offline(&proof);
    to_js_json_value(&report)
}

/// Verify an Ed25519-signed store state proof JSON completely offline using a 64-char hex public key.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProof)]
pub fn verify_signed_state_proof_js(
    signed_proof_json: &str,
    public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_ed25519_hex(&signed, public_key_hex)
        .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Verify a pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signed state proof JSON completely offline.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProofMlDsa87)]
pub fn verify_signed_state_proof_mldsa87_js(
    signed_proof_json: &str,
    mldsa87_public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_mldsa87_hex(&signed, mldsa87_public_key_hex)
        .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Verify a hybrid `ed25519+mldsa87` signed state proof JSON completely offline.
/// Both the classical Ed25519 signature and the FIPS 204 ML-DSA-87 signature must verify.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProofHybrid)]
pub fn verify_signed_state_proof_hybrid_js(
    signed_proof_json: &str,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
        &signed,
        ed25519_public_key_hex,
        mldsa87_public_key_hex,
    )
    .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Verify an M-of-N Ed25519 quorum state proof JSON completely offline against a JSON map of
/// `{ [signer_id]: "<64-char hex Ed25519 public key>" }`.
/// Returns `{ valid, threshold, valid_signers, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifyQuorumStateProof)]
pub fn verify_quorum_state_proof_js(
    quorum_proof_json: &str,
    trusted_keys_json: &str,
    required_threshold: usize,
) -> Result<JsValue, JsError> {
    let quorum: QuorumSignedStateProof = serde_json::from_str(quorum_proof_json)
        .map_err(|e| JsError::new(&format!("invalid quorum state proof JSON: {e}")))?;
    let trusted_keys: BTreeMap<String, String> = serde_json::from_str(trusted_keys_json)
        .map_err(|e| JsError::new(&format!("invalid trusted keys JSON: {e}")))?;
    let report =
        verify_quorum_signed_state_proof_ed25519_hex(&quorum, &trusted_keys, required_threshold)
            .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Build a canonical CNSA 2.0 (`SHA-384`) `VerifiableStateProof` JSON string from domain leaves.
/// `leaves_json` must be a JSON array of `{ domain, record_count, summary }`.
/// `audit_chain_entries` must be a non-negative safe JS integer (`0..=2^53-1`).
#[wasm_bindgen(js_name = buildStateProof)]
pub fn build_state_proof_js(
    store_id: Option<String>,
    audit_chain_head: Option<String>,
    audit_chain_entries: f64,
    audit_chain_valid: bool,
    leaves_json: &str,
) -> Result<String, JsError> {
    const MAX_SAFE_JS_INTEGER: f64 = 9_007_199_254_740_991.0;
    if !audit_chain_entries.is_finite()
        || audit_chain_entries < 0.0
        || audit_chain_entries.fract() != 0.0
        || audit_chain_entries > MAX_SAFE_JS_INTEGER
    {
        return Err(JsError::new("audit_chain_entries must be a non-negative safe integer"));
    }
    let entries_u64 = audit_chain_entries as u64;
    let inputs: Vec<StoreStateLeafInput> = serde_json::from_str(leaves_json)
        .map_err(|e| JsError::new(&format!("invalid leaves JSON: {e}")))?;
    let mut leaves = Vec::with_capacity(inputs.len());
    for item in inputs {
        let leaf = build_state_leaf(item.domain, item.record_count, item.summary)
            .map_err(|e| JsError::new(&e))?;
        leaves.push(leaf);
    }
    let proof = assemble_state_proof(
        store_id.filter(|s| !s.trim().is_empty()),
        audit_chain_head.filter(|s| !s.trim().is_empty()),
        entries_u64,
        audit_chain_valid,
        leaves,
    )
    .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&proof).map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with Ed25519 (64-char hex seed).
/// Returns JSON `{ public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofEd25519)]
pub fn sign_state_proof_ed25519_js(
    proof_json: &str,
    signer_id: &str,
    signing_key_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (public_key_hex, signed_state_proof) =
        sign_state_proof_ed25519_hex(proof, signer_id, signing_key_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`.
/// Returns JSON `{ public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofMlDsa87)]
pub fn sign_state_proof_mldsa87_js(
    proof_json: &str,
    signer_id: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (public_key_hex, signed_state_proof) =
        sign_state_proof_mldsa87_hex(proof, signer_id, mldsa87_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with hybrid `ed25519+mldsa87`.
/// Returns JSON `{ ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofHybrid)]
pub fn sign_state_proof_hybrid_js(
    proof_json: &str,
    signer_id: &str,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
        sign_state_proof_hybrid_ed25519_mldsa87_hex(
            proof,
            signer_id,
            ed25519_seed_hex,
            mldsa87_seed_hex,
        )
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "ed25519_public_key_hex": ed25519_public_key_hex,
        "mldsa87_public_key_hex": mldsa87_public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with an M-of-N Ed25519 quorum.
/// `signers_json` must be a JSON array of `{ signer_id, seed_hex }`.
/// Returns `QuorumSignedStateProof` JSON string.
#[wasm_bindgen(js_name = signStateProofQuorumEd25519)]
pub fn sign_state_proof_quorum_ed25519_js(
    proof_json: &str,
    threshold: usize,
    signers_json: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let signers: Vec<QuorumSignerSeedInput> = serde_json::from_str(signers_json)
        .map_err(|e| JsError::new(&format!("invalid signers JSON: {e}")))?;
    let quorum = sign_state_proof_quorum_ed25519_hex(proof, threshold, &signers)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&quorum).map_err(|e| JsError::new(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_STATE_PROOF: &str = include_str!("../../test-vectors/state-proof-cnsa2-v1.json");
    const GOLDEN_SIGNED_ED25519: &str =
        include_str!("../../test-vectors/signed-state-proof-ed25519-v1.json");
    const GOLDEN_QUORUM_ED25519: &str =
        include_str!("../../test-vectors/quorum-state-proof-ed25519-v1.json");

    #[test]
    fn golden_cnsa2_state_proof_vector_verifies_and_catches_tamper() {
        let proof: VerifiableStateProof =
            serde_json::from_str(GOLDEN_STATE_PROOF).expect("parse golden proof");
        let report = verify_state_proof_offline(&proof);
        assert!(report.valid, "errors: {:?}", report.errors);
        assert_eq!(report.expected_root, report.actual_root);
        assert_eq!(report.actual_root.len(), 96);

        // Tampering a leaf summary fails offline checksum verification
        let mut tampered = proof.clone();
        tampered.leaves[3].summary =
            serde_json::json!({ "totals_by_currency": { "EUR": "49.95", "USD": "999.00" } });
        let tampered_report = verify_state_proof_offline(&tampered);
        assert!(!tampered_report.valid);
        assert!(tampered_report.errors.iter().any(|e| e.contains("checksum mismatch")));

        // Unbalanced GL trial balance fails even with recomputed root
        let mut unbalanced = proof;
        unbalanced.leaves[0] = build_state_leaf(
            "gl_trial_balance",
            2,
            serde_json::json!({ "total_debits": "199.95", "total_credits": "100.00" }),
        )
        .expect("unbalanced leaf");
        unbalanced.merkle_root_sha384 =
            compute_sha384_merkle_root(&unbalanced.leaves).expect("recompute root");
        let unbalanced_report = verify_state_proof_offline(&unbalanced);
        assert!(!unbalanced_report.valid);
        assert!(unbalanced_report.errors.iter().any(|e| e.contains("out of balance")));
    }

    #[test]
    fn golden_ed25519_signed_vector_verifies_and_rejects_wrong_key() {
        #[derive(Deserialize)]
        struct SignedVector {
            public_key_hex: String,
            signed_state_proof: SignedStateProof,
        }
        let vec: SignedVector =
            serde_json::from_str(GOLDEN_SIGNED_ED25519).expect("parse signed vector");

        let ok =
            verify_signed_state_proof_ed25519_hex(&vec.signed_state_proof, &vec.public_key_hex)
                .expect("verify");
        assert!(ok.valid, "errors: {:?}", ok.errors);

        let wrong_pk =
            hex::encode(SigningKey::from_bytes(&[0x99u8; 32]).verifying_key().to_bytes());
        let bad = verify_signed_state_proof_ed25519_hex(&vec.signed_state_proof, &wrong_pk)
            .expect("verify wrong key");
        assert!(!bad.valid);

        let mut tampered = vec.signed_state_proof;
        tampered.proof.store_id = Some("store:tampered".into());
        let tampered_res =
            verify_signed_state_proof_ed25519_hex(&tampered, &vec.public_key_hex).expect("verify");
        assert!(!tampered_res.valid);
    }

    #[test]
    fn golden_quorum_2_of_3_vector_enforces_threshold_and_anti_duplication() {
        #[derive(Deserialize)]
        struct QuorumVector {
            required_threshold: usize,
            trusted_keys: BTreeMap<String, String>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let vec: QuorumVector =
            serde_json::from_str(GOLDEN_QUORUM_ED25519).expect("parse quorum vector");

        let ok = verify_quorum_signed_state_proof_ed25519_hex(
            &vec.quorum_state_proof,
            &vec.trusted_keys,
            vec.required_threshold,
        )
        .expect("verify 2-of-3");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);

        // 3-of-3 threshold must fail
        let short = verify_quorum_signed_state_proof_ed25519_hex(
            &vec.quorum_state_proof,
            &vec.trusted_keys,
            3,
        )
        .expect("verify 3-of-3");
        assert!(!short.valid);
        assert!(short.errors.iter().any(|e| e.contains("quorum not met")));

        // Duplicate signer attack must fail
        let mut dup = vec.quorum_state_proof;
        dup.signatures[1] = dup.signatures[0].clone();
        let dup_res = verify_quorum_signed_state_proof_ed25519_hex(&dup, &vec.trusted_keys, 2)
            .expect("verify dup");
        assert!(!dup_res.valid);
        assert!(dup_res.errors.iter().any(|e| e.contains("duplicate signer")));
    }

    #[test]
    fn mldsa87_and_hybrid_state_proofs_sign_and_verify_offline() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            4,
            serde_json::json!({ "total_debits": "500.00", "total_credits": "500.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:wasm-cnsa2".into()),
            Some("c".repeat(96)),
            10,
            true,
            vec![leaf],
        )
        .expect("proof");

        let pq_seed = "55".repeat(32);
        let wrong_pq_pk = hex::encode(test_vector_ml_dsa_87_public_key(&[0x66u8; 32]));
        let (pq_pk, pqc_signed) =
            sign_state_proof_mldsa87_hex(proof.clone(), "edge:worker-cnsa2", &pq_seed)
                .expect("sign mldsa87");
        assert_eq!(pqc_signed.signature_algorithm, "mldsa87");
        assert!(verify_signed_state_proof_mldsa87_hex(&pqc_signed, &pq_pk).expect("verify").valid);
        assert!(
            !verify_signed_state_proof_mldsa87_hex(&pqc_signed, &wrong_pq_pk)
                .expect("verify wrong key")
                .valid
        );

        let mut pqc_tampered = pqc_signed;
        pqc_tampered.signer_id = "edge:impostor".into();
        assert!(
            !verify_signed_state_proof_mldsa87_hex(&pqc_tampered, &pq_pk)
                .expect("verify tampered")
                .valid
        );

        // Hybrid Ed25519 + ML-DSA-87
        let ed_seed = "77".repeat(32);
        let wrong_ed_pk =
            hex::encode(SigningKey::from_bytes(&[0x88u8; 32]).verifying_key().to_bytes());
        let (ed_pk, hyb_pq_pk, hybrid_signed) = sign_state_proof_hybrid_ed25519_mldsa87_hex(
            proof,
            "edge:worker-hybrid",
            &ed_seed,
            &pq_seed,
        )
        .expect("sign hybrid");
        assert_eq!(hybrid_signed.signature_algorithm, "ed25519+mldsa87");
        assert!(
            verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
                &hybrid_signed,
                &ed_pk,
                &hyb_pq_pk
            )
            .expect("verify hybrid")
            .valid
        );
        assert!(
            !verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
                &hybrid_signed,
                &wrong_ed_pk,
                &hyb_pq_pk
            )
            .expect("verify wrong ed")
            .valid
        );
        assert!(
            !verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
                &hybrid_signed,
                &ed_pk,
                &wrong_pq_pk
            )
            .expect("verify wrong pq")
            .valid
        );
    }

    #[test]
    fn quorum_signing_and_rogue_signer_rejection() {
        let leaf = build_state_leaf(
            "orders_ledger",
            3,
            serde_json::json!({ "totals_by_currency": { "USD": "300.00" } }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:wasm-quorum".into()),
            Some("d".repeat(96)),
            3,
            true,
            vec![leaf],
        )
        .expect("proof");

        let seed_a = "11".repeat(32);
        let seed_b = "22".repeat(32);
        let seed_rogue = "99".repeat(32);

        let mut trusted = BTreeMap::new();
        trusted.insert(
            "cfo@edge".to_string(),
            hex::encode(SigningKey::from_bytes(&[0x11u8; 32]).verifying_key().to_bytes()),
        );
        trusted.insert(
            "auditor@edge".to_string(),
            hex::encode(SigningKey::from_bytes(&[0x22u8; 32]).verifying_key().to_bytes()),
        );

        let quorum = sign_state_proof_quorum_ed25519_hex(
            proof.clone(),
            2,
            &[
                QuorumSignerSeedInput { signer_id: "cfo@edge".into(), seed_hex: seed_a.clone() },
                QuorumSignerSeedInput { signer_id: "auditor@edge".into(), seed_hex: seed_b },
            ],
        )
        .expect("quorum sign");
        let ok = verify_quorum_signed_state_proof_ed25519_hex(&quorum, &trusted, 2).expect("ok");
        assert!(ok.valid, "errors: {:?}", ok.errors);

        let rogue_quorum = sign_state_proof_quorum_ed25519_hex(
            proof,
            2,
            &[
                QuorumSignerSeedInput { signer_id: "cfo@edge".into(), seed_hex: seed_a },
                QuorumSignerSeedInput { signer_id: "rogue@evil".into(), seed_hex: seed_rogue },
            ],
        )
        .expect("rogue quorum");
        let rogue_res = verify_quorum_signed_state_proof_ed25519_hex(&rogue_quorum, &trusted, 2)
            .expect("rogue verify");
        assert!(!rogue_res.valid);
        assert_eq!(rogue_res.valid_signers, vec!["cfo@edge"]);
    }
}
