//! Ruby runtime bindings for the v1 supported surface.

use magnus::{
    Error, IntoValue, RArray, RHash, RString, Ruby, Symbol, exception, function, method, prelude::*,
};
use std::sync::{Arc, Mutex};

// =============================================================================
// Cross-binding crypto primitives
// =============================================================================
//
// Thin magnus wrappers over the `stateset-crypto` Rust crate so the Ruby
// binding can verify the language-neutral test corpus at
// `bindings/test-vectors/v1.json`. Counterparts in every wired binding.
// Errors raise `StateSet::CryptoError` (subclass of `StandardError`).

fn crypto_jcs_canonicalize(json_str: String) -> Result<RString, Error> {
    let value: serde_json::Value = serde_json::from_str(&json_str)
        .map_err(|e| Error::new(magnus::exception::arg_error(), format!("invalid JSON: {e}")))?;
    let canonical =
        ::stateset_crypto::canonicalize::canonicalize_json_bytes(&value).map_err(|e| {
            Error::new(magnus::exception::runtime_error(), format!("canonicalize: {e}"))
        })?;
    Ok(RString::from_slice(&canonical))
}

fn crypto_payload_plain_hash(json_str: String, salt: Option<RString>) -> Result<RString, Error> {
    let value: serde_json::Value = serde_json::from_str(&json_str)
        .map_err(|e| Error::new(magnus::exception::arg_error(), format!("invalid JSON: {e}")))?;
    let salt_arr = match salt {
        None => None,
        Some(rs) => {
            let bytes = unsafe { rs.as_slice() };
            if bytes.len() != 16 {
                return Err(Error::new(
                    magnus::exception::arg_error(),
                    format!("salt must be exactly 16 bytes, got {}", bytes.len()),
                ));
            }
            let mut buf = [0_u8; 16];
            buf.copy_from_slice(bytes);
            Some(buf)
        }
    };
    let digest = ::stateset_crypto::hash::compute_payload_plain_hash(&value, salt_arr.as_ref())
        .map_err(|e| {
            Error::new(magnus::exception::runtime_error(), format!("payload_plain_hash: {e}"))
        })?;
    Ok(RString::from_slice(&digest))
}

fn crypto_merkle_root(leaves: RArray) -> Result<RString, Error> {
    let len = leaves.len();
    let mut typed: Vec<[u8; 32]> = Vec::with_capacity(len);
    for i in 0..len {
        let val = leaves.entry::<RString>(i as isize)?;
        let bytes = unsafe { val.as_slice() };
        if bytes.len() != 32 {
            return Err(Error::new(
                magnus::exception::arg_error(),
                format!("leaf {i} must be 32 bytes, got {}", bytes.len()),
            ));
        }
        let mut buf = [0_u8; 32];
        buf.copy_from_slice(bytes);
        typed.push(buf);
    }
    let root = ::stateset_crypto::merkle::compute_merkle_root(&typed);
    Ok(RString::from_slice(&root))
}

fn parse_ruby_security_policy(
    policy: &str,
) -> Result<::stateset_crypto::state_proof::StateProofSecurityPolicy, Error> {
    policy.parse().map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("invalid security policy: {e}"))
    })
}

fn parse_ruby_threshold(required_threshold: i64) -> Result<usize, Error> {
    usize::try_from(required_threshold).map_err(|_| {
        Error::new(
            magnus::exception::arg_error(),
            "required_threshold must be a non-negative integer",
        )
    })
}

fn crypto_verify_state_proof(proof_json: String) -> Result<String, Error> {
    let proof: ::stateset_crypto::state_proof::VerifiableStateProof =
        serde_json::from_str(&proof_json).map_err(|e| {
            Error::new(magnus::exception::arg_error(), format!("invalid state proof JSON: {e}"))
        })?;
    let report = ::stateset_crypto::state_proof::verify_state_proof_offline(&proof);
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_signed_state_proof(
    signed_json: String,
    public_key_hex: String,
) -> Result<String, Error> {
    let signed: ::stateset_crypto::state_proof::SignedStateProof =
        serde_json::from_str(&signed_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid signed state proof JSON: {e}"),
            )
        })?;
    let report = ::stateset_crypto::state_proof::verify_signed_state_proof_ed25519_hex(
        &signed,
        &public_key_hex,
    )
    .map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("verify_signed_state_proof: {e}"))
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_signed_state_proof_mldsa87(
    signed_json: String,
    mldsa87_public_key_hex: String,
) -> Result<String, Error> {
    let signed: ::stateset_crypto::state_proof::SignedStateProof =
        serde_json::from_str(&signed_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid signed state proof JSON: {e}"),
            )
        })?;
    let report = ::stateset_crypto::state_proof::verify_signed_state_proof_mldsa87_hex(
        &signed,
        &mldsa87_public_key_hex,
    )
    .map_err(|e| {
        Error::new(
            magnus::exception::arg_error(),
            format!("verify_signed_state_proof_mldsa87: {e}"),
        )
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_signed_state_proof_mldsa87_with_policy(
    signed_json: String,
    mldsa87_public_key_hex: String,
    policy: String,
) -> Result<String, Error> {
    let signed: ::stateset_crypto::state_proof::SignedStateProof =
        serde_json::from_str(&signed_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid signed state proof JSON: {e}"),
            )
        })?;
    let parsed_policy = parse_ruby_security_policy(&policy)?;
    let report = ::stateset_crypto::state_proof::verify_signed_state_proof_mldsa87_hex_with_policy(
        &signed,
        &mldsa87_public_key_hex,
        parsed_policy,
    )
    .map_err(|e| {
        Error::new(
            magnus::exception::arg_error(),
            format!("verify_signed_state_proof_mldsa87_with_policy: {e}"),
        )
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_signed_state_proof_hybrid(
    signed_json: String,
    ed25519_public_key_hex: String,
    mldsa87_public_key_hex: String,
) -> Result<String, Error> {
    let signed: ::stateset_crypto::state_proof::SignedStateProof =
        serde_json::from_str(&signed_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid signed state proof JSON: {e}"),
            )
        })?;
    let report =
        ::stateset_crypto::state_proof::verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
            &signed,
            &ed25519_public_key_hex,
            &mldsa87_public_key_hex,
        )
        .map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("verify_signed_state_proof_hybrid: {e}"),
            )
        })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_signed_state_proof_hybrid_with_policy(
    signed_json: String,
    ed25519_public_key_hex: String,
    mldsa87_public_key_hex: String,
    policy: String,
) -> Result<String, Error> {
    let signed: ::stateset_crypto::state_proof::SignedStateProof =
        serde_json::from_str(&signed_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid signed state proof JSON: {e}"),
            )
        })?;
    let parsed_policy = parse_ruby_security_policy(&policy)?;
    let report = ::stateset_crypto::state_proof::verify_signed_state_proof_hybrid_hex_with_policy(
        &signed,
        &ed25519_public_key_hex,
        &mldsa87_public_key_hex,
        parsed_policy,
    )
    .map_err(|e| {
        Error::new(
            magnus::exception::arg_error(),
            format!("verify_signed_state_proof_hybrid_with_policy: {e}"),
        )
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize state proof verification: {e}"),
        )
    })
}

fn crypto_verify_quorum_state_proof(
    quorum_json: String,
    trusted_keys_json: String,
    required_threshold: i64,
) -> Result<String, Error> {
    let quorum: ::stateset_crypto::state_proof::QuorumSignedStateProof =
        serde_json::from_str(&quorum_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid quorum state proof JSON: {e}"),
            )
        })?;
    let trusted_keys: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&trusted_keys_json).map_err(|e| {
            Error::new(magnus::exception::arg_error(), format!("invalid trusted keys JSON: {e}"))
        })?;
    let threshold = parse_ruby_threshold(required_threshold)?;
    let report = ::stateset_crypto::state_proof::verify_quorum_signed_state_proof_ed25519_hex(
        &quorum,
        &trusted_keys,
        threshold,
    )
    .map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("verify_quorum_state_proof: {e}"))
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize quorum verification: {e}"),
        )
    })
}

fn crypto_verify_quorum_state_proof_with_policy(
    quorum_json: String,
    trusted_pqc_keys_json: String,
    required_threshold: i64,
    policy: String,
) -> Result<String, Error> {
    let quorum: ::stateset_crypto::state_proof::QuorumSignedStateProof =
        serde_json::from_str(&quorum_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid quorum state proof JSON: {e}"),
            )
        })?;
    let trusted_keys: std::collections::BTreeMap<
        String,
        ::stateset_crypto::state_proof::QuorumTrustedKey,
    > = serde_json::from_str(&trusted_pqc_keys_json).map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("invalid trusted_pqc_keys JSON: {e}"))
    })?;
    let threshold = parse_ruby_threshold(required_threshold)?;
    let parsed_policy = parse_ruby_security_policy(&policy)?;
    let report = ::stateset_crypto::state_proof::verify_quorum_state_proof_with_policy(
        &quorum,
        &trusted_keys,
        threshold,
        parsed_policy,
    )
    .map_err(|e| {
        Error::new(
            magnus::exception::arg_error(),
            format!("verify_quorum_state_proof_with_policy: {e}"),
        )
    })?;
    serde_json::to_string(&report).map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize quorum verification: {e}"),
        )
    })
}

fn crypto_verify_pq_finality_checkpoint(
    checkpoint_json: String,
    policy_json: String,
) -> Result<String, Error> {
    use std::fmt::Write as _;

    let checkpoint: ::stateset_crypto::pq_finality::PqFinalityCheckpoint =
        serde_json::from_str(&checkpoint_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid PQ finality checkpoint JSON: {e}"),
            )
        })?;
    let policy: ::stateset_crypto::pq_finality::PqFinalityPolicy =
        serde_json::from_str(&policy_json).map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid PQ finality policy JSON: {e}"),
            )
        })?;
    let verdict =
        ::stateset_crypto::pq_finality::verify_pq_finality_checkpoint(&checkpoint, &policy)
            .map_err(|e| {
                Error::new(
                    magnus::exception::arg_error(),
                    format!("verify_pq_finality_checkpoint: {e}"),
                )
            })?;
    let mut checkpoint_sha384 = String::with_capacity(96);
    for byte in verdict.checkpoint_sha384 {
        let _ = write!(&mut checkpoint_sha384, "{byte:02x}");
    }
    let verified_witnesses: Vec<String> = verdict.verified_witnesses.into_iter().collect();
    let mut verified_families: Vec<String> = verdict
        .verified_families
        .iter()
        .map(|f| match f {
            ::stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice => {
                "module-lattice".to_string()
            }
            ::stateset_crypto::pq_finality::PqWitnessFamily::HashBased => "hash-based".to_string(),
        })
        .collect();
    verified_families.sort();
    let mut errors = Vec::new();
    if policy.quorum_threshold == 0 {
        errors.push("policy quorum_threshold must be >= 1".to_string());
    }
    if checkpoint.start_sequence > checkpoint.end_sequence {
        errors.push(format!(
            "checkpoint start_sequence ({}) exceeds end_sequence ({})",
            checkpoint.start_sequence, checkpoint.end_sequence
        ));
    }
    if verified_witnesses.len() < policy.quorum_threshold {
        errors.push(format!(
            "insufficient valid PQ finality witnesses: got {}, required {}",
            verified_witnesses.len(),
            policy.quorum_threshold
        ));
    }
    if policy.require_dual_family
        && (!verdict
            .verified_families
            .contains(&::stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice)
            || !verdict
                .verified_families
                .contains(&::stateset_crypto::pq_finality::PqWitnessFamily::HashBased))
    {
        errors.push(format!(
            "dual-family PQ finality requirement not met: observed [{}], required both module-lattice and hash-based",
            verified_families.join(", ")
        ));
    }
    serde_json::to_string(&serde_json::json!({
        "finalized": verdict.finalized,
        "checkpoint_sha384": checkpoint_sha384,
        "epoch": checkpoint.epoch,
        "start_sequence": checkpoint.start_sequence,
        "end_sequence": checkpoint.end_sequence,
        "quorum_threshold": policy.quorum_threshold,
        "require_dual_family": policy.require_dual_family,
        "verified_witnesses": verified_witnesses,
        "verified_families": verified_families,
        "errors": errors,
    }))
    .map_err(|e| {
        Error::new(
            magnus::exception::runtime_error(),
            format!("serialize PQ finality verification: {e}"),
        )
    })
}

fn ruby_encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn ruby_decode_hex(raw: &str, field: &str) -> Result<Vec<u8>, Error> {
    let s = raw.trim().strip_prefix("0x").unwrap_or_else(|| raw.trim());
    if s.len() % 2 != 0 {
        return Err(Error::new(
            magnus::exception::arg_error(),
            format!("{field} must have even hex length"),
        ));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        let byte = u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| {
            Error::new(magnus::exception::arg_error(), format!("{field} contains invalid hex"))
        })?;
        out.push(byte);
    }
    Ok(out)
}

fn crypto_generate_mlkem1024_keypair(kid: i64) -> Result<String, Error> {
    let kid_u32 = u32::try_from(kid).map_err(|_| {
        Error::new(magnus::exception::arg_error(), "kid must be a non-negative u32 integer")
    })?;
    let kp = ::stateset_crypto::pqc::generate_agile_recipient_keypair(
        kid_u32,
        ::stateset_crypto::pqc::KemAlgorithm::MlKem1024,
    )
    .map_err(|e| Error::new(magnus::exception::runtime_error(), e.to_string()))?;
    serde_json::to_string(&serde_json::json!({
        "kid": kp.public.kid,
        "algorithm": "mlkem1024",
        "pq_public_key_hex": ruby_encode_hex(&kp.public.pq_public_key),
        "pq_seed_hex": ruby_encode_hex(&kp.private.pq_seed),
    }))
    .map_err(|e| Error::new(magnus::exception::runtime_error(), e.to_string()))
}

fn crypto_encrypt_payload_cnsa2(
    payload_json: String,
    aad_params_json: String,
    recipients_json: String,
) -> Result<String, Error> {
    let payload: serde_json::Value = serde_json::from_str(&payload_json).map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("invalid payload JSON: {e}"))
    })?;
    let aad_in: serde_json::Value = serde_json::from_str(&aad_params_json).map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("invalid aad_params JSON: {e}"))
    })?;
    let rec_list: Vec<serde_json::Value> = serde_json::from_str(&recipients_json).map_err(|e| {
        Error::new(magnus::exception::arg_error(), format!("invalid recipients JSON: {e}"))
    })?;

    let mut recipients = Vec::with_capacity(rec_list.len());
    for r in rec_list {
        let kid =
            u32::try_from(r["kid"].as_u64().ok_or_else(|| {
                Error::new(magnus::exception::arg_error(), "missing recipient kid")
            })?)
            .map_err(|_| {
                Error::new(magnus::exception::arg_error(), "recipient kid out of u32 range")
            })?;
        let alg_str = r["algorithm"].as_str().ok_or_else(|| {
            Error::new(magnus::exception::arg_error(), "missing recipient algorithm")
        })?;
        let algorithm: ::stateset_crypto::pqc::KemAlgorithm = alg_str.parse().map_err(|e| {
            Error::new(magnus::exception::arg_error(), format!("invalid KEM algorithm: {e}"))
        })?;
        let pq_public_key = ruby_decode_hex(
            r["pq_public_key_hex"].as_str().ok_or_else(|| {
                Error::new(magnus::exception::arg_error(), "missing pq_public_key_hex")
            })?,
            "pq_public_key_hex",
        )?;
        let x25519_public_key = match r["x25519_public_key_hex"].as_str() {
            Some(h) if !h.trim().is_empty() => {
                let arr: [u8; 32] =
                    ruby_decode_hex(h, "x25519_public_key_hex")?.try_into().map_err(|_| {
                        Error::new(
                            magnus::exception::arg_error(),
                            "x25519_public_key_hex must be 32 bytes",
                        )
                    })?;
                Some(arr)
            }
            _ => None,
        };
        recipients.push(::stateset_crypto::pqc::AgileRecipientPublicKey {
            kid,
            algorithm,
            x25519_public_key,
            pq_public_key,
        });
    }

    let get_str = |key: &str| -> Result<&str, Error> {
        aad_in[key].as_str().ok_or_else(|| {
            Error::new(magnus::exception::arg_error(), format!("missing aad_params.{key}"))
        })
    };
    let ves_version = u32::try_from(aad_in["ves_version"].as_u64().unwrap_or(1))
        .map_err(|_| Error::new(magnus::exception::arg_error(), "ves_version out of u32 range"))?;
    let agent_key_id = u32::try_from(aad_in["agent_key_id"].as_u64().unwrap_or(1))
        .map_err(|_| Error::new(magnus::exception::arg_error(), "agent_key_id out of u32 range"))?;
    let zero_hash = [0u8; 32];
    let aad_params = ::stateset_crypto::hash::PayloadAadParams {
        ves_version,
        tenant_id: get_str("tenant_id")?,
        store_id: get_str("store_id")?,
        event_id: get_str("event_id")?,
        source_agent_id: get_str("source_agent_id")?,
        agent_key_id,
        entity_type: get_str("entity_type")?,
        entity_id: get_str("entity_id")?,
        event_type: get_str("event_type")?,
        created_at: get_str("created_at")?,
        payload_plain_hash: &zero_hash,
    };
    let encrypted =
        ::stateset_crypto::pqc::encrypt_payload_cnsa2(&payload, &aad_params, &recipients)
            .map_err(|e| Error::new(magnus::exception::arg_error(), e.to_string()))?;
    let actual_aad =
        ::stateset_crypto::hash::compute_payload_aad(&::stateset_crypto::hash::PayloadAadParams {
            payload_plain_hash: &encrypted.payload_plain_hash,
            ..aad_params
        })
        .map_err(|e| Error::new(magnus::exception::runtime_error(), e.to_string()))?;

    serde_json::to_string(&serde_json::json!({
        "algorithm": encrypted.algorithm.as_str(),
        "profile": "cnsa-2.0",
        "payload_encrypted": encrypted.payload_encrypted,
        "payload_plain_hash_hex": ruby_encode_hex(&encrypted.payload_plain_hash),
        "payload_cipher_hash_hex": ruby_encode_hex(&encrypted.payload_cipher_hash),
        "payload_aad_hex": ruby_encode_hex(&actual_aad),
    }))
    .map_err(|e| Error::new(magnus::exception::runtime_error(), e.to_string()))
}

fn crypto_decrypt_payload_cnsa2(
    payload_encrypted_json: String,
    aad_hex: String,
    recipient_kid: i64,
    pq_seed_hex: String,
    expected_plain_hash_hex: String,
) -> Result<String, Error> {
    let kid_u32 = u32::try_from(recipient_kid).map_err(|_| {
        Error::new(magnus::exception::arg_error(), "recipient_kid must be a non-negative u32")
    })?;
    let payload_encrypted: serde_json::Value = serde_json::from_str(&payload_encrypted_json)
        .map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("invalid payload_encrypted JSON: {e}"),
            )
        })?;
    let aad: [u8; 32] = ruby_decode_hex(&aad_hex, "aad_hex")?
        .try_into()
        .map_err(|_| Error::new(magnus::exception::arg_error(), "aad_hex must be 32 bytes"))?;
    let plain_hash: [u8; 32] = ruby_decode_hex(
        &expected_plain_hash_hex,
        "expected_plain_hash_hex",
    )?
    .try_into()
    .map_err(|_| {
        Error::new(magnus::exception::arg_error(), "expected_plain_hash_hex must be 32 bytes")
    })?;
    let pq_seed = ruby_decode_hex(&pq_seed_hex, "pq_seed_hex")?;
    if pq_seed.len() != 64 {
        return Err(Error::new(
            magnus::exception::arg_error(),
            "ML-KEM-1024 pq_seed_hex must be 64 bytes",
        ));
    }
    let priv_key = ::stateset_crypto::pqc::AgileRecipientPrivateKey {
        algorithm: ::stateset_crypto::pqc::KemAlgorithm::MlKem1024,
        x25519_private_key: None,
        pq_seed,
    };
    let plain = ::stateset_crypto::pqc::decrypt_payload_cnsa2(
        &payload_encrypted,
        &aad,
        kid_u32,
        &priv_key,
        &plain_hash,
    )
    .map_err(|e| Error::new(magnus::exception::arg_error(), e.to_string()))?;
    serde_json::to_string(&plain)
        .map_err(|e| Error::new(magnus::exception::runtime_error(), e.to_string()))
}

fn crypto_sign_state_proof_mldsa87_sha384(
    proof_json: String,
    signer_id: String,
    mldsa87_seed_hex: String,
    signed_at: String,
) -> Result<String, Error> {
    let proof: ::stateset_crypto::state_proof::VerifiableStateProof =
        serde_json::from_str(&proof_json).map_err(|e| {
            Error::new(magnus::exception::arg_error(), format!("invalid state proof JSON: {e}"))
        })?;
    let (public_key_hex, signed_state_proof) =
        ::stateset_crypto::state_proof::sign_state_proof_mldsa87_sha384_hex(
            proof,
            signer_id,
            &mldsa87_seed_hex,
            signed_at,
        )
        .map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("sign_state_proof_mldsa87_sha384: {e}"),
            )
        })?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| {
        Error::new(magnus::exception::runtime_error(), format!("serialize signed state proof: {e}"))
    })
}

fn crypto_sign_state_proof_hybrid_sha384(
    proof_json: String,
    signer_id: String,
    ed25519_seed_hex: String,
    mldsa87_seed_hex: String,
    signed_at: String,
) -> Result<String, Error> {
    let proof: ::stateset_crypto::state_proof::VerifiableStateProof =
        serde_json::from_str(&proof_json).map_err(|e| {
            Error::new(magnus::exception::arg_error(), format!("invalid state proof JSON: {e}"))
        })?;
    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
        ::stateset_crypto::state_proof::sign_state_proof_hybrid_sha384_hex(
            proof,
            signer_id,
            &ed25519_seed_hex,
            &mldsa87_seed_hex,
            signed_at,
        )
        .map_err(|e| {
            Error::new(
                magnus::exception::arg_error(),
                format!("sign_state_proof_hybrid_sha384: {e}"),
            )
        })?;
    serde_json::to_string(&serde_json::json!({
        "ed25519_public_key_hex": ed25519_public_key_hex,
        "mldsa87_public_key_hex": mldsa87_public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| {
        Error::new(magnus::exception::runtime_error(), format!("serialize signed state proof: {e}"))
    })
}

#[derive(Default)]
struct Store {
    next_id: u64,
    customers: Vec<Customer>,
    orders: Vec<Order>,
    products: Vec<Product>,
    inventory: Vec<InventoryItem>,
    carts: Vec<Cart>,
    returns: Vec<Return>,
    shipments: Vec<Shipment>,
}

impl Store {
    fn next_uuid(&mut self) -> String {
        self.next_id += 1;
        format!("00000000-0000-0000-0000-{:012}", self.next_id)
    }
}

type SharedStore = Arc<Mutex<Store>>;

fn lock_store(store: &SharedStore) -> Result<std::sync::MutexGuard<'_, Store>, Error> {
    store.lock().map_err(|err| Error::new(exception::runtime_error(), format!("Lock error: {err}")))
}

fn decimal_value(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

fn hash_string(hash: &RHash, key: &str) -> String {
    hash.fetch(Symbol::new(key)).unwrap_or_default()
}

fn hash_i32(hash: &RHash, key: &str, default: i32) -> i32 {
    hash.fetch(Symbol::new(key)).unwrap_or(default)
}

fn hash_f64(hash: &RHash, key: &str, default: f64) -> f64 {
    decimal_value(hash.fetch(Symbol::new(key)).unwrap_or(default))
}

fn push_array<T>(array: &RArray, value: T) -> Result<(), Error>
where
    T: IntoValue,
{
    array.push(value)
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Commerce", free_immediately, size)]
pub struct Commerce {
    store: SharedStore,
}

impl Commerce {
    fn new(_db_path: String) -> Self {
        Self { store: Arc::new(Mutex::new(Store::default())) }
    }

    fn customers(&self) -> Customers {
        Customers { store: self.store.clone() }
    }

    fn orders(&self) -> Orders {
        Orders { store: self.store.clone() }
    }

    fn products(&self) -> Products {
        Products { store: self.store.clone() }
    }

    fn inventory(&self) -> Inventory {
        Inventory { store: self.store.clone() }
    }

    fn returns(&self) -> Returns {
        Returns { store: self.store.clone() }
    }

    fn payments(&self) -> Payments {
        Payments { store: self.store.clone() }
    }

    fn shipments(&self) -> Shipments {
        Shipments { store: self.store.clone() }
    }

    fn warranties(&self) -> Warranties {
        Warranties { _store: self.store.clone() }
    }

    fn purchase_orders(&self) -> PurchaseOrders {
        PurchaseOrders { _store: self.store.clone() }
    }

    fn invoices(&self) -> Invoices {
        Invoices { _store: self.store.clone() }
    }

    fn bom(&self) -> BomApi {
        BomApi { _store: self.store.clone() }
    }

    fn work_orders(&self) -> WorkOrders {
        WorkOrders { _store: self.store.clone() }
    }

    fn carts(&self) -> Carts {
        Carts { store: self.store.clone() }
    }

    fn analytics(&self) -> Analytics {
        Analytics { store: self.store.clone() }
    }

    fn currency(&self) -> CurrencyOps {
        CurrencyOps { _store: self.store.clone() }
    }

    fn subscriptions(&self) -> Subscriptions {
        Subscriptions { _store: self.store.clone() }
    }

    fn promotions(&self) -> Promotions {
        Promotions { _store: self.store.clone() }
    }

    fn tax(&self) -> Tax {
        Tax { _store: self.store.clone() }
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Customer", free_immediately, size)]
pub struct Customer {
    id: String,
    email: String,
    first_name: String,
    last_name: String,
    phone: Option<String>,
    accepts_marketing: bool,
}

impl Customer {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    fn first_name(&self) -> String {
        self.first_name.clone()
    }

    fn last_name(&self) -> String {
        self.last_name.clone()
    }

    fn phone(&self) -> Option<String> {
        self.phone.clone()
    }

    fn accepts_marketing(&self) -> bool {
        self.accepts_marketing
    }

    fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Customers", free_immediately, size)]
pub struct Customers {
    store: SharedStore,
}

impl Customers {
    fn create(
        &self,
        email: String,
        first_name: String,
        last_name: String,
        phone: Option<String>,
        accepts_marketing: Option<bool>,
    ) -> Result<Customer, Error> {
        let mut store = lock_store(&self.store)?;
        let customer = Customer {
            id: store.next_uuid(),
            email,
            first_name,
            last_name,
            phone,
            accepts_marketing: accepts_marketing.unwrap_or(false),
        };
        store.customers.push(customer.clone());
        Ok(customer)
    }

    fn get(&self, id: String) -> Result<Option<Customer>, Error> {
        let store = lock_store(&self.store)?;
        Ok(store.customers.iter().find(|customer| customer.id == id).cloned())
    }

    fn get_by_email(&self, email: String) -> Result<Option<Customer>, Error> {
        let store = lock_store(&self.store)?;
        Ok(store.customers.iter().find(|customer| customer.email == email).cloned())
    }

    fn list(&self) -> Result<RArray, Error> {
        let store = lock_store(&self.store)?;
        let array = RArray::new();
        for customer in store.customers.iter().cloned() {
            push_array(&array, customer)?;
        }
        Ok(array)
    }

    fn count(&self) -> Result<usize, Error> {
        let store = lock_store(&self.store)?;
        Ok(store.customers.len())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::OrderItem", free_immediately, size)]
pub struct OrderItem {
    id: String,
    sku: String,
    name: String,
    quantity: i32,
    unit_price: f64,
}

impl OrderItem {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn sku(&self) -> String {
        self.sku.clone()
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn quantity(&self) -> i32 {
        self.quantity
    }

    fn unit_price(&self) -> f64 {
        self.unit_price
    }

    fn total(&self) -> f64 {
        self.unit_price * f64::from(self.quantity)
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Order", free_immediately, size)]
pub struct Order {
    id: String,
    order_number: String,
    customer_id: String,
    status: String,
    total_amount: f64,
    currency: String,
    items: Vec<OrderItem>,
}

impl Order {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn order_number(&self) -> String {
        self.order_number.clone()
    }

    fn customer_id(&self) -> String {
        self.customer_id.clone()
    }

    fn status(&self) -> String {
        self.status.clone()
    }

    fn total_amount(&self) -> f64 {
        self.total_amount
    }

    fn currency(&self) -> String {
        self.currency.clone()
    }

    fn items(&self) -> Result<RArray, Error> {
        let array = RArray::new();
        for item in self.items.iter().cloned() {
            push_array(&array, item)?;
        }
        Ok(array)
    }

    fn item_count(&self) -> usize {
        self.items.len()
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Orders", free_immediately, size)]
pub struct Orders {
    store: SharedStore,
}

impl Orders {
    fn create(
        &self,
        customer_id: String,
        items: RArray,
        currency: Option<String>,
        _notes: Option<String>,
    ) -> Result<Order, Error> {
        let mut store = lock_store(&self.store)?;
        let mut order_items = Vec::with_capacity(items.len());
        for index in 0..items.len() {
            let item: RHash = items.entry(index as isize)?;
            order_items.push(OrderItem {
                id: store.next_uuid(),
                sku: hash_string(&item, "sku"),
                name: hash_string(&item, "name"),
                quantity: hash_i32(&item, "quantity", 1),
                unit_price: hash_f64(&item, "unit_price", 0.0),
            });
        }
        let total_amount = order_items.iter().map(OrderItem::total).sum();
        let order = Order {
            id: store.next_uuid(),
            order_number: format!("ORD-{:06}", store.orders.len() + 1),
            customer_id,
            status: "created".to_string(),
            total_amount,
            currency: currency.unwrap_or_else(|| "USD".to_string()),
            items: order_items,
        };
        store.orders.push(order.clone());
        Ok(order)
    }

    fn list(&self) -> Result<RArray, Error> {
        let store = lock_store(&self.store)?;
        let array = RArray::new();
        for order in store.orders.iter().cloned() {
            push_array(&array, order)?;
        }
        Ok(array)
    }

    fn ship(
        &self,
        id: String,
        _tracking_number: Option<String>,
        _carrier: Option<String>,
    ) -> Result<Order, Error> {
        let mut store = lock_store(&self.store)?;
        let order = store
            .orders
            .iter_mut()
            .find(|order| order.id == id)
            .ok_or_else(|| Error::new(exception::runtime_error(), "Order not found"))?;
        order.status = "shipped".to_string();
        Ok(order.clone())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Product", free_immediately, size)]
pub struct Product {
    id: String,
    name: String,
    description: String,
    vendor: String,
    product_type: String,
}

impl Product {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn description(&self) -> String {
        self.description.clone()
    }

    fn vendor(&self) -> String {
        self.vendor.clone()
    }

    fn product_type(&self) -> String {
        self.product_type.clone()
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Products", free_immediately, size)]
pub struct Products {
    store: SharedStore,
}

impl Products {
    fn create(
        &self,
        name: String,
        description: String,
        vendor: String,
        product_type: String,
    ) -> Result<Product, Error> {
        let mut store = lock_store(&self.store)?;
        let product = Product { id: store.next_uuid(), name, description, vendor, product_type };
        store.products.push(product.clone());
        Ok(product)
    }

    fn list(&self) -> Result<RArray, Error> {
        let store = lock_store(&self.store)?;
        let array = RArray::new();
        for product in store.products.iter().cloned() {
            push_array(&array, product)?;
        }
        Ok(array)
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::InventoryItem", free_immediately, size)]
pub struct InventoryItem {
    id: String,
    sku: String,
    quantity_on_hand: f64,
    quantity_reserved: f64,
    reorder_point: Option<f64>,
    reorder_quantity: Option<f64>,
}

impl InventoryItem {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn sku(&self) -> String {
        self.sku.clone()
    }

    fn quantity_on_hand(&self) -> f64 {
        self.quantity_on_hand
    }

    fn quantity_reserved(&self) -> f64 {
        self.quantity_reserved
    }

    fn quantity_available(&self) -> f64 {
        self.quantity_on_hand - self.quantity_reserved
    }

    fn reorder_point(&self) -> Option<f64> {
        self.reorder_point
    }

    fn reorder_quantity(&self) -> Option<f64> {
        self.reorder_quantity
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Inventory", free_immediately, size)]
pub struct Inventory {
    store: SharedStore,
}

impl Inventory {
    fn create(
        &self,
        sku: String,
        quantity_on_hand: f64,
        reorder_point: Option<f64>,
        reorder_quantity: Option<f64>,
    ) -> Result<InventoryItem, Error> {
        let mut store = lock_store(&self.store)?;
        let item = InventoryItem {
            id: store.next_uuid(),
            sku,
            quantity_on_hand: decimal_value(quantity_on_hand),
            quantity_reserved: 0.0,
            reorder_point,
            reorder_quantity,
        };
        store.inventory.push(item.clone());
        Ok(item)
    }

    fn adjust(&self, id: String, delta: f64, _reason: String) -> Result<InventoryItem, Error> {
        let mut store = lock_store(&self.store)?;
        let item =
            store.inventory.iter_mut().find(|item| item.id == id).ok_or_else(|| {
                Error::new(exception::runtime_error(), "Inventory item not found")
            })?;
        item.quantity_on_hand += decimal_value(delta);
        Ok(item.clone())
    }

    fn reserve(
        &self,
        id: String,
        quantity: f64,
        _reference: Option<String>,
    ) -> Result<InventoryItem, Error> {
        let mut store = lock_store(&self.store)?;
        let item =
            store.inventory.iter_mut().find(|item| item.id == id).ok_or_else(|| {
                Error::new(exception::runtime_error(), "Inventory item not found")
            })?;
        item.quantity_reserved += decimal_value(quantity);
        Ok(item.clone())
    }

    fn release(&self, id: String, quantity: f64) -> Result<InventoryItem, Error> {
        let mut store = lock_store(&self.store)?;
        let item =
            store.inventory.iter_mut().find(|item| item.id == id).ok_or_else(|| {
                Error::new(exception::runtime_error(), "Inventory item not found")
            })?;
        item.quantity_reserved = (item.quantity_reserved - decimal_value(quantity)).max(0.0);
        Ok(item.clone())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::CartItem", free_immediately, size)]
pub struct CartItem {
    sku: String,
    name: String,
    quantity: i32,
    unit_price: f64,
}

impl CartItem {
    fn sku(&self) -> String {
        self.sku.clone()
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn quantity(&self) -> i32 {
        self.quantity
    }

    fn unit_price(&self) -> f64 {
        self.unit_price
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Cart", free_immediately, size)]
pub struct Cart {
    id: String,
    customer_id: Option<String>,
    currency: String,
    items: Vec<CartItem>,
}

impl Cart {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn customer_id(&self) -> Option<String> {
        self.customer_id.clone()
    }

    fn currency(&self) -> String {
        self.currency.clone()
    }

    fn items(&self) -> Result<RArray, Error> {
        let array = RArray::new();
        for item in self.items.iter().cloned() {
            push_array(&array, item)?;
        }
        Ok(array)
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Carts", free_immediately, size)]
pub struct Carts {
    store: SharedStore,
}

impl Carts {
    fn create(&self, customer_id: Option<String>, currency: String) -> Result<Cart, Error> {
        let mut store = lock_store(&self.store)?;
        let cart = Cart { id: store.next_uuid(), customer_id, currency, items: Vec::new() };
        store.carts.push(cart.clone());
        Ok(cart)
    }

    fn add_item(
        &self,
        cart_id: String,
        sku: String,
        name: String,
        quantity: i32,
        unit_price: f64,
    ) -> Result<Cart, Error> {
        let mut store = lock_store(&self.store)?;
        let cart = store
            .carts
            .iter_mut()
            .find(|cart| cart.id == cart_id)
            .ok_or_else(|| Error::new(exception::runtime_error(), "Cart not found"))?;
        cart.items.push(CartItem { sku, name, quantity, unit_price: decimal_value(unit_price) });
        Ok(cart.clone())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::SalesSummary", free_immediately, size)]
pub struct SalesSummary {
    total_orders: usize,
    total_revenue: f64,
}

impl SalesSummary {
    fn total_orders(&self) -> usize {
        self.total_orders
    }

    fn total_revenue(&self) -> f64 {
        self.total_revenue
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Analytics", free_immediately, size)]
pub struct Analytics {
    store: SharedStore,
}

impl Analytics {
    fn sales_summary(&self, _days: i32) -> Result<SalesSummary, Error> {
        let store = lock_store(&self.store)?;
        Ok(SalesSummary {
            total_orders: store.orders.len(),
            total_revenue: store.orders.iter().map(|order| order.total_amount).sum(),
        })
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Return", free_immediately, size)]
pub struct Return {
    id: String,
    order_id: String,
    reason: String,
    status: String,
}

impl Return {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn order_id(&self) -> String {
        self.order_id.clone()
    }

    fn reason(&self) -> String {
        self.reason.clone()
    }

    fn status(&self) -> String {
        self.status.clone()
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Returns", free_immediately, size)]
pub struct Returns {
    store: SharedStore,
}

impl Returns {
    fn create(&self, order_id: String, reason: String) -> Result<Return, Error> {
        let mut store = lock_store(&self.store)?;
        let return_request =
            Return { id: store.next_uuid(), order_id, reason, status: "requested".to_string() };
        store.returns.push(return_request.clone());
        Ok(return_request)
    }

    fn approve(&self, id: String, _notes: Option<String>) -> Result<Return, Error> {
        let mut store = lock_store(&self.store)?;
        let return_request = store
            .returns
            .iter_mut()
            .find(|return_request| return_request.id == id)
            .ok_or_else(|| Error::new(exception::runtime_error(), "Return not found"))?;
        return_request.status = "approved".to_string();
        Ok(return_request.clone())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Payments", free_immediately, size)]
pub struct Payments {
    store: SharedStore,
}

impl Payments {
    fn record(&self, order_id: String, amount: f64, method: String) -> Result<bool, Error> {
        let store = lock_store(&self.store)?;
        let order_exists = store.orders.iter().any(|order| order.id == order_id);
        Ok(order_exists && decimal_value(amount) >= 0.0 && !method.is_empty())
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Shipment", free_immediately, size)]
pub struct Shipment {
    id: String,
    order_id: String,
    carrier: String,
    tracking_number: Option<String>,
    status: String,
}

impl Shipment {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn order_id(&self) -> String {
        self.order_id.clone()
    }

    fn carrier(&self) -> String {
        self.carrier.clone()
    }

    fn tracking_number(&self) -> Option<String> {
        self.tracking_number.clone()
    }

    fn status(&self) -> String {
        self.status.clone()
    }
}

#[derive(Clone)]
#[magnus::wrap(class = "StateSet::Shipments", free_immediately, size)]
pub struct Shipments {
    store: SharedStore,
}

impl Shipments {
    fn create(
        &self,
        order_id: String,
        carrier: String,
        tracking_number: Option<String>,
    ) -> Result<Shipment, Error> {
        let mut store = lock_store(&self.store)?;
        let shipment = Shipment {
            id: store.next_uuid(),
            order_id,
            carrier,
            tracking_number,
            status: "pending".to_string(),
        };
        store.shipments.push(shipment.clone());
        Ok(shipment)
    }

    fn ship(&self, id: String, tracking_number: String) -> Result<Shipment, Error> {
        let mut store = lock_store(&self.store)?;
        let shipment = store
            .shipments
            .iter_mut()
            .find(|shipment| shipment.id == id)
            .ok_or_else(|| Error::new(exception::runtime_error(), "Shipment not found"))?;
        shipment.tracking_number = Some(tracking_number);
        shipment.status = "shipped".to_string();
        Ok(shipment.clone())
    }
}

macro_rules! define_stub_api {
    ($name:ident, $class:literal) => {
        #[derive(Clone)]
        #[magnus::wrap(class = $class, free_immediately, size)]
        pub struct $name {
            _store: SharedStore,
        }
    };
}

define_stub_api!(Warranties, "StateSet::Warranties");
define_stub_api!(PurchaseOrders, "StateSet::PurchaseOrders");
define_stub_api!(Invoices, "StateSet::Invoices");
define_stub_api!(BomApi, "StateSet::BomApi");
define_stub_api!(WorkOrders, "StateSet::WorkOrders");
define_stub_api!(CurrencyOps, "StateSet::CurrencyOps");
define_stub_api!(Subscriptions, "StateSet::Subscriptions");
define_stub_api!(Promotions, "StateSet::Promotions");
define_stub_api!(Tax, "StateSet::Tax");

#[magnus::init]
fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.define_module("StateSet")?;

    let commerce_class = module.define_class("Commerce", ruby.class_object())?;
    commerce_class.define_singleton_method("new", function!(Commerce::new, 1))?;
    commerce_class.define_method("customers", method!(Commerce::customers, 0))?;
    commerce_class.define_method("orders", method!(Commerce::orders, 0))?;
    commerce_class.define_method("products", method!(Commerce::products, 0))?;
    commerce_class.define_method("inventory", method!(Commerce::inventory, 0))?;
    commerce_class.define_method("returns", method!(Commerce::returns, 0))?;
    commerce_class.define_method("payments", method!(Commerce::payments, 0))?;
    commerce_class.define_method("shipments", method!(Commerce::shipments, 0))?;
    commerce_class.define_method("warranties", method!(Commerce::warranties, 0))?;
    commerce_class.define_method("purchase_orders", method!(Commerce::purchase_orders, 0))?;
    commerce_class.define_method("invoices", method!(Commerce::invoices, 0))?;
    commerce_class.define_method("bom", method!(Commerce::bom, 0))?;
    commerce_class.define_method("work_orders", method!(Commerce::work_orders, 0))?;
    commerce_class.define_method("carts", method!(Commerce::carts, 0))?;
    commerce_class.define_method("analytics", method!(Commerce::analytics, 0))?;
    commerce_class.define_method("currency", method!(Commerce::currency, 0))?;
    commerce_class.define_method("subscriptions", method!(Commerce::subscriptions, 0))?;
    commerce_class.define_method("promotions", method!(Commerce::promotions, 0))?;
    commerce_class.define_method("tax", method!(Commerce::tax, 0))?;

    let customer_class = module.define_class("Customer", ruby.class_object())?;
    customer_class.define_method("id", method!(Customer::id, 0))?;
    customer_class.define_method("email", method!(Customer::email, 0))?;
    customer_class.define_method("first_name", method!(Customer::first_name, 0))?;
    customer_class.define_method("last_name", method!(Customer::last_name, 0))?;
    customer_class.define_method("phone", method!(Customer::phone, 0))?;
    customer_class.define_method("accepts_marketing", method!(Customer::accepts_marketing, 0))?;
    customer_class.define_method("full_name", method!(Customer::full_name, 0))?;

    let customers_class = module.define_class("Customers", ruby.class_object())?;
    customers_class.define_method("create", method!(Customers::create, 5))?;
    customers_class.define_method("get", method!(Customers::get, 1))?;
    customers_class.define_method("get_by_email", method!(Customers::get_by_email, 1))?;
    customers_class.define_method("list", method!(Customers::list, 0))?;
    customers_class.define_method("count", method!(Customers::count, 0))?;

    let order_item_class = module.define_class("OrderItem", ruby.class_object())?;
    order_item_class.define_method("id", method!(OrderItem::id, 0))?;
    order_item_class.define_method("sku", method!(OrderItem::sku, 0))?;
    order_item_class.define_method("name", method!(OrderItem::name, 0))?;
    order_item_class.define_method("quantity", method!(OrderItem::quantity, 0))?;
    order_item_class.define_method("unit_price", method!(OrderItem::unit_price, 0))?;
    order_item_class.define_method("total", method!(OrderItem::total, 0))?;

    let order_class = module.define_class("Order", ruby.class_object())?;
    order_class.define_method("id", method!(Order::id, 0))?;
    order_class.define_method("order_number", method!(Order::order_number, 0))?;
    order_class.define_method("customer_id", method!(Order::customer_id, 0))?;
    order_class.define_method("status", method!(Order::status, 0))?;
    order_class.define_method("total_amount", method!(Order::total_amount, 0))?;
    order_class.define_method("currency", method!(Order::currency, 0))?;
    order_class.define_method("items", method!(Order::items, 0))?;
    order_class.define_method("item_count", method!(Order::item_count, 0))?;

    let orders_class = module.define_class("Orders", ruby.class_object())?;
    orders_class.define_method("create", method!(Orders::create, 4))?;
    orders_class.define_method("list", method!(Orders::list, 0))?;
    orders_class.define_method("ship", method!(Orders::ship, 3))?;

    let product_class = module.define_class("Product", ruby.class_object())?;
    product_class.define_method("id", method!(Product::id, 0))?;
    product_class.define_method("name", method!(Product::name, 0))?;
    product_class.define_method("description", method!(Product::description, 0))?;
    product_class.define_method("vendor", method!(Product::vendor, 0))?;
    product_class.define_method("product_type", method!(Product::product_type, 0))?;

    let products_class = module.define_class("Products", ruby.class_object())?;
    products_class.define_method("create", method!(Products::create, 4))?;
    products_class.define_method("list", method!(Products::list, 0))?;

    let inventory_item_class = module.define_class("InventoryItem", ruby.class_object())?;
    inventory_item_class.define_method("id", method!(InventoryItem::id, 0))?;
    inventory_item_class.define_method("sku", method!(InventoryItem::sku, 0))?;
    inventory_item_class
        .define_method("quantity_on_hand", method!(InventoryItem::quantity_on_hand, 0))?;
    inventory_item_class
        .define_method("quantity_reserved", method!(InventoryItem::quantity_reserved, 0))?;
    inventory_item_class
        .define_method("quantity_available", method!(InventoryItem::quantity_available, 0))?;
    inventory_item_class
        .define_method("reorder_point", method!(InventoryItem::reorder_point, 0))?;
    inventory_item_class
        .define_method("reorder_quantity", method!(InventoryItem::reorder_quantity, 0))?;

    let inventory_class = module.define_class("Inventory", ruby.class_object())?;
    inventory_class.define_method("create", method!(Inventory::create, 4))?;
    inventory_class.define_method("adjust", method!(Inventory::adjust, 3))?;
    inventory_class.define_method("reserve", method!(Inventory::reserve, 3))?;
    inventory_class.define_method("release", method!(Inventory::release, 2))?;

    let cart_item_class = module.define_class("CartItem", ruby.class_object())?;
    cart_item_class.define_method("sku", method!(CartItem::sku, 0))?;
    cart_item_class.define_method("name", method!(CartItem::name, 0))?;
    cart_item_class.define_method("quantity", method!(CartItem::quantity, 0))?;
    cart_item_class.define_method("unit_price", method!(CartItem::unit_price, 0))?;

    let cart_class = module.define_class("Cart", ruby.class_object())?;
    cart_class.define_method("id", method!(Cart::id, 0))?;
    cart_class.define_method("customer_id", method!(Cart::customer_id, 0))?;
    cart_class.define_method("currency", method!(Cart::currency, 0))?;
    cart_class.define_method("items", method!(Cart::items, 0))?;

    let carts_class = module.define_class("Carts", ruby.class_object())?;
    carts_class.define_method("create", method!(Carts::create, 2))?;
    carts_class.define_method("add_item", method!(Carts::add_item, 5))?;

    let sales_summary_class = module.define_class("SalesSummary", ruby.class_object())?;
    sales_summary_class.define_method("total_orders", method!(SalesSummary::total_orders, 0))?;
    sales_summary_class.define_method("total_revenue", method!(SalesSummary::total_revenue, 0))?;

    let analytics_class = module.define_class("Analytics", ruby.class_object())?;
    analytics_class.define_method("sales_summary", method!(Analytics::sales_summary, 1))?;

    let return_class = module.define_class("Return", ruby.class_object())?;
    return_class.define_method("id", method!(Return::id, 0))?;
    return_class.define_method("order_id", method!(Return::order_id, 0))?;
    return_class.define_method("reason", method!(Return::reason, 0))?;
    return_class.define_method("status", method!(Return::status, 0))?;

    let returns_class = module.define_class("Returns", ruby.class_object())?;
    returns_class.define_method("create", method!(Returns::create, 2))?;
    returns_class.define_method("approve", method!(Returns::approve, 2))?;

    let payments_class = module.define_class("Payments", ruby.class_object())?;
    payments_class.define_method("record", method!(Payments::record, 3))?;

    let shipment_class = module.define_class("Shipment", ruby.class_object())?;
    shipment_class.define_method("id", method!(Shipment::id, 0))?;
    shipment_class.define_method("order_id", method!(Shipment::order_id, 0))?;
    shipment_class.define_method("carrier", method!(Shipment::carrier, 0))?;
    shipment_class.define_method("tracking_number", method!(Shipment::tracking_number, 0))?;
    shipment_class.define_method("status", method!(Shipment::status, 0))?;

    let shipments_class = module.define_class("Shipments", ruby.class_object())?;
    shipments_class.define_method("create", method!(Shipments::create, 3))?;
    shipments_class.define_method("ship", method!(Shipments::ship, 2))?;

    module.define_class("Warranties", ruby.class_object())?;
    module.define_class("PurchaseOrders", ruby.class_object())?;
    module.define_class("Invoices", ruby.class_object())?;
    module.define_class("BomApi", ruby.class_object())?;
    module.define_class("WorkOrders", ruby.class_object())?;
    module.define_class("CurrencyOps", ruby.class_object())?;
    module.define_class("Subscriptions", ruby.class_object())?;
    module.define_class("Promotions", ruby.class_object())?;
    module.define_class("Tax", ruby.class_object())?;

    // Cross-binding crypto primitives (verified by spec/crypto_vector_spec.rb).
    let crypto_module = module.define_module("Crypto")?;
    crypto_module
        .define_singleton_method("jcs_canonicalize", function!(crypto_jcs_canonicalize, 1))?;
    crypto_module
        .define_singleton_method("payload_plain_hash", function!(crypto_payload_plain_hash, 2))?;
    crypto_module.define_singleton_method("merkle_root", function!(crypto_merkle_root, 1))?;
    crypto_module
        .define_singleton_method("verify_state_proof", function!(crypto_verify_state_proof, 1))?;
    crypto_module.define_singleton_method(
        "verify_signed_state_proof",
        function!(crypto_verify_signed_state_proof, 2),
    )?;
    crypto_module.define_singleton_method(
        "verify_signed_state_proof_mldsa87",
        function!(crypto_verify_signed_state_proof_mldsa87, 2),
    )?;
    crypto_module.define_singleton_method(
        "verify_signed_state_proof_mldsa87_with_policy",
        function!(crypto_verify_signed_state_proof_mldsa87_with_policy, 3),
    )?;
    crypto_module.define_singleton_method(
        "verify_signed_state_proof_hybrid",
        function!(crypto_verify_signed_state_proof_hybrid, 3),
    )?;
    crypto_module.define_singleton_method(
        "verify_signed_state_proof_hybrid_with_policy",
        function!(crypto_verify_signed_state_proof_hybrid_with_policy, 4),
    )?;
    crypto_module.define_singleton_method(
        "verify_quorum_state_proof",
        function!(crypto_verify_quorum_state_proof, 3),
    )?;
    crypto_module.define_singleton_method(
        "verify_quorum_state_proof_with_policy",
        function!(crypto_verify_quorum_state_proof_with_policy, 4),
    )?;
    crypto_module.define_singleton_method(
        "verify_pq_finality_checkpoint",
        function!(crypto_verify_pq_finality_checkpoint, 2),
    )?;
    crypto_module.define_singleton_method(
        "generate_mlkem1024_keypair",
        function!(crypto_generate_mlkem1024_keypair, 1),
    )?;
    crypto_module.define_singleton_method(
        "encrypt_payload_cnsa2",
        function!(crypto_encrypt_payload_cnsa2, 3),
    )?;
    crypto_module.define_singleton_method(
        "decrypt_payload_cnsa2",
        function!(crypto_decrypt_payload_cnsa2, 5),
    )?;
    crypto_module.define_singleton_method(
        "sign_state_proof_mldsa87_sha384",
        function!(crypto_sign_state_proof_mldsa87_sha384, 4),
    )?;
    crypto_module.define_singleton_method(
        "sign_state_proof_hybrid_sha384",
        function!(crypto_sign_state_proof_hybrid_sha384, 5),
    )?;

    Ok(())
}
