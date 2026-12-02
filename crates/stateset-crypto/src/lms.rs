//! Stateful hash-based Leighton-Micali Signatures (**LMS / LM-OTS**) per
//! **RFC 8554** and **NIST SP 800-208** for CNSA 2.0 software & firmware
//! root-of-trust signing.
//!
//! Pure `#![deny(unsafe_code)]` Rust implementation built solely on `SHA-256`
//! (`sha2::Sha256`) with zero lattice or classical elliptic-curve assumptions.
//!
//! Supported parameter sets:
//! - [`LmsAlgorithm::LmsSha256M32H5`] (`typecode = 0x0000_0005`, 32 one-time signatures)
//! - [`LmsAlgorithm::LmsSha256M32H10`] (`typecode = 0x0000_0006`, 1,024 one-time signatures)
//!
//! Paired with **`LMOTS_SHA256_N32_W4`** (`typecode = 0x0000_0003`, `n = 32`, `w = 4`,
//! `p = 67`, `ls = 4`).
//!
//! # Security Warning (Statefulness)
//!
//! Each leaf index `q` in an LMS tree MUST be used **at most once**. Signing
//! advances `next_leaf_index` monotonically and fails closed once `q >= 2^H`.
//! Callers persisting [`LmsPrivateKey`] MUST atomically persist the updated
//! `next_leaf_index` to durable storage **before** releasing the signature.

use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

use crate::CryptoError;

/// RFC 8554 `LMOTS_SHA256_N32_W4` algorithm typecode (`0x0000_0003`).
pub const LMOTS_SHA256_N32_W4_TYPECODE: u32 = 0x0000_0003;
/// RFC 8554 `LMS_SHA256_M32_H5` algorithm typecode (`0x0000_0005`, 32 signatures).
pub const LMS_SHA256_M32_H5_TYPECODE: u32 = 0x0000_0005;
/// RFC 8554 `LMS_SHA256_M32_H10` algorithm typecode (`0x0000_0006`, 1,024 signatures).
pub const LMS_SHA256_M32_H10_TYPECODE: u32 = 0x0000_0006;

/// Digest size `n = m = 32` bytes (`SHA-256`).
pub const LMS_HASH_LEN: usize = 32;
/// Key identifier `I` length (16 bytes per RFC 8554).
pub const LMS_ID_LEN: usize = 16;

// LMOTS_SHA256_N32_W4 parameters (RFC 8554 Section 4.1 / Table 1)
const W: usize = 4;
const W_STEPS: u8 = (1 << W) - 1; // 15
const P: usize = 67; // u = 64 nibbles of 32-byte hash + v = 3 nibbles of 12-bit checksum
const LS: u16 = 4; // left-shift for 16-bit checksum

// RFC 8554 Section 4 & 5 domain separation constants
const D_PBLC: [u8; 2] = [0x80, 0x80];
const D_MESG: [u8; 2] = [0x81, 0x81];
const D_LEAF: [u8; 2] = [0x82, 0x82];
const D_INTR: [u8; 2] = [0x83, 0x83];

/// Supported RFC 8554 / NIST SP 800-208 LMS parameter sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LmsAlgorithm {
    /// `LMS_SHA256_M32_H5` with `LMOTS_SHA256_N32_W4` (tree height 5, 32 one-time signatures).
    #[serde(rename = "lms-sha256-m32-h5")]
    LmsSha256M32H5,
    /// `LMS_SHA256_M32_H10` with `LMOTS_SHA256_N32_W4` (tree height 10, 1,024 one-time signatures).
    #[serde(rename = "lms-sha256-m32-h10")]
    LmsSha256M32H10,
}

impl LmsAlgorithm {
    /// Canonical wire identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LmsSha256M32H5 => "lms-sha256-m32-h5",
            Self::LmsSha256M32H10 => "lms-sha256-m32-h10",
        }
    }

    /// RFC 8554 32-bit LMS algorithm typecode.
    #[must_use]
    pub const fn typecode(self) -> u32 {
        match self {
            Self::LmsSha256M32H5 => LMS_SHA256_M32_H5_TYPECODE,
            Self::LmsSha256M32H10 => LMS_SHA256_M32_H10_TYPECODE,
        }
    }

    /// Merkle tree height `H`.
    #[must_use]
    pub const fn height(self) -> usize {
        match self {
            Self::LmsSha256M32H5 => 5,
            Self::LmsSha256M32H10 => 10,
        }
    }

    /// Total number of one-time signatures (`2^H`) supported by one keypair.
    #[must_use]
    pub const fn max_signatures(self) -> u32 {
        1u32 << self.height()
    }

    /// Resolve an LMS algorithm from its RFC 8554 32-bit typecode.
    #[must_use]
    pub const fn from_typecode(code: u32) -> Option<Self> {
        match code {
            LMS_SHA256_M32_H5_TYPECODE => Some(Self::LmsSha256M32H5),
            LMS_SHA256_M32_H10_TYPECODE => Some(Self::LmsSha256M32H10),
            _ => None,
        }
    }
}

/// RFC 8554 LMS public key (`typecode || ots_typecode || I || T[1]`, 56 bytes serialized).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LmsPublicKey {
    /// LMS tree parameter set.
    pub algorithm: LmsAlgorithm,
    /// 16-byte key identifier `I`.
    #[serde(with = "hex")]
    pub id: [u8; LMS_ID_LEN],
    /// 32-byte Merkle root `T[1]`.
    #[serde(with = "hex")]
    pub root: [u8; LMS_HASH_LEN],
}

impl LmsPublicKey {
    /// RFC 8554 canonical binary encoding (56 bytes).
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 56] {
        let mut out = [0u8; 56];
        out[0..4].copy_from_slice(&self.algorithm.typecode().to_be_bytes());
        out[4..8].copy_from_slice(&LMOTS_SHA256_N32_W4_TYPECODE.to_be_bytes());
        out[8..24].copy_from_slice(&self.id);
        out[24..56].copy_from_slice(&self.root);
        out
    }

    /// Parse an RFC 8554 56-byte binary LMS public key.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyLength`] or [`CryptoError::SignatureError`] if malformed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != 56 {
            return Err(CryptoError::SignatureError(format!(
                "invalid LMS public key length: expected 56, got {}",
                bytes.len()
            )));
        }
        let lms_tc = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let ots_tc = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if ots_tc != LMOTS_SHA256_N32_W4_TYPECODE {
            return Err(CryptoError::SignatureError(format!(
                "unsupported LM-OTS typecode: 0x{ots_tc:08x}"
            )));
        }
        let algorithm = LmsAlgorithm::from_typecode(lms_tc).ok_or_else(|| {
            CryptoError::SignatureError(format!("unsupported LMS typecode: 0x{lms_tc:08x}"))
        })?;
        let mut id = [0u8; LMS_ID_LEN];
        let mut root = [0u8; LMS_HASH_LEN];
        id.copy_from_slice(&bytes[8..24]);
        root.copy_from_slice(&bytes[24..56]);
        Ok(Self { algorithm, id, root })
    }
}

/// Stateful RFC 8554 LMS private key with zeroization on drop and redacted `Debug`.
#[derive(Clone, Serialize, Deserialize)]
pub struct LmsPrivateKey {
    /// LMS tree parameter set.
    pub algorithm: LmsAlgorithm,
    /// 16-byte key identifier `I`.
    #[serde(with = "hex")]
    pub id: [u8; LMS_ID_LEN],
    /// 32-byte master seed used to derive all `2^H` LM-OTS leaf secrets deterministically.
    #[serde(with = "hex")]
    pub seed: [u8; 32],
    /// Monotonically advancing next unused leaf index `q` (`0 <= q <= 2^H`).
    pub next_leaf_index: u32,
}

impl core::fmt::Debug for LmsPrivateKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LmsPrivateKey")
            .field("algorithm", &self.algorithm)
            .field("id", &hex::encode(self.id))
            .field("seed", &"<redacted>")
            .field("next_leaf_index", &self.next_leaf_index)
            .field("remaining_signatures", &self.remaining_signatures())
            .finish()
    }
}

impl PartialEq for LmsPrivateKey {
    fn eq(&self, other: &Self) -> bool {
        self.algorithm == other.algorithm
            && self.id == other.id
            && self.next_leaf_index == other.next_leaf_index
            && bool::from(self.seed.ct_eq(&other.seed))
    }
}

impl Eq for LmsPrivateKey {}

impl Drop for LmsPrivateKey {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

impl LmsPrivateKey {
    /// Number of remaining unused one-time signatures before this LMS key is exhausted.
    #[must_use]
    pub const fn remaining_signatures(&self) -> u32 {
        self.algorithm.max_signatures().saturating_sub(self.next_leaf_index)
    }
}

/// Complete LMS signing keypair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LmsKeypair {
    /// Public key (`T[1]` root + `I`).
    pub public: LmsPublicKey,
    /// Stateful private key.
    pub private: LmsPrivateKey,
}

/// RFC 8554 LMS signature (`q || lmots_sig || lms_typecode || auth_path`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LmsSignature {
    /// LMS parameter set.
    pub algorithm: LmsAlgorithm,
    /// Leaf index `q` used for this one-time signature.
    pub leaf_index: u32,
    /// 32-byte per-signature randomizer `C`.
    #[serde(with = "hex")]
    pub randomizer: [u8; LMS_HASH_LEN],
    /// `p = 67` LM-OTS hash-chain outputs `y[0..67]` (2,144 bytes).
    #[serde(with = "hex")]
    pub ots_y: Vec<u8>,
    /// `H` Merkle authentication path sibling hashes (`H * 32` bytes).
    #[serde(with = "hex")]
    pub auth_path: Vec<u8>,
}

impl LmsSignature {
    /// RFC 8554 canonical binary encoding (`4 + 4 + 32 + 67*32 + 4 + H*32` bytes).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out =
            Vec::with_capacity(4 + 4 + LMS_HASH_LEN + self.ots_y.len() + 4 + self.auth_path.len());
        out.extend_from_slice(&self.leaf_index.to_be_bytes());
        out.extend_from_slice(&LMOTS_SHA256_N32_W4_TYPECODE.to_be_bytes());
        out.extend_from_slice(&self.randomizer);
        out.extend_from_slice(&self.ots_y);
        out.extend_from_slice(&self.algorithm.typecode().to_be_bytes());
        out.extend_from_slice(&self.auth_path);
        out
    }

    /// Parse an RFC 8554 binary LMS signature.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::SignatureError`] if length or typecodes are invalid.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        let header_and_ots = 4 + 4 + LMS_HASH_LEN + P * LMS_HASH_LEN + 4;
        if bytes.len() < header_and_ots {
            return Err(CryptoError::SignatureError("LMS signature truncated".into()));
        }
        let leaf_index = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let ots_tc = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if ots_tc != LMOTS_SHA256_N32_W4_TYPECODE {
            return Err(CryptoError::SignatureError(format!(
                "unsupported LM-OTS typecode: 0x{ots_tc:08x}"
            )));
        }
        let mut randomizer = [0u8; LMS_HASH_LEN];
        randomizer.copy_from_slice(&bytes[8..40]);
        let ots_end = 40 + P * LMS_HASH_LEN;
        let ots_y = bytes[40..ots_end].to_vec();
        let lms_tc = u32::from_be_bytes([
            bytes[ots_end],
            bytes[ots_end + 1],
            bytes[ots_end + 2],
            bytes[ots_end + 3],
        ]);
        let algorithm = LmsAlgorithm::from_typecode(lms_tc).ok_or_else(|| {
            CryptoError::SignatureError(format!("unsupported LMS typecode: 0x{lms_tc:08x}"))
        })?;
        let expected_auth_len = algorithm.height() * LMS_HASH_LEN;
        let auth_path = bytes[ots_end + 4..].to_vec();
        if auth_path.len() != expected_auth_len {
            return Err(CryptoError::SignatureError(format!(
                "invalid LMS auth path length: expected {expected_auth_len}, got {}",
                auth_path.len()
            )));
        }
        Ok(Self { algorithm, leaf_index, randomizer, ots_y, auth_path })
    }
}

/// Derive secret chain start `x[i]` for leaf `q` per RFC 8554 Appendix A.
fn derive_ots_secret(
    seed: &[u8; 32],
    id: &[u8; LMS_ID_LEN],
    q: u32,
    i: u16,
) -> Zeroizing<[u8; 32]> {
    let mut hasher = Sha256::new();
    hasher.update(id);
    hasher.update(q.to_be_bytes());
    hasher.update(i.to_be_bytes());
    hasher.update([0xffu8]);
    hasher.update(seed);
    Zeroizing::new(hasher.finalize().into())
}

/// Advance an LM-OTS hash chain from step `start` to `end` (RFC 8554 Section 4.3).
fn ots_chain(
    id: &[u8; LMS_ID_LEN],
    q: u32,
    i: u16,
    initial: [u8; 32],
    start: u8,
    end: u8,
) -> [u8; 32] {
    let mut tmp = initial;
    for j in start..end {
        let mut hasher = Sha256::new();
        hasher.update(id);
        hasher.update(q.to_be_bytes());
        hasher.update(i.to_be_bytes());
        hasher.update([j]);
        hasher.update(tmp);
        tmp = hasher.finalize().into();
    }
    tmp
}

/// Compute the 16-bit Winternitz checksum `cksm(Q)` for `w = 4` (RFC 8554 Section 4.4).
fn lmots_checksum(q_hash: &[u8; 32]) -> u16 {
    let mut sum: u16 = 0;
    for &byte in q_hash {
        let hi = u16::from((byte >> 4) & 0x0f);
        let lo = u16::from(byte & 0x0f);
        sum = sum.wrapping_add(u16::from(W_STEPS) - hi);
        sum = sum.wrapping_add(u16::from(W_STEPS) - lo);
    }
    sum << LS
}

/// Extract the `i`-th 4-bit coefficient `coef(Q || cksm(Q), i, 4)` for `0 <= i < 67`.
const fn lmots_coef(q_hash: &[u8; 32], cksm: u16, i: usize) -> u8 {
    let cksm_bytes = cksm.to_be_bytes();
    let byte = if i < 64 { q_hash[i / 2] } else { cksm_bytes[(i - 64) / 2] };
    if i % 2 == 0 { (byte >> 4) & 0x0f } else { byte & 0x0f }
}

/// Compute the LM-OTS public key `K` for leaf `q`.
fn compute_lmots_public_key(seed: &[u8; 32], id: &[u8; LMS_ID_LEN], q: u32) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(id);
    hasher.update(q.to_be_bytes());
    hasher.update(D_PBLC);
    for i in 0..P {
        let i_u16 = u16::try_from(i).unwrap_or(0);
        let x = derive_ots_secret(seed, id, q, i_u16);
        let y_end = ots_chain(id, q, i_u16, *x, 0, W_STEPS);
        hasher.update(y_end);
    }
    hasher.finalize().into()
}

/// Hash a leaf `T[2^H + q] = SHA256(I || u32(r) || D_LEAF || K)`.
fn hash_leaf(id: &[u8; LMS_ID_LEN], node_num: u32, ots_pk: &[u8; 32]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(id);
    hasher.update(node_num.to_be_bytes());
    hasher.update(D_LEAF);
    hasher.update(ots_pk);
    hasher.finalize().into()
}

/// Hash an internal Merkle node `T[r] = SHA256(I || u32(r) || D_INTR || T[2r] || T[2r+1])`.
fn hash_internal(
    id: &[u8; LMS_ID_LEN],
    node_num: u32,
    left: &[u8; 32],
    right: &[u8; 32],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(id);
    hasher.update(node_num.to_be_bytes());
    hasher.update(D_INTR);
    hasher.update(left);
    hasher.update(right);
    hasher.finalize().into()
}

/// Build the full 1-indexed LMS Merkle tree (`tree[1]` is root `T[1]`).
fn build_lms_tree(
    algorithm: LmsAlgorithm,
    seed: &[u8; 32],
    id: &[u8; LMS_ID_LEN],
) -> Vec<[u8; 32]> {
    let leaves = 1usize << algorithm.height();
    let mut tree = vec![[0u8; 32]; leaves * 2];
    for q in 0..leaves {
        let q_u32 = u32::try_from(q).unwrap_or(0);
        let node_num = u32::try_from(leaves + q).unwrap_or(0);
        let ots_pk = compute_lmots_public_key(seed, id, q_u32);
        tree[leaves + q] = hash_leaf(id, node_num, &ots_pk);
    }
    for r in (1..leaves).rev() {
        let r_u32 = u32::try_from(r).unwrap_or(0);
        tree[r] = hash_internal(id, r_u32, &tree[2 * r], &tree[2 * r + 1]);
    }
    tree
}

/// Derive a deterministic RFC 8554 LMS keypair from `(seed, id)`.
#[must_use]
pub fn lms_keypair_from_seed(
    algorithm: LmsAlgorithm,
    seed: [u8; 32],
    id: [u8; LMS_ID_LEN],
) -> LmsKeypair {
    let tree = build_lms_tree(algorithm, &seed, &id);
    let root = tree[1];
    LmsKeypair {
        public: LmsPublicKey { algorithm, id, root },
        private: LmsPrivateKey { algorithm, id, seed, next_leaf_index: 0 },
    }
}

/// Generate a fresh random RFC 8554 / NIST SP 800-208 LMS keypair.
#[must_use]
pub fn generate_lms_keypair(algorithm: LmsAlgorithm) -> LmsKeypair {
    let mut rng = rand::thread_rng();
    let mut seed = Zeroizing::new([0u8; 32]);
    let mut id = [0u8; LMS_ID_LEN];
    rng.fill_bytes(seed.as_mut());
    rng.fill_bytes(&mut id);
    lms_keypair_from_seed(algorithm, *seed, id)
}

/// Sign `message` with a stateful RFC 8554 LMS private key, advancing
/// `private_key.next_leaf_index` by 1.
///
/// # Errors
///
/// Returns [`CryptoError::SignatureError`] if the LMS key has no unused leaves left.
pub fn lms_sign(
    message: &[u8],
    private_key: &mut LmsPrivateKey,
) -> Result<LmsSignature, CryptoError> {
    let max = private_key.algorithm.max_signatures();
    if private_key.next_leaf_index >= max {
        return Err(CryptoError::SignatureError(format!(
            "LMS signing key {} exhausted (used all {max} one-time leaves)",
            private_key.algorithm.as_str()
        )));
    }
    let q = private_key.next_leaf_index;
    // Advance state BEFORE generating the signature so errors can never repeat `q`.
    private_key.next_leaf_index = q.saturating_add(1);

    let mut randomizer = [0u8; LMS_HASH_LEN];
    rand::thread_rng().fill_bytes(&mut randomizer);

    // Q = SHA256(I || u32(q) || D_MESG || C || message)
    let mut q_hasher = Sha256::new();
    q_hasher.update(private_key.id);
    q_hasher.update(q.to_be_bytes());
    q_hasher.update(D_MESG);
    q_hasher.update(randomizer);
    q_hasher.update(message);
    let q_hash: [u8; 32] = q_hasher.finalize().into();
    let cksm = lmots_checksum(&q_hash);

    let mut ots_y = Vec::with_capacity(P * LMS_HASH_LEN);
    for i in 0..P {
        let i_u16 = u16::try_from(i).unwrap_or(0);
        let a = lmots_coef(&q_hash, cksm, i);
        let x = derive_ots_secret(&private_key.seed, &private_key.id, q, i_u16);
        let y = ots_chain(&private_key.id, q, i_u16, *x, 0, a);
        ots_y.extend_from_slice(&y);
    }

    let tree = build_lms_tree(private_key.algorithm, &private_key.seed, &private_key.id);
    let h = private_key.algorithm.height();
    let mut auth_path = Vec::with_capacity(h * LMS_HASH_LEN);
    let mut node = (1usize << h) + usize::try_from(q).unwrap_or(0);
    for _ in 0..h {
        let sibling = node ^ 1;
        auth_path.extend_from_slice(&tree[sibling]);
        node >>= 1;
    }

    Ok(LmsSignature {
        algorithm: private_key.algorithm,
        leaf_index: q,
        randomizer,
        ots_y,
        auth_path,
    })
}

/// Verify an RFC 8554 / NIST SP 800-208 LMS signature against `message` and `public_key`.
#[must_use]
pub fn lms_verify(message: &[u8], signature: &LmsSignature, public_key: &LmsPublicKey) -> bool {
    if signature.algorithm != public_key.algorithm {
        return false;
    }
    let h = public_key.algorithm.height();
    if signature.leaf_index >= public_key.algorithm.max_signatures()
        || signature.ots_y.len() != P * LMS_HASH_LEN
        || signature.auth_path.len() != h * LMS_HASH_LEN
    {
        return false;
    }

    let q = signature.leaf_index;
    let mut q_hasher = Sha256::new();
    q_hasher.update(public_key.id);
    q_hasher.update(q.to_be_bytes());
    q_hasher.update(D_MESG);
    q_hasher.update(signature.randomizer);
    q_hasher.update(message);
    let q_hash: [u8; 32] = q_hasher.finalize().into();
    let cksm = lmots_checksum(&q_hash);

    // Reconstruct candidate LM-OTS public key Kc
    let mut kc_hasher = Sha256::new();
    kc_hasher.update(public_key.id);
    kc_hasher.update(q.to_be_bytes());
    kc_hasher.update(D_PBLC);
    for i in 0..P {
        let i_u16 = u16::try_from(i).unwrap_or(0);
        let a = lmots_coef(&q_hash, cksm, i);
        let mut y = [0u8; 32];
        y.copy_from_slice(&signature.ots_y[i * 32..(i + 1) * 32]);
        let z = ots_chain(&public_key.id, q, i_u16, y, a, W_STEPS);
        kc_hasher.update(z);
    }
    let kc: [u8; 32] = kc_hasher.finalize().into();

    // Climb the Merkle authentication path to candidate root Tc
    let mut node_num = (1u32 << h) + q;
    let mut tmp = hash_leaf(&public_key.id, node_num, &kc);
    for level in 0..h {
        let mut sibling = [0u8; 32];
        sibling.copy_from_slice(&signature.auth_path[level * 32..(level + 1) * 32]);
        let parent = node_num >> 1;
        tmp = if node_num % 2 == 1 {
            hash_internal(&public_key.id, parent, &sibling, &tmp)
        } else {
            hash_internal(&public_key.id, parent, &tmp, &sibling)
        };
        node_num = parent;
    }

    bool::from(tmp.ct_eq(&public_key.root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lms_h5_keygen_sign_verify_and_tamper_rejection() {
        let mut kp = generate_lms_keypair(LmsAlgorithm::LmsSha256M32H5);
        assert_eq!(kp.private.remaining_signatures(), 32);

        // Binary public key roundtrip (56 bytes per RFC 8554).
        let pub_bytes = kp.public.to_bytes();
        assert_eq!(pub_bytes.len(), 56);
        assert_eq!(LmsPublicKey::from_bytes(&pub_bytes).unwrap(), kp.public);

        // Sign multiple sequential artifacts and verify monotonic state advance.
        for idx in 0..3u32 {
            let msg = format!("stateset-icommerce release artifact #{idx}");
            let sig = lms_sign(msg.as_bytes(), &mut kp.private).unwrap();
            assert_eq!(sig.leaf_index, idx);
            assert_eq!(kp.private.next_leaf_index, idx + 1);
            assert!(lms_verify(msg.as_bytes(), &sig, &kp.public));

            // Binary signature roundtrip.
            let sig_bytes = sig.to_bytes();
            let decoded = LmsSignature::from_bytes(&sig_bytes).unwrap();
            assert!(lms_verify(msg.as_bytes(), &decoded, &kp.public));

            // Wrong message fails.
            assert!(!lms_verify(b"tampered artifact", &sig, &kp.public));

            // Tampered auth path fails.
            let mut bad_path = sig.clone();
            bad_path.auth_path[0] ^= 0x01;
            assert!(!lms_verify(msg.as_bytes(), &bad_path, &kp.public));

            // Tampered OTS chain fails.
            let mut bad_ots = sig;
            bad_ots.ots_y[0] ^= 0x80;
            assert!(!lms_verify(msg.as_bytes(), &bad_ots, &kp.public));
        }

        // Exhaustion protection: fast-forward to max leaves and ensure refusal.
        kp.private.next_leaf_index = 32;
        assert_eq!(kp.private.remaining_signatures(), 0);
        assert!(lms_sign(b"must fail", &mut kp.private).is_err());
    }
}
