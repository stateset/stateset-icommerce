//! Crypto-agile post-quantum cryptography primitives including NIST Level 5
//! (`ML-DSA-87` and `ML-KEM-1024`).
//!
//! While [`crate::pqc`] keeps the original Level 3 (`ML-DSA-65` / `ML-KEM-768`)
//! types and wire formats intact for backward compatibility, this module
//! provides algorithm-tagged key, signature, and key-wrap types so callers can
//! upgrade security levels (for example, Level 3 -> Level 5) or adopt future
//! non-lattice PQ algorithms without changing struct shapes.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};
use base64::Engine;
use hkdf::Hkdf;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384};
use subtle::ConstantTimeEq;
use x25519_dalek::{EphemeralSecret, PublicKey as X25519PublicKey, StaticSecret};
use zeroize::{Zeroize, Zeroizing};

use crate::CryptoError;
use crate::canonicalize::canonicalize_json;
use crate::hash::{
    PayloadAadParams, PayloadCipherParams, compute_payload_aad, compute_payload_cipher_hash,
    compute_payload_plain_hash, compute_recipients_hash,
};
use crate::pqc::{
    HYBRID_KEM_SCHEME, HYBRID_SIGNATURE_SCHEME, HYBRID_WRAP_SCHEME, HybridRecipientKeypair,
    HybridRecipientPrivateKey, HybridRecipientPublicKey, HybridSignatureBundle,
    HybridSigningKeypair, HybridSigningPrivateKey, HybridSigningPublicKey, STRICT_KEM_SCHEME,
    STRICT_SIGNATURE_SCHEME, STRICT_WRAP_SCHEME, SecurityProfile, StrictRecipientKeypair,
    StrictRecipientPrivateKey, StrictRecipientPublicKey, StrictSigningKeypair,
    StrictSigningPrivateKey, StrictSigningPublicKey,
};
use crate::pqc_backend::{
    MlDsa65SigningKey, MlDsa65VerifyingKey, MlDsa87SigningKey, MlDsa87VerifyingKey,
    MlKem768DecapsulationKey, MlKem768EncapsulationKey, MlKem1024DecapsulationKey,
    MlKem1024EncapsulationKey, SlhDsaSha2_128sSigningKey, SlhDsaSha2_128sVerifyingKey,
};
use crate::sign::{generate_keypair, sign_message, verify_message_signature};

const NONCE_SIZE: usize = 12;
const SALT_SIZE: usize = 16;
const KEY_SIZE: usize = 32;
const TAG_SIZE: usize = 16;
const HYBRID_ENC_VERSION: u64 = 2;
const STRICT_ENC_VERSION: u64 = 3;
const AGILE_ENC_VERSION: u64 = 4;
const PAYLOAD_AEAD_ALGORITHM: &str = "AES-256-GCM";
const WRAP_AEAD_ALGORITHM: &str = "AES-256-GCM";

const WRAP_HYBRID_L3_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_HYBRID_V1";
const WRAP_STRICT_L3_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_STRICT_V1";
const WRAP_HYBRID_L5_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_HYBRID_L5_V1";
const WRAP_STRICT_L5_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_STRICT_L5_V1";
const WRAP_CNSA2_HYBRID_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_CNSA2_HYBRID_SHA384_V1";
const WRAP_CNSA2_STRICT_INFO_PREFIX: &[u8] = b"VES_PQC_WRAP_CNSA2_STRICT_SHA384_V1";

const HYBRID_L3_HKDF_SALT: &[u8] = b"VES_PQC_HYBRID_HKDF_SALT_V1";
const STRICT_L3_HKDF_SALT: &[u8] = b"VES_PQC_STRICT_HKDF_SALT_V1";
const HYBRID_L5_HKDF_SALT: &[u8] = b"VES_PQC_HYBRID_L5_HKDF_SALT_V1";
const STRICT_L5_HKDF_SALT: &[u8] = b"VES_PQC_STRICT_L5_HKDF_SALT_V1";
const CNSA2_HYBRID_HKDF_SALT: &[u8] = b"VES_PQC_CNSA2_HYBRID_HKDF_SHA384_SALT_V1";
const CNSA2_STRICT_HKDF_SALT: &[u8] = b"VES_PQC_CNSA2_STRICT_HKDF_SHA384_SALT_V1";

const POP_V1_DOMAIN: &[u8] = b"VES_POP_V1";
const POP_V2_DOMAIN: &[u8] = b"VES_POP_V2";
const BATCH_ROOT_DOMAIN: &[u8] = b"VES_BATCH_ROOT_V1";

/// Hybrid Level 5 signature scheme identifier (`Ed25519 + ML-DSA-87`).
pub const HYBRID_L5_SIGNATURE_SCHEME: &str = "ed25519+mldsa87";
/// Hybrid Level 5 KEM identifier (`X25519 + ML-KEM-1024`).
pub const HYBRID_L5_KEM_SCHEME: &str = "x25519+mlkem1024";
/// Hybrid Level 5 key-wrap identifier (`X25519 + ML-KEM-1024 + HKDF-SHA256`).
pub const HYBRID_L5_WRAP_SCHEME: &str = "x25519+mlkem1024+hkdf-sha256";
/// PQC-strict Level 5 signature scheme identifier (`ML-DSA-87`).
pub const STRICT_L5_SIGNATURE_SCHEME: &str = "mldsa87";
/// PQC-strict Level 5 KEM identifier (`ML-KEM-1024`).
pub const STRICT_L5_KEM_SCHEME: &str = "mlkem1024";
/// PQC-strict Level 5 key-wrap identifier (`ML-KEM-1024 + HKDF-SHA256`).
pub const STRICT_L5_WRAP_SCHEME: &str = "mlkem1024+hkdf-sha256";
/// CNSA 2.0 strict key-wrap identifier (`ML-KEM-1024 + HKDF-SHA384`).
pub const CNSA2_WRAP_SCHEME: &str = "mlkem1024+hkdf-sha384";
/// CNSA 2.0 hybrid transition key-wrap identifier (`X25519 + ML-KEM-1024 + HKDF-SHA384`).
pub const CNSA2_HYBRID_WRAP_SCHEME: &str = "x25519+mlkem1024+hkdf-sha384";
/// Hybrid stateless hash-based signature scheme (`Ed25519 + SLH-DSA-SHA2-128s`).
pub const HYBRID_SLH_DSA_SHA2_128S_SIGNATURE_SCHEME: &str = "ed25519+slh-dsa-sha2-128s";
/// Strict stateless hash-based signature scheme (`SLH-DSA-SHA2-128s`).
pub const STRICT_SLH_DSA_SHA2_128S_SIGNATURE_SCHEME: &str = "slh-dsa-sha2-128s";

/// FIPS 204 ML-DSA-65 public key size in bytes.
pub const ML_DSA_65_PUBLIC_KEY_LEN: usize = 1952;
/// FIPS 204 ML-DSA-65 signature size in bytes.
pub const ML_DSA_65_SIGNATURE_LEN: usize = 3309;
/// FIPS 204 ML-DSA-87 public key size in bytes.
pub const ML_DSA_87_PUBLIC_KEY_LEN: usize = 2592;
/// FIPS 204 ML-DSA-87 signature size in bytes.
pub const ML_DSA_87_SIGNATURE_LEN: usize = 4627;

/// FIPS 205 SLH-DSA-SHA2-128s public key size in bytes.
pub const SLH_DSA_SHA2_128S_PUBLIC_KEY_LEN: usize = 32;
/// FIPS 205 SLH-DSA-SHA2-128s serialized signing key size in bytes (`sk_seed || sk_prf || pk_seed || pk_root`).
pub const SLH_DSA_SHA2_128S_SIGNING_KEY_LEN: usize = 64;
/// FIPS 205 SLH-DSA-SHA2-128s deterministic keygen seed size in bytes (`sk_seed || sk_prf || pk_seed`).
pub const SLH_DSA_SHA2_128S_SEED_LEN: usize = 48;
/// FIPS 205 SLH-DSA-SHA2-128s signature size in bytes.
pub const SLH_DSA_SHA2_128S_SIGNATURE_LEN: usize = 7856;

/// FIPS 203 ML-KEM-768 encapsulation (public) key size in bytes.
pub const ML_KEM_768_PUBLIC_KEY_LEN: usize = 1184;
/// FIPS 203 ML-KEM-768 ciphertext size in bytes.
pub const ML_KEM_768_CIPHERTEXT_LEN: usize = 1088;
/// FIPS 203 ML-KEM-1024 encapsulation (public) key size in bytes.
pub const ML_KEM_1024_PUBLIC_KEY_LEN: usize = 1568;
/// FIPS 203 ML-KEM-1024 ciphertext size in bytes.
pub const ML_KEM_1024_CIPHERTEXT_LEN: usize = 1568;

/// NIST post-quantum security category for configurable PQC operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PqcSecurityLevel {
    /// NIST Category 1 (128-bit PQ, e.g. `SLH-DSA-SHA2-128s`).
    Level1,
    /// NIST Category 3 (`ML-DSA-65` / `ML-KEM-768`).
    Level3,
    /// NIST Category 5 (`ML-DSA-87` / `ML-KEM-1024`, CNSA 2.0 default).
    #[default]
    Level5,
}

/// Algorithm identifier for crypto-agile signing operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SignatureAlgorithm {
    /// Classical Ed25519 only.
    #[serde(rename = "ed25519")]
    Ed25519,
    /// PQC-strict ML-DSA-65 (NIST Category 3, module-lattice).
    #[serde(rename = "mldsa65")]
    MlDsa65,
    /// Hybrid Ed25519 + ML-DSA-65 (NIST Category 3, module-lattice).
    #[serde(rename = "ed25519+mldsa65")]
    Ed25519MlDsa65,
    /// PQC-strict ML-DSA-87 (NIST Category 5, module-lattice).
    #[serde(rename = "mldsa87")]
    MlDsa87,
    /// Hybrid Ed25519 + ML-DSA-87 (NIST Category 5, module-lattice).
    #[serde(rename = "ed25519+mldsa87")]
    Ed25519MlDsa87,
    /// PQC-strict SLH-DSA-SHA2-128s (FIPS 205, NIST Category 1, stateless hash-based).
    #[serde(rename = "slh-dsa-sha2-128s")]
    SlhDsaSha2_128s,
    /// Hybrid Ed25519 + SLH-DSA-SHA2-128s (FIPS 205, stateless hash-based).
    #[serde(rename = "ed25519+slh-dsa-sha2-128s")]
    Ed25519SlhDsaSha2_128s,
}

impl SignatureAlgorithm {
    /// Return the canonical wire identifier for this signature algorithm.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ed25519 => "ed25519",
            Self::MlDsa65 => STRICT_SIGNATURE_SCHEME,
            Self::Ed25519MlDsa65 => HYBRID_SIGNATURE_SCHEME,
            Self::MlDsa87 => STRICT_L5_SIGNATURE_SCHEME,
            Self::Ed25519MlDsa87 => HYBRID_L5_SIGNATURE_SCHEME,
            Self::SlhDsaSha2_128s => STRICT_SLH_DSA_SHA2_128S_SIGNATURE_SCHEME,
            Self::Ed25519SlhDsaSha2_128s => HYBRID_SLH_DSA_SHA2_128S_SIGNATURE_SCHEME,
        }
    }

    /// Returns `true` if this scheme includes a post-quantum signature component.
    #[must_use]
    pub const fn is_post_quantum(self) -> bool {
        !matches!(self, Self::Ed25519)
    }

    /// Returns `true` if this scheme combines classical and post-quantum signatures.
    #[must_use]
    pub const fn is_hybrid(self) -> bool {
        matches!(self, Self::Ed25519MlDsa65 | Self::Ed25519MlDsa87 | Self::Ed25519SlhDsaSha2_128s)
    }

    /// Returns `true` if this scheme is post-quantum only (no classical component).
    #[must_use]
    pub const fn is_strict_pqc(self) -> bool {
        matches!(self, Self::MlDsa65 | Self::MlDsa87 | Self::SlhDsaSha2_128s)
    }

    /// Returns `true` if the post-quantum component is hash-based (zero lattice assumptions).
    #[must_use]
    pub const fn is_hash_based(self) -> bool {
        matches!(self, Self::SlhDsaSha2_128s | Self::Ed25519SlhDsaSha2_128s)
    }

    /// Returns `true` if the post-quantum component is lattice-based.
    #[must_use]
    pub const fn is_lattice_based(self) -> bool {
        matches!(self, Self::MlDsa65 | Self::Ed25519MlDsa65 | Self::MlDsa87 | Self::Ed25519MlDsa87)
    }

    /// Return the NIST PQC security level, or `None` for classical-only schemes.
    #[must_use]
    pub const fn security_level(self) -> Option<PqcSecurityLevel> {
        match self {
            Self::Ed25519 => None,
            Self::SlhDsaSha2_128s | Self::Ed25519SlhDsaSha2_128s => Some(PqcSecurityLevel::Level1),
            Self::MlDsa65 | Self::Ed25519MlDsa65 => Some(PqcSecurityLevel::Level3),
            Self::MlDsa87 | Self::Ed25519MlDsa87 => Some(PqcSecurityLevel::Level5),
        }
    }

    /// Returns `true` if this algorithm is `ML-DSA-87` alone, the only signature NSA CNSA 2.0 approves.
    ///
    /// The `Ed25519` + `ML-DSA-87` hybrid does not qualify: `EdDSA` is in neither CNSA 2.0 nor
    /// CNSA 1.0, and NSA's December 2026 advisory lists it among the algorithms to replace.
    #[must_use]
    pub const fn is_cnsa2_compliant(self) -> bool {
        matches!(self, Self::MlDsa87)
    }

    /// Return the recommended signing algorithm for a security profile and PQC level.
    #[must_use]
    pub const fn for_profile(profile: SecurityProfile, level: PqcSecurityLevel) -> Self {
        match (profile, level) {
            (SecurityProfile::Legacy, _) => Self::Ed25519,
            (SecurityProfile::Hybrid, PqcSecurityLevel::Level1) => Self::Ed25519SlhDsaSha2_128s,
            (SecurityProfile::Hybrid, PqcSecurityLevel::Level3) => Self::Ed25519MlDsa65,
            (SecurityProfile::Hybrid, PqcSecurityLevel::Level5) => Self::Ed25519MlDsa87,
            (SecurityProfile::PqcStrict, PqcSecurityLevel::Level1) => Self::SlhDsaSha2_128s,
            (SecurityProfile::PqcStrict, PqcSecurityLevel::Level3) => Self::MlDsa65,
            (SecurityProfile::PqcStrict, PqcSecurityLevel::Level5) => Self::MlDsa87,
            (SecurityProfile::Cnsa2, _) => Self::MlDsa87,
        }
    }

    /// Returns `true` if this algorithm satisfies the given security profile.
    #[must_use]
    pub const fn matches_profile(self, profile: SecurityProfile) -> bool {
        match profile {
            SecurityProfile::Legacy => true,
            SecurityProfile::Hybrid => self.is_hybrid(),
            SecurityProfile::PqcStrict => self.is_strict_pqc(),
            SecurityProfile::Cnsa2 => self.is_cnsa2_compliant(),
        }
    }
}

impl fmt::Display for SignatureAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SignatureAlgorithm {
    type Err = CryptoError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ed25519" => Ok(Self::Ed25519),
            "mldsa65" | "ml-dsa-65" | "ml_dsa_65" => Ok(Self::MlDsa65),
            "ed25519+mldsa65" | "ed25519+ml-dsa-65" | "ed25519_ml_dsa_65" => {
                Ok(Self::Ed25519MlDsa65)
            }
            "mldsa87" | "ml-dsa-87" | "ml_dsa_87" => Ok(Self::MlDsa87),
            "ed25519+mldsa87" | "ed25519+ml-dsa-87" | "ed25519_ml_dsa_87" => {
                Ok(Self::Ed25519MlDsa87)
            }
            "slh-dsa-sha2-128s" | "slh_dsa_sha2_128s" | "slhdsasha2128s" => {
                Ok(Self::SlhDsaSha2_128s)
            }
            "ed25519+slh-dsa-sha2-128s" | "ed25519_slh_dsa_sha2_128s" => {
                Ok(Self::Ed25519SlhDsaSha2_128s)
            }
            other => Err(CryptoError::SignatureError(format!(
                "Unsupported signature algorithm: {other}"
            ))),
        }
    }
}

/// Algorithm identifier for crypto-agile KEM key wrapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KemAlgorithm {
    /// Classical X25519 ECDH only.
    #[serde(rename = "x25519")]
    X25519,
    /// PQC-strict ML-KEM-768 (NIST Category 3).
    #[serde(rename = "mlkem768")]
    MlKem768,
    /// Hybrid X25519 + ML-KEM-768 (NIST Category 3).
    #[serde(rename = "x25519+mlkem768")]
    X25519MlKem768,
    /// PQC-strict ML-KEM-1024 (NIST Category 5).
    #[serde(rename = "mlkem1024")]
    MlKem1024,
    /// Hybrid X25519 + ML-KEM-1024 (NIST Category 5).
    #[serde(rename = "x25519+mlkem1024")]
    X25519MlKem1024,
}

impl KemAlgorithm {
    /// Return the canonical KEM wire identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X25519 => "x25519",
            Self::MlKem768 => STRICT_KEM_SCHEME,
            Self::X25519MlKem768 => HYBRID_KEM_SCHEME,
            Self::MlKem1024 => STRICT_L5_KEM_SCHEME,
            Self::X25519MlKem1024 => HYBRID_L5_KEM_SCHEME,
        }
    }

    /// Return the canonical recipient `wrap_alg` identifier for this KEM.
    #[must_use]
    pub const fn wrap_scheme_str(self) -> &'static str {
        match self {
            Self::X25519 => "x25519-hkdf-sha256",
            Self::MlKem768 => STRICT_WRAP_SCHEME,
            Self::X25519MlKem768 => HYBRID_WRAP_SCHEME,
            Self::MlKem1024 => STRICT_L5_WRAP_SCHEME,
            Self::X25519MlKem1024 => HYBRID_L5_WRAP_SCHEME,
        }
    }

    /// Parse a KEM algorithm from a recipient `wrap_alg` wire string.
    #[must_use]
    pub fn from_wrap_scheme(wrap_alg: &str) -> Option<Self> {
        match wrap_alg.trim().to_ascii_lowercase().as_str() {
            "x25519-hkdf-sha256" => Some(Self::X25519),
            "mlkem768+hkdf-sha256" => Some(Self::MlKem768),
            "x25519+mlkem768+hkdf-sha256" => Some(Self::X25519MlKem768),
            "mlkem1024+hkdf-sha256" | "mlkem1024+hkdf-sha384" => Some(Self::MlKem1024),
            "x25519+mlkem1024+hkdf-sha256" | "x25519+mlkem1024+hkdf-sha384" => {
                Some(Self::X25519MlKem1024)
            }
            _ => None,
        }
    }

    /// Returns `true` if this KEM includes a post-quantum component.
    #[must_use]
    pub const fn is_post_quantum(self) -> bool {
        !matches!(self, Self::X25519)
    }

    /// Returns `true` if this KEM combines classical X25519 and post-quantum ML-KEM.
    #[must_use]
    pub const fn is_hybrid(self) -> bool {
        matches!(self, Self::X25519MlKem768 | Self::X25519MlKem1024)
    }

    /// Returns `true` if this KEM is post-quantum only.
    #[must_use]
    pub const fn is_strict_pqc(self) -> bool {
        matches!(self, Self::MlKem768 | Self::MlKem1024)
    }

    /// Return the NIST PQC security level, or `None` for classical-only X25519.
    #[must_use]
    pub const fn security_level(self) -> Option<PqcSecurityLevel> {
        match self {
            Self::X25519 => None,
            Self::MlKem768 | Self::X25519MlKem768 => Some(PqcSecurityLevel::Level3),
            Self::MlKem1024 | Self::X25519MlKem1024 => Some(PqcSecurityLevel::Level5),
        }
    }

    /// Returns `true` if this KEM is `ML-KEM-1024` alone, the only key establishment NSA CNSA 2.0
    /// approves. The `X25519` hybrid does not qualify: Curve25519 is in neither CNSA suite.
    #[must_use]
    pub const fn is_cnsa2_compliant(self) -> bool {
        matches!(self, Self::MlKem1024)
    }

    /// Return the CNSA 2.0 HKDF-SHA384 recipient `wrap_alg` identifier for Level 5 KEMs.
    #[must_use]
    pub const fn cnsa2_wrap_scheme_str(self) -> Option<&'static str> {
        match self {
            Self::MlKem1024 => Some(CNSA2_WRAP_SCHEME),
            Self::X25519MlKem1024 => Some(CNSA2_HYBRID_WRAP_SCHEME),
            Self::X25519 | Self::MlKem768 | Self::X25519MlKem768 => None,
        }
    }

    /// Return the recommended KEM for a security profile and PQC level.
    #[must_use]
    pub const fn for_profile(profile: SecurityProfile, level: PqcSecurityLevel) -> Self {
        match (profile, level) {
            (SecurityProfile::Legacy, _) => Self::X25519,
            (SecurityProfile::Hybrid, PqcSecurityLevel::Level1 | PqcSecurityLevel::Level3) => {
                Self::X25519MlKem768
            }
            (SecurityProfile::Hybrid, PqcSecurityLevel::Level5) => Self::X25519MlKem1024,
            (SecurityProfile::PqcStrict, PqcSecurityLevel::Level1 | PqcSecurityLevel::Level3) => {
                Self::MlKem768
            }
            (SecurityProfile::PqcStrict, PqcSecurityLevel::Level5)
            | (SecurityProfile::Cnsa2, _) => Self::MlKem1024,
        }
    }

    /// Returns `true` if this KEM satisfies the given security profile.
    #[must_use]
    pub const fn matches_profile(self, profile: SecurityProfile) -> bool {
        match profile {
            SecurityProfile::Legacy => true,
            SecurityProfile::Hybrid => self.is_hybrid(),
            SecurityProfile::PqcStrict => self.is_strict_pqc(),
            SecurityProfile::Cnsa2 => self.is_cnsa2_compliant(),
        }
    }

    const fn hkdf_salt(self) -> Option<&'static [u8]> {
        match self {
            Self::X25519 => None,
            Self::MlKem768 => Some(STRICT_L3_HKDF_SALT),
            Self::X25519MlKem768 => Some(HYBRID_L3_HKDF_SALT),
            Self::MlKem1024 => Some(STRICT_L5_HKDF_SALT),
            Self::X25519MlKem1024 => Some(HYBRID_L5_HKDF_SALT),
        }
    }

    const fn wrap_info_prefix(self) -> Option<&'static [u8]> {
        match self {
            Self::X25519 => None,
            Self::MlKem768 => Some(WRAP_STRICT_L3_INFO_PREFIX),
            Self::X25519MlKem768 => Some(WRAP_HYBRID_L3_INFO_PREFIX),
            Self::MlKem1024 => Some(WRAP_STRICT_L5_INFO_PREFIX),
            Self::X25519MlKem1024 => Some(WRAP_HYBRID_L5_INFO_PREFIX),
        }
    }
}

impl fmt::Display for KemAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for KemAlgorithm {
    type Err = CryptoError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "x25519" => Ok(Self::X25519),
            "mlkem768" | "ml-kem-768" | "ml_kem_768" => Ok(Self::MlKem768),
            "x25519+mlkem768" | "x25519+ml-kem-768" | "x25519_ml_kem_768" => {
                Ok(Self::X25519MlKem768)
            }
            "mlkem1024" | "ml-kem-1024" | "ml_kem_1024" => Ok(Self::MlKem1024),
            "x25519+mlkem1024" | "x25519+ml-kem-1024" | "x25519_ml_kem_1024" => {
                Ok(Self::X25519MlKem1024)
            }
            other => Err(CryptoError::KeyWrapError(format!("Unsupported KEM algorithm: {other}"))),
        }
    }
}

mod opt_hex_32 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S>(value: &Option<[u8; 32]>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(bytes) => serializer.serialize_some(&hex::encode(bytes)),
            None => serializer.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Option<[u8; 32]>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<String>::deserialize(deserializer)?;
        match opt {
            None => Ok(None),
            Some(encoded) => {
                let bytes = hex::decode(encoded).map_err(serde::de::Error::custom)?;
                let array: [u8; 32] = bytes
                    .try_into()
                    .map_err(|_| serde::de::Error::custom("expected 32 hex-encoded bytes"))?;
                Ok(Some(array))
            }
        }
    }
}

mod opt_hex_64 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S>(value: &Option<[u8; 64]>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(bytes) => serializer.serialize_some(&hex::encode(bytes)),
            None => serializer.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Option<[u8; 64]>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<String>::deserialize(deserializer)?;
        match opt {
            None => Ok(None),
            Some(encoded) => {
                let bytes = hex::decode(encoded).map_err(serde::de::Error::custom)?;
                let array: [u8; 64] = bytes
                    .try_into()
                    .map_err(|_| serde::de::Error::custom("expected 64 hex-encoded bytes"))?;
                Ok(Some(array))
            }
        }
    }
}

// ===========================================================================
// Crypto-agile signing types
// ===========================================================================

/// Algorithm-tagged verifying key supporting classical, hybrid, and strict PQC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileSigningPublicKey {
    /// Concrete signature algorithm identifier.
    pub algorithm: SignatureAlgorithm,
    /// Optional classical Ed25519 verifying key (present for classical and hybrid modes).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_32")]
    pub ed25519_public_key: Option<[u8; 32]>,
    /// Post-quantum verifying key bytes (empty for classical-only Ed25519).
    #[serde(default, with = "hex")]
    pub pq_public_key: Vec<u8>,
}

/// Algorithm-tagged signing private key with zeroization and redacted debug output.
#[derive(Clone, Serialize, Deserialize)]
pub struct AgileSigningPrivateKey {
    /// Concrete signature algorithm identifier.
    pub algorithm: SignatureAlgorithm,
    /// Optional classical Ed25519 signing seed.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_32")]
    pub ed25519_private_key: Option<[u8; 32]>,
    /// Post-quantum signing seed bytes (32 bytes for ML-DSA-65 / ML-DSA-87).
    #[serde(default, with = "hex")]
    pub pq_seed: Vec<u8>,
}

impl fmt::Debug for AgileSigningPrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AgileSigningPrivateKey")
            .field("algorithm", &self.algorithm)
            .field("ed25519_private_key", &self.ed25519_private_key.as_ref().map(|_| "<redacted>"))
            .field("pq_seed", &"<redacted>")
            .finish()
    }
}

impl PartialEq for AgileSigningPrivateKey {
    fn eq(&self, other: &Self) -> bool {
        if self.algorithm != other.algorithm {
            return false;
        }
        let ed_eq = match (&self.ed25519_private_key, &other.ed25519_private_key) {
            (Some(a), Some(b)) => a[..].ct_eq(&b[..]),
            (None, None) => subtle::Choice::from(1u8),
            _ => subtle::Choice::from(0u8),
        };
        let pq_eq = self.pq_seed[..].ct_eq(&other.pq_seed[..]);
        (ed_eq & pq_eq).into()
    }
}

impl Eq for AgileSigningPrivateKey {}

impl Drop for AgileSigningPrivateKey {
    fn drop(&mut self) {
        if let Some(ref mut ed) = self.ed25519_private_key {
            ed.zeroize();
        }
        self.pq_seed.zeroize();
    }
}

/// Algorithm-tagged signing keypair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileSigningKeypair {
    /// Public verifying key bundle.
    pub public: AgileSigningPublicKey,
    /// Private signing key bundle.
    pub private: AgileSigningPrivateKey,
}

/// Algorithm-tagged event or receipt signature bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileSignatureBundle {
    /// Concrete signature algorithm identifier.
    pub algorithm: SignatureAlgorithm,
    /// Optional classical Ed25519 signature (64 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_64")]
    pub ed25519_signature: Option<[u8; 64]>,
    /// Post-quantum signature bytes (empty for classical-only Ed25519).
    #[serde(default, with = "hex")]
    pub pq_signature: Vec<u8>,
}

impl From<HybridSigningPublicKey> for AgileSigningPublicKey {
    fn from(value: HybridSigningPublicKey) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519MlDsa65,
            ed25519_public_key: Some(value.ed25519_public_key),
            pq_public_key: value.ml_dsa_65_public_key,
        }
    }
}

impl From<HybridSigningPrivateKey> for AgileSigningPrivateKey {
    fn from(value: HybridSigningPrivateKey) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519MlDsa65,
            ed25519_private_key: Some(value.ed25519_private_key),
            pq_seed: value.ml_dsa_65_seed.to_vec(),
        }
    }
}

impl From<HybridSigningKeypair> for AgileSigningKeypair {
    fn from(value: HybridSigningKeypair) -> Self {
        Self { public: value.public.into(), private: value.private.into() }
    }
}

impl From<HybridSignatureBundle> for AgileSignatureBundle {
    fn from(value: HybridSignatureBundle) -> Self {
        Self {
            algorithm: SignatureAlgorithm::Ed25519MlDsa65,
            ed25519_signature: Some(value.ed25519_signature),
            pq_signature: value.ml_dsa_65_signature,
        }
    }
}

impl From<StrictSigningPublicKey> for AgileSigningPublicKey {
    fn from(value: StrictSigningPublicKey) -> Self {
        Self {
            algorithm: SignatureAlgorithm::MlDsa65,
            ed25519_public_key: None,
            pq_public_key: value.ml_dsa_65_public_key,
        }
    }
}

impl From<StrictSigningPrivateKey> for AgileSigningPrivateKey {
    fn from(value: StrictSigningPrivateKey) -> Self {
        Self {
            algorithm: SignatureAlgorithm::MlDsa65,
            ed25519_private_key: None,
            pq_seed: value.ml_dsa_65_seed.to_vec(),
        }
    }
}

impl From<StrictSigningKeypair> for AgileSigningKeypair {
    fn from(value: StrictSigningKeypair) -> Self {
        Self { public: value.public.into(), private: value.private.into() }
    }
}

// ===========================================================================
// Crypto-agile signing operations
// ===========================================================================

fn seed_32(bytes: &[u8], label: &str) -> Result<[u8; 32], CryptoError> {
    bytes.try_into().map_err(|_| {
        CryptoError::SignatureError(format!("{label} seed must be 32 bytes, got {}", bytes.len()))
    })
}

fn seed_64(bytes: &[u8], label: &str) -> Result<[u8; 64], CryptoError> {
    bytes.try_into().map_err(|_| {
        CryptoError::KeyWrapError(format!("{label} seed must be 64 bytes, got {}", bytes.len()))
    })
}

fn slh_dsa_signing_key_from_slice(bytes: &[u8]) -> Result<SlhDsaSha2_128sSigningKey, CryptoError> {
    if bytes.len() == SLH_DSA_SHA2_128S_SIGNING_KEY_LEN {
        return SlhDsaSha2_128sSigningKey::from_bytes(bytes);
    }
    if bytes.len() == SLH_DSA_SHA2_128S_SEED_LEN {
        let mut seed = Zeroizing::new([0u8; SLH_DSA_SHA2_128S_SEED_LEN]);
        seed.copy_from_slice(bytes);
        return Ok(SlhDsaSha2_128sSigningKey::from_seed(&seed));
    }
    Err(CryptoError::SignatureError(format!(
        "SLH-DSA-SHA2-128s signing key must be {SLH_DSA_SHA2_128S_SIGNING_KEY_LEN} bytes (or {SLH_DSA_SHA2_128S_SEED_LEN}-byte seed), got {}",
        bytes.len()
    )))
}

/// Generate a signing keypair for the specified [`SignatureAlgorithm`].
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if key generation fails.
pub fn generate_agile_signing_keypair(
    algorithm: SignatureAlgorithm,
) -> Result<AgileSigningKeypair, CryptoError> {
    let mut rng = rand::rng();

    match algorithm {
        SignatureAlgorithm::Ed25519 => {
            let (ed_priv, ed_pub) = generate_keypair();
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: Some(ed_pub),
                    pq_public_key: Vec::new(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: Some(*ed_priv),
                    pq_seed: Vec::new(),
                },
            })
        }
        SignatureAlgorithm::MlDsa65 => {
            let mut seed = Zeroizing::new([0u8; 32]);
            rng.fill_bytes(seed.as_mut());
            let sk = MlDsa65SigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: None,
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: None,
                    pq_seed: seed.to_vec(),
                },
            })
        }
        SignatureAlgorithm::Ed25519MlDsa65 => {
            let (ed_priv, ed_pub) = generate_keypair();
            let mut seed = Zeroizing::new([0u8; 32]);
            rng.fill_bytes(seed.as_mut());
            let sk = MlDsa65SigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: Some(ed_pub),
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: Some(*ed_priv),
                    pq_seed: seed.to_vec(),
                },
            })
        }
        SignatureAlgorithm::MlDsa87 => {
            let mut seed = Zeroizing::new([0u8; 32]);
            rng.fill_bytes(seed.as_mut());
            let sk = MlDsa87SigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: None,
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: None,
                    pq_seed: seed.to_vec(),
                },
            })
        }
        SignatureAlgorithm::Ed25519MlDsa87 => {
            let (ed_priv, ed_pub) = generate_keypair();
            let mut seed = Zeroizing::new([0u8; 32]);
            rng.fill_bytes(seed.as_mut());
            let sk = MlDsa87SigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: Some(ed_pub),
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: Some(*ed_priv),
                    pq_seed: seed.to_vec(),
                },
            })
        }
        SignatureAlgorithm::SlhDsaSha2_128s => {
            let mut seed = Zeroizing::new([0u8; SLH_DSA_SHA2_128S_SEED_LEN]);
            rng.fill_bytes(seed.as_mut());
            let sk = SlhDsaSha2_128sSigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: None,
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: None,
                    pq_seed: sk.to_bytes(),
                },
            })
        }
        SignatureAlgorithm::Ed25519SlhDsaSha2_128s => {
            let (ed_priv, ed_pub) = generate_keypair();
            let mut seed = Zeroizing::new([0u8; SLH_DSA_SHA2_128S_SEED_LEN]);
            rng.fill_bytes(seed.as_mut());
            let sk = SlhDsaSha2_128sSigningKey::from_seed(&seed);
            Ok(AgileSigningKeypair {
                public: AgileSigningPublicKey {
                    algorithm,
                    ed25519_public_key: Some(ed_pub),
                    pq_public_key: sk.verifying_key_bytes(),
                },
                private: AgileSigningPrivateKey {
                    algorithm,
                    ed25519_private_key: Some(*ed_priv),
                    pq_seed: sk.to_bytes(),
                },
            })
        }
    }
}

/// Sign an arbitrary message slice using an algorithm-tagged private key.
///
/// Unlike [`agile_sign_event_hash`], this does not restrict messages to 32 bytes,
/// allowing CNSA 2.0 Level 5 callers to sign full 48-byte `SHA-384` digests or
/// domain-separated preimages directly without truncation.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if required key components are missing
/// or if signing fails.
pub fn agile_sign_message(
    message: &[u8],
    private_key: &AgileSigningPrivateKey,
) -> Result<AgileSignatureBundle, CryptoError> {
    match private_key.algorithm {
        SignatureAlgorithm::Ed25519 => {
            let ed_priv = private_key.ed25519_private_key.as_ref().ok_or_else(|| {
                CryptoError::SignatureError("Missing Ed25519 private key".to_string())
            })?;
            let ed_sig = sign_message(message, ed_priv)?;
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::Ed25519,
                ed25519_signature: Some(ed_sig),
                pq_signature: Vec::new(),
            })
        }
        SignatureAlgorithm::MlDsa65 => {
            let seed = Zeroizing::new(seed_32(&private_key.pq_seed, "ML-DSA-65")?);
            let sk = MlDsa65SigningKey::from_seed(&seed);
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::MlDsa65,
                ed25519_signature: None,
                pq_signature: sk.sign(message)?,
            })
        }
        SignatureAlgorithm::Ed25519MlDsa65 => {
            let ed_priv = private_key.ed25519_private_key.as_ref().ok_or_else(|| {
                CryptoError::SignatureError("Missing Ed25519 private key".to_string())
            })?;
            let seed = Zeroizing::new(seed_32(&private_key.pq_seed, "ML-DSA-65")?);
            let ed_sig = sign_message(message, ed_priv)?;
            let sk = MlDsa65SigningKey::from_seed(&seed);
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::Ed25519MlDsa65,
                ed25519_signature: Some(ed_sig),
                pq_signature: sk.sign(message)?,
            })
        }
        SignatureAlgorithm::MlDsa87 => {
            let seed = Zeroizing::new(seed_32(&private_key.pq_seed, "ML-DSA-87")?);
            let sk = MlDsa87SigningKey::from_seed(&seed);
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::MlDsa87,
                ed25519_signature: None,
                pq_signature: sk.sign(message)?,
            })
        }
        SignatureAlgorithm::Ed25519MlDsa87 => {
            let ed_priv = private_key.ed25519_private_key.as_ref().ok_or_else(|| {
                CryptoError::SignatureError("Missing Ed25519 private key".to_string())
            })?;
            let seed = Zeroizing::new(seed_32(&private_key.pq_seed, "ML-DSA-87")?);
            let ed_sig = sign_message(message, ed_priv)?;
            let sk = MlDsa87SigningKey::from_seed(&seed);
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::Ed25519MlDsa87,
                ed25519_signature: Some(ed_sig),
                pq_signature: sk.sign(message)?,
            })
        }
        SignatureAlgorithm::SlhDsaSha2_128s => {
            let sk = slh_dsa_signing_key_from_slice(&private_key.pq_seed)?;
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::SlhDsaSha2_128s,
                ed25519_signature: None,
                pq_signature: sk.sign(message)?,
            })
        }
        SignatureAlgorithm::Ed25519SlhDsaSha2_128s => {
            let ed_priv = private_key.ed25519_private_key.as_ref().ok_or_else(|| {
                CryptoError::SignatureError("Missing Ed25519 private key".to_string())
            })?;
            let ed_sig = sign_message(message, ed_priv)?;
            let sk = slh_dsa_signing_key_from_slice(&private_key.pq_seed)?;
            Ok(AgileSignatureBundle {
                algorithm: SignatureAlgorithm::Ed25519SlhDsaSha2_128s,
                ed25519_signature: Some(ed_sig),
                pq_signature: sk.sign(message)?,
            })
        }
    }
}

/// Sign a full 48-byte CNSA 2.0 `SHA-384` digest without truncation.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if required key components are missing
/// or if signing fails.
pub fn agile_sign_sha384_digest(
    digest: &[u8; 48],
    private_key: &AgileSigningPrivateKey,
) -> Result<AgileSignatureBundle, CryptoError> {
    agile_sign_message(digest, private_key)
}

/// Sign a 32-byte event-signing hash using an algorithm-tagged private key.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if required key components are missing
/// or if signing fails.
pub fn agile_sign_event_hash(
    event_signing_hash: &[u8; 32],
    private_key: &AgileSigningPrivateKey,
) -> Result<AgileSignatureBundle, CryptoError> {
    agile_sign_message(event_signing_hash, private_key)
}

/// Verify an algorithm-tagged signature bundle over an arbitrary message slice.
///
/// Rejects algorithm mismatches, missing required components, and extraneous
/// classical material on strict-PQC signatures.
#[must_use]
pub fn agile_verify_message_signature(
    message: &[u8],
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    if signature.algorithm != public_key.algorithm {
        return false;
    }

    match signature.algorithm {
        SignatureAlgorithm::Ed25519 => {
            if !signature.pq_signature.is_empty() || !public_key.pq_public_key.is_empty() {
                return false;
            }
            let (Some(sig), Some(pk)) =
                (&signature.ed25519_signature, &public_key.ed25519_public_key)
            else {
                return false;
            };
            verify_message_signature(message, sig, pk)
        }
        SignatureAlgorithm::MlDsa65 => {
            if signature.ed25519_signature.is_some() || public_key.ed25519_public_key.is_some() {
                return false;
            }
            let Ok(vk) = MlDsa65VerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
        SignatureAlgorithm::Ed25519MlDsa65 => {
            let (Some(ed_sig), Some(ed_pk)) =
                (&signature.ed25519_signature, &public_key.ed25519_public_key)
            else {
                return false;
            };
            if !verify_message_signature(message, ed_sig, ed_pk) {
                return false;
            }
            let Ok(vk) = MlDsa65VerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
        SignatureAlgorithm::MlDsa87 => {
            if signature.ed25519_signature.is_some() || public_key.ed25519_public_key.is_some() {
                return false;
            }
            let Ok(vk) = MlDsa87VerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
        SignatureAlgorithm::Ed25519MlDsa87 => {
            let (Some(ed_sig), Some(ed_pk)) =
                (&signature.ed25519_signature, &public_key.ed25519_public_key)
            else {
                return false;
            };
            if !verify_message_signature(message, ed_sig, ed_pk) {
                return false;
            }
            let Ok(vk) = MlDsa87VerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
        SignatureAlgorithm::SlhDsaSha2_128s => {
            if signature.ed25519_signature.is_some() || public_key.ed25519_public_key.is_some() {
                return false;
            }
            let Ok(vk) = SlhDsaSha2_128sVerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
        SignatureAlgorithm::Ed25519SlhDsaSha2_128s => {
            let (Some(ed_sig), Some(ed_pk)) =
                (&signature.ed25519_signature, &public_key.ed25519_public_key)
            else {
                return false;
            };
            if !verify_message_signature(message, ed_sig, ed_pk) {
                return false;
            }
            let Ok(vk) = SlhDsaSha2_128sVerifyingKey::from_bytes(&public_key.pq_public_key) else {
                return false;
            };
            vk.verify(message, &signature.pq_signature).is_ok()
        }
    }
}

/// Verify an algorithm-tagged signature bundle over a full 48-byte CNSA 2.0 `SHA-384` digest.
#[must_use]
pub fn agile_verify_sha384_digest(
    digest: &[u8; 48],
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    agile_verify_message_signature(digest, signature, public_key)
}

/// Verify an algorithm-tagged signature bundle against an algorithm-tagged public key.
///
/// Rejects algorithm mismatches, missing required components, and extraneous
/// classical material on strict-PQC signatures.
#[must_use]
pub fn agile_verify_event_signature(
    event_signing_hash: &[u8; 32],
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    agile_verify_message_signature(event_signing_hash, signature, public_key)
}

fn agile_pop_challenge(public_key: &AgileSigningPublicKey) -> Result<[u8; 32], CryptoError> {
    let mut hasher = Sha256::new();
    match public_key.algorithm {
        // Keep exact wire compatibility with VES_POP_V1 for existing Level 3 schemes.
        SignatureAlgorithm::Ed25519MlDsa65 => {
            let ed_pk = public_key.ed25519_public_key.as_ref().ok_or_else(|| {
                CryptoError::SignatureError("Missing Ed25519 public key for PoP".to_string())
            })?;
            hasher.update(POP_V1_DOMAIN);
            hasher.update(ed_pk);
            hasher.update(&public_key.pq_public_key);
        }
        SignatureAlgorithm::MlDsa65 => {
            hasher.update(POP_V1_DOMAIN);
            hasher.update(&public_key.pq_public_key);
        }
        // Domain-separate Level 5, hash-based SLH-DSA, and agile schemes explicitly by algorithm name.
        SignatureAlgorithm::Ed25519
        | SignatureAlgorithm::MlDsa87
        | SignatureAlgorithm::Ed25519MlDsa87
        | SignatureAlgorithm::SlhDsaSha2_128s
        | SignatureAlgorithm::Ed25519SlhDsaSha2_128s => {
            hasher.update(POP_V2_DOMAIN);
            hasher.update(public_key.algorithm.as_str().as_bytes());
            hasher.update([0u8]);
            if let Some(ed_pk) = public_key.ed25519_public_key.as_ref() {
                hasher.update(ed_pk);
            }
            hasher.update(&public_key.pq_public_key);
        }
    }
    Ok(hasher.finalize().into())
}

/// Generate a proof-of-possession signature bundle for an agile signing keypair.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if key material is inconsistent or signing fails.
pub fn agile_generate_signing_pop(
    keypair: &AgileSigningKeypair,
) -> Result<AgileSignatureBundle, CryptoError> {
    if keypair.public.algorithm != keypair.private.algorithm {
        return Err(CryptoError::SignatureError(
            "Public and private key algorithms must match for PoP".to_string(),
        ));
    }
    let challenge = agile_pop_challenge(&keypair.public)?;
    agile_sign_event_hash(&challenge, &keypair.private)
}

/// Verify a proof-of-possession signature bundle for an agile signing public key.
#[must_use]
pub fn agile_verify_signing_pop(
    pop: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    let Ok(challenge) = agile_pop_challenge(public_key) else {
        return false;
    };
    agile_verify_event_signature(&challenge, pop, public_key)
}

/// Sign a receipt hash using an algorithm-tagged signing key per VES-RECEIPT-2.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if signing fails.
pub fn agile_sign_receipt_hash(
    receipt_hash: &[u8; 32],
    private_key: &AgileSigningPrivateKey,
) -> Result<AgileSignatureBundle, CryptoError> {
    agile_sign_event_hash(receipt_hash, private_key)
}

/// Verify a receipt signature bundle using an algorithm-tagged public key.
#[must_use]
pub fn agile_verify_receipt_signature(
    receipt_hash: &[u8; 32],
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    agile_verify_event_signature(receipt_hash, signature, public_key)
}

// ===========================================================================
// Batch Merkle root signing (PQ hard finality — supports hash-based SLH-DSA)
// ===========================================================================

/// Parameters bound into a sequencer batch commitment root signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchRootSigningParams<'a> {
    /// Tenant UUID string.
    pub tenant_id: &'a str,
    /// Store UUID string.
    pub store_id: &'a str,
    /// Unique batch identifier.
    pub batch_id: &'a str,
    /// 32-byte Merkle root over the batch's sequenced events.
    pub merkle_root: &'a [u8; 32],
    /// Optional 32-byte previous batch Merkle root for chain linking.
    pub previous_root: Option<&'a [u8; 32]>,
    /// Inclusive first sequence number covered by the batch.
    pub start_sequence: u64,
    /// Inclusive last sequence number covered by the batch.
    pub end_sequence: u64,
    /// Number of events in the batch.
    pub event_count: u32,
}

/// Compute the domain-separated SHA-256 hash (`VES_BATCH_ROOT_V1`) over a
/// sequencer batch commitment for post-quantum root signing.
#[must_use]
pub fn compute_batch_root_signing_hash(params: &BatchRootSigningParams<'_>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(BATCH_ROOT_DOMAIN);
    hasher.update(crate::encoding::encode_string(params.tenant_id));
    hasher.update(crate::encoding::encode_string(params.store_id));
    hasher.update(crate::encoding::encode_string(params.batch_id));
    hasher.update(params.merkle_root);
    match params.previous_root {
        Some(prev) => {
            hasher.update([1u8]);
            hasher.update(prev);
        }
        None => hasher.update([0u8]),
    }
    hasher.update(params.start_sequence.to_be_bytes());
    hasher.update(params.end_sequence.to_be_bytes());
    hasher.update(params.event_count.to_be_bytes());
    hasher.finalize().into()
}

/// Sign a sequencer batch commitment root using an algorithm-tagged signing key.
///
/// Recommended with [`SignatureAlgorithm::Ed25519SlhDsaSha2_128s`] or
/// [`SignatureAlgorithm::SlhDsaSha2_128s`] for hash-based post-quantum
/// foundation diversity on long-lived batch roots.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if signing fails.
pub fn sign_batch_commitment_root(
    params: &BatchRootSigningParams<'_>,
    private_key: &AgileSigningPrivateKey,
) -> Result<AgileSignatureBundle, CryptoError> {
    let hash = compute_batch_root_signing_hash(params);
    agile_sign_event_hash(&hash, private_key)
}

/// Verify a sequencer batch commitment root signature.
#[must_use]
pub fn verify_batch_commitment_root(
    params: &BatchRootSigningParams<'_>,
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    let hash = compute_batch_root_signing_hash(params);
    agile_verify_event_signature(&hash, signature, public_key)
}

/// Verify a sequencer batch commitment root signature and require that its
/// post-quantum component is hash-based (FIPS 205 `SLH-DSA`, zero lattice assumptions).
#[must_use]
pub fn verify_batch_commitment_root_hash_based(
    params: &BatchRootSigningParams<'_>,
    signature: &AgileSignatureBundle,
    public_key: &AgileSigningPublicKey,
) -> bool {
    if !signature.algorithm.is_hash_based() || !public_key.algorithm.is_hash_based() {
        return false;
    }
    verify_batch_commitment_root(params, signature, public_key)
}

// ===========================================================================
// Crypto-agile KEM & payload encryption types
// ===========================================================================

/// Algorithm-tagged recipient public key for payload key wrapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileRecipientPublicKey {
    /// Recipient key identifier.
    pub kid: u32,
    /// Concrete KEM algorithm identifier.
    pub algorithm: KemAlgorithm,
    /// Optional classical X25519 public key (present in hybrid modes).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_32")]
    pub x25519_public_key: Option<[u8; 32]>,
    /// Post-quantum encapsulation key bytes (`ML-KEM-768` or `ML-KEM-1024`).
    #[serde(default, with = "hex")]
    pub pq_public_key: Vec<u8>,
}

/// Algorithm-tagged recipient private key with zeroization and redacted debug output.
#[derive(Clone, Serialize, Deserialize)]
pub struct AgileRecipientPrivateKey {
    /// Concrete KEM algorithm identifier.
    pub algorithm: KemAlgorithm,
    /// Optional classical X25519 private key.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_32")]
    pub x25519_private_key: Option<[u8; 32]>,
    /// Post-quantum decapsulation key seed (64 bytes for ML-KEM-768 / ML-KEM-1024).
    #[serde(default, with = "hex")]
    pub pq_seed: Vec<u8>,
}

impl fmt::Debug for AgileRecipientPrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AgileRecipientPrivateKey")
            .field("algorithm", &self.algorithm)
            .field("x25519_private_key", &self.x25519_private_key.as_ref().map(|_| "<redacted>"))
            .field("pq_seed", &"<redacted>")
            .finish()
    }
}

impl PartialEq for AgileRecipientPrivateKey {
    fn eq(&self, other: &Self) -> bool {
        if self.algorithm != other.algorithm {
            return false;
        }
        let x_eq = match (&self.x25519_private_key, &other.x25519_private_key) {
            (Some(a), Some(b)) => a[..].ct_eq(&b[..]),
            (None, None) => subtle::Choice::from(1u8),
            _ => subtle::Choice::from(0u8),
        };
        let pq_eq = self.pq_seed[..].ct_eq(&other.pq_seed[..]);
        (x_eq & pq_eq).into()
    }
}

impl Eq for AgileRecipientPrivateKey {}

impl Drop for AgileRecipientPrivateKey {
    fn drop(&mut self) {
        if let Some(ref mut x) = self.x25519_private_key {
            x.zeroize();
        }
        self.pq_seed.zeroize();
    }
}

/// Full algorithm-tagged recipient keypair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileRecipientKeypair {
    /// Public encapsulation key material.
    pub public: AgileRecipientPublicKey,
    /// Private decapsulation key material.
    pub private: AgileRecipientPrivateKey,
}

/// Algorithm-tagged wrapped DEK for a single recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgileWrappedDek {
    /// Recipient key identifier.
    pub recipient_kid: u32,
    /// Concrete KEM algorithm used for wrapping.
    pub algorithm: KemAlgorithm,
    /// Canonical `wrap_alg` wire string.
    pub wrap_alg: Cow<'static, str>,
    /// Ephemeral X25519 public key (present in hybrid modes).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_32")]
    pub x25519_enc: Option<[u8; 32]>,
    /// Post-quantum KEM ciphertext (`ML-KEM-768` or `ML-KEM-1024`).
    #[serde(default, with = "hex")]
    pub pq_kem_ct: Vec<u8>,
    /// AES-256-GCM nonce for DEK wrapping.
    #[serde(with = "hex")]
    pub wrap_nonce: [u8; NONCE_SIZE],
    /// Wrapped DEK ciphertext + authentication tag.
    #[serde(with = "hex")]
    pub wrapped_key: Vec<u8>,
}

/// Result of crypto-agile payload encryption.
#[derive(Debug, Clone)]
pub struct AgileEncryptionResult {
    /// KEM algorithm used to wrap recipient DEKs.
    pub algorithm: KemAlgorithm,
    /// JSON encrypted payload envelope.
    pub payload_encrypted: serde_json::Value,
    /// 16-byte plaintext salt.
    pub salt: [u8; SALT_SIZE],
    /// 32-byte domain-separated plaintext hash.
    pub payload_plain_hash: [u8; 32],
    /// 32-byte domain-separated ciphertext hash.
    pub payload_cipher_hash: [u8; 32],
}

impl From<HybridRecipientPublicKey> for AgileRecipientPublicKey {
    fn from(value: HybridRecipientPublicKey) -> Self {
        Self {
            kid: value.kid,
            algorithm: KemAlgorithm::X25519MlKem768,
            x25519_public_key: Some(value.x25519_public_key),
            pq_public_key: value.ml_kem_768_public_key,
        }
    }
}

impl From<HybridRecipientPrivateKey> for AgileRecipientPrivateKey {
    fn from(value: HybridRecipientPrivateKey) -> Self {
        Self {
            algorithm: KemAlgorithm::X25519MlKem768,
            x25519_private_key: Some(value.x25519_private_key),
            pq_seed: value.ml_kem_768_seed.to_vec(),
        }
    }
}

impl From<HybridRecipientKeypair> for AgileRecipientKeypair {
    fn from(value: HybridRecipientKeypair) -> Self {
        Self { public: value.public.into(), private: value.private.into() }
    }
}

impl From<StrictRecipientPublicKey> for AgileRecipientPublicKey {
    fn from(value: StrictRecipientPublicKey) -> Self {
        Self {
            kid: value.kid,
            algorithm: KemAlgorithm::MlKem768,
            x25519_public_key: None,
            pq_public_key: value.ml_kem_768_public_key,
        }
    }
}

impl From<StrictRecipientPrivateKey> for AgileRecipientPrivateKey {
    fn from(value: StrictRecipientPrivateKey) -> Self {
        Self {
            algorithm: KemAlgorithm::MlKem768,
            x25519_private_key: None,
            pq_seed: value.ml_kem_768_seed.to_vec(),
        }
    }
}

impl From<StrictRecipientKeypair> for AgileRecipientKeypair {
    fn from(value: StrictRecipientKeypair) -> Self {
        Self { public: value.public.into(), private: value.private.into() }
    }
}

// ===========================================================================
// Crypto-agile KEM & payload encryption operations
// ===========================================================================

fn hkdf_derive_wrap_key(
    shared_secret: &[u8],
    algorithm: KemAlgorithm,
    info: &[u8],
) -> Result<Zeroizing<[u8; KEY_SIZE]>, CryptoError> {
    let salt = algorithm.hkdf_salt().ok_or_else(|| {
        CryptoError::KeyWrapError(format!("KEM {algorithm} is not supported for PQC wrapping"))
    })?;
    let prefix = algorithm.wrap_info_prefix().ok_or_else(|| {
        CryptoError::KeyWrapError(format!("KEM {algorithm} is not supported for PQC wrapping"))
    })?;

    let mut derived_info = Vec::with_capacity(prefix.len() + info.len());
    derived_info.extend_from_slice(prefix);
    derived_info.extend_from_slice(info);

    let hk = Hkdf::<Sha256>::new(Some(salt), shared_secret);
    let mut wrapping_key = Zeroizing::new([0u8; KEY_SIZE]);
    hk.expand(&derived_info, wrapping_key.as_mut()).map_err(|error| {
        CryptoError::KeyWrapError(format!("HKDF expand failed for wrap key: {error}"))
    })?;
    Ok(wrapping_key)
}

/// Compute a CNSA 2.0-compliant SHA-384 digest (48 bytes).
#[must_use]
pub fn compute_sha384_digest(bytes: &[u8]) -> [u8; 48] {
    Sha384::digest(bytes).into()
}

/// Compute a domain-separated CNSA 2.0 SHA-384 event signing hash (`VES_EVENTSIG_SHA384_V1`).
#[must_use]
pub fn compute_event_signing_hash_sha384(canonical_event_bytes: &[u8]) -> [u8; 48] {
    let mut hasher = Sha384::new();
    hasher.update(crate::domain::EVENTSIG_SHA384);
    hasher.update(canonical_event_bytes);
    hasher.finalize().into()
}

/// Compute a domain-separated CNSA 2.0 SHA-384 receipt hash (`VES_RECEIPT_SHA384_V1`).
#[must_use]
pub fn compute_receipt_hash_sha384(canonical_receipt_bytes: &[u8]) -> [u8; 48] {
    let mut hasher = Sha384::new();
    hasher.update(crate::domain::RECEIPT_SHA384);
    hasher.update(canonical_receipt_bytes);
    hasher.finalize().into()
}

fn hkdf_sha384_derive_wrap_key(
    shared_secret: &[u8],
    algorithm: KemAlgorithm,
    info: &[u8],
) -> Result<Zeroizing<[u8; KEY_SIZE]>, CryptoError> {
    let (salt, prefix) = match algorithm {
        KemAlgorithm::MlKem1024 => (CNSA2_STRICT_HKDF_SALT, WRAP_CNSA2_STRICT_INFO_PREFIX),
        KemAlgorithm::X25519MlKem1024 => (CNSA2_HYBRID_HKDF_SALT, WRAP_CNSA2_HYBRID_INFO_PREFIX),
        _ => {
            return Err(CryptoError::KeyWrapError(format!(
                "KEM {algorithm} is not CNSA 2.0 compliant (requires ML-KEM-1024)"
            )));
        }
    };

    let mut derived_info = Vec::with_capacity(prefix.len() + info.len());
    derived_info.extend_from_slice(prefix);
    derived_info.extend_from_slice(info);

    let hk = Hkdf::<Sha384>::new(Some(salt), shared_secret);
    let mut wrapping_key = Zeroizing::new([0u8; KEY_SIZE]);
    hk.expand(&derived_info, wrapping_key.as_mut()).map_err(|error| {
        CryptoError::KeyWrapError(format!("HKDF-SHA384 expand failed for wrap key: {error}"))
    })?;
    Ok(wrapping_key)
}

/// Generate a post-quantum or hybrid recipient keypair for the requested [`KemAlgorithm`].
///
/// # Errors
///
/// Returns [`CryptoError::KeyWrapError`] if `KemAlgorithm::X25519` (classical-only)
/// is passed; use [`crate::encrypt`] for legacy X25519 HPKE keys.
pub fn generate_agile_recipient_keypair(
    kid: u32,
    algorithm: KemAlgorithm,
) -> Result<AgileRecipientKeypair, CryptoError> {
    if !algorithm.is_post_quantum() {
        return Err(CryptoError::KeyWrapError(
            "generate_agile_recipient_keypair requires a post-quantum or hybrid KEM algorithm"
                .to_string(),
        ));
    }

    let mut rng = rand::rng();
    let (x25519_private_key, x25519_public_key) = if algorithm.is_hybrid() {
        let priv_bytes = StaticSecret::random_from_rng(&mut rng).to_bytes();
        let secret = StaticSecret::from(priv_bytes);
        let pub_bytes = *X25519PublicKey::from(&secret).as_bytes();
        (Some(priv_bytes), Some(pub_bytes))
    } else {
        (None, None)
    };

    let mut pq_seed = Zeroizing::new([0u8; 64]);
    rng.fill_bytes(pq_seed.as_mut());

    let pq_public_key = match algorithm {
        KemAlgorithm::MlKem768 | KemAlgorithm::X25519MlKem768 => {
            MlKem768DecapsulationKey::from_seed(&pq_seed).encapsulation_key_bytes()
        }
        KemAlgorithm::MlKem1024 | KemAlgorithm::X25519MlKem1024 => {
            MlKem1024DecapsulationKey::from_seed(&pq_seed).encapsulation_key_bytes()
        }
        KemAlgorithm::X25519 => unreachable!("checked is_post_quantum above"),
    };

    Ok(AgileRecipientKeypair {
        public: AgileRecipientPublicKey { kid, algorithm, x25519_public_key, pq_public_key },
        private: AgileRecipientPrivateKey {
            algorithm,
            x25519_private_key,
            pq_seed: pq_seed.to_vec(),
        },
    })
}

/// Wrap a 32-byte DEK using the recipient's configured post-quantum or hybrid KEM.
///
/// # Errors
///
/// Returns [`CryptoError::KeyWrapError`] if key material is invalid or wrapping fails.
pub fn wrap_dek_agile(
    dek: &[u8; 32],
    recipient_public_key: &AgileRecipientPublicKey,
    info: &[u8],
) -> Result<AgileWrappedDek, CryptoError> {
    let algorithm = recipient_public_key.algorithm;
    if !algorithm.is_post_quantum() {
        return Err(CryptoError::KeyWrapError(
            "wrap_dek_agile requires a post-quantum or hybrid KEM algorithm".to_string(),
        ));
    }

    let mut rng = rand::rng();
    let mut ml_kem_random = Zeroizing::new([0u8; 32]);
    rng.fill_bytes(ml_kem_random.as_mut());

    let (pq_kem_ct, ml_kem_ss) = match algorithm {
        KemAlgorithm::MlKem768 | KemAlgorithm::X25519MlKem768 => {
            let ek = MlKem768EncapsulationKey::from_bytes(&recipient_public_key.pq_public_key)?;
            ek.encapsulate_deterministic(&ml_kem_random)
        }
        KemAlgorithm::MlKem1024 | KemAlgorithm::X25519MlKem1024 => {
            let ek = MlKem1024EncapsulationKey::from_bytes(&recipient_public_key.pq_public_key)?;
            ek.encapsulate_deterministic(&ml_kem_random)
        }
        KemAlgorithm::X25519 => unreachable!("checked is_post_quantum above"),
    };

    let (x25519_enc, wrapping_key) = if algorithm.is_hybrid() {
        let recipient_x25519 = recipient_public_key.x25519_public_key.ok_or_else(|| {
            CryptoError::KeyWrapError("Hybrid KEM recipient requires x25519_public_key".to_string())
        })?;
        let ephemeral_secret = EphemeralSecret::random_from_rng(&mut rng);
        let ephemeral_public = X25519PublicKey::from(&ephemeral_secret);
        let x25519_ss = ephemeral_secret.diffie_hellman(&X25519PublicKey::from(recipient_x25519));

        let mut combined_ss = Zeroizing::new([0u8; 64]);
        combined_ss[..32].copy_from_slice(&ml_kem_ss);
        combined_ss[32..].copy_from_slice(x25519_ss.as_bytes());
        let wk = hkdf_derive_wrap_key(&*combined_ss, algorithm, info)?;
        (Some(*ephemeral_public.as_bytes()), wk)
    } else {
        if recipient_public_key.x25519_public_key.is_some() {
            return Err(CryptoError::KeyWrapError(
                "Strict PQC KEM recipient must not include x25519_public_key".to_string(),
            ));
        }
        let ml_kem_ss = Zeroizing::new(ml_kem_ss);
        let wk = hkdf_derive_wrap_key(&*ml_kem_ss, algorithm, info)?;
        (None, wk)
    };

    let mut wrap_nonce = [0u8; NONCE_SIZE];
    rng.fill_bytes(&mut wrap_nonce);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*wrapping_key));
    let wrapped_key = cipher
        .encrypt(
            Nonce::from_slice(&wrap_nonce),
            aes_gcm::aead::Payload { msg: dek.as_ref(), aad: info },
        )
        .map_err(|error| CryptoError::KeyWrapError(error.to_string()))?;

    Ok(AgileWrappedDek {
        recipient_kid: recipient_public_key.kid,
        algorithm,
        wrap_alg: Cow::Borrowed(algorithm.wrap_scheme_str()),
        x25519_enc,
        pq_kem_ct,
        wrap_nonce,
        wrapped_key,
    })
}

/// Wrap a 32-byte DEK using CNSA 2.0 Level 5 KEM (`ML-KEM-1024` strict or `X25519 + ML-KEM-1024`
/// hybrid transition) with **HKDF-SHA384** key derivation and **AES-256-GCM**.
///
/// Rejects any KEM weaker than NIST Category 5 (`ML-KEM-1024`).
///
/// # Errors
///
/// Returns [`CryptoError::KeyWrapError`] if the recipient key is not CNSA 2.0 compliant or
/// wrapping fails.
pub fn wrap_dek_cnsa2(
    dek: &[u8; 32],
    recipient_public_key: &AgileRecipientPublicKey,
    info: &[u8],
) -> Result<AgileWrappedDek, CryptoError> {
    let algorithm = recipient_public_key.algorithm;
    let wrap_alg = algorithm
        .cnsa2_wrap_scheme_str()
        .filter(|_| algorithm.is_cnsa2_compliant())
        .ok_or_else(|| {
            CryptoError::KeyWrapError(format!(
                "wrap_dek_cnsa2 requires ML-KEM-1024 with no classical share, got {algorithm}"
            ))
        })?;

    let mut rng = rand::rng();
    let mut ml_kem_random = Zeroizing::new([0u8; 32]);
    rng.fill_bytes(ml_kem_random.as_mut());

    let ek = MlKem1024EncapsulationKey::from_bytes(&recipient_public_key.pq_public_key)?;
    let (pq_kem_ct, ml_kem_ss) = ek.encapsulate_deterministic(&ml_kem_random);

    let (x25519_enc, wrapping_key) = if algorithm.is_hybrid() {
        let recipient_x25519 = recipient_public_key.x25519_public_key.ok_or_else(|| {
            CryptoError::KeyWrapError("Hybrid KEM recipient requires x25519_public_key".to_string())
        })?;
        let ephemeral_secret = EphemeralSecret::random_from_rng(&mut rng);
        let ephemeral_public = X25519PublicKey::from(&ephemeral_secret);
        let x25519_ss = ephemeral_secret.diffie_hellman(&X25519PublicKey::from(recipient_x25519));

        let mut combined_ss = Zeroizing::new([0u8; 64]);
        combined_ss[..32].copy_from_slice(&ml_kem_ss);
        combined_ss[32..].copy_from_slice(x25519_ss.as_bytes());
        let wk = hkdf_sha384_derive_wrap_key(&*combined_ss, algorithm, info)?;
        (Some(*ephemeral_public.as_bytes()), wk)
    } else {
        if recipient_public_key.x25519_public_key.is_some() {
            return Err(CryptoError::KeyWrapError(
                "Strict CNSA 2.0 ML-KEM-1024 recipient must not include x25519_public_key"
                    .to_string(),
            ));
        }
        let ml_kem_ss = Zeroizing::new(ml_kem_ss);
        let wk = hkdf_sha384_derive_wrap_key(&*ml_kem_ss, algorithm, info)?;
        (None, wk)
    };

    let mut wrap_nonce = [0u8; NONCE_SIZE];
    rng.fill_bytes(&mut wrap_nonce);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*wrapping_key));
    let wrapped_key = cipher
        .encrypt(
            Nonce::from_slice(&wrap_nonce),
            aes_gcm::aead::Payload { msg: dek.as_ref(), aad: info },
        )
        .map_err(|error| CryptoError::KeyWrapError(error.to_string()))?;

    Ok(AgileWrappedDek {
        recipient_kid: recipient_public_key.kid,
        algorithm,
        wrap_alg: Cow::Borrowed(wrap_alg),
        x25519_enc,
        pq_kem_ct,
        wrap_nonce,
        wrapped_key,
    })
}

/// Unwrap a 32-byte DEK wrapped with CNSA 2.0 (`ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`).
///
/// # Errors
///
/// Returns [`CryptoError::KeyWrapError`] on non-CNSA-2.0 scheme, invalid ciphertext, or tag failure.
pub fn unwrap_dek_cnsa2(
    wrapped: &AgileWrappedDek,
    recipient_private_key: &AgileRecipientPrivateKey,
    info: &[u8],
) -> Result<[u8; 32], CryptoError> {
    let algorithm = recipient_private_key.algorithm;
    let expected_wrap = algorithm
        .cnsa2_wrap_scheme_str()
        .filter(|_| algorithm.is_cnsa2_compliant())
        .ok_or_else(|| {
            CryptoError::KeyWrapError(format!(
                "unwrap_dek_cnsa2 requires ML-KEM-1024 with no classical share, got {algorithm}"
            ))
        })?;
    if wrapped.algorithm != algorithm || wrapped.wrap_alg != expected_wrap {
        return Err(CryptoError::KeyWrapError(format!(
            "CNSA 2.0 wrapped DEK algorithm mismatch: expected {expected_wrap}, got {}",
            wrapped.wrap_alg
        )));
    }
    unwrap_dek_agile(wrapped, recipient_private_key, info)
}

/// Unwrap a 32-byte DEK using the recipient's configured post-quantum or hybrid private key.
///
/// # Errors
///
/// Returns [`CryptoError::KeyWrapError`] on algorithm mismatch, invalid ciphertext,
/// or authentication tag failure.
pub fn unwrap_dek_agile(
    wrapped: &AgileWrappedDek,
    recipient_private_key: &AgileRecipientPrivateKey,
    info: &[u8],
) -> Result<[u8; 32], CryptoError> {
    let algorithm = recipient_private_key.algorithm;
    let is_cnsa2_sha384 =
        algorithm.cnsa2_wrap_scheme_str().is_some_and(|cnsa2_wrap| wrapped.wrap_alg == cnsa2_wrap);
    if wrapped.algorithm != algorithm
        || (!is_cnsa2_sha384 && wrapped.wrap_alg != algorithm.wrap_scheme_str())
    {
        return Err(CryptoError::KeyWrapError(format!(
            "Wrapped DEK algorithm mismatch: expected {}, got {}",
            algorithm.wrap_scheme_str(),
            wrapped.wrap_alg
        )));
    }
    if !algorithm.is_post_quantum() {
        return Err(CryptoError::KeyWrapError(
            "unwrap_dek_agile requires a post-quantum or hybrid KEM algorithm".to_string(),
        ));
    }

    let ml_kem_ss = match algorithm {
        KemAlgorithm::MlKem768 | KemAlgorithm::X25519MlKem768 => {
            let seed = Zeroizing::new(seed_64(&recipient_private_key.pq_seed, "ML-KEM-768")?);
            let dk = MlKem768DecapsulationKey::from_seed(&seed);
            Zeroizing::new(dk.decapsulate(&wrapped.pq_kem_ct)?)
        }
        KemAlgorithm::MlKem1024 | KemAlgorithm::X25519MlKem1024 => {
            let seed = Zeroizing::new(seed_64(&recipient_private_key.pq_seed, "ML-KEM-1024")?);
            let dk = MlKem1024DecapsulationKey::from_seed(&seed);
            Zeroizing::new(dk.decapsulate(&wrapped.pq_kem_ct)?)
        }
        KemAlgorithm::X25519 => unreachable!("checked is_post_quantum above"),
    };

    let wrapping_key = if algorithm.is_hybrid() {
        let x25519_priv = recipient_private_key.x25519_private_key.ok_or_else(|| {
            CryptoError::KeyWrapError("Hybrid KEM decryption requires x25519_private_key".into())
        })?;
        let x25519_enc = wrapped.x25519_enc.ok_or_else(|| {
            CryptoError::KeyWrapError("Hybrid wrapped DEK missing x25519_enc".into())
        })?;
        let x25519_ss =
            StaticSecret::from(x25519_priv).diffie_hellman(&X25519PublicKey::from(x25519_enc));
        let mut combined_ss = Zeroizing::new([0u8; 64]);
        combined_ss[..32].copy_from_slice(&*ml_kem_ss);
        combined_ss[32..].copy_from_slice(x25519_ss.as_bytes());
        if is_cnsa2_sha384 {
            hkdf_sha384_derive_wrap_key(&*combined_ss, algorithm, info)?
        } else {
            hkdf_derive_wrap_key(&*combined_ss, algorithm, info)?
        }
    } else {
        if wrapped.x25519_enc.is_some() {
            return Err(CryptoError::KeyWrapError(
                "Strict PQC wrapped DEK must not contain x25519_enc".to_string(),
            ));
        }
        if is_cnsa2_sha384 {
            hkdf_sha384_derive_wrap_key(&*ml_kem_ss, algorithm, info)?
        } else {
            hkdf_derive_wrap_key(&*ml_kem_ss, algorithm, info)?
        }
    };

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*wrapping_key));
    let dek_bytes = cipher
        .decrypt(
            Nonce::from_slice(&wrapped.wrap_nonce),
            aes_gcm::aead::Payload { msg: wrapped.wrapped_key.as_slice(), aad: info },
        )
        .map_err(|error| CryptoError::KeyWrapError(error.to_string()))?;

    if dek_bytes.len() != KEY_SIZE {
        return Err(CryptoError::KeyWrapError(format!(
            "Invalid unwrapped DEK length: expected {KEY_SIZE}, got {}",
            dek_bytes.len()
        )));
    }

    let mut dek = Zeroizing::new([0u8; KEY_SIZE]);
    dek.copy_from_slice(&dek_bytes);
    Ok(*dek)
}

fn agile_wrapped_dek_to_json(wrapped: &AgileWrappedDek) -> serde_json::Value {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    if let Some(x25519_enc) = wrapped.x25519_enc {
        serde_json::json!({
            "recipient_kid": wrapped.recipient_kid,
            "wrap_alg": wrapped.wrap_alg,
            "x25519_enc_b64u": b64.encode(x25519_enc),
            "mlkem_ct_b64u": b64.encode(&wrapped.pq_kem_ct),
            "wrap_nonce_b64u": b64.encode(wrapped.wrap_nonce),
            "ct_b64u": b64.encode(&wrapped.wrapped_key),
        })
    } else {
        serde_json::json!({
            "recipient_kid": wrapped.recipient_kid,
            "wrap_alg": wrapped.wrap_alg,
            "mlkem_ct_b64u": b64.encode(&wrapped.pq_kem_ct),
            "wrap_nonce_b64u": b64.encode(wrapped.wrap_nonce),
            "ct_b64u": b64.encode(&wrapped.wrapped_key),
        })
    }
}

fn agile_wrapped_dek_from_json(value: &serde_json::Value) -> Result<AgileWrappedDek, CryptoError> {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let recipient_kid = value
        .get("recipient_kid")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| CryptoError::DecryptionError("Missing recipient_kid".to_string()))?;
    let recipient_kid = u32::try_from(recipient_kid)
        .map_err(|_| CryptoError::DecryptionError("recipient_kid out of u32 range".to_string()))?;
    let wrap_alg_str = value
        .get("wrap_alg")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CryptoError::DecryptionError("Missing wrap_alg".to_string()))?;
    let algorithm = KemAlgorithm::from_wrap_scheme(wrap_alg_str).ok_or_else(|| {
        CryptoError::DecryptionError(format!("Unsupported wrap_alg: {wrap_alg_str}"))
    })?;
    if !algorithm.is_post_quantum() {
        return Err(CryptoError::DecryptionError(format!(
            "Unsupported non-PQ wrap_alg for agile decryption: {wrap_alg_str}"
        )));
    }

    let x25519_enc = match value.get("x25519_enc_b64u").and_then(serde_json::Value::as_str) {
        Some(encoded) => {
            let decoded = b64
                .decode(encoded)
                .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
            let arr: [u8; 32] = decoded.try_into().map_err(|_| {
                CryptoError::DecryptionError("Invalid x25519_enc_b64u length".to_string())
            })?;
            Some(arr)
        }
        None => None,
    };

    let pq_ct_b64 = value
        .get("pq_kem_ct_b64u")
        .or_else(|| value.get("mlkem_ct_b64u"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CryptoError::DecryptionError("Missing mlkem_ct_b64u".to_string()))?;
    let pq_kem_ct =
        b64.decode(pq_ct_b64).map_err(|error| CryptoError::DecryptionError(error.to_string()))?;

    let wrap_nonce_bytes = b64
        .decode(
            value.get("wrap_nonce_b64u").and_then(serde_json::Value::as_str).ok_or_else(|| {
                CryptoError::DecryptionError("Missing wrap_nonce_b64u".to_string())
            })?,
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
    let wrap_nonce: [u8; NONCE_SIZE] = wrap_nonce_bytes.try_into().map_err(|_| {
        CryptoError::DecryptionError(format!(
            "Invalid wrap_nonce_b64u length: expected {NONCE_SIZE}"
        ))
    })?;

    let wrapped_key = b64
        .decode(
            value
                .get("ct_b64u")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| CryptoError::DecryptionError("Missing ct_b64u".to_string()))?,
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;

    Ok(AgileWrappedDek {
        recipient_kid,
        algorithm,
        wrap_alg: Cow::Owned(wrap_alg_str.to_string()),
        x25519_enc,
        pq_kem_ct,
        wrap_nonce,
        wrapped_key,
    })
}

/// Encrypt a JSON payload using full **NSA CNSA 2.0** parameters:
/// `AES-256-GCM` + `ML-KEM-1024` (or `X25519+ML-KEM-1024` transition) + `HKDF-SHA384`.
///
/// Rejects any recipient key weaker than NIST Category 5 (`ML-KEM-1024`).
///
/// # Errors
///
/// Returns an error if any recipient is not CNSA 2.0 Level 5, recipients have mixed
/// algorithms, or encryption/wrapping fails.
pub fn encrypt_payload_cnsa2(
    payload: &serde_json::Value,
    aad_params: &PayloadAadParams<'_>,
    recipient_keys: &[AgileRecipientPublicKey],
) -> Result<AgileEncryptionResult, CryptoError> {
    let first = recipient_keys.first().ok_or(CryptoError::NoRecipients)?;
    let algorithm = first.algorithm;
    if !algorithm.is_cnsa2_compliant() {
        return Err(CryptoError::EncryptionError(format!(
            "encrypt_payload_cnsa2 requires ML-KEM-1024 with no classical share, got {algorithm}"
        )));
    }
    for key in recipient_keys {
        if key.algorithm != algorithm {
            return Err(CryptoError::EncryptionError(
                "All CNSA 2.0 recipients in one envelope must share the same Level 5 KEM algorithm"
                    .to_string(),
            ));
        }
    }

    let mut seen_kids = HashSet::with_capacity(recipient_keys.len());
    for key in recipient_keys {
        if !seen_kids.insert(key.kid) {
            return Err(CryptoError::EncryptionError(format!(
                "Duplicate recipient kid {}",
                key.kid
            )));
        }
    }

    let mut rng = rand::rng();
    let mut salt = [0u8; SALT_SIZE];
    let mut dek = Zeroizing::new([0u8; KEY_SIZE]);
    let mut nonce = [0u8; NONCE_SIZE];
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(dek.as_mut());
    rng.fill_bytes(&mut nonce);

    let canonical = canonicalize_json(payload)?;
    let mut plaintext = Vec::with_capacity(SALT_SIZE + canonical.len());
    plaintext.extend_from_slice(&salt);
    plaintext.extend_from_slice(canonical.as_bytes());
    let payload_plain_hash = compute_payload_plain_hash(payload, Some(&salt))?;
    let payload_aad = compute_payload_aad(&PayloadAadParams {
        payload_plain_hash: &payload_plain_hash,
        ..*aad_params
    })?;

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*dek));
    let encrypted = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            aes_gcm::aead::Payload { msg: plaintext.as_slice(), aad: &payload_aad },
        )
        .map_err(|error| CryptoError::EncryptionError(error.to_string()))?;

    let ct_len = encrypted.len().saturating_sub(TAG_SIZE);
    let ciphertext = &encrypted[..ct_len];
    let tag = &encrypted[ct_len..];

    let mut sorted_keys: Vec<&AgileRecipientPublicKey> = recipient_keys.iter().collect();
    sorted_keys.sort_by_key(|key| key.kid);
    let mut recipient_wraps = Vec::with_capacity(sorted_keys.len());
    for key in sorted_keys {
        recipient_wraps.push(wrap_dek_cnsa2(&dek, key, &payload_aad)?);
    }

    let recipients_json: Vec<serde_json::Value> =
        recipient_wraps.iter().map(agile_wrapped_dek_to_json).collect();
    let recipients_hash = compute_recipients_hash(&recipients_json)?;
    let payload_cipher_hash = compute_payload_cipher_hash(Some(&PayloadCipherParams {
        nonce: &nonce,
        payload_aad: &payload_aad,
        ciphertext,
        tag,
        recipients_hash: &recipients_hash,
    }));

    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let payload_encrypted = serde_json::json!({
        "enc_version": AGILE_ENC_VERSION,
        "aead": PAYLOAD_AEAD_ALGORITHM,
        "nonce_b64u": b64.encode(nonce),
        "ciphertext_b64u": b64.encode(ciphertext),
        "tag_b64u": b64.encode(tag),
        "hpke": {
            "mode": if algorithm.is_hybrid() { "hybrid-cnsa2" } else { "pqc-cnsa2" },
            "kem": algorithm.as_str(),
            "kdf": "HKDF-SHA384",
            "aead": WRAP_AEAD_ALGORITHM,
        },
        "profile": "cnsa-2.0",
        "recipients": recipients_json,
    });

    Ok(AgileEncryptionResult {
        algorithm,
        payload_encrypted,
        salt,
        payload_plain_hash,
        payload_cipher_hash,
    })
}

/// Decrypt a CNSA 2.0 encrypted payload, enforcing `ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`.
///
/// # Errors
///
/// Returns [`CryptoError::DecryptionError`] if the envelope is not CNSA 2.0 compliant,
/// the recipient key is below Level 5, or decryption/authentication fails.
pub fn decrypt_payload_cnsa2(
    payload_encrypted: &serde_json::Value,
    payload_aad: &[u8; 32],
    recipient_kid: u32,
    recipient_private_key: &AgileRecipientPrivateKey,
    expected_plain_hash: &[u8; 32],
) -> Result<serde_json::Value, CryptoError> {
    if !recipient_private_key.algorithm.is_cnsa2_compliant() {
        return Err(CryptoError::DecryptionError(format!(
            "decrypt_payload_cnsa2 requires ML-KEM-1024 with no classical share, got {}",
            recipient_private_key.algorithm
        )));
    }
    let hpke = payload_encrypted
        .get("hpke")
        .ok_or_else(|| CryptoError::DecryptionError("Missing hpke metadata".to_string()))?;
    let kdf = hpke.get("kdf").and_then(serde_json::Value::as_str);
    if kdf != Some("HKDF-SHA384") {
        return Err(CryptoError::DecryptionError(
            "CNSA 2.0 payload decryption requires HKDF-SHA384 envelope".to_string(),
        ));
    }
    if hpke.get("aead").and_then(serde_json::Value::as_str) != Some(WRAP_AEAD_ALGORITHM) {
        return Err(CryptoError::DecryptionError(
            "CNSA 2.0 payload decryption requires AES-256-GCM wrap AEAD".to_string(),
        ));
    }
    decrypt_payload_agile_inner(
        payload_encrypted,
        payload_aad,
        recipient_kid,
        recipient_private_key,
        expected_plain_hash,
        true,
    )
}

/// Encrypt a JSON payload using AES-256-GCM and crypto-agile post-quantum or
/// hybrid recipient DEK wrapping (`ML-KEM-768` or `ML-KEM-1024`).
///
/// All recipients in a single envelope must share the same [`KemAlgorithm`] to
/// prevent mixed-level downgrade ambiguity.
///
/// # Errors
///
/// Returns an error if recipient validation, canonicalization, encryption, or
/// key wrapping fails.
pub fn encrypt_payload_agile(
    payload: &serde_json::Value,
    aad_params: &PayloadAadParams<'_>,
    recipient_keys: &[AgileRecipientPublicKey],
) -> Result<AgileEncryptionResult, CryptoError> {
    let first = recipient_keys.first().ok_or(CryptoError::NoRecipients)?;
    let algorithm = first.algorithm;
    if !algorithm.is_post_quantum() {
        return Err(CryptoError::EncryptionError(
            "encrypt_payload_agile requires a post-quantum or hybrid KEM algorithm".to_string(),
        ));
    }

    let mut seen_kids = HashSet::with_capacity(recipient_keys.len());
    for recipient in recipient_keys {
        if recipient.algorithm != algorithm {
            return Err(CryptoError::EncryptionError(format!(
                "Mixed KEM algorithms in one envelope: expected {algorithm}, got {}",
                recipient.algorithm
            )));
        }
        if !seen_kids.insert(recipient.kid) {
            return Err(CryptoError::EncryptionError(format!(
                "Duplicate recipient_kid entry: {}",
                recipient.kid
            )));
        }
    }

    let mut rng = rand::rng();
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let mut salt = [0u8; SALT_SIZE];
    let mut dek = Zeroizing::new([0u8; KEY_SIZE]);
    let mut nonce_bytes = [0u8; NONCE_SIZE];
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(dek.as_mut());
    rng.fill_bytes(&mut nonce_bytes);

    let payload_plain_hash = compute_payload_plain_hash(payload, Some(&salt))?;
    let updated_aad_params =
        PayloadAadParams { payload_plain_hash: &payload_plain_hash, ..*aad_params };
    let payload_aad = compute_payload_aad(&updated_aad_params)?;

    let canonical = canonicalize_json(payload)?;
    let mut plaintext = Vec::with_capacity(SALT_SIZE + canonical.len());
    plaintext.extend_from_slice(&salt);
    plaintext.extend_from_slice(canonical.as_bytes());

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*dek));
    let ciphertext_with_tag = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            aes_gcm::aead::Payload { msg: &plaintext, aad: &payload_aad },
        )
        .map_err(|error| CryptoError::EncryptionError(error.to_string()))?;
    if ciphertext_with_tag.len() < TAG_SIZE {
        return Err(CryptoError::EncryptionError(
            "AES-GCM output shorter than authentication tag".to_string(),
        ));
    }

    let ct_len = ciphertext_with_tag.len() - TAG_SIZE;
    let ciphertext = &ciphertext_with_tag[..ct_len];
    let tag = &ciphertext_with_tag[ct_len..];

    let mut recipients = Vec::with_capacity(recipient_keys.len());
    for rk in recipient_keys {
        let wrapped = wrap_dek_agile(&dek, rk, &payload_aad)?;
        recipients.push(agile_wrapped_dek_to_json(&wrapped));
    }
    recipients.sort_by(|a, b| {
        let ak = a.get("recipient_kid").and_then(serde_json::Value::as_u64).unwrap_or_default();
        let bk = b.get("recipient_kid").and_then(serde_json::Value::as_u64).unwrap_or_default();
        ak.cmp(&bk)
    });

    let recipients_hash = compute_recipients_hash(&recipients)?;
    let cipher_params = PayloadCipherParams {
        nonce: &nonce_bytes,
        payload_aad: &payload_aad,
        ciphertext,
        tag,
        recipients_hash: &recipients_hash,
    };
    let payload_cipher_hash = compute_payload_cipher_hash(Some(&cipher_params));

    let (enc_version, hpke_mode) = match algorithm {
        KemAlgorithm::X25519MlKem768 => (HYBRID_ENC_VERSION, "hybrid-base"),
        KemAlgorithm::MlKem768 => (STRICT_ENC_VERSION, "pqc-base"),
        KemAlgorithm::X25519MlKem1024 => (AGILE_ENC_VERSION, "hybrid-agile"),
        KemAlgorithm::MlKem1024 => (AGILE_ENC_VERSION, "pqc-agile"),
        KemAlgorithm::X25519 => unreachable!("checked is_post_quantum above"),
    };

    let payload_encrypted = serde_json::json!({
        "enc_version": enc_version,
        "aead": PAYLOAD_AEAD_ALGORITHM,
        "nonce_b64u": b64.encode(nonce_bytes),
        "ciphertext_b64u": b64.encode(ciphertext),
        "tag_b64u": b64.encode(tag),
        "hpke": {
            "mode": hpke_mode,
            "kem": algorithm.as_str(),
            "kdf": "HKDF-SHA256",
            "aead": WRAP_AEAD_ALGORITHM,
        },
        "recipients": recipients,
    });

    Ok(AgileEncryptionResult {
        algorithm,
        payload_encrypted,
        salt,
        payload_plain_hash,
        payload_cipher_hash,
    })
}

/// Decrypt a crypto-agile encrypted payload (`enc_version` 2, 3, or 4).
///
/// # Errors
///
/// Returns an error if the payload format is invalid, recipient key or
/// algorithm does not match, decryption fails, or plaintext hash verification fails.
pub fn decrypt_payload_agile(
    payload_encrypted: &serde_json::Value,
    payload_aad: &[u8; 32],
    recipient_kid: u32,
    recipient_private_key: &AgileRecipientPrivateKey,
    expected_plain_hash: &[u8; 32],
) -> Result<serde_json::Value, CryptoError> {
    decrypt_payload_agile_inner(
        payload_encrypted,
        payload_aad,
        recipient_kid,
        recipient_private_key,
        expected_plain_hash,
        false,
    )
}

fn decrypt_payload_agile_inner(
    payload_encrypted: &serde_json::Value,
    payload_aad: &[u8; 32],
    recipient_kid: u32,
    recipient_private_key: &AgileRecipientPrivateKey,
    expected_plain_hash: &[u8; 32],
    require_cnsa2: bool,
) -> Result<serde_json::Value, CryptoError> {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let enc_version = payload_encrypted
        .get("enc_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| CryptoError::DecryptionError("Missing enc_version".to_string()))?;
    if require_cnsa2 {
        if enc_version != AGILE_ENC_VERSION {
            return Err(CryptoError::DecryptionError(format!(
                "CNSA 2.0 payload decryption requires enc_version {AGILE_ENC_VERSION}, got {enc_version}"
            )));
        }
    } else if !matches!(enc_version, HYBRID_ENC_VERSION | STRICT_ENC_VERSION | AGILE_ENC_VERSION) {
        return Err(CryptoError::DecryptionError(format!(
            "Unsupported agile enc_version: {enc_version}"
        )));
    }

    let aead = payload_encrypted
        .get("aead")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CryptoError::DecryptionError("Missing aead".to_string()))?;
    if aead != PAYLOAD_AEAD_ALGORITHM {
        return Err(CryptoError::DecryptionError(format!("Unsupported aead: {aead}")));
    }

    if let Some(envelope_kem) = payload_encrypted
        .get("hpke")
        .and_then(|hpke| hpke.get("kem"))
        .and_then(serde_json::Value::as_str)
        && envelope_kem != recipient_private_key.algorithm.as_str()
    {
        return Err(CryptoError::DecryptionError(format!(
            "Envelope KEM mismatch: expected {}, got {envelope_kem}",
            recipient_private_key.algorithm.as_str()
        )));
    }

    let recipients = payload_encrypted
        .get("recipients")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| CryptoError::DecryptionError("Missing recipients array".to_string()))?;
    let wrapped = recipients
        .iter()
        .find(|recipient| {
            recipient.get("recipient_kid").and_then(serde_json::Value::as_u64)
                == Some(u64::from(recipient_kid))
        })
        .ok_or(CryptoError::RecipientNotFound(recipient_kid))
        .and_then(agile_wrapped_dek_from_json)?;

    // Enforce HKDF-SHA384 recipient wrap scheme on the CNSA 2.0 path so rewriting
    // the unauthenticated `hpke.kdf` metadata field cannot downgrade to HKDF-SHA256.
    let dek = if require_cnsa2 {
        unwrap_dek_cnsa2(&wrapped, recipient_private_key, payload_aad)?
    } else {
        unwrap_dek_agile(&wrapped, recipient_private_key, payload_aad)?
    };

    let nonce_bytes = b64
        .decode(
            payload_encrypted
                .get("nonce_b64u")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| CryptoError::DecryptionError("Missing nonce_b64u".to_string()))?,
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
    if nonce_bytes.len() != NONCE_SIZE {
        return Err(CryptoError::DecryptionError(format!(
            "Invalid nonce length: expected {NONCE_SIZE}, got {}",
            nonce_bytes.len()
        )));
    }

    let ciphertext = b64
        .decode(
            payload_encrypted
                .get("ciphertext_b64u")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    CryptoError::DecryptionError("Missing ciphertext_b64u".to_string())
                })?,
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
    let tag = b64
        .decode(
            payload_encrypted
                .get("tag_b64u")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| CryptoError::DecryptionError("Missing tag_b64u".to_string()))?,
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
    if tag.len() != TAG_SIZE {
        return Err(CryptoError::DecryptionError(format!(
            "Invalid tag length: expected {TAG_SIZE}, got {}",
            tag.len()
        )));
    }

    let mut ciphertext_with_tag = Vec::with_capacity(ciphertext.len() + tag.len());
    ciphertext_with_tag.extend_from_slice(&ciphertext);
    ciphertext_with_tag.extend_from_slice(&tag);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&dek));
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            aes_gcm::aead::Payload { msg: &ciphertext_with_tag, aad: payload_aad },
        )
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;
    if plain.len() < SALT_SIZE {
        return Err(CryptoError::DecryptionError(
            "Payload plaintext shorter than salt".to_string(),
        ));
    }

    let mut salt = [0u8; SALT_SIZE];
    salt.copy_from_slice(&plain[..SALT_SIZE]);
    let payload: serde_json::Value = serde_json::from_slice(&plain[SALT_SIZE..])
        .map_err(|error| CryptoError::DecryptionError(error.to_string()))?;

    let computed = compute_payload_plain_hash(&payload, Some(&salt))?;
    if computed.ct_ne(expected_plain_hash).into() {
        return Err(CryptoError::PayloadHashMismatch);
    }
    Ok(payload)
}

/// Known-answer 48-byte seed for deterministic SLH-DSA-SHA2-128s test vectors.
pub const TEST_VECTOR_SLH_DSA_SEED: [u8; SLH_DSA_SHA2_128S_SEED_LEN] = [
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f,
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f,
];

/// Derive the ML-DSA-87 public key from a known 32-byte seed for deterministic test vectors.
#[must_use]
pub fn test_vector_ml_dsa_87_public_key(seed: &[u8; 32]) -> Vec<u8> {
    MlDsa87SigningKey::from_seed(seed).verifying_key_bytes()
}

/// Derive the ML-KEM-1024 public key from a known 64-byte seed for deterministic test vectors.
#[must_use]
pub fn test_vector_ml_kem_1024_public_key(seed: &[u8; 64]) -> Vec<u8> {
    MlKem1024DecapsulationKey::from_seed(seed).encapsulation_key_bytes()
}

/// Derive the SLH-DSA-SHA2-128s public key from a known 48-byte seed for deterministic test vectors.
#[must_use]
pub fn test_vector_slh_dsa_sha2_128s_public_key(
    seed: &[u8; SLH_DSA_SHA2_128S_SEED_LEN],
) -> Vec<u8> {
    SlhDsaSha2_128sSigningKey::from_seed(seed).verifying_key_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pqc::{
        TEST_VECTOR_KEM_SEED, TEST_VECTOR_MESSAGE_HASH, TEST_VECTOR_SIGNING_SEED,
        decrypt_payload_hybrid, decrypt_payload_strict, generate_hybrid_signing_keypair,
        generate_hybrid_signing_pop, generate_strict_signing_keypair, generate_strict_signing_pop,
    };
    use serde_json::json;

    const TEST_UUID: &str = "550e8400-e29b-41d4-a716-446655440000";

    fn test_aad_params(plain_hash: &[u8; 32]) -> PayloadAadParams<'_> {
        PayloadAadParams {
            ves_version: 1,
            tenant_id: TEST_UUID,
            store_id: TEST_UUID,
            event_id: TEST_UUID,
            source_agent_id: TEST_UUID,
            agent_key_id: 1,
            entity_type: "order",
            entity_id: "ord_l5_001",
            event_type: "order.created",
            created_at: "2026-11-30T00:00:00Z",
            payload_plain_hash: plain_hash,
        }
    }

    #[test]
    fn ml_dsa_87_hybrid_and_strict_roundtrips_and_sizes() {
        for algorithm in [
            SignatureAlgorithm::Ed25519,
            SignatureAlgorithm::MlDsa65,
            SignatureAlgorithm::Ed25519MlDsa65,
            SignatureAlgorithm::MlDsa87,
            SignatureAlgorithm::Ed25519MlDsa87,
        ] {
            let kp = generate_agile_signing_keypair(algorithm).unwrap();
            let sig = agile_sign_event_hash(&TEST_VECTOR_MESSAGE_HASH, &kp.private).unwrap();

            assert!(agile_verify_event_signature(&TEST_VECTOR_MESSAGE_HASH, &sig, &kp.public));

            let mut wrong_hash = TEST_VECTOR_MESSAGE_HASH;
            wrong_hash[0] ^= 0xff;
            assert!(!agile_verify_event_signature(&wrong_hash, &sig, &kp.public));

            match algorithm {
                SignatureAlgorithm::MlDsa65 | SignatureAlgorithm::Ed25519MlDsa65 => {
                    assert_eq!(kp.public.pq_public_key.len(), ML_DSA_65_PUBLIC_KEY_LEN);
                    assert_eq!(sig.pq_signature.len(), ML_DSA_65_SIGNATURE_LEN);
                }
                SignatureAlgorithm::MlDsa87 | SignatureAlgorithm::Ed25519MlDsa87 => {
                    assert_eq!(kp.public.pq_public_key.len(), ML_DSA_87_PUBLIC_KEY_LEN);
                    assert_eq!(sig.pq_signature.len(), ML_DSA_87_SIGNATURE_LEN);
                }
                SignatureAlgorithm::SlhDsaSha2_128s
                | SignatureAlgorithm::Ed25519SlhDsaSha2_128s => {
                    assert_eq!(kp.public.pq_public_key.len(), SLH_DSA_SHA2_128S_PUBLIC_KEY_LEN);
                    assert_eq!(sig.pq_signature.len(), SLH_DSA_SHA2_128S_SIGNATURE_LEN);
                }
                SignatureAlgorithm::Ed25519 => {
                    assert!(kp.public.pq_public_key.is_empty());
                    assert!(sig.pq_signature.is_empty());
                }
            }
        }
    }

    #[test]
    fn hybrid_l5_rejects_tampered_ed25519_or_mldsa87() {
        let kp = generate_agile_signing_keypair(SignatureAlgorithm::Ed25519MlDsa87).unwrap();
        let sig = agile_sign_event_hash(&TEST_VECTOR_MESSAGE_HASH, &kp.private).unwrap();

        let mut bad_ed = sig.clone();
        bad_ed.ed25519_signature.as_mut().unwrap()[0] ^= 0x01;
        assert!(!agile_verify_event_signature(&TEST_VECTOR_MESSAGE_HASH, &bad_ed, &kp.public));

        let mut bad_pq = sig;
        bad_pq.pq_signature[0] ^= 0x01;
        assert!(!agile_verify_event_signature(&TEST_VECTOR_MESSAGE_HASH, &bad_pq, &kp.public));
    }

    #[test]
    fn agile_verify_rejects_algorithm_mismatch_and_extraneous_classical_material() {
        let kp_l3 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa65).unwrap();
        let kp_l5 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let sig_l5 = agile_sign_event_hash(&TEST_VECTOR_MESSAGE_HASH, &kp_l5.private).unwrap();

        assert!(!agile_verify_event_signature(&TEST_VECTOR_MESSAGE_HASH, &sig_l5, &kp_l3.public));

        let mut poisoned_sig = sig_l5;
        poisoned_sig.ed25519_signature = Some([0u8; 64]);
        assert!(!agile_verify_event_signature(
            &TEST_VECTOR_MESSAGE_HASH,
            &poisoned_sig,
            &kp_l5.public
        ));
    }

    #[test]
    fn agile_pop_roundtrips_and_interoperates_with_l3() {
        for algorithm in [
            SignatureAlgorithm::Ed25519,
            SignatureAlgorithm::MlDsa65,
            SignatureAlgorithm::Ed25519MlDsa65,
            SignatureAlgorithm::MlDsa87,
            SignatureAlgorithm::Ed25519MlDsa87,
        ] {
            let kp = generate_agile_signing_keypair(algorithm).unwrap();
            let pop = agile_generate_signing_pop(&kp).unwrap();
            assert!(agile_verify_signing_pop(&pop, &kp.public));

            let other = generate_agile_signing_keypair(algorithm).unwrap();
            assert!(!agile_verify_signing_pop(&pop, &other.public));
        }

        // L3 hybrid PoP created by legacy helper verifies through agile verifier.
        let legacy_hybrid = generate_hybrid_signing_keypair().unwrap();
        let legacy_hybrid_pop = generate_hybrid_signing_pop(&legacy_hybrid).unwrap();
        assert!(agile_verify_signing_pop(&legacy_hybrid_pop.into(), &legacy_hybrid.public.into()));

        // L3 strict PoP created by legacy helper verifies through agile verifier.
        let legacy_strict = generate_strict_signing_keypair().unwrap();
        let legacy_strict_pop = generate_strict_signing_pop(&legacy_strict).unwrap();
        let agile_strict_pop = AgileSignatureBundle {
            algorithm: SignatureAlgorithm::MlDsa65,
            ed25519_signature: None,
            pq_signature: legacy_strict_pop,
        };
        assert!(agile_verify_signing_pop(&agile_strict_pop, &legacy_strict.public.into()));
    }

    #[test]
    fn ml_kem_1024_and_768_encrypt_decrypt_roundtrip_and_sizes() {
        let payload = json!({
            "order_id": "ORD-L5-900",
            "total": "25000.00",
            "currency": "USD"
        });
        let provisional_plain_hash = compute_payload_plain_hash(&payload, None).unwrap();
        let aad_params = test_aad_params(&provisional_plain_hash);

        for algorithm in [
            KemAlgorithm::X25519MlKem768,
            KemAlgorithm::MlKem768,
            KemAlgorithm::X25519MlKem1024,
            KemAlgorithm::MlKem1024,
        ] {
            let rk = generate_agile_recipient_keypair(11, algorithm).unwrap();
            match algorithm {
                KemAlgorithm::MlKem768 | KemAlgorithm::X25519MlKem768 => {
                    assert_eq!(rk.public.pq_public_key.len(), ML_KEM_768_PUBLIC_KEY_LEN);
                }
                KemAlgorithm::MlKem1024 | KemAlgorithm::X25519MlKem1024 => {
                    assert_eq!(rk.public.pq_public_key.len(), ML_KEM_1024_PUBLIC_KEY_LEN);
                }
                KemAlgorithm::X25519 => unreachable!(),
            }

            let wrapped = wrap_dek_agile(&[0x55; 32], &rk.public, b"wrap-aad").unwrap();
            match algorithm {
                KemAlgorithm::MlKem768 | KemAlgorithm::X25519MlKem768 => {
                    assert_eq!(wrapped.pq_kem_ct.len(), ML_KEM_768_CIPHERTEXT_LEN);
                }
                KemAlgorithm::MlKem1024 | KemAlgorithm::X25519MlKem1024 => {
                    assert_eq!(wrapped.pq_kem_ct.len(), ML_KEM_1024_CIPHERTEXT_LEN);
                }
                KemAlgorithm::X25519 => unreachable!(),
            }
            assert_eq!(unwrap_dek_agile(&wrapped, &rk.private, b"wrap-aad").unwrap(), [0x55; 32]);

            let encrypted =
                encrypt_payload_agile(&payload, &aad_params, std::slice::from_ref(&rk.public))
                    .unwrap();
            let decrypt_aad = PayloadAadParams {
                payload_plain_hash: &encrypted.payload_plain_hash,
                ..aad_params
            };
            let payload_aad = compute_payload_aad(&decrypt_aad).unwrap();

            let decrypted = decrypt_payload_agile(
                &encrypted.payload_encrypted,
                &payload_aad,
                rk.public.kid,
                &rk.private,
                &encrypted.payload_plain_hash,
            )
            .unwrap();
            assert_eq!(decrypted, payload);

            // Verify L3 wire compatibility with legacy decryptors.
            if algorithm == KemAlgorithm::X25519MlKem768 {
                let legacy_priv = HybridRecipientPrivateKey {
                    x25519_private_key: rk.private.x25519_private_key.unwrap(),
                    ml_kem_768_seed: rk.private.pq_seed.clone().try_into().unwrap(),
                };
                let legacy_dec = decrypt_payload_hybrid(
                    &encrypted.payload_encrypted,
                    &payload_aad,
                    rk.public.kid,
                    &legacy_priv,
                    &encrypted.payload_plain_hash,
                )
                .unwrap();
                assert_eq!(legacy_dec, payload);
            } else if algorithm == KemAlgorithm::MlKem768 {
                let legacy_priv = StrictRecipientPrivateKey {
                    ml_kem_768_seed: rk.private.pq_seed.clone().try_into().unwrap(),
                };
                let legacy_dec = decrypt_payload_strict(
                    &encrypted.payload_encrypted,
                    &payload_aad,
                    rk.public.kid,
                    &legacy_priv,
                    &encrypted.payload_plain_hash,
                )
                .unwrap();
                assert_eq!(legacy_dec, payload);
            }
        }
    }

    #[test]
    fn agile_encrypt_rejects_mixed_kem_algorithms_and_classical_only() {
        let rk_l3 = generate_agile_recipient_keypair(1, KemAlgorithm::X25519MlKem768).unwrap();
        let rk_l5 = generate_agile_recipient_keypair(2, KemAlgorithm::X25519MlKem1024).unwrap();
        let payload = json!({ "a": 1 });
        let hash = compute_payload_plain_hash(&payload, None).unwrap();
        let aad = test_aad_params(&hash);

        let err = encrypt_payload_agile(&payload, &aad, &[rk_l3.public, rk_l5.public]).unwrap_err();
        assert!(err.to_string().contains("Mixed KEM"));

        assert!(generate_agile_recipient_keypair(1, KemAlgorithm::X25519).is_err());
    }

    #[test]
    fn agile_private_keys_redact_debug_and_roundtrip_serde() {
        let signing = generate_agile_signing_keypair(SignatureAlgorithm::Ed25519MlDsa87).unwrap();
        let debug_str = format!("{signing:?}");
        assert!(debug_str.contains("<redacted>"));
        assert!(!debug_str.contains(&hex::encode(&signing.private.pq_seed[..8])));

        let json_str = serde_json::to_string(&signing).unwrap();
        let decoded: AgileSigningKeypair = serde_json::from_str(&json_str).unwrap();
        assert_eq!(signing, decoded);

        let recipient = generate_agile_recipient_keypair(3, KemAlgorithm::X25519MlKem1024).unwrap();
        let r_debug = format!("{recipient:?}");
        assert!(r_debug.contains("<redacted>"));
        assert!(!r_debug.contains(&hex::encode(&recipient.private.pq_seed[..8])));

        let r_json = serde_json::to_string(&recipient).unwrap();
        let r_decoded: AgileRecipientKeypair = serde_json::from_str(&r_json).unwrap();
        assert_eq!(recipient, r_decoded);
    }

    #[test]
    fn deterministic_level5_test_vectors() {
        let dsa87_pk1 = test_vector_ml_dsa_87_public_key(&TEST_VECTOR_SIGNING_SEED);
        let dsa87_pk2 = test_vector_ml_dsa_87_public_key(&TEST_VECTOR_SIGNING_SEED);
        assert_eq!(dsa87_pk1, dsa87_pk2);
        assert_eq!(dsa87_pk1.len(), ML_DSA_87_PUBLIC_KEY_LEN);

        let kem1024_pk1 = test_vector_ml_kem_1024_public_key(&TEST_VECTOR_KEM_SEED);
        let kem1024_pk2 = test_vector_ml_kem_1024_public_key(&TEST_VECTOR_KEM_SEED);
        assert_eq!(kem1024_pk1, kem1024_pk2);
        assert_eq!(kem1024_pk1.len(), ML_KEM_1024_PUBLIC_KEY_LEN);
    }

    #[test]
    fn algorithm_profile_matching_and_parsing() {
        assert_eq!(
            SignatureAlgorithm::for_profile(SecurityProfile::Hybrid, PqcSecurityLevel::Level5),
            SignatureAlgorithm::Ed25519MlDsa87
        );
        assert_eq!(
            KemAlgorithm::for_profile(SecurityProfile::Hybrid, PqcSecurityLevel::Level5),
            KemAlgorithm::X25519MlKem1024
        );
        assert!(SignatureAlgorithm::Ed25519MlDsa87.matches_profile(SecurityProfile::Hybrid));
        assert!(!SignatureAlgorithm::Ed25519MlDsa87.matches_profile(SecurityProfile::PqcStrict));
        assert!(SignatureAlgorithm::MlDsa87.matches_profile(SecurityProfile::PqcStrict));
        assert!(KemAlgorithm::X25519MlKem1024.matches_profile(SecurityProfile::Hybrid));
        assert!(KemAlgorithm::MlKem1024.matches_profile(SecurityProfile::PqcStrict));

        assert_eq!(
            "ed25519+ml-dsa-87".parse::<SignatureAlgorithm>().unwrap(),
            SignatureAlgorithm::Ed25519MlDsa87
        );
        assert_eq!(
            "x25519+ml-kem-1024".parse::<KemAlgorithm>().unwrap(),
            KemAlgorithm::X25519MlKem1024
        );
        assert_eq!(
            KemAlgorithm::from_wrap_scheme(HYBRID_L5_WRAP_SCHEME),
            Some(KemAlgorithm::X25519MlKem1024)
        );
        assert_eq!(
            "ed25519+slh-dsa-sha2-128s".parse::<SignatureAlgorithm>().unwrap(),
            SignatureAlgorithm::Ed25519SlhDsaSha2_128s
        );
        assert!(SignatureAlgorithm::SlhDsaSha2_128s.is_hash_based());
        assert!(!SignatureAlgorithm::SlhDsaSha2_128s.is_lattice_based());
        assert!(SignatureAlgorithm::Ed25519SlhDsaSha2_128s.is_hash_based());
        assert!(SignatureAlgorithm::Ed25519SlhDsaSha2_128s.is_hybrid());
        assert!(SignatureAlgorithm::Ed25519MlDsa87.is_lattice_based());
    }

    #[test]
    fn slh_dsa_sha2_128s_strict_and_hybrid_roundtrip_and_batch_root_finality() {
        let merkle_root = [0x9a; 32];
        let prev_root = [0x1b; 32];
        let params = BatchRootSigningParams {
            tenant_id: TEST_UUID,
            store_id: TEST_UUID,
            batch_id: "batch-2026-11-30-001",
            merkle_root: &merkle_root,
            previous_root: Some(&prev_root),
            start_sequence: 1,
            end_sequence: 128,
            event_count: 128,
        };

        for algorithm in
            [SignatureAlgorithm::SlhDsaSha2_128s, SignatureAlgorithm::Ed25519SlhDsaSha2_128s]
        {
            let kp = generate_agile_signing_keypair(algorithm).unwrap();
            assert_eq!(kp.public.pq_public_key.len(), SLH_DSA_SHA2_128S_PUBLIC_KEY_LEN);
            assert_eq!(kp.private.pq_seed.len(), SLH_DSA_SHA2_128S_SIGNING_KEY_LEN);

            let sig = sign_batch_commitment_root(&params, &kp.private).unwrap();
            assert_eq!(sig.pq_signature.len(), SLH_DSA_SHA2_128S_SIGNATURE_LEN);
            assert!(verify_batch_commitment_root(&params, &sig, &kp.public));
            assert!(verify_batch_commitment_root_hash_based(&params, &sig, &kp.public));

            // Tampered root must fail.
            let bad_root = [0x9b; 32];
            let bad_params = BatchRootSigningParams { merkle_root: &bad_root, ..params };
            assert!(!verify_batch_commitment_root(&bad_params, &sig, &kp.public));

            // Tampered SLH-DSA signature must fail.
            let mut bad_pq = sig.clone();
            bad_pq.pq_signature[0] ^= 0x01;
            assert!(!verify_batch_commitment_root(&params, &bad_pq, &kp.public));

            // Tampered Ed25519 component in hybrid mode must fail.
            if algorithm.is_hybrid() {
                let mut bad_ed = sig;
                bad_ed.ed25519_signature.as_mut().unwrap()[0] ^= 0x01;
                assert!(!verify_batch_commitment_root(&params, &bad_ed, &kp.public));
            }

            // PoP roundtrip for SLH-DSA key registration.
            let pop = agile_generate_signing_pop(&kp).unwrap();
            assert!(agile_verify_signing_pop(&pop, &kp.public));
        }

        // Lattice signature verifies via general verifier, but MUST be rejected by hash-based-only root verifier.
        let lattice_kp =
            generate_agile_signing_keypair(SignatureAlgorithm::Ed25519MlDsa87).unwrap();
        let lattice_sig = sign_batch_commitment_root(&params, &lattice_kp.private).unwrap();
        assert!(verify_batch_commitment_root(&params, &lattice_sig, &lattice_kp.public));
        assert!(!verify_batch_commitment_root_hash_based(
            &params,
            &lattice_sig,
            &lattice_kp.public
        ));
    }

    #[test]
    fn deterministic_slh_dsa_test_vector() {
        let pk1 = test_vector_slh_dsa_sha2_128s_public_key(&TEST_VECTOR_SLH_DSA_SEED);
        let pk2 = test_vector_slh_dsa_sha2_128s_public_key(&TEST_VECTOR_SLH_DSA_SEED);
        assert_eq!(pk1, pk2);
        assert_eq!(pk1.len(), SLH_DSA_SHA2_128S_PUBLIC_KEY_LEN);
    }

    #[test]
    fn cnsa2_profile_enforces_level5_and_hkdf_sha384() {
        assert_eq!(serde_json::to_string(&SecurityProfile::Cnsa2).unwrap(), "\"cnsa-2.0\"");
        assert_eq!(
            serde_json::from_str::<SecurityProfile>("\"cnsa-2.0\"").unwrap(),
            SecurityProfile::Cnsa2
        );

        assert_eq!(
            SignatureAlgorithm::for_profile(SecurityProfile::Cnsa2, PqcSecurityLevel::Level3),
            SignatureAlgorithm::MlDsa87
        );
        assert_eq!(
            KemAlgorithm::for_profile(SecurityProfile::Cnsa2, PqcSecurityLevel::Level3),
            KemAlgorithm::MlKem1024
        );

        assert!(SignatureAlgorithm::MlDsa87.matches_profile(SecurityProfile::Cnsa2));
        // EdDSA is in neither CNSA suite, so the hybrid is a `hybrid`-profile algorithm only.
        assert!(!SignatureAlgorithm::Ed25519MlDsa87.matches_profile(SecurityProfile::Cnsa2));
        assert!(SignatureAlgorithm::Ed25519MlDsa87.matches_profile(SecurityProfile::Hybrid));
        assert!(!SignatureAlgorithm::MlDsa65.matches_profile(SecurityProfile::Cnsa2));
        assert!(!SignatureAlgorithm::Ed25519MlDsa65.matches_profile(SecurityProfile::Cnsa2));
        assert!(!SignatureAlgorithm::Ed25519.matches_profile(SecurityProfile::Cnsa2));

        assert!(KemAlgorithm::MlKem1024.matches_profile(SecurityProfile::Cnsa2));
        assert!(!KemAlgorithm::X25519MlKem1024.matches_profile(SecurityProfile::Cnsa2));
        assert!(KemAlgorithm::X25519MlKem1024.matches_profile(SecurityProfile::Hybrid));
        assert!(!KemAlgorithm::MlKem768.matches_profile(SecurityProfile::Cnsa2));
        assert!(!KemAlgorithm::X25519MlKem768.matches_profile(SecurityProfile::Cnsa2));

        // Round-trip CNSA 2.0 HKDF-SHA384 DEK wrap/unwrap for ML-KEM-1024.
        let dek = [0x42u8; 32];
        let info = b"tenant:acme|store:prod|cnsa2";
        {
            let alg = KemAlgorithm::MlKem1024;
            let kp = generate_agile_recipient_keypair(7, alg).unwrap();
            let wrapped = wrap_dek_cnsa2(&dek, &kp.public, info).unwrap();
            assert_eq!(wrapped.wrap_alg.as_ref(), alg.cnsa2_wrap_scheme_str().unwrap());
            assert_eq!(KemAlgorithm::from_wrap_scheme(&wrapped.wrap_alg), Some(alg));

            let unwrapped = unwrap_dek_cnsa2(&wrapped, &kp.private, info).unwrap();
            assert_eq!(unwrapped, dek);
            // unwrap_dek_agile transparently handles CNSA 2.0 HKDF-SHA384 wrapped DEKs too.
            let unwrapped_agile = unwrap_dek_agile(&wrapped, &kp.private, info).unwrap();
            assert_eq!(unwrapped_agile, dek);

            // Tampered AAD fails.
            assert!(unwrap_dek_cnsa2(&wrapped, &kp.private, b"tampered-info").is_err());

            // Non-CNSA SHA-256 wrap must be rejected by unwrap_dek_cnsa2.
            let sha256_wrapped = wrap_dek_agile(&dek, &kp.public, info).unwrap();
            assert!(unwrap_dek_cnsa2(&sha256_wrapped, &kp.private, info).is_err());
        }

        // The X25519 hybrid MUST be rejected by the CNSA 2.0 wrap and payload APIs.
        let hybrid_kp = generate_agile_recipient_keypair(9, KemAlgorithm::X25519MlKem1024).unwrap();
        assert!(wrap_dek_cnsa2(&dek, &hybrid_kp.public, info).is_err());
        let hybrid_sha256 = wrap_dek_agile(&dek, &hybrid_kp.public, info).unwrap();
        assert!(unwrap_dek_cnsa2(&hybrid_sha256, &hybrid_kp.private, info).is_err());

        // Level 3 ML-KEM-768 MUST be rejected by wrap_dek_cnsa2.
        let l3_kp = generate_agile_recipient_keypair(8, KemAlgorithm::MlKem768).unwrap();
        assert!(wrap_dek_cnsa2(&dek, &l3_kp.public, info).is_err());

        // SHA-384 digest sanity (FIPS 180-4 empty vector prefix: 38b060a751ac9638...).
        let empty_sha384 = compute_sha384_digest(b"");
        assert_eq!(empty_sha384.len(), 48);
        assert_eq!(&empty_sha384[..4], &[0x38, 0xb0, 0x60, 0xa7]);

        // Domain-separated SHA-384 event vs receipt hashes are distinct.
        let ev_h = compute_event_signing_hash_sha384(b"{}");
        let rc_h = compute_receipt_hash_sha384(b"{}");
        assert_ne!(ev_h, rc_h);

        // Full CNSA 2.0 payload encryption/decryption roundtrip (ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM).
        assert_eq!(PqcSecurityLevel::default(), PqcSecurityLevel::Level5);
        let recipient = generate_agile_recipient_keypair(99, KemAlgorithm::MlKem1024).unwrap();
        let nil_id = "00000000-0000-0000-0000-000000000000";
        let aad = PayloadAadParams {
            ves_version: 1,
            tenant_id: nil_id,
            store_id: nil_id,
            event_id: nil_id,
            source_agent_id: nil_id,
            agent_key_id: 1,
            entity_type: "order",
            entity_id: "ORD-CNSA2",
            event_type: "order.created",
            created_at: "2026-12-02T00:00:00Z",
            payload_plain_hash: &[0u8; 32],
        };
        let payload = serde_json::json!({ "order": "ORD-CNSA2", "amount": "499.00" });
        let enc =
            encrypt_payload_cnsa2(&payload, &aad, std::slice::from_ref(&recipient.public)).unwrap();
        assert_eq!(enc.payload_encrypted["hpke"]["kdf"], "HKDF-SHA384");
        assert_eq!(enc.payload_encrypted["profile"], "cnsa-2.0");
        let computed_aad = compute_payload_aad(&PayloadAadParams {
            payload_plain_hash: &enc.payload_plain_hash,
            ..aad
        })
        .unwrap();
        let dec = decrypt_payload_cnsa2(
            &enc.payload_encrypted,
            &computed_aad,
            99,
            &recipient.private,
            &enc.payload_plain_hash,
        )
        .unwrap();
        assert_eq!(dec, payload);

        // Regression: rewriting unauthenticated `hpke.kdf` on an HKDF-SHA256 ML-KEM-1024
        // envelope must NOT bypass CNSA 2.0 KDF enforcement in `decrypt_payload_cnsa2`.
        let agile_enc = encrypt_payload_agile(&payload, &aad, &[recipient.public]).unwrap();
        let agile_aad = compute_payload_aad(&PayloadAadParams {
            payload_plain_hash: &agile_enc.payload_plain_hash,
            ..aad
        })
        .unwrap();
        let mut spoofed = agile_enc.payload_encrypted;
        spoofed["hpke"]["kdf"] = serde_json::json!("HKDF-SHA384");
        assert!(
            decrypt_payload_cnsa2(
                &spoofed,
                &agile_aad,
                99,
                &recipient.private,
                &agile_enc.payload_plain_hash,
            )
            .is_err(),
            "decrypt_payload_cnsa2 must reject mlkem1024+hkdf-sha256 even when hpke.kdf is spoofed"
        );
    }
}
