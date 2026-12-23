#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

/// Read-only audit access. JSON strings retain the native portable wire contract.
#[pyclass]
pub struct KernelAudit {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl KernelAudit {
    fn verify_chain(&self) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let result = audit.verify_chain().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&result, "audit verification")
    }

    fn checkpoint(&self) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let result = audit.checkpoint().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&result, "audit checkpoint")
    }

    /// Export a checkpoint signed with a 32-byte Ed25519 private key as JSON.
    fn signed_checkpoint(
        &self,
        signer_id: String,
        key_id: String,
        private_key: &[u8],
    ) -> PyResult<String> {
        let key: [u8; 32] = private_key.try_into().map_err(|_| {
            PyValueError::new_err("Invalid private_key: expected exactly 32 raw Ed25519 key bytes")
        })?;
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let signed = audit
            .signed_checkpoint(signer_id, key_id, &key)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&signed, "signed audit checkpoint")
    }

    fn verify_checkpoint(&self, checkpoint_json: String) -> PyResult<bool> {
        let checkpoint = serde_json::from_str(&checkpoint_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid audit checkpoint JSON: {e}")))?;
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        audit.verify_checkpoint(&checkpoint).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    fn export_bundle(&self) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let result = audit.export_bundle().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&result, "audit bundle")
    }

    /// Verify portable JSON without opening a database or contacting a service.
    #[staticmethod]
    fn verify_bundle(bundle_json: String) -> PyResult<String> {
        let bundle = serde_json::from_str(&bundle_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid audit bundle JSON: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_bundle(&bundle)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "audit verification")
    }

    /// Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
    #[pyo3(signature = (store_id=None))]
    fn export_state_proof(&self, store_id: Option<String>) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let proof = commerce
            .export_verifiable_state_proof(store_id.as_deref())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&proof, "state proof")
    }

    /// Export an Ed25519-signed state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
    #[pyo3(signature = (signer_id, signing_key_seed_hex, store_id=None))]
    fn export_signed_state_proof(
        &self,
        signer_id: String,
        signing_key_seed_hex: String,
        store_id: Option<String>,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (public_key_hex, signed_state_proof) = commerce
            .export_signed_state_proof_ed25519_hex(
                store_id.as_deref(),
                signer_id,
                &signing_key_seed_hex,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }),
            "signed state proof",
        )
    }

    /// Verify a CNSA 2.0 (SHA-384) store state proof completely offline.
    #[staticmethod]
    fn verify_state_proof(proof_json: String) -> PyResult<String> {
        let proof = serde_json::from_str(&proof_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid state proof JSON: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_state_proof(&proof);
        serialize_json(&result, "state proof verification")
    }

    /// Verify an Ed25519-signed state proof completely offline using a 64-char hex public key.
    #[staticmethod]
    fn verify_signed_state_proof(signed_json: String, public_key_hex: String) -> PyResult<String> {
        let signed = serde_json::from_str(&signed_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid signed state proof JSON: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_signed_state_proof_hex(
            &signed,
            &public_key_hex,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "signed state proof verification")
    }

    /// Verify an M-of-N Ed25519 quorum state proof completely offline.
    /// `trusted_keys_json` is a JSON object mapping `signer_id -> 64-char hex Ed25519 public key`.
    #[staticmethod]
    fn verify_quorum_state_proof(
        quorum_json: String,
        trusted_keys_json: String,
        required_threshold: usize,
    ) -> PyResult<String> {
        let quorum = serde_json::from_str(&quorum_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid quorum state proof JSON: {e}")))?;
        let trusted_keys: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&trusted_keys_json)
                .map_err(|e| PyValueError::new_err(format!("Invalid trusted keys JSON: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_quorum_state_proof_hex(
            &quorum,
            &trusted_keys,
            required_threshold,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "quorum state proof verification")
    }

    /// Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
    #[pyo3(signature = (signer_id, mldsa87_seed_hex, store_id=None))]
    fn export_signed_state_proof_mldsa87(
        &self,
        signer_id: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (public_key_hex, signed_state_proof) = commerce
            .export_signed_state_proof_mldsa87_hex(
                store_id.as_deref(),
                signer_id,
                &mldsa87_seed_hex,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }),
            "mldsa87 signed state proof",
        )
    }

    /// Verify a pure CNSA 2.0 Level 5 ML-DSA-87 signed state proof completely offline.
    #[staticmethod]
    fn verify_signed_state_proof_mldsa87(
        signed_json: String,
        mldsa87_public_key_hex: String,
    ) -> PyResult<String> {
        let signed = serde_json::from_str(&signed_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid signed state proof JSON: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex(
            &signed,
            &mldsa87_public_key_hex,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "mldsa87 state proof verification")
    }

    /// Export a pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signed state proof over the
    /// **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
    #[pyo3(signature = (signer_id, mldsa87_seed_hex, store_id=None))]
    fn export_signed_state_proof_mldsa87_sha384(
        &self,
        signer_id: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (public_key_hex, signed_state_proof) = commerce
            .export_signed_state_proof_mldsa87_sha384_hex(
                store_id.as_deref(),
                signer_id,
                &mldsa87_seed_hex,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }),
            "mldsa87-sha384 signed state proof",
        )
    }

    /// Export a hybrid `Ed25519 + ML-DSA-87` signed state proof over the **full 48-byte
    /// `SHA-384` digest** (`ed25519+mldsa87-sha384`, zero truncation).
    #[pyo3(signature = (signer_id, ed25519_seed_hex, mldsa87_seed_hex, store_id=None))]
    fn export_signed_state_proof_hybrid_sha384(
        &self,
        signer_id: String,
        ed25519_seed_hex: String,
        mldsa87_seed_hex: String,
        store_id: Option<String>,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) = commerce
            .export_signed_state_proof_hybrid_sha384_hex(
                store_id.as_deref(),
                signer_id,
                &ed25519_seed_hex,
                &mldsa87_seed_hex,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_state_proof": signed_state_proof,
            }),
            "hybrid-sha384 signed state proof",
        )
    }

    /// Verify a pure `ML-DSA-87` signed state proof offline under an explicit security policy
    /// (`legacy_compatible`, `post_quantum_required`, or `cnsa2_strict`).
    #[staticmethod]
    fn verify_signed_state_proof_mldsa87_with_policy(
        signed_json: String,
        mldsa87_public_key_hex: String,
        policy: String,
    ) -> PyResult<String> {
        let signed = serde_json::from_str(&signed_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid signed state proof JSON: {e}")))?;
        let parsed_policy: ::stateset_embedded::StateProofSecurityPolicy = policy
            .parse()
            .map_err(|e| PyValueError::new_err(format!("Invalid security policy: {e}")))?;
        let result =
            ::stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex_with_policy(
                &signed,
                &mldsa87_public_key_hex,
                parsed_policy,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "mldsa87 state proof verification")
    }

    /// Verify a hybrid `ed25519+mldsa87` or `ed25519+mldsa87-sha384` signed state proof offline
    /// under an explicit security policy.
    #[staticmethod]
    fn verify_signed_state_proof_hybrid_with_policy(
        signed_json: String,
        ed25519_public_key_hex: String,
        mldsa87_public_key_hex: String,
        policy: String,
    ) -> PyResult<String> {
        let signed = serde_json::from_str(&signed_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid signed state proof JSON: {e}")))?;
        let parsed_policy: ::stateset_embedded::StateProofSecurityPolicy = policy
            .parse()
            .map_err(|e| PyValueError::new_err(format!("Invalid security policy: {e}")))?;
        let result =
            ::stateset_embedded::KernelAudit::verify_signed_state_proof_hybrid_hex_with_policy(
                &signed,
                &ed25519_public_key_hex,
                &mldsa87_public_key_hex,
                parsed_policy,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "hybrid state proof verification")
    }

    /// Verify an algorithm-agile `M-of-N` quorum state proof (`Ed25519`, `ML-DSA-87`, or hybrid)
    /// offline under an explicit security policy.
    #[staticmethod]
    fn verify_quorum_state_proof_with_policy(
        quorum_json: String,
        trusted_pqc_keys_json: String,
        required_threshold: usize,
        policy: String,
    ) -> PyResult<String> {
        let quorum = serde_json::from_str(&quorum_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid quorum state proof JSON: {e}")))?;
        let trusted_keys: std::collections::BTreeMap<
            String,
            ::stateset_embedded::QuorumTrustedKey,
        > = serde_json::from_str(&trusted_pqc_keys_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid trusted_pqc_keys JSON: {e}")))?;
        let parsed_policy: ::stateset_embedded::StateProofSecurityPolicy = policy
            .parse()
            .map_err(|e| PyValueError::new_err(format!("Invalid security policy: {e}")))?;
        let result = ::stateset_embedded::KernelAudit::verify_quorum_state_proof_with_policy(
            &quorum,
            &trusted_keys,
            required_threshold,
            parsed_policy,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "quorum state proof verification")
    }

    /// Mint a kernel audit checkpoint signed with an Ed25519 64-char hex seed.
    fn signed_checkpoint_ed25519_hex(
        &self,
        signer_id: String,
        key_id: String,
        ed25519_seed_hex: String,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (public_key_hex, signed_checkpoint) = audit
            .signed_checkpoint_ed25519_hex(signer_id, key_id, &ed25519_seed_hex)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }),
            "ed25519 signed audit checkpoint",
        )
    }

    /// Mint a kernel audit checkpoint signed with pure CNSA 2.0 Level 5 `mldsa87-sha384`.
    fn signed_checkpoint_mldsa87_sha384(
        &self,
        signer_id: String,
        key_id: String,
        mldsa87_seed_hex: String,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (public_key_hex, signed_checkpoint) = audit
            .signed_checkpoint_mldsa87_sha384_hex(signer_id, key_id, &mldsa87_seed_hex)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }),
            "mldsa87-sha384 signed audit checkpoint",
        )
    }

    /// Mint a kernel audit checkpoint signed with hybrid `ed25519+mldsa87-sha384`.
    fn signed_checkpoint_hybrid_sha384(
        &self,
        signer_id: String,
        key_id: String,
        ed25519_seed_hex: String,
        mldsa87_seed_hex: String,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_checkpoint) = audit
            .signed_checkpoint_hybrid_sha384_hex(
                signer_id,
                key_id,
                &ed25519_seed_hex,
                &mldsa87_seed_hex,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(
            &serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }),
            "hybrid-sha384 signed audit checkpoint",
        )
    }

    /// Verify a post-quantum, hybrid, or classical signed audit checkpoint JSON against a
    /// `PqcCheckpointKeyRegistry` JSON under an explicit security policy.
    #[staticmethod]
    #[pyo3(signature = (signed_checkpoint_json, registry_json, required_signer, policy, verify_at=None))]
    fn verify_signed_checkpoint_pqc(
        signed_checkpoint_json: String,
        registry_json: String,
        required_signer: String,
        policy: String,
        verify_at: Option<String>,
    ) -> PyResult<bool> {
        let parsed_policy: ::stateset_embedded::StateProofSecurityPolicy = policy
            .parse()
            .map_err(|e| PyValueError::new_err(format!("Invalid security policy: {e}")))?;
        let at = verify_at
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|raw| {
                chrono::DateTime::parse_from_rfc3339(raw)
                    .map(|dt| dt.with_timezone(&chrono::Utc))
                    .map_err(|e| {
                        PyValueError::new_err(format!("Invalid verify_at RFC 3339 timestamp: {e}"))
                    })
            })
            .transpose()?;
        ::stateset_embedded::KernelAudit::verify_signed_checkpoint_pqc_json(
            &signed_checkpoint_json,
            &registry_json,
            &required_signer,
            parsed_policy,
            at,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Verify a dual-family post-quantum hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`:
    /// `ML-DSA-87` lattice + `LMS-SHA256` / `SLH-DSA-SHA2-128s` hash-based witness quorum)
    /// completely offline. Returns a JSON verdict string.
    #[staticmethod]
    fn verify_pq_finality_checkpoint(
        checkpoint_json: String,
        policy_json: String,
    ) -> PyResult<String> {
        let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
            serde_json::from_str(&checkpoint_json).map_err(|e| {
                PyValueError::new_err(format!("Invalid PQ finality checkpoint JSON: {e}"))
            })?;
        let policy: stateset_crypto::pq_finality::PqFinalityPolicy =
            serde_json::from_str(&policy_json).map_err(|e| {
                PyValueError::new_err(format!("Invalid PQ finality policy JSON: {e}"))
            })?;
        let verdict =
            stateset_crypto::pq_finality::verify_pq_finality_checkpoint(&checkpoint, &policy)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;

        let checkpoint_sha384 = hex::encode(verdict.checkpoint_sha384);
        let verified_witnesses: Vec<String> = verdict.verified_witnesses.into_iter().collect();
        let mut verified_families: Vec<String> = verdict
            .verified_families
            .iter()
            .map(|f| match f {
                stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice => {
                    "module-lattice".to_string()
                }
                stateset_crypto::pq_finality::PqWitnessFamily::HashBased => {
                    "hash-based".to_string()
                }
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
                .contains(&stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice)
                || !verdict
                    .verified_families
                    .contains(&stateset_crypto::pq_finality::PqWitnessFamily::HashBased))
        {
            errors.push(format!(
                "dual-family PQ finality requirement not met: observed [{}], required both module-lattice and hash-based",
                verified_families.join(", ")
            ));
        }

        serialize_json(
            &serde_json::json!({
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
            }),
            "pq finality verification",
        )
    }

    /// Verify and durably anchor a dual-family PQ hard-finality checkpoint into the store DB.
    #[pyo3(signature = (checkpoint_json, policy_json, expected_checkpoint_sha384=None, strict_cnsa2=false))]
    fn anchor_pq_finality_checkpoint(
        &self,
        checkpoint_json: &str,
        policy_json: &str,
        expected_checkpoint_sha384: Option<&str>,
        strict_cnsa2: bool,
    ) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let result = audit
            .anchor_pq_finality_checkpoint_json(
                checkpoint_json,
                policy_json,
                expected_checkpoint_sha384,
                strict_cnsa2,
            )
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&result, "pq finality anchor result")
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
    #[pyo3(signature = (limit=None))]
    fn list_pq_finality_checkpoints(&self, limit: Option<u32>) -> PyResult<String> {
        let commerce = self.commerce.lock().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let audit = commerce.kernel_audit().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let list = audit
            .list_pq_finality_checkpoints_json(limit)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&list, "pq finality checkpoints")
    }

    /// Generate a CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024` recipient keypair as JSON.
    #[staticmethod]
    fn generate_mlkem1024_keypair(kid: u32) -> PyResult<String> {
        let kp = ::stateset_embedded::KernelAudit::generate_mlkem1024_keypair_json(kid)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&kp, "mlkem1024 keypair")
    }

    /// Encrypt a JSON payload using CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM`.
    #[staticmethod]
    fn encrypt_payload_cnsa2(
        payload_json: &str,
        aad_params_json: &str,
        recipients_json: &str,
    ) -> PyResult<String> {
        let enc = ::stateset_embedded::KernelAudit::encrypt_payload_cnsa2_json(
            payload_json,
            aad_params_json,
            recipients_json,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&enc, "cnsa2 encrypted payload")
    }

    /// Decrypt a CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` payload JSON.
    #[staticmethod]
    fn decrypt_payload_cnsa2(
        payload_encrypted_json: &str,
        aad_hex: &str,
        recipient_kid: u32,
        pq_seed_hex: &str,
        expected_plain_hash_hex: &str,
    ) -> PyResult<String> {
        let plain = ::stateset_embedded::KernelAudit::decrypt_payload_cnsa2_json(
            payload_encrypted_json,
            aad_hex,
            recipient_kid,
            pq_seed_hex,
            expected_plain_hash_hex,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serialize_json(&plain, "cnsa2 decrypted payload")
    }
}
