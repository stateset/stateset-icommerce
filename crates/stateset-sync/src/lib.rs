#![deny(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]
#![doc = include_str!("../README.md")]
//!
//! ## Modules
//!
//! - [`event`] -- The [`SyncEvent`] type representing state changes
//! - [`outbox`] -- Append-only event [`Outbox`] for recording local events
//! - [`buffer`] -- Bounded FIFO [`EventBuffer`] for pulled events
//! - [`conflict`] -- [`ConflictResolver`] with pluggable strategies
//! - [`attestation`] -- Verifiable command settlement proofs anchored in remote commitments
//! - [`commitment`] -- Signed commitment manifests for counterparty/sequencer trust
//! - [`convergence`] -- Command-level counterparty convergence derived from kernel receipts
//! - [`kernel`] -- Local transaction-kernel types for policy/budget enforcement
//! - [`transport`] -- Async [`Transport`] trait for push/pull
//! - [`http_transport`] -- Concrete HTTP transport for the StateSet sequencer
//! - [`engine`] -- The main [`SyncEngine`] orchestrator
//! - [`config`] -- [`SyncConfig`] for engine configuration
//! - [`state`] -- [`SyncState`] and [`SyncStatus`] types
//! - [`error`] -- [`SyncError`] error type

pub mod attestation;
pub mod buffer;
pub mod commitment;
pub mod config;
pub mod conflict;
pub mod convergence;
pub mod engine;
pub mod error;
pub mod event;
pub mod finality;
pub mod http_transport;
pub mod kernel;
pub mod outbox;
mod snapshot;
pub mod state;
pub mod transport;

// Re-exports for convenience
pub use attestation::{
    AttestationError, CommandAttestation, CommandInclusionProof, compute_command_settlement_leaf,
    verify_command_inclusion_proof,
};
pub use buffer::EventBuffer;
pub use commitment::{
    CommitmentManifest, ED25519_SIGNATURE_SCHEME, HYBRID_SHA384_SIGNATURE_SCHEME,
    MLDSA87_SHA384_SIGNATURE_SCHEME, ManifestVerificationError, VerifiedCommitmentManifest,
    compute_commitment_manifest_hash, compute_commitment_manifest_hash_sha384,
    is_cnsa2_commitment_scheme, sign_commitment_manifest, sign_commitment_manifest_hybrid_sha384,
    sign_commitment_manifest_mldsa87_sha384, verify_commitment_manifest,
    verify_commitment_manifest_against_state,
};
pub use config::{CommitmentTrustPolicy, SignerTrustMode, SyncConfig};
pub use conflict::{ConflictResolver, ConflictStrategy, Resolution};
pub use convergence::{CommandConvergence, CounterpartyCommitment, CounterpartyConvergenceStatus};
pub use engine::{DeadLetter, KernelReceipt, KernelReceiptStatus, PushConfirmation, SyncEngine};
pub use error::SyncError;
pub use event::{
    BudgetCheckpoint, KernelMetadata, PolicyCheckpoint, PolicyDecision, SequenceAuthority,
    SyncEvent,
};
pub use finality::{
    PqFinalityCheckpoint, PqFinalityError, PqFinalityPolicy, PqFinalityVerdict,
    PqWitnessAttestation, PqWitnessFamily, PqWitnessPublicKey, PqWitnessSignature,
    VerifiedPqFinalityCheckpoint, attest_pq_finality_agile, attest_pq_finality_lms,
    compute_pq_finality_digest_sha384, verify_chained_pq_finality_checkpoint,
    verify_pq_finality_checkpoint,
};
pub use http_transport::SequencerHttpTransport;
pub use kernel::{BudgetAuthorization, KernelExecutionError, KernelTransaction};
pub use outbox::Outbox;
pub use state::{SyncState, SyncStatus};
pub use transport::{
    NullTransport, PullPage, PullResult, PushAcknowledgement, PushRejection, PushResult,
    RemoteHead, Transport,
};

/// Compiles the code examples in `README.md` as doctests, so the crates.io
/// landing page can never drift from the real API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
