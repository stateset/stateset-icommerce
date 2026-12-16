use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384};
use stateset_crypto::pqc::{
    AgileSignatureBundle, AgileSigningPrivateKey, AgileSigningPublicKey, SignatureAlgorithm,
    agile_sign_sha384_digest, agile_verify_sha384_digest, test_vector_ml_dsa_87_public_key,
};
use stateset_crypto::sign::{sign_event_hash, verify_event_signature};
use stateset_crypto::u64_be;
use thiserror::Error;

use crate::state::SyncState;

const COMMITMENT_MANIFEST_DOMAIN: &[u8] = b"STATESET_COMMITMENT_MANIFEST_V1";
const COMMITMENT_MANIFEST_SHA384_DOMAIN: &[u8] = b"STATESET_COMMITMENT_MANIFEST_SHA384_V1";
/// Classical Ed25519 commitment manifest signature scheme.
pub const ED25519_SIGNATURE_SCHEME: &str = "ed25519";
/// CNSA 2.0 Level 5 pure FIPS 204 `ML-DSA-87` over full 48-byte `SHA-384`.
pub const MLDSA87_SHA384_SIGNATURE_SCHEME: &str = "mldsa87-sha384";
/// Hybrid `Ed25519 + ML-DSA-87` over full 48-byte `SHA-384`.
pub const HYBRID_SHA384_SIGNATURE_SCHEME: &str = "ed25519+mldsa87-sha384";

/// Return `true` if `scheme` satisfies CNSA 2.0 full 48-byte `SHA-384` post-quantum signing.
#[must_use]
pub fn is_cnsa2_commitment_scheme(scheme: &str) -> bool {
    matches!(scheme, MLDSA87_SHA384_SIGNATURE_SCHEME | HYBRID_SHA384_SIGNATURE_SCHEME)
}

/// Signed commitment manifest published by a sequencer or counterparty.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommitmentManifest {
    /// Unique commitment identifier.
    pub commitment_id: String,
    /// Previous commitment in the chain, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_commitment_id: Option<String>,
    /// Hex-encoded state root committed by the signer.
    pub state_root: String,
    /// Highest canonical remote sequence covered by the commitment.
    pub remote_head: u64,
    /// Logical identifier for the signer.
    pub signer_id: String,
    /// Signature scheme used for the manifest.
    #[serde(default = "default_signature_scheme")]
    pub signature_scheme: String,
    /// Hex-encoded Ed25519 public key of the signer.
    ///
    /// Supplied by the manifest itself and therefore untrusted input: it must
    /// be bound to an operator trust anchor (see
    /// [`crate::CommitmentTrustPolicy`]) before the manifest may be relied on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer_public_key: Option<String>,
    /// Hex-encoded detached signature over the manifest hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Timestamp when the manifest was issued.
    pub issued_at: DateTime<Utc>,
}

impl CommitmentManifest {
    /// Create a new unsigned commitment manifest.
    #[must_use]
    pub fn new(
        commitment_id: impl Into<String>,
        state_root: impl Into<String>,
        remote_head: u64,
        signer_id: impl Into<String>,
    ) -> Self {
        Self {
            commitment_id: commitment_id.into(),
            previous_commitment_id: None,
            state_root: state_root.into(),
            remote_head,
            signer_id: signer_id.into(),
            signature_scheme: default_signature_scheme(),
            signer_public_key: None,
            signature: None,
            issued_at: Utc::now(),
        }
    }

    /// Attach a previous commitment id to the manifest.
    #[must_use]
    pub fn with_previous_commitment_id(
        mut self,
        previous_commitment_id: impl Into<String>,
    ) -> Self {
        self.previous_commitment_id = Some(previous_commitment_id.into());
        self
    }

    /// Attach a signature bundle to the manifest.
    #[must_use]
    pub fn with_signature(
        mut self,
        signer_public_key: impl Into<String>,
        signature: impl Into<String>,
    ) -> Self {
        self.signer_public_key = Some(signer_public_key.into());
        self.signature = Some(signature.into());
        self
    }
}

/// Persisted record that a commitment manifest signature was verified locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerifiedCommitmentManifest {
    /// Unique commitment identifier.
    pub commitment_id: String,
    /// Previous commitment in the chain, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_commitment_id: Option<String>,
    /// Hex-encoded state root anchored by the signer.
    pub state_root: String,
    /// Highest canonical remote sequence covered by the commitment.
    pub remote_head: u64,
    /// Logical identifier for the signer.
    pub signer_id: String,
    /// Signature scheme used by the signer.
    pub signature_scheme: String,
    /// Hex-encoded signer public key.
    pub signer_public_key: String,
    /// Hex-encoded detached signature.
    pub signature: String,
    /// Timestamp when the manifest was issued by the signer.
    pub issued_at: DateTime<Utc>,
    /// Timestamp when the local engine verified the manifest.
    pub verified_at: DateTime<Utc>,
}

/// Errors raised while hashing, signing, or verifying commitment manifests.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ManifestVerificationError {
    #[error("unsupported commitment signature scheme `{0}`")]
    UnsupportedSignatureScheme(String),
    #[error("commitment manifest `{0}` is missing signer_public_key")]
    MissingSignerPublicKey(String),
    #[error("commitment manifest `{0}` is missing signature")]
    MissingSignature(String),
    #[error("invalid hex in `{field}` for commitment `{commitment_id}`")]
    InvalidHex { commitment_id: String, field: String },
    #[error("signature verification failed for commitment `{0}`")]
    SignatureVerificationFailed(String),
    #[error(
        "remote state root mismatch for commitment `{commitment_id}`: expected `{expected}`, got `{actual}`"
    )]
    StateRootMismatch { commitment_id: String, expected: String, actual: String },
    #[error("remote commitment id mismatch: expected `{expected}`, got `{actual}`")]
    CommitmentIdMismatch { expected: String, actual: String },
    #[error(
        "remote head mismatch for commitment `{commitment_id}`: expected {expected}, got {actual}"
    )]
    RemoteHeadMismatch { commitment_id: String, expected: u64, actual: u64 },
    #[error("commitment manifest `{commitment_id}` failed trust policy: {reason}")]
    TrustPolicyViolation { commitment_id: String, reason: String },
    #[error("persist verified commitment manifest `{commitment_id}` failed: {reason}")]
    PersistenceFailed { commitment_id: String, reason: String },
}

/// Compute the deterministic signing hash for a commitment manifest.
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if the state root is malformed.
pub fn compute_commitment_manifest_hash(
    manifest: &CommitmentManifest,
) -> Result<[u8; 32], ManifestVerificationError> {
    let state_root =
        decode_hex_array32(&manifest.commitment_id, "state_root", &manifest.state_root)?;

    let mut hasher = Sha256::new();
    hasher.update(COMMITMENT_MANIFEST_DOMAIN);
    hasher.update(u64_be(manifest.commitment_id.len() as u64));
    hasher.update(manifest.commitment_id.as_bytes());

    if let Some(previous_commitment_id) = manifest.previous_commitment_id.as_deref() {
        hasher.update([1_u8]);
        hasher.update(u64_be(previous_commitment_id.len() as u64));
        hasher.update(previous_commitment_id.as_bytes());
    } else {
        hasher.update([0_u8]);
    }

    hasher.update(state_root);
    hasher.update(u64_be(manifest.remote_head));
    hasher.update(u64_be(manifest.signer_id.len() as u64));
    hasher.update(manifest.signer_id.as_bytes());
    hasher.update(u64_be(manifest.signature_scheme.len() as u64));
    hasher.update(manifest.signature_scheme.as_bytes());
    let issued_at = manifest.issued_at.to_rfc3339();
    hasher.update(u64_be(issued_at.len() as u64));
    hasher.update(issued_at.as_bytes());
    Ok(hasher.finalize().into())
}

/// Compute the deterministic full 48-byte CNSA 2.0 `SHA-384` signing digest for a commitment
/// manifest (supports both 32-byte `SHA-256` and 48-byte `SHA-384` state roots).
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if `state_root` is neither 32 nor 48 bytes of valid hex.
pub fn compute_commitment_manifest_hash_sha384(
    manifest: &CommitmentManifest,
) -> Result<[u8; 48], ManifestVerificationError> {
    let trimmed = manifest.state_root.strip_prefix("0x").unwrap_or(&manifest.state_root);
    let state_root = hex::decode(trimmed).map_err(|_| ManifestVerificationError::InvalidHex {
        commitment_id: manifest.commitment_id.clone(),
        field: "state_root".to_owned(),
    })?;
    if state_root.len() != 32 && state_root.len() != 48 {
        return Err(ManifestVerificationError::InvalidHex {
            commitment_id: manifest.commitment_id.clone(),
            field: "state_root".to_owned(),
        });
    }

    let mut hasher = Sha384::new();
    hasher.update(COMMITMENT_MANIFEST_SHA384_DOMAIN);
    hasher.update(u64_be(manifest.commitment_id.len() as u64));
    hasher.update(manifest.commitment_id.as_bytes());

    if let Some(previous_commitment_id) = manifest.previous_commitment_id.as_deref() {
        hasher.update([1_u8]);
        hasher.update(u64_be(previous_commitment_id.len() as u64));
        hasher.update(previous_commitment_id.as_bytes());
    } else {
        hasher.update([0_u8]);
    }

    hasher.update(u64_be(state_root.len() as u64));
    hasher.update(&state_root);
    hasher.update(u64_be(manifest.remote_head));
    hasher.update(u64_be(manifest.signer_id.len() as u64));
    hasher.update(manifest.signer_id.as_bytes());
    hasher.update(u64_be(manifest.signature_scheme.len() as u64));
    hasher.update(manifest.signature_scheme.as_bytes());
    let issued_at = manifest.issued_at.to_rfc3339();
    hasher.update(u64_be(issued_at.len() as u64));
    hasher.update(issued_at.as_bytes());
    Ok(hasher.finalize().into())
}

/// Sign a commitment manifest with the provided Ed25519 private/public keypair.
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if the manifest cannot be hashed.
pub fn sign_commitment_manifest(
    mut manifest: CommitmentManifest,
    private_key: &[u8; 32],
    public_key: &[u8; 32],
) -> Result<CommitmentManifest, ManifestVerificationError> {
    let signing_hash = compute_commitment_manifest_hash(&manifest)?;
    let signature = sign_event_hash(&signing_hash, private_key).map_err(|_| {
        ManifestVerificationError::SignatureVerificationFailed(manifest.commitment_id.clone())
    })?;
    manifest.signer_public_key = Some(hex::encode(public_key));
    manifest.signature = Some(hex::encode(signature));
    Ok(manifest)
}

/// Sign a commitment manifest with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` over the
/// **full 48-byte `SHA-384` manifest digest** (`mldsa87-sha384`).
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if the manifest cannot be hashed or signed.
pub fn sign_commitment_manifest_mldsa87_sha384(
    mut manifest: CommitmentManifest,
    mldsa87_seed: &[u8; 32],
) -> Result<CommitmentManifest, ManifestVerificationError> {
    manifest.signature_scheme = MLDSA87_SHA384_SIGNATURE_SCHEME.to_owned();
    let digest = compute_commitment_manifest_hash_sha384(&manifest)?;
    let public_key = test_vector_ml_dsa_87_public_key(mldsa87_seed);
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|_| {
        ManifestVerificationError::SignatureVerificationFailed(manifest.commitment_id.clone())
    })?;
    manifest.signer_public_key = Some(hex::encode(public_key));
    manifest.signature = Some(hex::encode(bundle.pq_signature));
    Ok(manifest)
}

/// Sign a commitment manifest with hybrid `Ed25519 + ML-DSA-87` over the **full 48-byte
/// `SHA-384` manifest digest** (`ed25519+mldsa87-sha384`).
///
/// Encodes `signer_public_key` as `hex(ed25519_pub[32] || mldsa87_pub)` and
/// `signature` as `hex(ed25519_sig[64] || mldsa87_sig)`.
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if the manifest cannot be hashed or signed.
pub fn sign_commitment_manifest_hybrid_sha384(
    mut manifest: CommitmentManifest,
    ed25519_private_key: &[u8; 32],
    ed25519_public_key: &[u8; 32],
    mldsa87_seed: &[u8; 32],
) -> Result<CommitmentManifest, ManifestVerificationError> {
    manifest.signature_scheme = HYBRID_SHA384_SIGNATURE_SCHEME.to_owned();
    let digest = compute_commitment_manifest_hash_sha384(&manifest)?;
    let mldsa_pk = test_vector_ml_dsa_87_public_key(mldsa87_seed);
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(*ed25519_private_key),
        pq_seed: mldsa87_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key).map_err(|_| {
        ManifestVerificationError::SignatureVerificationFailed(manifest.commitment_id.clone())
    })?;
    let ed_sig = bundle.ed25519_signature.ok_or_else(|| {
        ManifestVerificationError::SignatureVerificationFailed(manifest.commitment_id.clone())
    })?;
    let mut combined_pk = Vec::with_capacity(32 + mldsa_pk.len());
    combined_pk.extend_from_slice(ed25519_public_key);
    combined_pk.extend_from_slice(&mldsa_pk);
    let mut combined_sig = Vec::with_capacity(64 + bundle.pq_signature.len());
    combined_sig.extend_from_slice(&ed_sig);
    combined_sig.extend_from_slice(&bundle.pq_signature);
    manifest.signer_public_key = Some(hex::encode(combined_pk));
    manifest.signature = Some(hex::encode(combined_sig));
    Ok(manifest)
}

/// Verify a signed commitment manifest and return the retained verified record.
///
/// # Security: this check is self-certifying
///
/// The signature is verified against the manifest's **own embedded**
/// [`CommitmentManifest::signer_public_key`]. A success result therefore only
/// proves the manifest is internally consistent — it does **not** prove the
/// manifest was produced by a party you trust: anyone able to serve a manifest
/// can sign it with a freshly generated key and pass this check.
///
/// Callers MUST additionally bind the returned
/// [`VerifiedCommitmentManifest::signer_public_key`] to an out-of-band trust
/// anchor. [`crate::SyncEngine::verify_commitment_manifest`] does this by
/// enforcing the configured [`crate::CommitmentTrustPolicy`], which rejects
/// all manifests by default until signer keys are pinned; prefer that entry
/// point over calling this function directly.
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if signature material is missing or invalid.
pub fn verify_commitment_manifest(
    manifest: &CommitmentManifest,
) -> Result<VerifiedCommitmentManifest, ManifestVerificationError> {
    let public_key_hex = manifest.signer_public_key.as_deref().ok_or_else(|| {
        ManifestVerificationError::MissingSignerPublicKey(manifest.commitment_id.clone())
    })?;
    let signature_hex = manifest.signature.as_deref().ok_or_else(|| {
        ManifestVerificationError::MissingSignature(manifest.commitment_id.clone())
    })?;

    match manifest.signature_scheme.as_str() {
        ED25519_SIGNATURE_SCHEME => {
            let signing_hash = compute_commitment_manifest_hash(manifest)?;
            let public_key =
                decode_hex_array32(&manifest.commitment_id, "signer_public_key", public_key_hex)?;
            let signature =
                decode_hex_array64(&manifest.commitment_id, "signature", signature_hex)?;
            if !verify_event_signature(&signing_hash, &signature, &public_key) {
                return Err(ManifestVerificationError::SignatureVerificationFailed(
                    manifest.commitment_id.clone(),
                ));
            }
        }
        MLDSA87_SHA384_SIGNATURE_SCHEME => {
            let digest = compute_commitment_manifest_hash_sha384(manifest)?;
            let pq_pk =
                decode_hex_vec(&manifest.commitment_id, "signer_public_key", public_key_hex)?;
            let pq_sig = decode_hex_vec(&manifest.commitment_id, "signature", signature_hex)?;
            let ok = agile_verify_sha384_digest(
                &digest,
                &AgileSignatureBundle {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_signature: None,
                    pq_signature: pq_sig,
                },
                &AgileSigningPublicKey {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_public_key: None,
                    pq_public_key: pq_pk,
                },
            );
            if !ok {
                return Err(ManifestVerificationError::SignatureVerificationFailed(
                    manifest.commitment_id.clone(),
                ));
            }
        }
        HYBRID_SHA384_SIGNATURE_SCHEME => {
            let digest = compute_commitment_manifest_hash_sha384(manifest)?;
            let pk_bytes =
                decode_hex_vec(&manifest.commitment_id, "signer_public_key", public_key_hex)?;
            let sig_bytes = decode_hex_vec(&manifest.commitment_id, "signature", signature_hex)?;
            if pk_bytes.len() <= 32 {
                return Err(ManifestVerificationError::InvalidHex {
                    commitment_id: manifest.commitment_id.clone(),
                    field: "signer_public_key".to_owned(),
                });
            }
            if sig_bytes.len() <= 64 {
                return Err(ManifestVerificationError::InvalidHex {
                    commitment_id: manifest.commitment_id.clone(),
                    field: "signature".to_owned(),
                });
            }
            let mut ed_pk = [0_u8; 32];
            ed_pk.copy_from_slice(&pk_bytes[..32]);
            let mut ed_sig = [0_u8; 64];
            ed_sig.copy_from_slice(&sig_bytes[..64]);
            let ok = agile_verify_sha384_digest(
                &digest,
                &AgileSignatureBundle {
                    algorithm: SignatureAlgorithm::Ed25519MlDsa87,
                    ed25519_signature: Some(ed_sig),
                    pq_signature: sig_bytes[64..].to_vec(),
                },
                &AgileSigningPublicKey {
                    algorithm: SignatureAlgorithm::Ed25519MlDsa87,
                    ed25519_public_key: Some(ed_pk),
                    pq_public_key: pk_bytes[32..].to_vec(),
                },
            );
            if !ok {
                return Err(ManifestVerificationError::SignatureVerificationFailed(
                    manifest.commitment_id.clone(),
                ));
            }
        }
        other => {
            return Err(ManifestVerificationError::UnsupportedSignatureScheme(other.to_owned()));
        }
    }

    Ok(VerifiedCommitmentManifest {
        commitment_id: manifest.commitment_id.clone(),
        previous_commitment_id: manifest.previous_commitment_id.clone(),
        state_root: manifest.state_root.clone(),
        remote_head: manifest.remote_head,
        signer_id: manifest.signer_id.clone(),
        signature_scheme: manifest.signature_scheme.clone(),
        signer_public_key: public_key_hex.to_owned(),
        signature: signature_hex.to_owned(),
        issued_at: manifest.issued_at,
        verified_at: Utc::now(),
    })
}

/// Verify that a signed commitment manifest is consistent with the engine's current remote state.
///
/// # Security: this check is self-certifying
///
/// Like [`verify_commitment_manifest`], the signature is checked against the
/// manifest's own embedded signer key and establishes no signer authenticity
/// on its own. Callers must additionally enforce a signer trust anchor (see
/// [`crate::CommitmentTrustPolicy`]); prefer
/// [`crate::SyncEngine::verify_commitment_manifest`], which does so.
///
/// # Errors
///
/// Returns [`ManifestVerificationError`] if the signed manifest does not match known remote state.
pub fn verify_commitment_manifest_against_state(
    manifest: &CommitmentManifest,
    state: &SyncState,
) -> Result<VerifiedCommitmentManifest, ManifestVerificationError> {
    let verified = verify_commitment_manifest(manifest)?;

    if let Some(expected_state_root) = state.remote_state_root.as_deref() {
        if expected_state_root != verified.state_root {
            return Err(ManifestVerificationError::StateRootMismatch {
                commitment_id: verified.commitment_id,
                expected: expected_state_root.to_owned(),
                actual: verified.state_root,
            });
        }
    }
    if let Some(expected_commitment_id) = state.last_commitment_id.as_deref() {
        if expected_commitment_id != verified.commitment_id {
            return Err(ManifestVerificationError::CommitmentIdMismatch {
                expected: expected_commitment_id.to_owned(),
                actual: verified.commitment_id,
            });
        }
    }
    if state.remote_head > 0 && state.remote_head != verified.remote_head {
        return Err(ManifestVerificationError::RemoteHeadMismatch {
            commitment_id: verified.commitment_id,
            expected: state.remote_head,
            actual: verified.remote_head,
        });
    }

    Ok(verified)
}

fn default_signature_scheme() -> String {
    ED25519_SIGNATURE_SCHEME.to_owned()
}

fn decode_hex_vec(
    commitment_id: &str,
    field: &str,
    value: &str,
) -> Result<Vec<u8>, ManifestVerificationError> {
    let trimmed = value.strip_prefix("0x").unwrap_or(value);
    hex::decode(trimmed).map_err(|_| ManifestVerificationError::InvalidHex {
        commitment_id: commitment_id.to_owned(),
        field: field.to_owned(),
    })
}

fn decode_hex_array32(
    commitment_id: &str,
    field: &str,
    value: &str,
) -> Result<[u8; 32], ManifestVerificationError> {
    let trimmed = value.strip_prefix("0x").unwrap_or(value);
    let bytes = hex::decode(trimmed).map_err(|_| ManifestVerificationError::InvalidHex {
        commitment_id: commitment_id.to_owned(),
        field: field.to_owned(),
    })?;
    if bytes.len() != 32 {
        return Err(ManifestVerificationError::InvalidHex {
            commitment_id: commitment_id.to_owned(),
            field: field.to_owned(),
        });
    }
    let mut out = [0_u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

fn decode_hex_array64(
    commitment_id: &str,
    field: &str,
    value: &str,
) -> Result<[u8; 64], ManifestVerificationError> {
    let trimmed = value.strip_prefix("0x").unwrap_or(value);
    let bytes = hex::decode(trimmed).map_err(|_| ManifestVerificationError::InvalidHex {
        commitment_id: commitment_id.to_owned(),
        field: field.to_owned(),
    })?;
    if bytes.len() != 64 {
        return Err(ManifestVerificationError::InvalidHex {
            commitment_id: commitment_id.to_owned(),
            field: field.to_owned(),
        });
    }
    let mut out = [0_u8; 64];
    out.copy_from_slice(&bytes);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use stateset_crypto::sign::generate_keypair;

    use super::*;

    #[test]
    fn signed_commitment_manifest_verifies() {
        let (private_key, public_key) = generate_keypair();
        let manifest = sign_commitment_manifest(
            CommitmentManifest::new("BATCH-1", "11".repeat(32), 7, "sequencer-a"),
            &private_key,
            &public_key,
        )
        .unwrap();

        let verified = verify_commitment_manifest(&manifest).unwrap();
        assert_eq!(verified.commitment_id, "BATCH-1");
        assert_eq!(verified.remote_head, 7);
        assert_eq!(verified.signer_id, "sequencer-a");
    }

    #[test]
    fn cnsa2_mldsa87_and_hybrid_sha384_commitment_manifests_verify_and_detect_tamper() {
        let pq_seed = [0x42_u8; 32];
        let (ed_priv, ed_pub) = generate_keypair();
        let sha384_root = "ab".repeat(48);

        let pq_manifest = sign_commitment_manifest_mldsa87_sha384(
            CommitmentManifest::new("BATCH-PQ-1", &sha384_root, 12, "sequencer-cnsa2"),
            &pq_seed,
        )
        .unwrap();
        assert_eq!(pq_manifest.signature_scheme, MLDSA87_SHA384_SIGNATURE_SCHEME);
        let pq_verified = verify_commitment_manifest(&pq_manifest).unwrap();
        assert_eq!(pq_verified.state_root, sha384_root);
        assert!(is_cnsa2_commitment_scheme(&pq_verified.signature_scheme));

        // Flip remote_head -> must fail verification
        let mut tampered_pq = pq_manifest;
        tampered_pq.remote_head = 13;
        assert!(matches!(
            verify_commitment_manifest(&tampered_pq),
            Err(ManifestVerificationError::SignatureVerificationFailed(_))
        ));

        let hybrid_manifest = sign_commitment_manifest_hybrid_sha384(
            CommitmentManifest::new("BATCH-HYB-1", &sha384_root, 15, "sequencer-hybrid"),
            &ed_priv,
            &ed_pub,
            &pq_seed,
        )
        .unwrap();
        assert_eq!(hybrid_manifest.signature_scheme, HYBRID_SHA384_SIGNATURE_SCHEME);
        let hyb_verified = verify_commitment_manifest(&hybrid_manifest).unwrap();
        assert_eq!(hyb_verified.remote_head, 15);
        assert!(is_cnsa2_commitment_scheme(&hyb_verified.signature_scheme));

        // Corrupt Ed25519 half of hybrid signature -> must fail verification
        let mut tampered_hyb = hybrid_manifest;
        let orig_sig = tampered_hyb.signature.clone().unwrap();
        let flipped = if orig_sig.starts_with("00") { "ff" } else { "00" };
        tampered_hyb.signature = Some(format!("{flipped}{}", &orig_sig[2..]));
        assert!(matches!(
            verify_commitment_manifest(&tampered_hyb),
            Err(ManifestVerificationError::SignatureVerificationFailed(_))
        ));
    }
}
