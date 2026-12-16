//! PQC-Strict Operations (ML-DSA-65 only, ML-KEM-768 only).
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]
// The `#[napi]` free functions here are reached only through napi's
// registration, which rustc cannot see from inside a private module.
#![allow(dead_code)]

use super::*;

// =============================================================================
// PQC-Strict Operations (ML-DSA-65 only, ML-KEM-768 only)
// =============================================================================

#[napi(object)]
pub struct StrictSigningKeypairOutput {
    pub ml_dsa_65_public_key: Buffer,
    pub ml_dsa_65_seed: Buffer,
}

#[napi(object)]
pub struct StrictRecipientKeypairOutput {
    pub kid: u32,
    pub ml_kem_768_public_key: Buffer,
    pub ml_kem_768_seed: Buffer,
}

#[napi(object)]
pub struct StrictRecipientPrivateKeyInput {
    pub ml_kem_768_seed: Buffer,
}

#[napi(object)]
pub struct StrictRecipientPublicKeyInput {
    pub kid: u32,
    pub ml_kem_768_public_key: Buffer,
}

#[napi(object)]
pub struct StrictEncryptionResultOutput {
    pub payload_encrypted_json: String,
    pub salt: Buffer,
    pub payload_plain_hash: Buffer,
    pub payload_cipher_hash: Buffer,
}

/// Generate an ML-DSA-65-only signing keypair for PQC-strict mode.
#[napi]
pub fn ves_strict_generate_signing_keypair() -> Result<StrictSigningKeypairOutput> {
    guard(|| {
        let keypair = stateset_crypto::pqc::generate_strict_signing_keypair()
            .map_err(|e| wrap(ErrCode::Internal, "Strict signing key generation failed", e))?;

        Ok(StrictSigningKeypairOutput {
            ml_dsa_65_public_key: Buffer::from(keypair.public.ml_dsa_65_public_key.as_slice()),
            ml_dsa_65_seed: Buffer::from(keypair.private.ml_dsa_65_seed.as_slice()),
        })
    })
}

/// Sign a 32-byte hash with ML-DSA-65 only (PQC-strict mode).
#[napi]
pub fn ves_strict_sign_event_hash(hash: Buffer, ml_dsa_65_seed: Buffer) -> Result<Buffer> {
    guard(|| {
        if hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "Hash must be 32 bytes"));
        }
        if ml_dsa_65_seed.len() != 32 {
            return Err(coded(ErrCode::Validation, "ML-DSA-65 seed must be 32 bytes"));
        }

        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(hash.as_ref());
        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(ml_dsa_65_seed.as_ref());

        let signature = stateset_crypto::pqc::strict_sign_event_hash(
            &hash_arr,
            &stateset_crypto::pqc::StrictSigningPrivateKey { ml_dsa_65_seed: seed_arr },
        )
        .map_err(|e| wrap(ErrCode::Internal, "Strict signing failed", e))?;

        Ok(Buffer::from(signature))
    })
}

/// Verify a 32-byte hash with ML-DSA-65 only (PQC-strict mode).
#[napi]
pub fn ves_strict_verify_event_signature(
    hash: Buffer,
    ml_dsa_65_signature: Buffer,
    ml_dsa_65_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        if hash.len() != 32 {
            return Ok(false);
        }

        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(hash.as_ref());

        Ok(stateset_crypto::pqc::strict_verify_event_signature(
            &hash_arr,
            ml_dsa_65_signature.as_ref(),
            &stateset_crypto::pqc::StrictSigningPublicKey {
                ml_dsa_65_public_key: ml_dsa_65_public_key.as_ref().to_vec(),
            },
        ))
    })
}

/// Generate an ML-KEM-768-only recipient keypair for PQC-strict mode.
#[napi]
pub fn ves_strict_generate_recipient_keypair(kid: u32) -> Result<StrictRecipientKeypairOutput> {
    guard(|| {
        let keypair = stateset_crypto::pqc::generate_strict_recipient_keypair(kid)
            .map_err(|e| wrap(ErrCode::Internal, "Strict recipient key generation failed", e))?;

        Ok(StrictRecipientKeypairOutput {
            kid: keypair.public.kid,
            ml_kem_768_public_key: Buffer::from(keypair.public.ml_kem_768_public_key.as_slice()),
            ml_kem_768_seed: Buffer::from(keypair.private.ml_kem_768_seed.as_slice()),
        })
    })
}

/// Encrypt a JSON payload using ML-KEM-768-only recipient wrapping (PQC-strict).
#[napi]
pub fn ves_strict_encrypt_payload(
    payload_json: String,
    aad_params: HybridPayloadAadParamsInput,
    recipients: Vec<StrictRecipientPublicKeyInput>,
) -> Result<StrictEncryptionResultOutput> {
    guard(|| {
        if aad_params.payload_plain_hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "payload_plain_hash must be 32 bytes"));
        }

        let payload: serde_json::Value = serde_json::from_str(&payload_json)
            .map_err(|e| wrap(ErrCode::Validation, "Invalid payload JSON", e))?;

        let mut payload_plain_hash = [0u8; 32];
        payload_plain_hash.copy_from_slice(aad_params.payload_plain_hash.as_ref());

        let recipient_keys: Vec<stateset_crypto::pqc::StrictRecipientPublicKey> = recipients
            .into_iter()
            .map(|r| stateset_crypto::pqc::StrictRecipientPublicKey {
                kid: r.kid,
                ml_kem_768_public_key: r.ml_kem_768_public_key.as_ref().to_vec(),
            })
            .collect();

        let aad = stateset_crypto::hash::PayloadAadParams {
            ves_version: aad_params.ves_version,
            tenant_id: &aad_params.tenant_id,
            store_id: &aad_params.store_id,
            event_id: &aad_params.event_id,
            source_agent_id: &aad_params.source_agent_id,
            agent_key_id: aad_params.agent_key_id,
            entity_type: &aad_params.entity_type,
            entity_id: &aad_params.entity_id,
            event_type: &aad_params.event_type,
            created_at: &aad_params.created_at,
            payload_plain_hash: &payload_plain_hash,
        };

        let encrypted =
            stateset_crypto::pqc::encrypt_payload_strict(&payload, &aad, &recipient_keys)
                .map_err(|e| wrap(ErrCode::Internal, "Strict payload encryption failed", e))?;

        Ok(StrictEncryptionResultOutput {
            payload_encrypted_json: serde_json::to_string(&encrypted.payload_encrypted)
                .map_err(|e| wrap(ErrCode::Internal, "Failed to serialize", e))?,
            salt: Buffer::from(encrypted.salt.as_slice()),
            payload_plain_hash: Buffer::from(encrypted.payload_plain_hash.as_slice()),
            payload_cipher_hash: Buffer::from(encrypted.payload_cipher_hash.as_slice()),
        })
    })
}

/// Decrypt a JSON payload using ML-KEM-768-only recipient wrapping (PQC-strict).
#[napi]
pub fn ves_strict_decrypt_payload(
    payload_encrypted_json: String,
    payload_aad: Buffer,
    recipient_kid: u32,
    recipient_private_key: StrictRecipientPrivateKeyInput,
    expected_plain_hash: Buffer,
) -> Result<String> {
    guard(|| {
        if payload_aad.len() != 32 {
            return Err(coded(ErrCode::Validation, "payload_aad must be 32 bytes"));
        }
        if recipient_private_key.ml_kem_768_seed.len() != 64 {
            return Err(coded(ErrCode::Validation, "ml_kem_768_seed must be 64 bytes"));
        }
        if expected_plain_hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "expected_plain_hash must be 32 bytes"));
        }

        let payload_encrypted: serde_json::Value = serde_json::from_str(&payload_encrypted_json)
            .map_err(|e| wrap(ErrCode::Validation, "Invalid encrypted payload JSON", e))?;

        let mut aad_arr = [0u8; 32];
        aad_arr.copy_from_slice(payload_aad.as_ref());
        let mut seed = [0u8; 64];
        seed.copy_from_slice(recipient_private_key.ml_kem_768_seed.as_ref());
        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(expected_plain_hash.as_ref());

        let decrypted = stateset_crypto::pqc::decrypt_payload_strict(
            &payload_encrypted,
            &aad_arr,
            recipient_kid,
            &stateset_crypto::pqc::StrictRecipientPrivateKey { ml_kem_768_seed: seed },
            &hash_arr,
        )
        .map_err(|e| wrap(ErrCode::Internal, "Strict payload decryption failed", e))?;

        serde_json::to_string(&decrypted)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to serialize", e))
    })
}

/// Generate a hybrid signing proof-of-possession bundle.
#[napi]
pub fn ves_hybrid_generate_signing_pop(
    ed25519_private_key: Buffer,
    ml_dsa_65_seed: Buffer,
    ed25519_public_key: Buffer,
    ml_dsa_65_public_key: Buffer,
) -> Result<HybridSignatureBundleOutput> {
    guard(|| {
        if ed25519_private_key.len() != 32
            || ml_dsa_65_seed.len() != 32
            || ed25519_public_key.len() != 32
        {
            return Err(coded(ErrCode::Validation, "Key sizes invalid"));
        }

        let mut ed_priv = [0u8; 32];
        ed_priv.copy_from_slice(ed25519_private_key.as_ref());
        let mut ml_seed = [0u8; 32];
        ml_seed.copy_from_slice(ml_dsa_65_seed.as_ref());
        let mut ed_pub = [0u8; 32];
        ed_pub.copy_from_slice(ed25519_public_key.as_ref());

        let keypair = stateset_crypto::pqc::HybridSigningKeypair {
            public: stateset_crypto::pqc::HybridSigningPublicKey {
                ed25519_public_key: ed_pub,
                ml_dsa_65_public_key: ml_dsa_65_public_key.as_ref().to_vec(),
            },
            private: stateset_crypto::pqc::HybridSigningPrivateKey {
                ed25519_private_key: ed_priv,
                ml_dsa_65_seed: ml_seed,
            },
        };

        let pop = stateset_crypto::pqc::generate_hybrid_signing_pop(&keypair)
            .map_err(|e| wrap(ErrCode::Internal, "PoP generation failed", e))?;

        Ok(HybridSignatureBundleOutput {
            ed25519_signature: Buffer::from(pop.ed25519_signature.as_slice()),
            ml_dsa_65_signature: Buffer::from(pop.ml_dsa_65_signature.as_slice()),
        })
    })
}

/// Verify a hybrid signing proof-of-possession bundle.
#[napi]
pub fn ves_hybrid_verify_signing_pop(
    ed25519_signature: Buffer,
    ml_dsa_65_signature: Buffer,
    ed25519_public_key: Buffer,
    ml_dsa_65_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        if ed25519_signature.len() != 64 || ed25519_public_key.len() != 32 {
            return Ok(false);
        }

        let mut ed_sig = [0u8; 64];
        ed_sig.copy_from_slice(ed25519_signature.as_ref());
        let mut ed_pub = [0u8; 32];
        ed_pub.copy_from_slice(ed25519_public_key.as_ref());

        Ok(stateset_crypto::pqc::verify_hybrid_signing_pop(
            &stateset_crypto::pqc::HybridSignatureBundle {
                ed25519_signature: ed_sig,
                ml_dsa_65_signature: ml_dsa_65_signature.as_ref().to_vec(),
            },
            &stateset_crypto::pqc::HybridSigningPublicKey {
                ed25519_public_key: ed_pub,
                ml_dsa_65_public_key: ml_dsa_65_public_key.as_ref().to_vec(),
            },
        ))
    })
}

/// Generate a PQC-strict signing proof-of-possession.
#[napi]
pub fn ves_strict_generate_signing_pop(
    ml_dsa_65_seed: Buffer,
    ml_dsa_65_public_key: Buffer,
) -> Result<Buffer> {
    guard(|| {
        if ml_dsa_65_seed.len() != 32 {
            return Err(coded(ErrCode::Validation, "ML-DSA-65 seed must be 32 bytes"));
        }
        let mut seed = [0u8; 32];
        seed.copy_from_slice(ml_dsa_65_seed.as_ref());

        let keypair = stateset_crypto::pqc::StrictSigningKeypair {
            public: stateset_crypto::pqc::StrictSigningPublicKey {
                ml_dsa_65_public_key: ml_dsa_65_public_key.as_ref().to_vec(),
            },
            private: stateset_crypto::pqc::StrictSigningPrivateKey { ml_dsa_65_seed: seed },
        };

        let pop = stateset_crypto::pqc::generate_strict_signing_pop(&keypair)
            .map_err(|e| wrap(ErrCode::Internal, "Strict PoP generation failed", e))?;
        Ok(Buffer::from(pop))
    })
}

/// Verify a PQC-strict signing proof-of-possession.
#[napi]
pub fn ves_strict_verify_signing_pop(
    ml_dsa_65_signature: Buffer,
    ml_dsa_65_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        Ok(stateset_crypto::pqc::verify_strict_signing_pop(
            ml_dsa_65_signature.as_ref(),
            &stateset_crypto::pqc::StrictSigningPublicKey {
                ml_dsa_65_public_key: ml_dsa_65_public_key.as_ref().to_vec(),
            },
        ))
    })
}

/// Encrypt a buffer with AES-256-GCM
///
/// Returns nonce (12 bytes) || ciphertext || tag (16 bytes)
#[napi]
pub fn aes_gcm_encrypt(plaintext: Buffer, key: Buffer, aad: Buffer) -> Result<Buffer> {
    guard(|| {
        use aes_gcm::aead::Aead;
        use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};

        if key.len() != 32 {
            return Err(coded(ErrCode::Validation, "Key must be 32 bytes"));
        }

        let aes_key = Key::<Aes256Gcm>::from_slice(key.as_ref());
        let cipher = Aes256Gcm::new(aes_key);

        let mut nonce_bytes = [0u8; 12];
        use rand::RngCore;
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let payload = aes_gcm::aead::Payload { msg: plaintext.as_ref(), aad: aad.as_ref() };
        let ciphertext_tag = cipher
            .encrypt(nonce, payload)
            .map_err(|e| wrap(ErrCode::Internal, "Encryption failed", e))?;

        let mut result = Vec::with_capacity(12 + ciphertext_tag.len());
        result.extend_from_slice(&nonce_bytes);
        result.extend_from_slice(&ciphertext_tag);
        Ok(Buffer::from(result))
    })
}

/// Decrypt a buffer with AES-256-GCM
///
/// Input: nonce (12 bytes) || ciphertext || tag (16 bytes)
#[napi]
pub fn aes_gcm_decrypt(encrypted: Buffer, key: Buffer, aad: Buffer) -> Result<Buffer> {
    guard(|| {
        use aes_gcm::aead::Aead;
        use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};

        if key.len() != 32 {
            return Err(coded(ErrCode::Validation, "Key must be 32 bytes"));
        }
        if encrypted.len() < 28 {
            return Err(coded(
                ErrCode::Validation,
                "Encrypted data too short (need at least nonce + tag)",
            ));
        }

        let nonce = Nonce::from_slice(&encrypted[..12]);
        let ciphertext_tag = &encrypted[12..];

        let aes_key = Key::<Aes256Gcm>::from_slice(key.as_ref());
        let cipher = Aes256Gcm::new(aes_key);

        let payload = aes_gcm::aead::Payload { msg: ciphertext_tag, aad: aad.as_ref() };
        let plaintext = cipher
            .decrypt(nonce, payload)
            .map_err(|e| wrap(ErrCode::Internal, "Decryption failed", e))?;

        Ok(Buffer::from(plaintext))
    })
}

/// Compute Merkle root from an array of 32-byte leaf hashes
#[napi]
pub fn merkle_root(leaves: Vec<Buffer>) -> Result<Buffer> {
    guard(|| {
        let leaf_arrays: std::result::Result<Vec<[u8; 32]>, _> = leaves
            .iter()
            .map(|b| {
                if b.len() != 32 {
                    Err(coded(ErrCode::Validation, "Each leaf must be 32 bytes"))
                } else {
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(b.as_ref());
                    Ok(arr)
                }
            })
            .collect();

        let leaf_arrays = leaf_arrays?;
        let root = stateset_crypto::merkle::compute_merkle_root(&leaf_arrays);
        Ok(Buffer::from(root.as_slice()))
    })
}

// =============================================================================
// Crypto-Agile PQC Operations (ML-DSA-65/87, ML-KEM-768/1024, SLH-DSA-SHA2-128s)
// =============================================================================

#[napi(object)]
pub struct AgileSigningKeypairOutput {
    pub algorithm: String,
    pub ed25519_public_key: Option<Buffer>,
    pub ed25519_private_key: Option<Buffer>,
    pub pq_public_key: Buffer,
    pub pq_seed: Buffer,
}

#[napi(object)]
pub struct AgileSignatureBundleOutput {
    pub algorithm: String,
    pub ed25519_signature: Option<Buffer>,
    pub pq_signature: Buffer,
}

#[napi(object)]
pub struct AgileRecipientKeypairOutput {
    pub kid: u32,
    pub algorithm: String,
    pub x25519_public_key: Option<Buffer>,
    pub x25519_private_key: Option<Buffer>,
    pub pq_public_key: Buffer,
    pub pq_seed: Buffer,
}

#[napi(object)]
pub struct AgileRecipientPublicKeyInput {
    pub kid: u32,
    pub algorithm: String,
    pub x25519_public_key: Option<Buffer>,
    pub pq_public_key: Buffer,
}

#[napi(object)]
pub struct AgileRecipientPrivateKeyInput {
    pub algorithm: String,
    pub x25519_private_key: Option<Buffer>,
    pub pq_seed: Buffer,
}

#[napi(object)]
pub struct AgileEncryptionResultOutput {
    pub algorithm: String,
    pub payload_encrypted_json: String,
    pub salt: Buffer,
    pub payload_plain_hash: Buffer,
    pub payload_cipher_hash: Buffer,
}

#[napi(object)]
pub struct BatchRootSigningParamsInput {
    pub tenant_id: String,
    pub store_id: String,
    pub batch_id: String,
    pub merkle_root: Buffer,
    pub previous_root: Option<Buffer>,
    pub start_sequence: i64,
    pub end_sequence: i64,
    pub event_count: u32,
}

fn parse_opt_array_32(buf: Option<&Buffer>, field: &str) -> Result<Option<[u8; 32]>> {
    match buf {
        None => Ok(None),
        Some(b) => {
            if b.len() != 32 {
                return Err(coded(ErrCode::Validation, format!("{field} must be 32 bytes")));
            }
            let mut arr = [0u8; 32];
            arr.copy_from_slice(b.as_ref());
            Ok(Some(arr))
        }
    }
}

fn parse_opt_array_64(buf: Option<&Buffer>, field: &str) -> Result<Option<[u8; 64]>> {
    match buf {
        None => Ok(None),
        Some(b) => {
            if b.len() != 64 {
                return Err(coded(ErrCode::Validation, format!("{field} must be 64 bytes")));
            }
            let mut arr = [0u8; 64];
            arr.copy_from_slice(b.as_ref());
            Ok(Some(arr))
        }
    }
}

fn parse_sig_alg(algorithm: &str) -> Result<stateset_crypto::pqc::SignatureAlgorithm> {
    algorithm
        .parse::<stateset_crypto::pqc::SignatureAlgorithm>()
        .map_err(|e| wrap(ErrCode::Validation, "Unsupported signature algorithm", e))
}

fn parse_kem_alg(algorithm: &str) -> Result<stateset_crypto::pqc::KemAlgorithm> {
    algorithm
        .parse::<stateset_crypto::pqc::KemAlgorithm>()
        .map_err(|e| wrap(ErrCode::Validation, "Unsupported KEM algorithm", e))
}

/// Generate a crypto-agile signing keypair (`ed25519`, `mldsa65`, `ed25519+mldsa65`,
/// `mldsa87`, `ed25519+mldsa87`, `slh-dsa-sha2-128s`, `ed25519+slh-dsa-sha2-128s`).
#[napi]
pub fn ves_agile_generate_signing_keypair(algorithm: String) -> Result<AgileSigningKeypairOutput> {
    guard(|| {
        let alg = parse_sig_alg(&algorithm)?;
        let kp = stateset_crypto::pqc::generate_agile_signing_keypair(alg)
            .map_err(|e| wrap(ErrCode::Internal, "Agile signing key generation failed", e))?;
        Ok(AgileSigningKeypairOutput {
            algorithm: alg.as_str().to_string(),
            ed25519_public_key: kp.public.ed25519_public_key.map(|k| Buffer::from(k.as_slice())),
            ed25519_private_key: kp.private.ed25519_private_key.map(|k| Buffer::from(k.as_slice())),
            pq_public_key: Buffer::from(kp.public.pq_public_key.as_slice()),
            pq_seed: Buffer::from(kp.private.pq_seed.as_slice()),
        })
    })
}

/// Sign a 32-byte hash with a crypto-agile signing private key.
#[napi]
pub fn ves_agile_sign_event_hash(
    algorithm: String,
    hash: Buffer,
    ed25519_private_key: Option<Buffer>,
    pq_seed: Buffer,
) -> Result<AgileSignatureBundleOutput> {
    guard(|| {
        if hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "Hash must be 32 bytes"));
        }
        let alg = parse_sig_alg(&algorithm)?;
        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(hash.as_ref());
        let ed_priv = parse_opt_array_32(ed25519_private_key.as_ref(), "ed25519_private_key")?;
        let priv_key = stateset_crypto::pqc::AgileSigningPrivateKey {
            algorithm: alg,
            ed25519_private_key: ed_priv,
            pq_seed: pq_seed.as_ref().to_vec(),
        };
        let sig = stateset_crypto::pqc::agile_sign_event_hash(&hash_arr, &priv_key)
            .map_err(|e| wrap(ErrCode::Internal, "Agile signing failed", e))?;
        Ok(AgileSignatureBundleOutput {
            algorithm: sig.algorithm.as_str().to_string(),
            ed25519_signature: sig.ed25519_signature.map(|s| Buffer::from(s.as_slice())),
            pq_signature: Buffer::from(sig.pq_signature.as_slice()),
        })
    })
}

/// Verify a 32-byte hash against a crypto-agile signature bundle and public key.
#[napi]
pub fn ves_agile_verify_event_signature(
    algorithm: String,
    hash: Buffer,
    ed25519_signature: Option<Buffer>,
    pq_signature: Buffer,
    ed25519_public_key: Option<Buffer>,
    pq_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        if hash.len() != 32 {
            return Ok(false);
        }
        let Ok(alg) = parse_sig_alg(&algorithm) else {
            return Ok(false);
        };
        let Ok(ed_sig) = parse_opt_array_64(ed25519_signature.as_ref(), "ed25519_signature") else {
            return Ok(false);
        };
        let Ok(ed_pub) = parse_opt_array_32(ed25519_public_key.as_ref(), "ed25519_public_key")
        else {
            return Ok(false);
        };
        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(hash.as_ref());

        let sig = stateset_crypto::pqc::AgileSignatureBundle {
            algorithm: alg,
            ed25519_signature: ed_sig,
            pq_signature: pq_signature.as_ref().to_vec(),
        };
        let pk = stateset_crypto::pqc::AgileSigningPublicKey {
            algorithm: alg,
            ed25519_public_key: ed_pub,
            pq_public_key: pq_public_key.as_ref().to_vec(),
        };
        Ok(stateset_crypto::pqc::agile_verify_event_signature(&hash_arr, &sig, &pk))
    })
}

/// Sign a full 48-byte CNSA 2.0 `SHA-384` digest with a crypto-agile signing private key
/// (zero 32-byte truncation — preserves full 192-bit quantum collision resistance).
#[napi]
pub fn ves_agile_sign_sha384_digest(
    algorithm: String,
    digest: Buffer,
    ed25519_private_key: Option<Buffer>,
    pq_seed: Buffer,
) -> Result<AgileSignatureBundleOutput> {
    guard(|| {
        if digest.len() != 48 {
            return Err(coded(ErrCode::Validation, "SHA-384 digest must be exactly 48 bytes"));
        }
        let alg = parse_sig_alg(&algorithm)?;
        let mut digest_arr = [0u8; 48];
        digest_arr.copy_from_slice(digest.as_ref());
        let ed_priv = parse_opt_array_32(ed25519_private_key.as_ref(), "ed25519_private_key")?;
        let priv_key = stateset_crypto::pqc::AgileSigningPrivateKey {
            algorithm: alg,
            ed25519_private_key: ed_priv,
            pq_seed: pq_seed.as_ref().to_vec(),
        };
        let sig = stateset_crypto::pqc::agile_sign_sha384_digest(&digest_arr, &priv_key)
            .map_err(|e| wrap(ErrCode::Internal, "Agile SHA-384 signing failed", e))?;
        Ok(AgileSignatureBundleOutput {
            algorithm: sig.algorithm.as_str().to_string(),
            ed25519_signature: sig.ed25519_signature.map(|s| Buffer::from(s.as_slice())),
            pq_signature: Buffer::from(sig.pq_signature.as_slice()),
        })
    })
}

/// Verify a full 48-byte CNSA 2.0 `SHA-384` digest against a crypto-agile signature bundle and public key.
#[napi]
pub fn ves_agile_verify_sha384_digest(
    algorithm: String,
    digest: Buffer,
    ed25519_signature: Option<Buffer>,
    pq_signature: Buffer,
    ed25519_public_key: Option<Buffer>,
    pq_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        if digest.len() != 48 {
            return Ok(false);
        }
        let Ok(alg) = parse_sig_alg(&algorithm) else {
            return Ok(false);
        };
        let Ok(ed_sig) = parse_opt_array_64(ed25519_signature.as_ref(), "ed25519_signature") else {
            return Ok(false);
        };
        let Ok(ed_pub) = parse_opt_array_32(ed25519_public_key.as_ref(), "ed25519_public_key")
        else {
            return Ok(false);
        };
        let mut digest_arr = [0u8; 48];
        digest_arr.copy_from_slice(digest.as_ref());

        let sig = stateset_crypto::pqc::AgileSignatureBundle {
            algorithm: alg,
            ed25519_signature: ed_sig,
            pq_signature: pq_signature.as_ref().to_vec(),
        };
        let pk = stateset_crypto::pqc::AgileSigningPublicKey {
            algorithm: alg,
            ed25519_public_key: ed_pub,
            pq_public_key: pq_public_key.as_ref().to_vec(),
        };
        Ok(stateset_crypto::pqc::agile_verify_sha384_digest(&digest_arr, &sig, &pk))
    })
}

/// Generate a proof-of-possession signature bundle for an agile signing keypair.
#[napi]
pub fn ves_agile_generate_signing_pop(
    algorithm: String,
    ed25519_private_key: Option<Buffer>,
    pq_seed: Buffer,
    ed25519_public_key: Option<Buffer>,
    pq_public_key: Buffer,
) -> Result<AgileSignatureBundleOutput> {
    guard(|| {
        let alg = parse_sig_alg(&algorithm)?;
        let ed_priv = parse_opt_array_32(ed25519_private_key.as_ref(), "ed25519_private_key")?;
        let ed_pub = parse_opt_array_32(ed25519_public_key.as_ref(), "ed25519_public_key")?;
        let keypair = stateset_crypto::pqc::AgileSigningKeypair {
            public: stateset_crypto::pqc::AgileSigningPublicKey {
                algorithm: alg,
                ed25519_public_key: ed_pub,
                pq_public_key: pq_public_key.as_ref().to_vec(),
            },
            private: stateset_crypto::pqc::AgileSigningPrivateKey {
                algorithm: alg,
                ed25519_private_key: ed_priv,
                pq_seed: pq_seed.as_ref().to_vec(),
            },
        };
        let pop = stateset_crypto::pqc::agile_generate_signing_pop(&keypair)
            .map_err(|e| wrap(ErrCode::Internal, "Agile PoP generation failed", e))?;
        Ok(AgileSignatureBundleOutput {
            algorithm: pop.algorithm.as_str().to_string(),
            ed25519_signature: pop.ed25519_signature.map(|s| Buffer::from(s.as_slice())),
            pq_signature: Buffer::from(pop.pq_signature.as_slice()),
        })
    })
}

/// Verify a proof-of-possession signature bundle for an agile signing public key.
#[napi]
pub fn ves_agile_verify_signing_pop(
    algorithm: String,
    ed25519_signature: Option<Buffer>,
    pq_signature: Buffer,
    ed25519_public_key: Option<Buffer>,
    pq_public_key: Buffer,
) -> Result<bool> {
    guard(|| {
        let Ok(alg) = parse_sig_alg(&algorithm) else {
            return Ok(false);
        };
        let Ok(ed_sig) = parse_opt_array_64(ed25519_signature.as_ref(), "ed25519_signature") else {
            return Ok(false);
        };
        let Ok(ed_pub) = parse_opt_array_32(ed25519_public_key.as_ref(), "ed25519_public_key")
        else {
            return Ok(false);
        };
        let pop = stateset_crypto::pqc::AgileSignatureBundle {
            algorithm: alg,
            ed25519_signature: ed_sig,
            pq_signature: pq_signature.as_ref().to_vec(),
        };
        let pk = stateset_crypto::pqc::AgileSigningPublicKey {
            algorithm: alg,
            ed25519_public_key: ed_pub,
            pq_public_key: pq_public_key.as_ref().to_vec(),
        };
        Ok(stateset_crypto::pqc::agile_verify_signing_pop(&pop, &pk))
    })
}

/// Generate a crypto-agile recipient KEM keypair (`mlkem768`, `x25519+mlkem768`,
/// `mlkem1024`, `x25519+mlkem1024`).
#[napi]
pub fn ves_agile_generate_recipient_keypair(
    kid: u32,
    algorithm: String,
) -> Result<AgileRecipientKeypairOutput> {
    guard(|| {
        let alg = parse_kem_alg(&algorithm)?;
        let kp = stateset_crypto::pqc::generate_agile_recipient_keypair(kid, alg)
            .map_err(|e| wrap(ErrCode::Internal, "Agile recipient key generation failed", e))?;
        Ok(AgileRecipientKeypairOutput {
            kid: kp.public.kid,
            algorithm: alg.as_str().to_string(),
            x25519_public_key: kp.public.x25519_public_key.map(|k| Buffer::from(k.as_slice())),
            x25519_private_key: kp.private.x25519_private_key.map(|k| Buffer::from(k.as_slice())),
            pq_public_key: Buffer::from(kp.public.pq_public_key.as_slice()),
            pq_seed: Buffer::from(kp.private.pq_seed.as_slice()),
        })
    })
}

/// Encrypt a JSON payload using crypto-agile PQ or hybrid KEM recipient wrapping.
#[napi]
pub fn ves_agile_encrypt_payload(
    payload_json: String,
    aad_params: HybridPayloadAadParamsInput,
    recipients: Vec<AgileRecipientPublicKeyInput>,
) -> Result<AgileEncryptionResultOutput> {
    agile_encrypt_payload(payload_json, aad_params, recipients, false)
}

/// Encrypt a JSON payload for the CNSA 2.0 profile: `ML-KEM-1024` recipients with
/// no classical share, wrapped with `HKDF-SHA384` and `AES-256-GCM`.
///
/// Rejects any other recipient algorithm, including `x25519+mlkem1024`.
#[napi]
pub fn ves_cnsa2_encrypt_payload(
    payload_json: String,
    aad_params: HybridPayloadAadParamsInput,
    recipients: Vec<AgileRecipientPublicKeyInput>,
) -> Result<AgileEncryptionResultOutput> {
    agile_encrypt_payload(payload_json, aad_params, recipients, true)
}

fn agile_encrypt_payload(
    payload_json: String,
    aad_params: HybridPayloadAadParamsInput,
    recipients: Vec<AgileRecipientPublicKeyInput>,
    cnsa2: bool,
) -> Result<AgileEncryptionResultOutput> {
    guard(|| {
        if aad_params.payload_plain_hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "payload_plain_hash must be 32 bytes"));
        }
        let payload: serde_json::Value = serde_json::from_str(&payload_json)
            .map_err(|e| wrap(ErrCode::Validation, "Invalid payload JSON", e))?;
        let mut payload_plain_hash = [0u8; 32];
        payload_plain_hash.copy_from_slice(aad_params.payload_plain_hash.as_ref());

        let mut recipient_keys = Vec::with_capacity(recipients.len());
        for r in recipients {
            let alg = parse_kem_alg(&r.algorithm)?;
            let x25519_public_key =
                parse_opt_array_32(r.x25519_public_key.as_ref(), "x25519_public_key")?;
            recipient_keys.push(stateset_crypto::pqc::AgileRecipientPublicKey {
                kid: r.kid,
                algorithm: alg,
                x25519_public_key,
                pq_public_key: r.pq_public_key.as_ref().to_vec(),
            });
        }

        let aad = stateset_crypto::hash::PayloadAadParams {
            ves_version: aad_params.ves_version,
            tenant_id: &aad_params.tenant_id,
            store_id: &aad_params.store_id,
            event_id: &aad_params.event_id,
            source_agent_id: &aad_params.source_agent_id,
            agent_key_id: aad_params.agent_key_id,
            entity_type: &aad_params.entity_type,
            entity_id: &aad_params.entity_id,
            event_type: &aad_params.event_type,
            created_at: &aad_params.created_at,
            payload_plain_hash: &payload_plain_hash,
        };

        let encrypted = if cnsa2 {
            stateset_crypto::pqc::encrypt_payload_cnsa2(&payload, &aad, &recipient_keys)
                .map_err(|e| wrap(ErrCode::Validation, "CNSA 2.0 payload encryption failed", e))?
        } else {
            stateset_crypto::pqc::encrypt_payload_agile(&payload, &aad, &recipient_keys)
                .map_err(|e| wrap(ErrCode::Internal, "Agile payload encryption failed", e))?
        };

        Ok(AgileEncryptionResultOutput {
            algorithm: encrypted.algorithm.as_str().to_string(),
            payload_encrypted_json: serde_json::to_string(&encrypted.payload_encrypted)
                .map_err(|e| wrap(ErrCode::Internal, "Failed to serialize", e))?,
            salt: Buffer::from(encrypted.salt.as_slice()),
            payload_plain_hash: Buffer::from(encrypted.payload_plain_hash.as_slice()),
            payload_cipher_hash: Buffer::from(encrypted.payload_cipher_hash.as_slice()),
        })
    })
}

/// Decrypt a crypto-agile encrypted payload (`enc_version` 2, 3, or 4).
#[napi]
pub fn ves_agile_decrypt_payload(
    payload_encrypted_json: String,
    payload_aad: Buffer,
    recipient_kid: u32,
    recipient_private_key: AgileRecipientPrivateKeyInput,
    expected_plain_hash: Buffer,
) -> Result<String> {
    agile_decrypt_payload(
        payload_encrypted_json,
        payload_aad,
        recipient_kid,
        recipient_private_key,
        expected_plain_hash,
        false,
    )
}

/// Decrypt a payload under the CNSA 2.0 profile. Refuses any envelope that is not
/// `ML-KEM-1024` with no classical share and `HKDF-SHA384`, so a weaker envelope
/// addressed to the same key cannot be accepted.
#[napi]
pub fn ves_cnsa2_decrypt_payload(
    payload_encrypted_json: String,
    payload_aad: Buffer,
    recipient_kid: u32,
    recipient_private_key: AgileRecipientPrivateKeyInput,
    expected_plain_hash: Buffer,
) -> Result<String> {
    agile_decrypt_payload(
        payload_encrypted_json,
        payload_aad,
        recipient_kid,
        recipient_private_key,
        expected_plain_hash,
        true,
    )
}

fn agile_decrypt_payload(
    payload_encrypted_json: String,
    payload_aad: Buffer,
    recipient_kid: u32,
    recipient_private_key: AgileRecipientPrivateKeyInput,
    expected_plain_hash: Buffer,
    cnsa2: bool,
) -> Result<String> {
    guard(|| {
        if payload_aad.len() != 32 {
            return Err(coded(ErrCode::Validation, "payload_aad must be 32 bytes"));
        }
        if expected_plain_hash.len() != 32 {
            return Err(coded(ErrCode::Validation, "expected_plain_hash must be 32 bytes"));
        }
        let alg = parse_kem_alg(&recipient_private_key.algorithm)?;
        let x25519_private_key = parse_opt_array_32(
            recipient_private_key.x25519_private_key.as_ref(),
            "x25519_private_key",
        )?;
        let payload_encrypted: serde_json::Value = serde_json::from_str(&payload_encrypted_json)
            .map_err(|e| wrap(ErrCode::Validation, "Invalid encrypted payload JSON", e))?;

        let mut aad_arr = [0u8; 32];
        aad_arr.copy_from_slice(payload_aad.as_ref());
        let mut hash_arr = [0u8; 32];
        hash_arr.copy_from_slice(expected_plain_hash.as_ref());

        let priv_key = stateset_crypto::pqc::AgileRecipientPrivateKey {
            algorithm: alg,
            x25519_private_key,
            pq_seed: recipient_private_key.pq_seed.as_ref().to_vec(),
        };

        let decrypted = if cnsa2 {
            stateset_crypto::pqc::decrypt_payload_cnsa2(
                &payload_encrypted,
                &aad_arr,
                recipient_kid,
                &priv_key,
                &hash_arr,
            )
            .map_err(|e| wrap(ErrCode::Internal, "CNSA 2.0 payload decryption failed", e))?
        } else {
            stateset_crypto::pqc::decrypt_payload_agile(
                &payload_encrypted,
                &aad_arr,
                recipient_kid,
                &priv_key,
                &hash_arr,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Agile payload decryption failed", e))?
        };

        serde_json::to_string(&decrypted)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to serialize", e))
    })
}

/// Sign a sequencer batch commitment Merkle root (supports hash-based `SLH-DSA-SHA2-128s`
/// for PQ hard finality).
#[napi]
pub fn ves_sign_batch_commitment_root(
    params: BatchRootSigningParamsInput,
    algorithm: String,
    ed25519_private_key: Option<Buffer>,
    pq_seed: Buffer,
) -> Result<AgileSignatureBundleOutput> {
    guard(|| {
        if params.merkle_root.len() != 32 {
            return Err(coded(ErrCode::Validation, "merkle_root must be 32 bytes"));
        }
        if params.start_sequence < 0 || params.end_sequence < 0 {
            return Err(coded(ErrCode::Validation, "sequence numbers must be non-negative"));
        }
        let mut merkle_root = [0u8; 32];
        merkle_root.copy_from_slice(params.merkle_root.as_ref());
        let prev_root = parse_opt_array_32(params.previous_root.as_ref(), "previous_root")?;

        let alg = parse_sig_alg(&algorithm)?;
        let ed_priv = parse_opt_array_32(ed25519_private_key.as_ref(), "ed25519_private_key")?;
        let priv_key = stateset_crypto::pqc::AgileSigningPrivateKey {
            algorithm: alg,
            ed25519_private_key: ed_priv,
            pq_seed: pq_seed.as_ref().to_vec(),
        };

        let root_params = stateset_crypto::pqc::BatchRootSigningParams {
            tenant_id: &params.tenant_id,
            store_id: &params.store_id,
            batch_id: &params.batch_id,
            merkle_root: &merkle_root,
            previous_root: prev_root.as_ref(),
            start_sequence: params.start_sequence as u64,
            end_sequence: params.end_sequence as u64,
            event_count: params.event_count,
        };
        let sig = stateset_crypto::pqc::sign_batch_commitment_root(&root_params, &priv_key)
            .map_err(|e| wrap(ErrCode::Internal, "Batch root signing failed", e))?;

        Ok(AgileSignatureBundleOutput {
            algorithm: sig.algorithm.as_str().to_string(),
            ed25519_signature: sig.ed25519_signature.map(|s| Buffer::from(s.as_slice())),
            pq_signature: Buffer::from(sig.pq_signature.as_slice()),
        })
    })
}

/// Verify a sequencer batch commitment Merkle root signature.
/// Set `requireHashBased: true` to enforce FIPS 205 `SLH-DSA` (zero lattice assumptions).
#[napi]
pub fn ves_verify_batch_commitment_root(
    params: BatchRootSigningParamsInput,
    algorithm: String,
    ed25519_signature: Option<Buffer>,
    pq_signature: Buffer,
    ed25519_public_key: Option<Buffer>,
    pq_public_key: Buffer,
    require_hash_based: Option<bool>,
) -> Result<bool> {
    guard(|| {
        if params.merkle_root.len() != 32 || params.start_sequence < 0 || params.end_sequence < 0 {
            return Ok(false);
        }
        let Ok(alg) = parse_sig_alg(&algorithm) else {
            return Ok(false);
        };
        let Ok(prev_root) = parse_opt_array_32(params.previous_root.as_ref(), "previous_root")
        else {
            return Ok(false);
        };
        let Ok(ed_sig) = parse_opt_array_64(ed25519_signature.as_ref(), "ed25519_signature") else {
            return Ok(false);
        };
        let Ok(ed_pub) = parse_opt_array_32(ed25519_public_key.as_ref(), "ed25519_public_key")
        else {
            return Ok(false);
        };
        let mut merkle_root = [0u8; 32];
        merkle_root.copy_from_slice(params.merkle_root.as_ref());

        let root_params = stateset_crypto::pqc::BatchRootSigningParams {
            tenant_id: &params.tenant_id,
            store_id: &params.store_id,
            batch_id: &params.batch_id,
            merkle_root: &merkle_root,
            previous_root: prev_root.as_ref(),
            start_sequence: params.start_sequence as u64,
            end_sequence: params.end_sequence as u64,
            event_count: params.event_count,
        };
        let sig = stateset_crypto::pqc::AgileSignatureBundle {
            algorithm: alg,
            ed25519_signature: ed_sig,
            pq_signature: pq_signature.as_ref().to_vec(),
        };
        let pk = stateset_crypto::pqc::AgileSigningPublicKey {
            algorithm: alg,
            ed25519_public_key: ed_pub,
            pq_public_key: pq_public_key.as_ref().to_vec(),
        };

        if require_hash_based.unwrap_or(false) {
            Ok(stateset_crypto::pqc::verify_batch_commitment_root_hash_based(
                &root_params,
                &sig,
                &pk,
            ))
        } else {
            Ok(stateset_crypto::pqc::verify_batch_commitment_root(&root_params, &sig, &pk))
        }
    })
}

/// Derive a deterministic ML-DSA-87 public key from a 32-byte seed (test vectors).
#[napi]
pub fn ves_test_vector_ml_dsa_87_public_key(seed: Buffer) -> Result<Buffer> {
    guard(|| {
        if seed.len() != 32 {
            return Err(coded(ErrCode::Validation, "Seed must be 32 bytes"));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(seed.as_ref());
        Ok(Buffer::from(stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(&arr)))
    })
}

/// Derive a deterministic ML-KEM-1024 public key from a 64-byte seed (test vectors).
#[napi]
pub fn ves_test_vector_ml_kem_1024_public_key(seed: Buffer) -> Result<Buffer> {
    guard(|| {
        if seed.len() != 64 {
            return Err(coded(ErrCode::Validation, "Seed must be 64 bytes"));
        }
        let mut arr = [0u8; 64];
        arr.copy_from_slice(seed.as_ref());
        Ok(Buffer::from(stateset_crypto::pqc::test_vector_ml_kem_1024_public_key(&arr)))
    })
}

/// Derive a deterministic SLH-DSA-SHA2-128s public key from a 48-byte seed (test vectors).
#[napi]
pub fn ves_test_vector_slh_dsa_sha2_128s_public_key(seed: Buffer) -> Result<Buffer> {
    guard(|| {
        if seed.len() != 48 {
            return Err(coded(ErrCode::Validation, "Seed must be 48 bytes"));
        }
        let mut arr = [0u8; 48];
        arr.copy_from_slice(seed.as_ref());
        Ok(Buffer::from(stateset_crypto::pqc::test_vector_slh_dsa_sha2_128s_public_key(&arr)))
    })
}
