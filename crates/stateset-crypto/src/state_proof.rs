//! Offline-verifiable CNSA 2.0 (`SHA-384` + `RFC 8785 JCS`) store state proof
//! verification and signing.
//!
//! Zero-database, pure-Rust implementation wire-compatible with proofs exported
//! by `stateset-db`, `stateset-embedded`, `stateset-http`, and every StateSet
//! language binding (Rust, Node, Python, Go, Swift, .NET, Java, Kotlin, WASM,
//! Ruby, and PHP).
//!
//! Supports:
//! - Unsigned `SHA-384` Merkle root, leaf checksum, and GL trial balance checks
//! - Classical `Ed25519` signed state proofs (`ed25519`)
//! - Full 48-byte `SHA-384` CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` (`mldsa87-sha384`)
//! - Full 48-byte `SHA-384` hybrid `Ed25519 + ML-DSA-87` (`ed25519+mldsa87-sha384`)
//! - Backward-compatible verification of legacy 32-byte-truncated `mldsa87` & `ed25519+mldsa87`
//! - Institutional `M-of-N` classical, post-quantum (`ML-DSA-87`), and hybrid quorums
//! - Policy-enforced verification via [`StateProofSecurityPolicy`]

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};

use crate::CryptoError;
use crate::canonicalize::canonicalize_json_bytes;
#[cfg(feature = "pqc")]
use crate::pqc::{
    AgileSignatureBundle, AgileSigningPrivateKey, AgileSigningPublicKey, SignatureAlgorithm,
    agile_sign_event_hash, agile_sign_sha384_digest, agile_verify_event_signature,
    agile_verify_sha384_digest, test_vector_ml_dsa_87_public_key,
};

/// Schema identifier for verifiable store state proofs.
pub const STATE_PROOF_SCHEMA_VERSION: &str = "stateset.state_proof.v1";

/// Hash & canonicalization suite identifier (CNSA 2.0 SHA-384 + RFC 8785 JCS).
pub const STATE_PROOF_HASH_ALGORITHM: &str = "sha384-jcs-v1";

/// Classical Ed25519 signature algorithm identifier.
pub const STATE_PROOF_ALG_ED25519: &str = "ed25519";
/// Legacy ML-DSA-87 signature algorithm identifier (signs 32-byte truncated SHA-384).
pub const STATE_PROOF_ALG_MLDSA87_LEGACY: &str = "mldsa87";
/// Legacy hybrid Ed25519 + ML-DSA-87 identifier (signs 32-byte truncated SHA-384).
pub const STATE_PROOF_ALG_HYBRID_LEGACY: &str = "ed25519+mldsa87";
/// Full CNSA 2.0 Level 5 ML-DSA-87 identifier (signs full 48-byte SHA-384 digest, zero truncation).
pub const STATE_PROOF_ALG_MLDSA87_SHA384: &str = "mldsa87-sha384";
/// Full CNSA 2.0 Level 5 hybrid Ed25519 + ML-DSA-87 identifier (signs full 48-byte SHA-384 digest).
pub const STATE_PROOF_ALG_HYBRID_SHA384: &str = "ed25519+mldsa87-sha384";

const LEAF_DOMAIN_SEP: &[u8] = b"stateset.state_proof.leaf.v1:";
const NODE_DOMAIN_SEP: &[u8] = b"stateset.state_proof.node.v1:";
const ATTEST_DOMAIN_SEP: &[u8] = b"stateset.state_proof.attest.v1:";

/// Minimum cryptographic security policy enforced when verifying attested state proofs.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StateProofSecurityPolicy {
    /// Accepts classical `ed25519`, legacy `mldsa87`/`ed25519+mldsa87`, and full
    /// 48-byte `SHA-384` CNSA 2.0 (`mldsa87-sha384` / `ed25519+mldsa87-sha384`).
    #[default]
    LegacyCompatible,
    /// Rejects classical-only `ed25519`; requires ML-DSA-87 or hybrid Ed25519+ML-DSA-87.
    PostQuantumRequired,
    /// Strict CNSA 2.0 Level 5: rejects classical-only `ed25519` AND legacy
    /// 32-byte-truncated PQC signatures; requires full 48-byte `SHA-384`
    /// (`mldsa87-sha384` or `ed25519+mldsa87-sha384`).
    Cnsa2Strict,
}

impl StateProofSecurityPolicy {
    /// Check whether a signature algorithm string satisfies this security policy.
    #[must_use]
    pub fn allows_algorithm(self, algorithm: &str) -> bool {
        match self {
            Self::LegacyCompatible => matches!(
                algorithm,
                STATE_PROOF_ALG_ED25519
                    | STATE_PROOF_ALG_MLDSA87_LEGACY
                    | STATE_PROOF_ALG_HYBRID_LEGACY
                    | STATE_PROOF_ALG_MLDSA87_SHA384
                    | STATE_PROOF_ALG_HYBRID_SHA384
            ),
            Self::PostQuantumRequired => matches!(
                algorithm,
                STATE_PROOF_ALG_MLDSA87_LEGACY
                    | STATE_PROOF_ALG_HYBRID_LEGACY
                    | STATE_PROOF_ALG_MLDSA87_SHA384
                    | STATE_PROOF_ALG_HYBRID_SHA384
            ),
            Self::Cnsa2Strict => {
                matches!(algorithm, STATE_PROOF_ALG_MLDSA87_SHA384 | STATE_PROOF_ALG_HYBRID_SHA384)
            }
        }
    }
}

impl FromStr for StateProofSecurityPolicy {
    type Err = CryptoError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "legacy" | "legacy_compatible" | "legacy-compatible" => Ok(Self::LegacyCompatible),
            "pq" | "pqc" | "post_quantum_required" | "post-quantum-required" => {
                Ok(Self::PostQuantumRequired)
            }
            "cnsa2" | "cnsa-2.0" | "cnsa2_strict" | "cnsa2-strict" => Ok(Self::Cnsa2Strict),
            other => Err(CryptoError::SerializationError(format!(
                "unsupported security policy '{other}' (expected legacy_compatible, post_quantum_required, or cnsa2_strict)"
            ))),
        }
    }
}

/// Trusted verifying key entry for algorithm-agile `M-of-N` quorum verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "algorithm", rename_all = "kebab-case")]
pub enum QuorumTrustedKey {
    /// Classical Ed25519 verifying key (64 hex chars).
    Ed25519 {
        /// 32-byte hex-encoded Ed25519 verifying key.
        public_key_hex: String,
    },
    /// Pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` verifying key (2,592 bytes = 5,184 hex chars).
    #[serde(rename = "mldsa87")]
    MlDsa87 {
        /// Hex-encoded ML-DSA-87 verifying key.
        public_key_hex: String,
    },
    /// Hybrid classical `Ed25519` + post-quantum `ML-DSA-87` verifying key pair.
    #[serde(rename = "ed25519+mldsa87")]
    Ed25519MlDsa87 {
        /// 32-byte hex-encoded Ed25519 verifying key.
        ed25519_public_key_hex: String,
        /// Hex-encoded ML-DSA-87 verifying key.
        mldsa87_public_key_hex: String,
    },
}

/// Signer seed descriptor for algorithm-agile `M-of-N` quorum signing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "algorithm", rename_all = "kebab-case")]
pub enum QuorumSignerSeed {
    /// Classical Ed25519 signer (32-byte hex seed).
    Ed25519 {
        /// Logical signer identifier.
        signer_id: String,
        /// 32-byte hex-encoded Ed25519 signing seed.
        seed_hex: String,
    },
    /// Pure CNSA 2.0 Level 5 `ML-DSA-87` signer over full 48-byte `SHA-384` (`mldsa87-sha384`).
    #[serde(rename = "mldsa87-sha384")]
    MlDsa87Sha384 {
        /// Logical signer identifier.
        signer_id: String,
        /// 32-byte hex-encoded ML-DSA-87 signing seed.
        seed_hex: String,
    },
    /// Hybrid `Ed25519 + ML-DSA-87` signer over full 48-byte `SHA-384` (`ed25519+mldsa87-sha384`).
    #[serde(rename = "ed25519+mldsa87-sha384")]
    HybridSha384 {
        /// Logical signer identifier.
        signer_id: String,
        /// 32-byte hex-encoded Ed25519 signing seed.
        ed25519_seed_hex: String,
        /// 32-byte hex-encoded ML-DSA-87 signing seed.
        mldsa87_seed_hex: String,
    },
}

/// A single domain leaf commitment inside a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoreStateLeaf {
    /// Logical domain name (e.g. `gl_trial_balance`, `inventory_on_hand`).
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
    /// Schema identifier (`stateset.state_proof.v1`).
    pub schema_version: String,
    /// Hash suite identifier (`sha384-jcs-v1`).
    pub hash_algorithm: String,
    /// Optional store identifier.
    pub store_id: Option<String>,
    /// RFC 3339 UTC timestamp when the proof was generated.
    pub generated_at: String,
    /// Optional hex head hash of the kernel audit chain.
    pub audit_chain_head: Option<String>,
    /// Number of kernel audit chain entries covered.
    pub audit_chain_entries: u64,
    /// Whether the live kernel audit chain verified valid at export time.
    pub audit_chain_valid: bool,
    /// Strictly ascending domain leaves.
    pub leaves: Vec<StoreStateLeaf>,
    /// 96-character lowercase hex `SHA-384` Merkle root over `leaves`.
    pub merkle_root_sha384: String,
}

/// Result of offline verification of a [`VerifiableStateProof`] or [`SignedStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StateProofVerification {
    /// `true` iff every cryptographic and accounting check succeeded.
    pub valid: bool,
    /// Merkle root declared inside the proof.
    pub expected_root: String,
    /// Recomputed `SHA-384` Merkle root over the leaves.
    pub actual_root: String,
    /// Detailed error descriptions when `valid == false`.
    pub errors: Vec<String>,
}

/// Cryptographically attested wrapper around a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedStateProof {
    /// Underlying verifiable state proof.
    pub proof: VerifiableStateProof,
    /// Logical signer identifier (e.g. `operator:node-1`).
    pub signer_id: String,
    /// Signature algorithm (`ed25519`, `mldsa87`, `ed25519+mldsa87`, `mldsa87-sha384`, or `ed25519+mldsa87-sha384`).
    pub signature_algorithm: String,
    /// Hex-encoded signature bytes.
    pub signature_hex: String,
    /// RFC 3339 timestamp when the attestation was signed.
    pub signed_at: String,
}

/// Single signer's attestation inside a [`QuorumSignedStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumStateProofSignature {
    /// Logical signer identifier.
    pub signer_id: String,
    /// Signature algorithm (`ed25519`, `mldsa87`, `ed25519+mldsa87`, `mldsa87-sha384`, or `ed25519+mldsa87-sha384`).
    pub signature_algorithm: String,
    /// Hex-encoded signature bytes.
    pub signature_hex: String,
    /// RFC 3339 timestamp when this signer attested the proof.
    pub signed_at: String,
}

/// Multi-signature (`M-of-N`) quorum attestation over a [`VerifiableStateProof`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumSignedStateProof {
    /// Underlying verifiable state proof.
    pub proof: VerifiableStateProof,
    /// Quorum threshold declared by the envelope.
    pub threshold: usize,
    /// Individual signer attestations.
    pub signatures: Vec<QuorumStateProofSignature>,
}

/// Result of offline `M-of-N` quorum state proof verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuorumStateProofVerification {
    /// `true` iff the proof, threshold, policy, and at least `threshold` distinct trusted signers verified.
    pub valid: bool,
    /// Required quorum threshold enforced during verification.
    pub threshold: usize,
    /// Distinct trusted signer IDs whose signatures verified.
    pub valid_signers: Vec<String>,
    /// Merkle root declared inside the proof.
    pub expected_root: String,
    /// Recomputed `SHA-384` Merkle root over the leaves.
    pub actual_root: String,
    /// Detailed error descriptions when `valid == false`.
    pub errors: Vec<String>,
}

fn parse_32_byte_hex(raw_hex: &str, label: &str) -> Result<[u8; 32], CryptoError> {
    let bytes = hex::decode(raw_hex.trim())
        .map_err(|err| CryptoError::InvalidHex(format!("invalid {label} hex: {err}")))?;
    bytes.try_into().map_err(|_| {
        CryptoError::InvalidHex(format!("{label} must be exactly 32 bytes (64 hex chars)"))
    })
}

/// Parse an exact base-10 decimal string into a canonical `(negative, int_digits, frac_digits)`
/// representation so two decimal strings compare equal iff their exact mathematical values match.
fn parse_canonical_decimal(raw: &str) -> Option<(bool, String, String)> {
    if raw.is_empty() {
        return None;
    }
    let (negative, unsigned) = if let Some(rest) = raw.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        (false, rest)
    } else {
        (false, raw)
    };
    if unsigned.is_empty() {
        return None;
    }

    let mut parts = unsigned.split('.');
    let int_part = parts.next()?;
    let frac_part = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }

    let trimmed_int = int_part.trim_start_matches('0');
    let trimmed_frac = frac_part.trim_end_matches('0');
    if trimmed_int.is_empty() && trimmed_frac.is_empty() {
        return Some((false, "0".to_string(), String::new()));
    }
    let norm_int = if trimmed_int.is_empty() { "0" } else { trimmed_int };
    Some((negative, norm_int.to_string(), trimmed_frac.to_string()))
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

const fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

const fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Normalize an RFC 3339 timestamp to UTC with `SecondsFormat::AutoSi` and `use_z = true`,
/// matching `chrono::DateTime::<Utc>::to_rfc3339_opts(SecondsFormat::AutoSi, true)`.
pub(crate) fn normalize_rfc3339_utc(raw: &str) -> Result<String, CryptoError> {
    let s = raw.trim();
    if s.len() < 20 || !s.is_ascii() {
        return Err(CryptoError::SerializationError(format!("invalid RFC 3339 timestamp: {raw}")));
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return Err(CryptoError::SerializationError(format!("invalid RFC 3339 timestamp: {raw}")));
    }

    let parse_u32 = |slice: &str| -> Result<u32, CryptoError> {
        if !slice.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CryptoError::SerializationError(format!(
                "invalid RFC 3339 timestamp: {raw}"
            )));
        }
        slice.parse::<u32>().map_err(|_| {
            CryptoError::SerializationError(format!("invalid RFC 3339 timestamp: {raw}"))
        })
    };

    let year = i64::from(parse_u32(&s[0..4])?);
    let month = parse_u32(&s[5..7])?;
    let day = parse_u32(&s[8..10])?;
    let hour = parse_u32(&s[11..13])?;
    let minute = parse_u32(&s[14..16])?;
    let second = parse_u32(&s[17..19])?;

    if !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(CryptoError::SerializationError(format!(
            "out-of-range RFC 3339 timestamp: {raw}"
        )));
    }

    let mut rest = &s[19..];
    let mut nanos: u32 = 0;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let frac_len = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        if frac_len == 0 {
            return Err(CryptoError::SerializationError(format!(
                "invalid RFC 3339 fractional seconds: {raw}"
            )));
        }
        let frac_str = &after_dot[..frac_len];
        let mut factor: u32 = 100_000_000;
        for ch in frac_str.bytes().take(9) {
            nanos += u32::from(ch - b'0') * factor;
            factor /= 10;
        }
        rest = &after_dot[frac_len..];
    }

    let offset_secs: i64 = if rest == "Z" || rest == "z" {
        0
    } else if rest.len() == 6
        && matches!(rest.as_bytes()[0], b'+' | b'-')
        && rest.as_bytes()[3] == b':'
    {
        let sign: i64 = if rest.as_bytes()[0] == b'+' { 1 } else { -1 };
        let off_h = parse_u32(&rest[1..3])?;
        let off_m = parse_u32(&rest[4..6])?;
        if off_h > 23 || off_m > 59 {
            return Err(CryptoError::SerializationError(format!(
                "out-of-range RFC 3339 timezone offset: {raw}"
            )));
        }
        sign * (i64::from(off_h) * 3600 + i64::from(off_m) * 60)
    } else {
        return Err(CryptoError::SerializationError(format!(
            "invalid RFC 3339 timezone suffix: {raw}"
        )));
    };

    let days = days_from_civil(year, month, day);
    let local_epoch =
        days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    let utc_epoch = local_epoch - offset_secs;
    let utc_days = utc_epoch.div_euclid(86_400);
    let secs_of_day = utc_epoch.rem_euclid(86_400) as u32;
    let (uy, um, ud) = civil_from_days(utc_days);
    let uh = secs_of_day / 3600;
    let umin = (secs_of_day % 3600) / 60;
    let usec = secs_of_day % 60;

    if nanos == 0 {
        Ok(format!("{uy:04}-{um:02}-{ud:02}T{uh:02}:{umin:02}:{usec:02}Z"))
    } else if nanos.is_multiple_of(1_000_000) {
        Ok(format!("{uy:04}-{um:02}-{ud:02}T{uh:02}:{umin:02}:{usec:02}.{:03}Z", nanos / 1_000_000))
    } else if nanos.is_multiple_of(1_000) {
        Ok(format!("{uy:04}-{um:02}-{ud:02}T{uh:02}:{umin:02}:{usec:02}.{:06}Z", nanos / 1_000))
    } else {
        Ok(format!("{uy:04}-{um:02}-{ud:02}T{uh:02}:{umin:02}:{usec:02}.{nanos:09}Z"))
    }
}

/// Compute the canonical `SHA-384` leaf checksum for a domain summary.
pub fn compute_leaf_checksum_sha384(
    domain: &str,
    record_count: u64,
    summary: &serde_json::Value,
) -> Result<String, CryptoError> {
    let canonical_payload = serde_json::json!({
        "domain": domain,
        "record_count": record_count,
        "summary": summary,
    });
    let canonical_bytes = canonicalize_json_bytes(&canonical_payload)?;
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
) -> Result<StoreStateLeaf, CryptoError> {
    let domain = domain.into();
    let checksum_sha384 = compute_leaf_checksum_sha384(&domain, record_count, &summary)?;
    Ok(StoreStateLeaf { domain, record_count, checksum_sha384, summary })
}

/// Compute the deterministic binary `SHA-384` Merkle root over domain leaves.
pub fn compute_sha384_merkle_root(leaves: &[StoreStateLeaf]) -> Result<String, CryptoError> {
    if leaves.is_empty() {
        let mut hasher = Sha384::new();
        hasher.update(NODE_DOMAIN_SEP);
        hasher.update(b"empty");
        return Ok(hex::encode(hasher.finalize()));
    }

    let mut level: Vec<Vec<u8>> = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let bytes = hex::decode(&leaf.checksum_sha384).map_err(|err| {
            CryptoError::InvalidHex(format!("invalid hex leaf digest for {}: {err}", leaf.domain))
        })?;
        if bytes.len() != 48 {
            return Err(CryptoError::InvalidHex(format!(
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

/// Assemble a [`VerifiableStateProof`] from domain leaves and audit metadata.
pub fn assemble_state_proof(
    store_id: Option<String>,
    generated_at: impl Into<String>,
    audit_chain_head: Option<String>,
    audit_chain_entries: u64,
    audit_chain_valid: bool,
    mut leaves: Vec<StoreStateLeaf>,
) -> Result<VerifiableStateProof, CryptoError> {
    let generated_at = normalize_rfc3339_utc(&generated_at.into())?;
    leaves.sort_by(|a, b| a.domain.cmp(&b.domain));
    for pair in leaves.windows(2) {
        if pair[0].domain == pair[1].domain {
            return Err(CryptoError::SerializationError(format!(
                "duplicate domain leaf: {}",
                pair[0].domain
            )));
        }
    }
    let merkle_root_sha384 = compute_sha384_merkle_root(&leaves)?;
    Ok(VerifiableStateProof {
        schema_version: STATE_PROOF_SCHEMA_VERSION.to_string(),
        hash_algorithm: STATE_PROOF_HASH_ALGORITHM.to_string(),
        store_id,
        generated_at,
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
                debits_str.and_then(parse_canonical_decimal),
                credits_str.and_then(parse_canonical_decimal),
            ) {
                (Some(debits), Some(credits)) if debits != credits => {
                    errors.push(format!(
                        "gl_trial_balance out of balance: debits {} != credits {}",
                        debits_str.unwrap_or_default(),
                        credits_str.unwrap_or_default()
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
    signed_at: &str,
) -> Result<Vec<u8>, CryptoError> {
    let normalized_signed_at = normalize_rfc3339_utc(signed_at)?;
    let canonical = canonicalize_json_bytes(&serde_json::json!({
        "schema_version": proof.schema_version,
        "hash_algorithm": proof.hash_algorithm,
        "store_id": proof.store_id,
        "merkle_root_sha384": proof.merkle_root_sha384,
        "audit_chain_head": proof.audit_chain_head,
        "audit_chain_entries": proof.audit_chain_entries,
        "signer_id": signer_id,
        "signed_at": normalized_signed_at,
    }))?;
    let mut out = Vec::with_capacity(ATTEST_DOMAIN_SEP.len() + canonical.len());
    out.extend_from_slice(ATTEST_DOMAIN_SEP);
    out.extend_from_slice(&canonical);
    Ok(out)
}

/// Compute the full 48-byte CNSA 2.0 `SHA-384` digest over the canonical state proof signing bytes
/// (zero truncation — preserves full 192-bit CNSA 2.0 Level 5 security).
pub fn state_proof_sha384_digest(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: &str,
) -> Result<[u8; 48], CryptoError> {
    let msg = state_proof_signing_bytes(proof, signer_id, signed_at)?;
    Ok(Sha384::digest(&msg).into())
}

#[cfg(feature = "pqc")]
fn state_proof_pqc_legacy_digest(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: &str,
) -> Result<[u8; 32], CryptoError> {
    let sha384 = state_proof_sha384_digest(proof, signer_id, signed_at)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&sha384[..32]);
    Ok(out)
}

/// Sign a [`VerifiableStateProof`] with Ed25519 at an explicit RFC 3339 UTC timestamp.
pub fn sign_state_proof_ed25519_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    seed_hex: &str,
    signed_at: impl Into<String>,
) -> Result<(String, SignedStateProof), CryptoError> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CryptoError::SignatureError("signer_id must not be empty".to_string()));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let seed = parse_32_byte_hex(seed_hex, "Ed25519 signing seed")?;
    let signing_key = SigningKey::from_bytes(&seed);
    let public_key_hex = hex::encode(signing_key.verifying_key().to_bytes());
    let msg = state_proof_signing_bytes(&proof, &signer_id, &signed_at)?;
    let sig = signing_key.sign(&msg);
    Ok((
        public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: STATE_PROOF_ALG_ED25519.to_string(),
            signature_hex: hex::encode(sig.to_bytes()),
            signed_at,
        },
    ))
}

/// Verify an Ed25519 [`SignedStateProof`] completely offline under an explicit security policy.
pub fn verify_signed_state_proof_ed25519_hex_with_policy(
    signed: &SignedStateProof,
    public_key_hex: &str,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification, CryptoError> {
    let pk_bytes = parse_32_byte_hex(public_key_hex, "Ed25519 public key")?;
    let verifying_key = VerifyingKey::from_bytes(&pk_bytes).map_err(|err| {
        CryptoError::SignatureError(format!("invalid Ed25519 verifying key: {err}"))
    })?;

    let mut report = verify_state_proof_offline(&signed.proof);
    if !policy.allows_algorithm(&signed.signature_algorithm) {
        report.errors.push(format!(
            "signature algorithm '{}' violates security policy {policy:?}",
            signed.signature_algorithm
        ));
    } else if signed.signature_algorithm != STATE_PROOF_ALG_ED25519 {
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
                    &signed.signed_at,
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
    Ok(report)
}

/// Verify an Ed25519 [`SignedStateProof`] completely offline using a 64-char hex public key.
pub fn verify_signed_state_proof_ed25519_hex(
    signed: &SignedStateProof,
    public_key_hex: &str,
) -> Result<StateProofVerification, CryptoError> {
    verify_signed_state_proof_ed25519_hex_with_policy(
        signed,
        public_key_hex,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Sign a [`VerifiableStateProof`] with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` over the
/// **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
#[cfg(feature = "pqc")]
pub fn sign_state_proof_mldsa87_sha384_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed_hex: &str,
    signed_at: impl Into<String>,
) -> Result<(String, SignedStateProof), CryptoError> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CryptoError::SignatureError("signer_id must not be empty".to_string()));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&seed));
    let digest = state_proof_sha384_digest(&proof, &signer_id, &signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key)?;
    Ok((
        public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: STATE_PROOF_ALG_MLDSA87_SHA384.to_string(),
            signature_hex: hex::encode(&bundle.pq_signature),
            signed_at,
        },
    ))
}

/// Sign a [`VerifiableStateProof`] with legacy `ML-DSA-87` (`mldsa87`, 32-byte truncated SHA-384).
/// Prefer [`sign_state_proof_mldsa87_sha384_hex`] for new CNSA 2.0 Level 5 deployments.
#[cfg(feature = "pqc")]
pub fn sign_state_proof_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed_hex: &str,
    signed_at: impl Into<String>,
) -> Result<(String, SignedStateProof), CryptoError> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CryptoError::SignatureError("signer_id must not be empty".to_string()));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&seed));
    let digest = state_proof_pqc_legacy_digest(&proof, &signer_id, &signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key)?;
    Ok((
        public_key_hex,
        SignedStateProof {
            proof,
            signer_id,
            signature_algorithm: STATE_PROOF_ALG_MLDSA87_LEGACY.to_string(),
            signature_hex: hex::encode(&bundle.pq_signature),
            signed_at,
        },
    ))
}

#[cfg(feature = "pqc")]
fn verify_mldsa87_signature_entry(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: &str,
    signature_algorithm: &str,
    signature_hex: &str,
    pk_bytes: &[u8],
) -> Result<(), String> {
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
        pq_public_key: pk_bytes.to_vec(),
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
            let digest = state_proof_pqc_legacy_digest(proof, signer_id, signed_at)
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

/// Verify a pure `ML-DSA-87` [`SignedStateProof`] (`mldsa87-sha384` or legacy `mldsa87`)
/// completely offline under an explicit [`StateProofSecurityPolicy`].
#[cfg(feature = "pqc")]
pub fn verify_signed_state_proof_mldsa87_hex_with_policy(
    signed: &SignedStateProof,
    mldsa87_public_key_hex: &str,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification, CryptoError> {
    let pk_bytes = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
        CryptoError::InvalidHex(format!("invalid ML-DSA-87 public key hex: {err}"))
    })?;

    let mut report = verify_state_proof_offline(&signed.proof);
    if !policy.allows_algorithm(&signed.signature_algorithm) {
        report.errors.push(format!(
            "signature algorithm '{}' violates security policy {policy:?}",
            signed.signature_algorithm
        ));
    } else if let Err(msg) = verify_mldsa87_signature_entry(
        &signed.proof,
        &signed.signer_id,
        &signed.signed_at,
        &signed.signature_algorithm,
        &signed.signature_hex,
        &pk_bytes,
    ) {
        report.errors.push(msg);
    }
    report.valid = report.errors.is_empty();
    Ok(report)
}

/// Verify a pure CNSA 2.0 `ML-DSA-87` [`SignedStateProof`] completely offline.
/// Accepts both full 48-byte `mldsa87-sha384` and legacy `mldsa87`.
#[cfg(feature = "pqc")]
pub fn verify_signed_state_proof_mldsa87_hex(
    signed: &SignedStateProof,
    mldsa87_public_key_hex: &str,
) -> Result<StateProofVerification, CryptoError> {
    verify_signed_state_proof_mldsa87_hex_with_policy(
        signed,
        mldsa87_public_key_hex,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Sign a [`VerifiableStateProof`] with hybrid classical Ed25519 + post-quantum `ML-DSA-87`
/// over the **full 48-byte `SHA-384` digest** (`ed25519+mldsa87-sha384`, zero truncation).
#[cfg(feature = "pqc")]
pub fn sign_state_proof_hybrid_sha384_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
    signed_at: impl Into<String>,
) -> Result<(String, String, SignedStateProof), CryptoError> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CryptoError::SignatureError("signer_id must not be empty".to_string()));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let ed_seed = parse_32_byte_hex(ed25519_seed_hex, "Ed25519 signing seed")?;
    let pq_seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let ed_public_key_hex =
        hex::encode(SigningKey::from_bytes(&ed_seed).verifying_key().to_bytes());
    let pq_public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&pq_seed));

    let digest = state_proof_sha384_digest(&proof, &signer_id, &signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(ed_seed),
        pq_seed: pq_seed.to_vec(),
    };
    let bundle = agile_sign_sha384_digest(&digest, &private_key)?;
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
            signature_algorithm: STATE_PROOF_ALG_HYBRID_SHA384.to_string(),
            signature_hex: hex::encode(combined),
            signed_at,
        },
    ))
}

/// Sign a [`VerifiableStateProof`] with legacy hybrid `ed25519+mldsa87` (32-byte truncated SHA-384).
/// Prefer [`sign_state_proof_hybrid_sha384_hex`] for new CNSA 2.0 Level 5 deployments.
#[cfg(feature = "pqc")]
pub fn sign_state_proof_hybrid_ed25519_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
    signed_at: impl Into<String>,
) -> Result<(String, String, SignedStateProof), CryptoError> {
    let signer_id = signer_id.into();
    if signer_id.trim().is_empty() {
        return Err(CryptoError::SignatureError("signer_id must not be empty".to_string()));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let ed_seed = parse_32_byte_hex(ed25519_seed_hex, "Ed25519 signing seed")?;
    let pq_seed = parse_32_byte_hex(mldsa87_seed_hex, "ML-DSA-87 signing seed")?;
    let ed_public_key_hex =
        hex::encode(SigningKey::from_bytes(&ed_seed).verifying_key().to_bytes());
    let pq_public_key_hex = hex::encode(test_vector_ml_dsa_87_public_key(&pq_seed));

    let digest = state_proof_pqc_legacy_digest(&proof, &signer_id, &signed_at)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::Ed25519MlDsa87,
        ed25519_private_key: Some(ed_seed),
        pq_seed: pq_seed.to_vec(),
    };
    let bundle = agile_sign_event_hash(&digest, &private_key)?;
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
            signature_algorithm: STATE_PROOF_ALG_HYBRID_LEGACY.to_string(),
            signature_hex: hex::encode(combined),
            signed_at,
        },
    ))
}

#[cfg(feature = "pqc")]
fn verify_hybrid_signature_entry(
    proof: &VerifiableStateProof,
    signer_id: &str,
    signed_at: &str,
    signature_algorithm: &str,
    signature_hex: &str,
    ed_pk: &[u8; 32],
    pq_pk: &[u8],
) -> Result<(), String> {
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
        ed25519_public_key: Some(*ed_pk),
        pq_public_key: pq_pk.to_vec(),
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
            let digest = state_proof_pqc_legacy_digest(proof, signer_id, signed_at)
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
#[cfg(feature = "pqc")]
pub fn verify_signed_state_proof_hybrid_hex_with_policy(
    signed: &SignedStateProof,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification, CryptoError> {
    let ed_pk = parse_32_byte_hex(ed25519_public_key_hex, "Ed25519 public key")?;
    let pq_pk = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
        CryptoError::InvalidHex(format!("invalid ML-DSA-87 public key hex: {err}"))
    })?;

    let mut report = verify_state_proof_offline(&signed.proof);
    if !policy.allows_algorithm(&signed.signature_algorithm) {
        report.errors.push(format!(
            "signature algorithm '{}' violates security policy {policy:?}",
            signed.signature_algorithm
        ));
    } else if let Err(msg) = verify_hybrid_signature_entry(
        &signed.proof,
        &signed.signer_id,
        &signed.signed_at,
        &signed.signature_algorithm,
        &signed.signature_hex,
        &ed_pk,
        &pq_pk,
    ) {
        report.errors.push(msg);
    }
    report.valid = report.errors.is_empty();
    Ok(report)
}

/// Verify a hybrid `ed25519+mldsa87` or `ed25519+mldsa87-sha384` [`SignedStateProof`] offline.
#[cfg(feature = "pqc")]
pub fn verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
    signed: &SignedStateProof,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
) -> Result<StateProofVerification, CryptoError> {
    verify_signed_state_proof_hybrid_hex_with_policy(
        signed,
        ed25519_public_key_hex,
        mldsa87_public_key_hex,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

/// Sign an `M-of-N` quorum state proof with algorithm-agile signers (Ed25519,
/// pure CNSA 2.0 `mldsa87-sha384`, and/or hybrid `ed25519+mldsa87-sha384`).
pub fn sign_state_proof_quorum_with_seeds_hex(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[QuorumSignerSeed],
    signed_at: impl Into<String>,
) -> Result<QuorumSignedStateProof, CryptoError> {
    if threshold == 0 {
        return Err(CryptoError::SignatureError("quorum threshold must be at least 1".to_string()));
    }
    if signers.len() < threshold {
        return Err(CryptoError::SignatureError(format!(
            "quorum threshold {threshold} exceeds provided signers ({})",
            signers.len()
        )));
    }
    let signed_at = normalize_rfc3339_utc(&signed_at.into())?;
    let mut seen = BTreeSet::new();
    let mut signatures = Vec::with_capacity(signers.len());

    for entry in signers {
        match entry {
            QuorumSignerSeed::Ed25519 { signer_id, seed_hex } => {
                if signer_id.trim().is_empty() {
                    return Err(CryptoError::SignatureError(
                        "signer_id must not be empty".to_string(),
                    ));
                }
                if !seen.insert(signer_id.clone()) {
                    return Err(CryptoError::SignatureError(format!(
                        "duplicate signer_id in quorum signing: {signer_id}"
                    )));
                }
                let (_, signed) = sign_state_proof_ed25519_hex(
                    proof.clone(),
                    signer_id.clone(),
                    seed_hex,
                    signed_at.clone(),
                )?;
                signatures.push(QuorumStateProofSignature {
                    signer_id: signed.signer_id,
                    signature_algorithm: signed.signature_algorithm,
                    signature_hex: signed.signature_hex,
                    signed_at: signed.signed_at,
                });
            }
            QuorumSignerSeed::MlDsa87Sha384 { signer_id, seed_hex } => {
                #[cfg(feature = "pqc")]
                {
                    if signer_id.trim().is_empty() {
                        return Err(CryptoError::SignatureError(
                            "signer_id must not be empty".to_string(),
                        ));
                    }
                    if !seen.insert(signer_id.clone()) {
                        return Err(CryptoError::SignatureError(format!(
                            "duplicate signer_id in quorum signing: {signer_id}"
                        )));
                    }
                    let (_, signed) = sign_state_proof_mldsa87_sha384_hex(
                        proof.clone(),
                        signer_id.clone(),
                        seed_hex,
                        signed_at.clone(),
                    )?;
                    signatures.push(QuorumStateProofSignature {
                        signer_id: signed.signer_id,
                        signature_algorithm: signed.signature_algorithm,
                        signature_hex: signed.signature_hex,
                        signed_at: signed.signed_at,
                    });
                }
                #[cfg(not(feature = "pqc"))]
                {
                    let _ = (signer_id, seed_hex);
                    return Err(CryptoError::SignatureError(
                        "ML-DSA-87 quorum signing requires the `pqc` feature".to_string(),
                    ));
                }
            }
            QuorumSignerSeed::HybridSha384 { signer_id, ed25519_seed_hex, mldsa87_seed_hex } => {
                #[cfg(feature = "pqc")]
                {
                    if signer_id.trim().is_empty() {
                        return Err(CryptoError::SignatureError(
                            "signer_id must not be empty".to_string(),
                        ));
                    }
                    if !seen.insert(signer_id.clone()) {
                        return Err(CryptoError::SignatureError(format!(
                            "duplicate signer_id in quorum signing: {signer_id}"
                        )));
                    }
                    let (_, _, signed) = sign_state_proof_hybrid_sha384_hex(
                        proof.clone(),
                        signer_id.clone(),
                        ed25519_seed_hex,
                        mldsa87_seed_hex,
                        signed_at.clone(),
                    )?;
                    signatures.push(QuorumStateProofSignature {
                        signer_id: signed.signer_id,
                        signature_algorithm: signed.signature_algorithm,
                        signature_hex: signed.signature_hex,
                        signed_at: signed.signed_at,
                    });
                }
                #[cfg(not(feature = "pqc"))]
                {
                    let _ = (signer_id, ed25519_seed_hex, mldsa87_seed_hex);
                    return Err(CryptoError::SignatureError(
                        "Hybrid ML-DSA-87 quorum signing requires the `pqc` feature".to_string(),
                    ));
                }
            }
        }
    }

    Ok(QuorumSignedStateProof { proof, threshold, signatures })
}

/// Verify an algorithm-agile `M-of-N` [`QuorumSignedStateProof`] completely offline
/// against a trusted key registry supporting `Ed25519`, `ML-DSA-87`, and `Ed25519+ML-DSA-87`,
/// enforcing the specified [`StateProofSecurityPolicy`].
pub fn verify_quorum_state_proof_with_policy(
    quorum: &QuorumSignedStateProof,
    trusted_keys: &BTreeMap<String, QuorumTrustedKey>,
    required_threshold: usize,
    policy: StateProofSecurityPolicy,
) -> Result<QuorumStateProofVerification, CryptoError> {
    enum ParsedTrustedKey {
        Ed25519(VerifyingKey),
        #[cfg(feature = "pqc")]
        MlDsa87(Vec<u8>),
        #[cfg(feature = "pqc")]
        Hybrid([u8; 32], Vec<u8>),
    }

    let mut parsed_keys: BTreeMap<String, ParsedTrustedKey> = BTreeMap::new();
    for (signer_id, key) in trusted_keys {
        match key {
            QuorumTrustedKey::Ed25519 { public_key_hex } => {
                let bytes = parse_32_byte_hex(public_key_hex, "Ed25519 public key")?;
                let vk = VerifyingKey::from_bytes(&bytes).map_err(|err| {
                    CryptoError::SignatureError(format!(
                        "invalid ed25519 public key for signer {signer_id}: {err}"
                    ))
                })?;
                parsed_keys.insert(signer_id.clone(), ParsedTrustedKey::Ed25519(vk));
            }
            QuorumTrustedKey::MlDsa87 { public_key_hex } => {
                #[cfg(feature = "pqc")]
                {
                    let bytes = hex::decode(public_key_hex.trim()).map_err(|err| {
                        CryptoError::InvalidHex(format!(
                            "invalid ML-DSA-87 public key hex for signer {signer_id}: {err}"
                        ))
                    })?;
                    parsed_keys.insert(signer_id.clone(), ParsedTrustedKey::MlDsa87(bytes));
                }
                #[cfg(not(feature = "pqc"))]
                {
                    let _ = public_key_hex;
                    return Err(CryptoError::SignatureError(
                        "ML-DSA-87 quorum verification requires the `pqc` feature".to_string(),
                    ));
                }
            }
            QuorumTrustedKey::Ed25519MlDsa87 { ed25519_public_key_hex, mldsa87_public_key_hex } => {
                #[cfg(feature = "pqc")]
                {
                    let ed_bytes = parse_32_byte_hex(ed25519_public_key_hex, "Ed25519 public key")?;
                    let pq_bytes = hex::decode(mldsa87_public_key_hex.trim()).map_err(|err| {
                        CryptoError::InvalidHex(format!(
                            "invalid ML-DSA-87 public key hex for signer {signer_id}: {err}"
                        ))
                    })?;
                    parsed_keys
                        .insert(signer_id.clone(), ParsedTrustedKey::Hybrid(ed_bytes, pq_bytes));
                }
                #[cfg(not(feature = "pqc"))]
                {
                    let _ = (ed25519_public_key_hex, mldsa87_public_key_hex);
                    return Err(CryptoError::SignatureError(
                        "Hybrid ML-DSA-87 quorum verification requires the `pqc` feature"
                            .to_string(),
                    ));
                }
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
        let Some(trusted_key) = parsed_keys.get(&entry.signer_id) else {
            continue;
        };

        match (trusted_key, entry.signature_algorithm.as_str()) {
            (ParsedTrustedKey::Ed25519(verifying_key), STATE_PROOF_ALG_ED25519) => {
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
                match state_proof_signing_bytes(&quorum.proof, &entry.signer_id, &entry.signed_at) {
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
            #[cfg(feature = "pqc")]
            (
                ParsedTrustedKey::MlDsa87(pk_bytes),
                STATE_PROOF_ALG_MLDSA87_SHA384 | STATE_PROOF_ALG_MLDSA87_LEGACY,
            ) => match verify_mldsa87_signature_entry(
                &quorum.proof,
                &entry.signer_id,
                &entry.signed_at,
                &entry.signature_algorithm,
                &entry.signature_hex,
                pk_bytes,
            ) {
                Ok(()) => valid_signers.push(entry.signer_id.clone()),
                Err(msg) => errors.push(format!("signer {}: {msg}", entry.signer_id)),
            },
            #[cfg(feature = "pqc")]
            (
                ParsedTrustedKey::Hybrid(ed_pk, pq_pk),
                STATE_PROOF_ALG_HYBRID_SHA384 | STATE_PROOF_ALG_HYBRID_LEGACY,
            ) => match verify_hybrid_signature_entry(
                &quorum.proof,
                &entry.signer_id,
                &entry.signed_at,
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

/// Verify an `M-of-N` Ed25519 [`QuorumSignedStateProof`] completely offline.
pub fn verify_quorum_signed_state_proof_ed25519_hex(
    quorum: &QuorumSignedStateProof,
    trusted_keys_hex: &BTreeMap<String, String>,
    required_threshold: usize,
) -> Result<QuorumStateProofVerification, CryptoError> {
    let trusted: BTreeMap<String, QuorumTrustedKey> = trusted_keys_hex
        .iter()
        .map(|(k, v)| (k.clone(), QuorumTrustedKey::Ed25519 { public_key_hex: v.clone() }))
        .collect();
    verify_quorum_state_proof_with_policy(
        quorum,
        &trusted,
        required_threshold,
        StateProofSecurityPolicy::LegacyCompatible,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_STATE_PROOF: &str =
        include_str!("../../../bindings/test-vectors/state-proof-cnsa2-v1.json");
    const GOLDEN_SIGNED_ED25519: &str =
        include_str!("../../../bindings/test-vectors/signed-state-proof-ed25519-v1.json");
    const GOLDEN_QUORUM_ED25519: &str =
        include_str!("../../../bindings/test-vectors/quorum-state-proof-ed25519-v1.json");
    #[cfg(feature = "pqc")]
    const GOLDEN_QUORUM_MLDSA87: &str =
        include_str!("../../../bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json");

    #[test]
    fn rfc3339_normalization_matches_chrono_autosi() {
        assert_eq!(
            normalize_rfc3339_utc("2026-12-15T00:05:00Z").expect("z"),
            "2026-12-15T00:05:00Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2026-12-15T00:05:00+00:00").expect("+00:00"),
            "2026-12-15T00:05:00Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2026-12-15T00:05:00.000Z").expect(".000"),
            "2026-12-15T00:05:00Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2026-12-15T00:05:00.1Z").expect(".1"),
            "2026-12-15T00:05:00.100Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2026-12-15T00:05:00.123400000Z").expect("micro"),
            "2026-12-15T00:05:00.123400Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2026-03-01T01:30:00+02:00").expect("day rollover"),
            "2026-02-28T23:30:00Z"
        );
        assert_eq!(
            normalize_rfc3339_utc("2024-03-01T01:30:00+02:00").expect("leap day"),
            "2024-02-29T23:30:00Z"
        );
        assert!(normalize_rfc3339_utc("not-a-timestamp").is_err());
        assert!(normalize_rfc3339_utc("2026-02-29T00:00:00Z").is_err());
    }

    #[test]
    fn canonical_decimal_comparison_handles_scale_and_signs() {
        assert_eq!(parse_canonical_decimal("199.95"), parse_canonical_decimal("199.9500"));
        assert_eq!(parse_canonical_decimal("-0.00"), parse_canonical_decimal("0"));
        assert_eq!(parse_canonical_decimal("+0042.50"), parse_canonical_decimal("42.5"));
        assert_ne!(parse_canonical_decimal("199.95"), parse_canonical_decimal("199.96"));
        assert!(parse_canonical_decimal("").is_none());
        assert!(parse_canonical_decimal("NaN").is_none());
        assert!(parse_canonical_decimal("1.2.3").is_none());
    }

    #[test]
    fn golden_state_proof_vectors_verify_and_detect_tampering() {
        let proof: VerifiableStateProof =
            serde_json::from_str(GOLDEN_STATE_PROOF).expect("parse golden proof");
        let ok = verify_state_proof_offline(&proof);
        assert!(ok.valid, "errors: {:?}", ok.errors);

        let mut tampered = proof.clone();
        tampered.leaves[3].summary =
            serde_json::json!({ "totals_by_currency": { "EUR": "49.95", "USD": "999.00" } });
        assert!(!verify_state_proof_offline(&tampered).valid);

        let mut unbalanced = proof;
        unbalanced.leaves[0] = build_state_leaf(
            "gl_trial_balance",
            2,
            serde_json::json!({ "total_debits": "199.95", "total_credits": "100.00" }),
        )
        .expect("leaf");
        unbalanced.merkle_root_sha384 =
            compute_sha384_merkle_root(&unbalanced.leaves).expect("root");
        let unbal_res = verify_state_proof_offline(&unbalanced);
        assert!(!unbal_res.valid);
        assert!(unbal_res.errors.iter().any(|e| e.contains("out of balance")));
    }

    #[test]
    fn golden_signed_and_quorum_ed25519_vectors_verify_and_respect_strict_policy() {
        #[derive(Deserialize)]
        struct SignedVec {
            public_key_hex: String,
            signed_state_proof: SignedStateProof,
        }
        let svec: SignedVec = serde_json::from_str(GOLDEN_SIGNED_ED25519).expect("signed vec");
        assert!(
            verify_signed_state_proof_ed25519_hex(&svec.signed_state_proof, &svec.public_key_hex)
                .expect("verify")
                .valid
        );

        // PostQuantumRequired & Cnsa2Strict MUST reject classical Ed25519
        let pq_rejected = verify_signed_state_proof_ed25519_hex_with_policy(
            &svec.signed_state_proof,
            &svec.public_key_hex,
            StateProofSecurityPolicy::PostQuantumRequired,
        )
        .expect("policy check");
        assert!(!pq_rejected.valid);
        assert!(pq_rejected.errors.iter().any(|e| e.contains("violates security policy")));

        #[derive(Deserialize)]
        struct QuorumVec {
            required_threshold: usize,
            trusted_keys: BTreeMap<String, String>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let qvec: QuorumVec = serde_json::from_str(GOLDEN_QUORUM_ED25519).expect("quorum vec");
        let qok = verify_quorum_signed_state_proof_ed25519_hex(
            &qvec.quorum_state_proof,
            &qvec.trusted_keys,
            qvec.required_threshold,
        )
        .expect("verify 2-of-3");
        assert!(qok.valid, "errors: {:?}", qok.errors);
        assert_eq!(qok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);

        let qshort = verify_quorum_signed_state_proof_ed25519_hex(
            &qvec.quorum_state_proof,
            &qvec.trusted_keys,
            3,
        )
        .expect("verify 3-of-3");
        assert!(!qshort.valid);
    }

    #[cfg(feature = "pqc")]
    #[test]
    fn cnsa2_full_sha384_mldsa87_hybrid_and_pq_quorum_enforce_strict_policy() {
        let proof: VerifiableStateProof =
            serde_json::from_str(GOLDEN_STATE_PROOF).expect("parse golden proof");
        let pq_seed = "55".repeat(32);
        let wrong_pq_pk = hex::encode(test_vector_ml_dsa_87_public_key(&[0x66u8; 32]));
        let ed_seed = "77".repeat(32);

        // 1. Full 48-byte SHA-384 ML-DSA-87 passes Cnsa2Strict
        let (pq_pk, full_pqc) = sign_state_proof_mldsa87_sha384_hex(
            proof.clone(),
            "node:cnsa2-full",
            &pq_seed,
            "2026-12-15T00:15:00Z",
        )
        .expect("sign mldsa87-sha384");
        assert_eq!(full_pqc.signature_algorithm, STATE_PROOF_ALG_MLDSA87_SHA384);
        assert!(
            verify_signed_state_proof_mldsa87_hex_with_policy(
                &full_pqc,
                &pq_pk,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("strict ok")
            .valid
        );
        assert!(
            !verify_signed_state_proof_mldsa87_hex_with_policy(
                &full_pqc,
                &wrong_pq_pk,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("wrong key")
            .valid
        );

        // 2. Legacy 32-byte-truncated ML-DSA-87 passes PostQuantumRequired but FAILS Cnsa2Strict
        let (_, legacy_pqc) = sign_state_proof_mldsa87_hex(
            proof.clone(),
            "node:cnsa2-legacy",
            &pq_seed,
            "2026-12-15T00:15:00Z",
        )
        .expect("sign legacy");
        assert!(
            verify_signed_state_proof_mldsa87_hex_with_policy(
                &legacy_pqc,
                &pq_pk,
                StateProofSecurityPolicy::PostQuantumRequired
            )
            .expect("pq ok")
            .valid
        );
        assert!(
            !verify_signed_state_proof_mldsa87_hex_with_policy(
                &legacy_pqc,
                &pq_pk,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("strict rejects legacy truncated")
            .valid
        );

        // 3. Full 48-byte SHA-384 Hybrid passes Cnsa2Strict
        let (ed_pk, hyb_pq_pk, full_hybrid) = sign_state_proof_hybrid_sha384_hex(
            proof.clone(),
            "node:hybrid-full",
            &ed_seed,
            &pq_seed,
            "2026-12-15T00:15:00Z",
        )
        .expect("sign hybrid-sha384");
        assert_eq!(full_hybrid.signature_algorithm, STATE_PROOF_ALG_HYBRID_SHA384);
        assert!(
            verify_signed_state_proof_hybrid_hex_with_policy(
                &full_hybrid,
                &ed_pk,
                &hyb_pq_pk,
                StateProofSecurityPolicy::Cnsa2Strict
            )
            .expect("strict hybrid ok")
            .valid
        );

        // 4. Pure CNSA 2.0 Level 5 2-of-3 ML-DSA-87 + Hybrid quorum passes Cnsa2Strict
        let seed_cfo = "11".repeat(32);
        let seed_aud = "22".repeat(32);
        let seed_ctrl = "33".repeat(32);
        let pk_cfo = hex::encode(test_vector_ml_dsa_87_public_key(&[0x11u8; 32]));
        let pk_aud = hex::encode(test_vector_ml_dsa_87_public_key(&[0x22u8; 32]));
        let pk_ctrl = hex::encode(test_vector_ml_dsa_87_public_key(&[0x33u8; 32]));

        let mut trusted = BTreeMap::new();
        trusted.insert(
            "cfo@stateset.example".to_string(),
            QuorumTrustedKey::MlDsa87 { public_key_hex: pk_cfo },
        );
        trusted.insert(
            "auditor@stateset.example".to_string(),
            QuorumTrustedKey::MlDsa87 { public_key_hex: pk_aud },
        );
        trusted.insert(
            "controller@stateset.example".to_string(),
            QuorumTrustedKey::MlDsa87 { public_key_hex: pk_ctrl },
        );

        let pq_quorum = sign_state_proof_quorum_with_seeds_hex(
            proof,
            2,
            &[
                QuorumSignerSeed::MlDsa87Sha384 {
                    signer_id: "cfo@stateset.example".to_string(),
                    seed_hex: seed_cfo,
                },
                QuorumSignerSeed::MlDsa87Sha384 {
                    signer_id: "auditor@stateset.example".to_string(),
                    seed_hex: seed_aud,
                },
            ],
            "2026-12-15T00:20:00Z",
        )
        .expect("sign pq quorum");

        let ok = verify_quorum_state_proof_with_policy(
            &pq_quorum,
            &trusted,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify pq quorum");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);

        // 3-of-3 threshold must fail
        let short = verify_quorum_state_proof_with_policy(
            &pq_quorum,
            &trusted,
            3,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify 3-of-3");
        assert!(!short.valid);

        // Duplicate signer attack must fail
        let mut dup = pq_quorum;
        dup.signatures[1] = dup.signatures[0].clone();
        let dup_res = verify_quorum_state_proof_with_policy(
            &dup,
            &trusted,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify dup");
        assert!(!dup_res.valid);
        assert!(dup_res.errors.iter().any(|e| e.contains("duplicate signer")));
        let _ = seed_ctrl;
    }

    #[cfg(feature = "pqc")]
    #[test]
    fn golden_quorum_mldsa87_cnsa2_vector_verifies_under_strict_policy() {
        #[derive(Deserialize)]
        struct PqQuorumVector {
            security_policy: String,
            required_threshold: usize,
            trusted_pqc_keys: BTreeMap<String, QuorumTrustedKey>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let vec: PqQuorumVector =
            serde_json::from_str(GOLDEN_QUORUM_MLDSA87).expect("parse golden pq quorum");
        let policy: StateProofSecurityPolicy =
            vec.security_policy.parse().expect("parse security policy");
        assert_eq!(policy, StateProofSecurityPolicy::Cnsa2Strict);

        let ok = verify_quorum_state_proof_with_policy(
            &vec.quorum_state_proof,
            &vec.trusted_pqc_keys,
            vec.required_threshold,
            policy,
        )
        .expect("verify golden 2-of-3 pq quorum");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);

        let short = verify_quorum_state_proof_with_policy(
            &vec.quorum_state_proof,
            &vec.trusted_pqc_keys,
            3,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify 3-of-3 fails");
        assert!(!short.valid);
        assert!(short.errors.iter().any(|e| e.contains("quorum not met")));

        let mut dup = vec.quorum_state_proof.clone();
        dup.signatures[1] = dup.signatures[0].clone();
        let dup_res = verify_quorum_state_proof_with_policy(
            &dup,
            &vec.trusted_pqc_keys,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify dup fails");
        assert!(!dup_res.valid);
        assert!(dup_res.errors.iter().any(|e| e.contains("duplicate signer")));

        let mut tampered = vec.quorum_state_proof;
        tampered.proof.store_id = Some("store:tampered".into());
        let bad = verify_quorum_state_proof_with_policy(
            &tampered,
            &vec.trusted_pqc_keys,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify tampered fails");
        assert!(!bad.valid);
    }

    #[test]
    fn normalize_rfc3339_utc_rejects_multibyte_utf8_without_panicking() {
        // Multi-byte UTF-8 character straddling byte 19 previously panicked on `&s[19..]`.
        let tricky = "2026-12-21T00:00:0éZ";
        assert!(normalize_rfc3339_utc(tricky).is_err());
        let tricky_prefix = "é026-12-21T00:00:00Z";
        assert!(normalize_rfc3339_utc(tricky_prefix).is_err());
    }
}
