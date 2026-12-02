//! **Post-Quantum Hard Finality Quorum Anchoring** (`VES_PQ_FINALITY_SHA384_V1`).
//!
//! Provides a cryptographically verifiable, zero-classical hard-finality
//! transparency checkpoint anchored by an independent `t-of-n` witness quorum
//! spanning **two distinct post-quantum mathematical families**:
//!
//! 1. **Module-Lattice (FIPS 204):** `ML-DSA-87` (CNSA 2.0 NIST Category 5)
//! 2. **Hash-Based (RFC 8554 / NIST SP 800-208 or FIPS 205):** `LMS-SHA256` or
//!    `SLH-DSA-SHA2-128s` (zero lattice assumptions)
//!
//! Breaking classical elliptic curves (`Ed25519`/`secp256k1`) OR breaking
//! module-lattice assumptions alone is **insufficient** to forge a dual-family
//! finalized checkpoint.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384};

use crate::CryptoError;
use crate::encoding::encode_string;
use crate::lms::{LmsPrivateKey, LmsPublicKey, LmsSignature, lms_sign, lms_verify};
use crate::pqc_agile::{
    AgileSignatureBundle, AgileSigningPrivateKey, AgileSigningPublicKey, SignatureAlgorithm,
    agile_sign_event_hash, agile_verify_event_signature,
};

const PQ_FINALITY_DOMAIN: &[u8] = b"VES_PQ_FINALITY_SHA384_V1";

/// Mathematical hardness family backing a post-quantum finality witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PqWitnessFamily {
    /// Module-lattice cryptography (FIPS 204 `ML-DSA-87`).
    ModuleLattice,
    /// Pure hash-based cryptography (RFC 8554 `LMS-SHA256` or FIPS 205 `SLH-DSA`).
    HashBased,
}

/// Registered public key for one independent finality witness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PqWitnessPublicKey {
    /// CNSA 2.0 Level 5 `ML-DSA-87` verifying key.
    MlDsa87 {
        /// Encoded FIPS 204 `ML-DSA-87` public key bytes.
        #[serde(with = "hex")]
        public_key: Vec<u8>,
    },
    /// RFC 8554 / NIST SP 800-208 stateful `LMS-SHA256` verifying key.
    LmsSha256(LmsPublicKey),
    /// FIPS 205 stateless `SLH-DSA-SHA2-128s` verifying key.
    SlhDsaSha2_128s {
        /// Encoded FIPS 205 `SLH-DSA-SHA2-128s` public key bytes (32 bytes).
        #[serde(with = "hex")]
        public_key: Vec<u8>,
    },
}

impl PqWitnessPublicKey {
    /// Return the mathematical hardness family of this witness key.
    #[must_use]
    pub const fn family(&self) -> PqWitnessFamily {
        match self {
            Self::MlDsa87 { .. } => PqWitnessFamily::ModuleLattice,
            Self::LmsSha256(_) | Self::SlhDsaSha2_128s { .. } => PqWitnessFamily::HashBased,
        }
    }
}

/// One witness attestation over a [`PqFinalityCheckpoint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqWitnessAttestation {
    /// Stable operator-assigned witness identifier (e.g. `"witness:sequencer-a"`).
    pub witness_id: String,
    /// Post-quantum signature over the checkpoint digest.
    pub signature: PqWitnessSignature,
}

/// Concrete post-quantum signature emitted by a finality witness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PqWitnessSignature {
    /// FIPS 204 `ML-DSA-87` signature bytes (4,627 bytes).
    MlDsa87 {
        /// Raw ML-DSA-87 signature bytes.
        #[serde(with = "hex")]
        signature: Vec<u8>,
    },
    /// RFC 8554 / NIST SP 800-208 `LMS-SHA256` signature.
    LmsSha256(LmsSignature),
    /// FIPS 205 `SLH-DSA-SHA2-128s` signature bytes (7,856 bytes).
    SlhDsaSha2_128s {
        /// Raw SLH-DSA-SHA2-128s signature bytes.
        #[serde(with = "hex")]
        signature: Vec<u8>,
    },
}

/// Operator policy governing when a [`PqFinalityCheckpoint`] achieves PQ hard finality.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqFinalityPolicy {
    /// Minimum number of distinct valid witness attestations required (`>= 1`).
    pub quorum_threshold: usize,
    /// When `true` (CNSA 2.0 default), requires valid witnesses from **both**
    /// [`PqWitnessFamily::ModuleLattice`] (`ML-DSA-87`) AND [`PqWitnessFamily::HashBased`]
    /// (`LMS-SHA256` or `SLH-DSA`).
    pub require_dual_family: bool,
    /// Trusted witness registry indexed by `witness_id`.
    pub witnesses: BTreeMap<String, PqWitnessPublicKey>,
}

/// Chain-linked, SHA-384 Merkle commitment checkpoint attested by a PQ witness quorum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PqFinalityCheckpoint {
    /// Tenant identifier.
    pub tenant_id: String,
    /// Store identifier.
    pub store_id: String,
    /// Monotonic checkpoint epoch number.
    pub epoch: u64,
    /// Inclusive starting event sequence number.
    pub start_sequence: u64,
    /// Inclusive ending event sequence number.
    pub end_sequence: u64,
    /// 48-byte CNSA 2.0 `SHA-384` Merkle commitment root over the batch.
    #[serde(with = "hex")]
    pub merkle_root_sha384: Vec<u8>,
    /// Optional 48-byte `SHA-384` digest of the immediately preceding finalized checkpoint.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_vec")]
    pub previous_checkpoint_sha384: Option<Vec<u8>>,
    /// Independent post-quantum witness attestations.
    #[serde(default)]
    pub attestations: Vec<PqWitnessAttestation>,
}

mod opt_hex_vec {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(val: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match val {
            Some(bytes) => s.serialize_str(&hex::encode(bytes)),
            None => s.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<u8>>, D::Error> {
        let opt = Option::<String>::deserialize(d)?;
        match opt {
            Some(h) => hex::decode(h).map(Some).map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

/// Verification verdict returned by [`verify_pq_finality_checkpoint`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PqFinalityVerdict {
    /// Whether the checkpoint achieved PQ hard finality under the policy.
    pub finalized: bool,
    /// 48-byte SHA-384 checkpoint digest for chaining the next epoch.
    pub checkpoint_sha384: [u8; 48],
    /// Distinct valid witness IDs that attested this checkpoint.
    pub verified_witnesses: BTreeSet<String>,
    /// Distinct cryptographic hardness families represented among valid witnesses.
    pub verified_families: BTreeSet<PqWitnessFamily>,
}

/// Compute the domain-separated 48-byte `SHA-384` digest of `checkpoint` (excluding attestations).
///
/// # Errors
///
/// Returns [`CryptoError::InvalidKeyLength`] if `merkle_root_sha384` or
/// `previous_checkpoint_sha384` is not 48 bytes.
pub fn compute_pq_finality_digest_sha384(
    checkpoint: &PqFinalityCheckpoint,
) -> Result<[u8; 48], CryptoError> {
    if checkpoint.merkle_root_sha384.len() != 48 {
        return Err(CryptoError::SignatureError(format!(
            "merkle_root_sha384 must be 48 bytes, got {}",
            checkpoint.merkle_root_sha384.len()
        )));
    }
    if let Some(prev) = &checkpoint.previous_checkpoint_sha384 {
        if prev.len() != 48 {
            return Err(CryptoError::SignatureError(format!(
                "previous_checkpoint_sha384 must be 48 bytes, got {}",
                prev.len()
            )));
        }
    }

    let mut hasher = Sha384::new();
    hasher.update(PQ_FINALITY_DOMAIN);
    hasher.update(encode_string(&checkpoint.tenant_id));
    hasher.update(encode_string(&checkpoint.store_id));
    hasher.update(checkpoint.epoch.to_be_bytes());
    hasher.update(checkpoint.start_sequence.to_be_bytes());
    hasher.update(checkpoint.end_sequence.to_be_bytes());
    hasher.update(&checkpoint.merkle_root_sha384);
    match &checkpoint.previous_checkpoint_sha384 {
        Some(prev) => {
            hasher.update([1u8]);
            hasher.update(prev);
        }
        None => hasher.update([0u8]),
    }
    Ok(hasher.finalize().into())
}

fn agile_32_from_sha384(sha384: &[u8; 48]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(PQ_FINALITY_DOMAIN);
    h.update(sha384);
    h.finalize().into()
}

/// Attest `checkpoint` using a FIPS 204 `ML-DSA-87` or FIPS 205 `SLH-DSA-SHA2-128s` witness key.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if the key algorithm is not `MlDsa87` or `SlhDsaSha2_128s`.
pub fn attest_pq_finality_agile(
    checkpoint: &PqFinalityCheckpoint,
    witness_id: impl Into<String>,
    private_key: &AgileSigningPrivateKey,
) -> Result<PqWitnessAttestation, CryptoError> {
    let sha384 = compute_pq_finality_digest_sha384(checkpoint)?;
    let digest32 = agile_32_from_sha384(&sha384);
    let sig = agile_sign_event_hash(&digest32, private_key)?;
    let signature = match private_key.algorithm {
        SignatureAlgorithm::MlDsa87 => PqWitnessSignature::MlDsa87 { signature: sig.pq_signature },
        SignatureAlgorithm::SlhDsaSha2_128s => {
            PqWitnessSignature::SlhDsaSha2_128s { signature: sig.pq_signature }
        }
        other => {
            return Err(CryptoError::SignatureError(format!(
                "PQ finality witness requires strict ML-DSA-87 or SLH-DSA-SHA2-128s, got {other}"
            )));
        }
    };
    Ok(PqWitnessAttestation { witness_id: witness_id.into(), signature })
}

/// Attest `checkpoint` using a stateful RFC 8554 / NIST SP 800-208 `LMS-SHA256` witness key.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if the LMS key is exhausted or checkpoint digest fails.
pub fn attest_pq_finality_lms(
    checkpoint: &PqFinalityCheckpoint,
    witness_id: impl Into<String>,
    private_key: &mut LmsPrivateKey,
) -> Result<PqWitnessAttestation, CryptoError> {
    let sha384 = compute_pq_finality_digest_sha384(checkpoint)?;
    let sig = lms_sign(&sha384, private_key)?;
    Ok(PqWitnessAttestation {
        witness_id: witness_id.into(),
        signature: PqWitnessSignature::LmsSha256(sig),
    })
}

/// Verify all witness attestations on `checkpoint` against `policy` and decide
/// whether PQ hard finality has been achieved.
///
/// # Errors
///
/// Returns [`CryptoError::InvalidKeyLength`] if the checkpoint SHA-384 fields are malformed.
pub fn verify_pq_finality_checkpoint(
    checkpoint: &PqFinalityCheckpoint,
    policy: &PqFinalityPolicy,
) -> Result<PqFinalityVerdict, CryptoError> {
    let checkpoint_sha384 = compute_pq_finality_digest_sha384(checkpoint)?;
    let digest32 = agile_32_from_sha384(&checkpoint_sha384);

    let mut verified_witnesses = BTreeSet::new();
    let mut verified_families = BTreeSet::new();

    if policy.quorum_threshold == 0 || checkpoint.start_sequence > checkpoint.end_sequence {
        return Ok(PqFinalityVerdict {
            finalized: false,
            checkpoint_sha384,
            verified_witnesses,
            verified_families,
        });
    }

    for att in &checkpoint.attestations {
        let Some(pub_key) = policy.witnesses.get(&att.witness_id) else {
            continue;
        };
        let valid = match (pub_key, &att.signature) {
            (
                PqWitnessPublicKey::MlDsa87 { public_key },
                PqWitnessSignature::MlDsa87 { signature },
            ) => agile_verify_event_signature(
                &digest32,
                &AgileSignatureBundle {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_signature: None,
                    pq_signature: signature.clone(),
                },
                &AgileSigningPublicKey {
                    algorithm: SignatureAlgorithm::MlDsa87,
                    ed25519_public_key: None,
                    pq_public_key: public_key.clone(),
                },
            ),
            (PqWitnessPublicKey::LmsSha256(pk), PqWitnessSignature::LmsSha256(sig)) => {
                lms_verify(&checkpoint_sha384, sig, pk)
            }
            (
                PqWitnessPublicKey::SlhDsaSha2_128s { public_key },
                PqWitnessSignature::SlhDsaSha2_128s { signature },
            ) => agile_verify_event_signature(
                &digest32,
                &AgileSignatureBundle {
                    algorithm: SignatureAlgorithm::SlhDsaSha2_128s,
                    ed25519_signature: None,
                    pq_signature: signature.clone(),
                },
                &AgileSigningPublicKey {
                    algorithm: SignatureAlgorithm::SlhDsaSha2_128s,
                    ed25519_public_key: None,
                    pq_public_key: public_key.clone(),
                },
            ),
            _ => false,
        };
        if valid {
            verified_witnesses.insert(att.witness_id.clone());
            verified_families.insert(pub_key.family());
        }
    }

    let meets_quorum = verified_witnesses.len() >= policy.quorum_threshold;
    let meets_diversity = !policy.require_dual_family
        || (verified_families.contains(&PqWitnessFamily::ModuleLattice)
            && verified_families.contains(&PqWitnessFamily::HashBased));

    Ok(PqFinalityVerdict {
        finalized: meets_quorum && meets_diversity,
        checkpoint_sha384,
        verified_witnesses,
        verified_families,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lms::{LmsAlgorithm, generate_lms_keypair};
    use crate::pqc_agile::generate_agile_signing_keypair;

    #[test]
    fn dual_family_pq_hard_finality_quorum_enforces_lattice_plus_hash() {
        let lattice_w1 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let lattice_w2 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let mut lms_w3 = generate_lms_keypair(LmsAlgorithm::LmsSha256M32H5);

        let policy = PqFinalityPolicy {
            quorum_threshold: 2,
            require_dual_family: true,
            witnesses: BTreeMap::from([
                (
                    "witness:lattice-1".into(),
                    PqWitnessPublicKey::MlDsa87 {
                        public_key: lattice_w1.public.pq_public_key.clone(),
                    },
                ),
                (
                    "witness:lattice-2".into(),
                    PqWitnessPublicKey::MlDsa87 {
                        public_key: lattice_w2.public.pq_public_key.clone(),
                    },
                ),
                ("witness:lms-3".into(), PqWitnessPublicKey::LmsSha256(lms_w3.public.clone())),
            ]),
        };

        let mut cp = PqFinalityCheckpoint {
            tenant_id: "tenant-acme".into(),
            store_id: "store-prod".into(),
            epoch: 1,
            start_sequence: 1,
            end_sequence: 500,
            merkle_root_sha384: Sha384::digest(b"batch-root-epoch-1").to_vec(),
            previous_checkpoint_sha384: None,
            attestations: Vec::new(),
        };

        let att_l1 =
            attest_pq_finality_agile(&cp, "witness:lattice-1", &lattice_w1.private).unwrap();
        let att_l2 =
            attest_pq_finality_agile(&cp, "witness:lattice-2", &lattice_w2.private).unwrap();
        let att_lms = attest_pq_finality_lms(&cp, "witness:lms-3", &mut lms_w3.private).unwrap();

        // Two lattice witnesses alone meet count=2, but MUST fail dual-family diversity.
        cp.attestations = vec![att_l1.clone(), att_l2];
        let lattice_only = verify_pq_finality_checkpoint(&cp, &policy).unwrap();
        assert!(!lattice_only.finalized);
        assert_eq!(lattice_only.verified_witnesses.len(), 2);
        assert_eq!(lattice_only.verified_families.len(), 1);

        // One ML-DSA-87 + one RFC 8554 LMS-SHA256 achieves dual-family PQ hard finality!
        cp.attestations = vec![att_l1.clone(), att_lms];
        let finalized = verify_pq_finality_checkpoint(&cp, &policy).unwrap();
        assert!(finalized.finalized);
        assert!(finalized.verified_families.contains(&PqWitnessFamily::ModuleLattice));
        assert!(finalized.verified_families.contains(&PqWitnessFamily::HashBased));

        // Duplicate witness replay cannot inflate quorum.
        let mut dup_cp = cp.clone();
        dup_cp.attestations = vec![att_l1.clone(), att_l1];
        assert!(!verify_pq_finality_checkpoint(&dup_cp, &policy).unwrap().finalized);

        // Tampering with Merkle root invalidates both ML-DSA-87 and LMS-SHA256 attestations.
        let mut tampered = cp;
        tampered.merkle_root_sha384[0] ^= 0xff;
        assert!(!verify_pq_finality_checkpoint(&tampered, &policy).unwrap().finalized);
    }
}
