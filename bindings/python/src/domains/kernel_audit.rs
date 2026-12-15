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
}
