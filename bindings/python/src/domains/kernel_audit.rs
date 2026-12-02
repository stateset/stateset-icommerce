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
}
