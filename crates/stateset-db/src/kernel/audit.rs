//! Backend-neutral access to the sealed kernel receipt audit chain.
//!
//! The chain is verified identically on both backends; only the SQL differs.
//! [`KernelAuditChain`] is the object-safe seam that lets a caller holding an
//! erased [`crate::Database`] verify and checkpoint the chain without knowing
//! which backend seals it.

use crate::kernel_outbox::{
    AnchoredPqFinalityCheckpoint, KernelAuditBundle, KernelAuditCheckpoint,
    KernelAuditVerification, PqFinalityAnchorResult,
};
use stateset_core::{CommerceError, Result};

/// Read-only verification of the append-only receipt hash chain, plus durable
/// dual-family PQ hard-finality checkpoint anchoring.
pub trait KernelAuditChain: Send + Sync + std::fmt::Debug {
    /// Recompute every link and report the first broken chain position.
    fn verify_chain(&self) -> Result<KernelAuditVerification>;

    /// Mint a portable checkpoint of the current chain head.
    fn checkpoint(&self) -> Result<KernelAuditCheckpoint>;

    /// Verify an externally retained checkpoint against the local chain.
    fn verify_checkpoint(&self, checkpoint: &KernelAuditCheckpoint) -> Result<bool>;

    /// Export the full chain as a portable bundle for offline verification.
    ///
    /// Provided rather than required so existing third-party implementations
    /// of this trait keep compiling; both first-party backends override it.
    fn export_bundle(&self) -> Result<KernelAuditBundle> {
        Err(CommerceError::Internal("this backend does not export kernel audit bundles".into()))
    }

    /// Durably anchor a verified dual-family PQ hard-finality checkpoint,
    /// enforcing epoch monotonicity, `previous_checkpoint_sha384` chaining,
    /// idempotent replay, and equivocation rejection.
    fn anchor_pq_finality_checkpoint(
        &self,
        _record: &AnchoredPqFinalityCheckpoint,
    ) -> Result<PqFinalityAnchorResult> {
        Err(CommerceError::Internal("this backend does not persist PQ finality checkpoints".into()))
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered
    /// by ascending epoch.
    fn list_pq_finality_checkpoints(
        &self,
        _limit: Option<u32>,
    ) -> Result<Vec<AnchoredPqFinalityCheckpoint>> {
        Err(CommerceError::Internal("this backend does not persist PQ finality checkpoints".into()))
    }
}
