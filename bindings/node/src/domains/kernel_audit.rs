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
}
