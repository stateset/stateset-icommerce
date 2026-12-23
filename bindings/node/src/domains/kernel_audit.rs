//! Portable, read-only receipt audit access. JSON text preserves the native wire
//! contract, including integer sequence values outside JavaScript's safe range.
#![allow(clippy::wildcard_imports)]
use super::*;

#[napi]
pub struct KernelAudit {
    pub(crate) commerce: Handle,
}

fn audit_json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value)
        .map_err(|error| wrap(ErrCode::Internal, "Audit serialization failed", error))
}

#[napi]
impl KernelAudit {
    /// Verify the live receipt chain; returns the native verification as JSON.
    #[napi]
    pub async fn verify_chain(&self) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&audit.verify_chain().map_err(|e| from_cause(ErrCode::Internal, e))?)
        })
        .await
    }

    /// Export a checkpoint as JSON for independent retention.
    #[napi]
    pub async fn checkpoint(&self) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&audit.checkpoint().map_err(|e| from_cause(ErrCode::Internal, e))?)
        })
        .await
    }

    /// Export a checkpoint signed with a 32-byte Ed25519 private key as JSON.
    #[napi]
    pub async fn signed_checkpoint(
        &self,
        signer_id: String,
        key_id: String,
        private_key: napi::bindgen_prelude::Buffer,
    ) -> Result<String> {
        let key: [u8; 32] = private_key.as_ref().try_into().map_err(|_| {
            coded(
                ErrCode::Validation,
                "Invalid private_key: expected exactly 32 raw Ed25519 key bytes",
            )
        })?;
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let signed = audit
                .signed_checkpoint(signer_id, key_id, &key)
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&signed)
        })
        .await
    }

    /// Compare a retained checkpoint with the live chain.
    #[napi]
    pub async fn verify_checkpoint(&self, checkpoint_json: String) -> Result<bool> {
        guard_async(async move {
            let checkpoint = serde_json::from_str(&checkpoint_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid audit checkpoint JSON", e))?;
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit.verify_checkpoint(&checkpoint).map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }

    /// Export the verified chain and checkpoint as portable JSON text.
    #[napi]
    pub async fn export_bundle(&self) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&audit.export_bundle().map_err(|e| from_cause(ErrCode::Internal, e))?)
        })
        .await
    }

    /// Verify a bundle offline. No Commerce instance, database or network is required.
    #[napi]
    pub async fn verify_bundle(bundle_json: String) -> Result<String> {
        guard_async(async move {
            let bundle = serde_json::from_str(&bundle_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid audit bundle JSON", e))?;
            let result = stateset_embedded::KernelAudit::verify_bundle(&bundle)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
    #[napi]
    pub async fn export_state_proof(&self, store_id: Option<String>) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let proof = commerce
                .export_verifiable_state_proof(store_id.as_deref())
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&proof)
        })
        .await
    }

    /// Export an Ed25519-signed state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
    #[napi]
    pub async fn export_signed_state_proof(
        &self,
        signer_id: String,
        signing_key_seed_hex: String,
        store_id: Option<String>,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_ed25519_hex(
                    store_id.as_deref(),
                    signer_id,
                    &signing_key_seed_hex,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
        .await
    }

    /// Verify a CNSA 2.0 (SHA-384) store state proof completely offline.
    #[napi]
    pub async fn verify_state_proof(proof_json: String) -> Result<String> {
        guard_async(async move {
            let proof = serde_json::from_str(&proof_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid state proof JSON", e))?;
            let result = stateset_embedded::KernelAudit::verify_state_proof(&proof);
            audit_json(&result)
        })
        .await
    }

    /// Verify an Ed25519-signed state proof completely offline using a 64-char hex public key.
    #[napi]
    pub async fn verify_signed_state_proof(
        signed_json: String,
        public_key_hex: String,
    ) -> Result<String> {
        guard_async(async move {
            let signed = serde_json::from_str(&signed_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid signed state proof JSON", e))?;
            let result = stateset_embedded::KernelAudit::verify_signed_state_proof_hex(
                &signed,
                &public_key_hex,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Verify an M-of-N Ed25519 quorum state proof completely offline.
    /// `trusted_keys_json` is a JSON object mapping `signer_id -> 64-char hex Ed25519 public key`.
    #[napi]
    pub async fn verify_quorum_state_proof(
        quorum_json: String,
        trusted_keys_json: String,
        required_threshold: u32,
    ) -> Result<String> {
        guard_async(async move {
            let quorum = serde_json::from_str(&quorum_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid quorum state proof JSON", e))?;
            let trusted_keys: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&trusted_keys_json)
                    .map_err(|e| wrap(ErrCode::Validation, "Invalid trusted keys JSON", e))?;
            let result = stateset_embedded::KernelAudit::verify_quorum_state_proof_hex(
                &quorum,
                &trusted_keys,
                required_threshold as usize,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
    #[napi]
    pub async fn export_signed_state_proof_mldsa87(
        &self,
        signer_id: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_mldsa87_hex(
                    store_id.as_deref(),
                    signer_id,
                    &mldsa87_seed_hex,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
        .await
    }

    /// Verify a pure CNSA 2.0 Level 5 ML-DSA-87 signed state proof completely offline.
    #[napi]
    pub async fn verify_signed_state_proof_mldsa87(
        signed_json: String,
        mldsa87_public_key_hex: String,
    ) -> Result<String> {
        guard_async(async move {
            let signed = serde_json::from_str(&signed_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid signed state proof JSON", e))?;
            let result = stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex(
                &signed,
                &mldsa87_public_key_hex,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Export a pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signed state proof over the
    /// **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
    #[napi]
    pub async fn export_signed_state_proof_mldsa87_sha384(
        &self,
        signer_id: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_mldsa87_sha384_hex(
                    store_id.as_deref(),
                    signer_id,
                    &mldsa87_seed_hex,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
        .await
    }

    /// Export a hybrid `Ed25519 + ML-DSA-87` signed state proof over the **full 48-byte
    /// `SHA-384` digest** (`ed25519+mldsa87-sha384`, zero truncation).
    #[napi]
    pub async fn export_signed_state_proof_hybrid_sha384(
        &self,
        signer_id: String,
        ed25519_seed_hex: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_hybrid_sha384_hex(
                    store_id.as_deref(),
                    signer_id,
                    &ed25519_seed_hex,
                    &mldsa87_seed_hex,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
        .await
    }

    /// Verify a pure `ML-DSA-87` signed state proof offline under an explicit security policy
    /// (`legacy_compatible`, `post_quantum_required`, or `cnsa2_strict`).
    #[napi]
    pub async fn verify_signed_state_proof_mldsa87_with_policy(
        signed_json: String,
        mldsa87_public_key_hex: String,
        policy: String,
    ) -> Result<String> {
        guard_async(async move {
            let signed = serde_json::from_str(&signed_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid signed state proof JSON", e))?;
            let parsed_policy: stateset_embedded::StateProofSecurityPolicy = policy
                .parse()
                .map_err(|e| wrap(ErrCode::Validation, "Invalid security policy", e))?;
            let result =
                stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex_with_policy(
                    &signed,
                    &mldsa87_public_key_hex,
                    parsed_policy,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Verify a hybrid `ed25519+mldsa87` or `ed25519+mldsa87-sha384` signed state proof offline
    /// under an explicit security policy.
    #[napi]
    pub async fn verify_signed_state_proof_hybrid_with_policy(
        signed_json: String,
        ed25519_public_key_hex: String,
        mldsa87_public_key_hex: String,
        policy: String,
    ) -> Result<String> {
        guard_async(async move {
            let signed = serde_json::from_str(&signed_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid signed state proof JSON", e))?;
            let parsed_policy: stateset_embedded::StateProofSecurityPolicy = policy
                .parse()
                .map_err(|e| wrap(ErrCode::Validation, "Invalid security policy", e))?;
            let result =
                stateset_embedded::KernelAudit::verify_signed_state_proof_hybrid_hex_with_policy(
                    &signed,
                    &ed25519_public_key_hex,
                    &mldsa87_public_key_hex,
                    parsed_policy,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Verify an algorithm-agile `M-of-N` quorum state proof (`Ed25519`, `ML-DSA-87`, or hybrid)
    /// offline under an explicit security policy (`legacy_compatible`, `post_quantum_required`,
    /// or `cnsa2_strict`).
    #[napi]
    pub async fn verify_quorum_state_proof_with_policy(
        quorum_json: String,
        trusted_pqc_keys_json: String,
        required_threshold: u32,
        policy: String,
    ) -> Result<String> {
        guard_async(async move {
            let quorum = serde_json::from_str(&quorum_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid quorum state proof JSON", e))?;
            let trusted_keys: std::collections::BTreeMap<
                String,
                stateset_embedded::QuorumTrustedKey,
            > = serde_json::from_str(&trusted_pqc_keys_json)
                .map_err(|e| wrap(ErrCode::Validation, "Invalid trusted_pqc_keys JSON", e))?;
            let parsed_policy: stateset_embedded::StateProofSecurityPolicy = policy
                .parse()
                .map_err(|e| wrap(ErrCode::Validation, "Invalid security policy", e))?;
            let result = stateset_embedded::KernelAudit::verify_quorum_state_proof_with_policy(
                &quorum,
                &trusted_keys,
                required_threshold as usize,
                parsed_policy,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&result)
        })
        .await
    }

    /// Mint a kernel audit checkpoint signed with an Ed25519 64-char hex seed.
    #[napi]
    pub async fn signed_checkpoint_ed25519_hex(
        &self,
        signer_id: String,
        key_id: String,
        ed25519_seed_hex: String,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let (public_key_hex, signed_checkpoint) = audit
                .signed_checkpoint_ed25519_hex(signer_id, key_id, &ed25519_seed_hex)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
        .await
    }

    /// Mint a kernel audit checkpoint signed with pure CNSA 2.0 Level 5 `mldsa87-sha384`.
    #[napi]
    pub async fn signed_checkpoint_mldsa87_sha384(
        &self,
        signer_id: String,
        key_id: String,
        mldsa87_seed_hex: String,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let (public_key_hex, signed_checkpoint) = audit
                .signed_checkpoint_mldsa87_sha384_hex(signer_id, key_id, &mldsa87_seed_hex)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
        .await
    }

    /// Mint a kernel audit checkpoint signed with hybrid `ed25519+mldsa87-sha384`.
    #[napi]
    pub async fn signed_checkpoint_hybrid_sha384(
        &self,
        signer_id: String,
        key_id: String,
        ed25519_seed_hex: String,
        mldsa87_seed_hex: String,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_checkpoint) = audit
                .signed_checkpoint_hybrid_sha384_hex(
                    signer_id,
                    key_id,
                    &ed25519_seed_hex,
                    &mldsa87_seed_hex,
                )
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            audit_json(&serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
        .await
    }

    /// Verify a post-quantum, hybrid, or classical signed audit checkpoint JSON against a
    /// `PqcCheckpointKeyRegistry` JSON under an explicit security policy.
    #[napi]
    pub async fn verify_signed_checkpoint_pqc(
        signed_checkpoint_json: String,
        registry_json: String,
        required_signer: String,
        policy: String,
        verify_at: Option<String>,
    ) -> Result<bool> {
        guard_async(async move {
            let parsed_policy: stateset_embedded::StateProofSecurityPolicy = policy
                .parse()
                .map_err(|e| wrap(ErrCode::Validation, "Invalid security policy", e))?;
            let at = verify_at
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|raw| {
                    chrono::DateTime::parse_from_rfc3339(raw)
                        .map(|dt| dt.with_timezone(&chrono::Utc))
                        .map_err(|e| {
                            wrap(ErrCode::Validation, "Invalid verify_at RFC 3339 timestamp", e)
                        })
                })
                .transpose()?;
            stateset_embedded::KernelAudit::verify_signed_checkpoint_pqc_json(
                &signed_checkpoint_json,
                &registry_json,
                &required_signer,
                parsed_policy,
                at,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))
        })
        .await
    }

    /// Verify a dual-family post-quantum hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`:
    /// `ML-DSA-87` module-lattice + `LMS-SHA256` / `SLH-DSA-SHA2-128s` hash-based quorum)
    /// completely offline. Returns a JSON verdict string.
    #[napi]
    pub async fn verify_pq_finality_checkpoint(
        checkpoint_json: String,
        policy_json: String,
    ) -> Result<String> {
        guard_async(async move {
            let report = stateset_embedded::KernelAudit::verify_pq_finality_checkpoint_json(
                &checkpoint_json,
                &policy_json,
            )
            .map_err(|e| from_cause(ErrCode::Validation, e))?;
            serde_json::to_string(&report)
                .map_err(|e| wrap(ErrCode::Internal, "Serialize PQ finality verdict", e))
        })
        .await
    }

    /// Verify a dual-family PQ hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`)
    /// and durably anchor it into the store database, enforcing epoch monotonicity,
    /// SHA-384 chain continuity, idempotent replay, and equivocation rejection.
    #[napi]
    pub async fn anchor_pq_finality_checkpoint(
        &self,
        checkpoint_json: String,
        policy_json: String,
        expected_checkpoint_sha384: Option<String>,
        strict_cnsa2: Option<bool>,
    ) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let result = audit
                .anchor_pq_finality_checkpoint_json(
                    &checkpoint_json,
                    &policy_json,
                    expected_checkpoint_sha384.as_deref(),
                    strict_cnsa2.unwrap_or(false),
                )
                .map_err(|e| match e {
                    stateset_embedded::CommerceError::Conflict(_) => {
                        from_cause(ErrCode::Conflict, e)
                    }
                    other => from_cause(ErrCode::Validation, other),
                })?;
            audit_json(&result)
        })
        .await
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
    #[napi]
    pub async fn list_pq_finality_checkpoints(&self, limit: Option<u32>) -> Result<String> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let audit = commerce.kernel_audit().map_err(|e| from_cause(ErrCode::Internal, e))?;
            let list = audit
                .list_pq_finality_checkpoints_json(limit)
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            audit_json(&list)
        })
        .await
    }
}
