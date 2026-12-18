//! Dual-family post-quantum hard finality checkpoint verification and durable anchoring
//! (`VES_PQ_FINALITY_SHA384_V1`).
//!
//! Bridges [`stateset_crypto::pq_finality`] into [`crate::SyncEngine`] so remote sequencer
//! checkpoints achieve cryptographic hard finality only when attested by an independent
//! `t-of-n` witness quorum spanning **both** `ModuleLattice` (`ML-DSA-87`) and
//! `HashBased` (`LMS-SHA256` or `SLH-DSA-SHA2-128s`) hardness families, with monotonic
//! epoch progression and `SHA-384` hash-chain linkage persisted across restarts.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use stateset_crypto::pq_finality::{
    PqFinalityCheckpoint, PqFinalityPolicy, PqFinalityVerdict, PqWitnessAttestation,
    PqWitnessFamily, PqWitnessPublicKey, PqWitnessSignature, attest_pq_finality_agile,
    attest_pq_finality_lms, compute_pq_finality_digest_sha384, verify_pq_finality_checkpoint,
};

/// Durably retained record of a verified dual-family post-quantum hard finality checkpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerifiedPqFinalityCheckpoint {
    /// Tenant identifier bound to this finalized epoch.
    pub tenant_id: String,
    /// Store identifier bound to this finalized epoch.
    pub store_id: String,
    /// Monotonic finalized checkpoint epoch number.
    pub epoch: u64,
    /// Inclusive starting event sequence finalized in this epoch.
    pub start_sequence: u64,
    /// Inclusive ending event sequence finalized in this epoch.
    pub end_sequence: u64,
    /// Hex-encoded 48-byte `SHA-384` Merkle commitment root.
    pub merkle_root_sha384: String,
    /// Hex-encoded 48-byte `SHA-384` digest of the preceding finalized checkpoint, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_checkpoint_sha384: Option<String>,
    /// Hex-encoded 48-byte `SHA-384` digest of this finalized checkpoint.
    pub checkpoint_sha384: String,
    /// Distinct trusted witness identifiers whose PQ signatures verified.
    pub verified_witnesses: Vec<String>,
    /// Distinct cryptographic hardness families satisfied (`module-lattice`, `hash-based`).
    pub verified_families: Vec<PqWitnessFamily>,
    /// Timestamp when the local sync engine verified and anchored this checkpoint.
    pub verified_at: DateTime<Utc>,
}

/// Errors returned when verifying or persisting a dual-family PQ hard finality checkpoint.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PqFinalityError {
    #[error(
        "dual-family PQ hard finality policy is not configured; set `SyncConfig::with_pq_finality_policy(..)`"
    )]
    PolicyNotConfigured,
    #[error("PQ finality checkpoint {field} mismatch: expected `{expected}`, got `{actual}`")]
    ScopeMismatch { field: &'static str, expected: String, actual: String },
    #[error(
        "PQ finality checkpoint epoch {actual} must be strictly greater than last finalized epoch {last_finalized}"
    )]
    EpochRegression { last_finalized: u64, actual: u64 },
    #[error(
        "PQ finality checkpoint epoch {epoch} previous_checkpoint_sha384 mismatch: expected `{expected}`, got `{actual}`"
    )]
    PreviousCheckpointMismatch { epoch: u64, expected: String, actual: String },
    #[error(
        "PQ finality checkpoint start_sequence {start} regressed behind previously finalized end_sequence {previous_end}"
    )]
    SequenceRegression { previous_end: u64, start: u64 },
    #[error(
        "PQ finality checkpoint epoch {epoch} did not meet quorum: {verified_witnesses}/{required_threshold} witnesses, families={verified_families:?}, require_dual_family={require_dual_family}"
    )]
    QuorumNotMet {
        epoch: u64,
        verified_witnesses: usize,
        required_threshold: usize,
        verified_families: Vec<PqWitnessFamily>,
        require_dual_family: bool,
    },
    #[error("PQ finality cryptographic error: {0}")]
    Crypto(String),
    #[error("persist verified PQ finality checkpoint epoch {epoch} failed: {reason}")]
    PersistenceFailed { epoch: u64, reason: String },
}

/// Verify `checkpoint` against `policy`, expected tenant/store scope, and optional previous
/// finalized checkpoint, returning a [`VerifiedPqFinalityCheckpoint`] ready for retention.
///
/// # Errors
///
/// Returns [`PqFinalityError`] on scope mismatch, epoch/sequence regression, broken chain link,
/// invalid SHA-384 dimensions, or unmet witness/dual-family quorum.
pub fn verify_chained_pq_finality_checkpoint(
    checkpoint: &PqFinalityCheckpoint,
    policy: &PqFinalityPolicy,
    expected_tenant_id: &str,
    expected_store_id: &str,
    previous: Option<&VerifiedPqFinalityCheckpoint>,
) -> Result<VerifiedPqFinalityCheckpoint, PqFinalityError> {
    if checkpoint.tenant_id != expected_tenant_id {
        return Err(PqFinalityError::ScopeMismatch {
            field: "tenant_id",
            expected: expected_tenant_id.to_owned(),
            actual: checkpoint.tenant_id.clone(),
        });
    }
    if checkpoint.store_id != expected_store_id {
        return Err(PqFinalityError::ScopeMismatch {
            field: "store_id",
            expected: expected_store_id.to_owned(),
            actual: checkpoint.store_id.clone(),
        });
    }

    if let Some(prev) = previous {
        if checkpoint.epoch <= prev.epoch {
            return Err(PqFinalityError::EpochRegression {
                last_finalized: prev.epoch,
                actual: checkpoint.epoch,
            });
        }
        if checkpoint.start_sequence <= prev.end_sequence {
            return Err(PqFinalityError::SequenceRegression {
                previous_end: prev.end_sequence,
                start: checkpoint.start_sequence,
            });
        }
        let actual_prev =
            checkpoint.previous_checkpoint_sha384.as_deref().map(hex::encode).unwrap_or_default();
        if actual_prev != prev.checkpoint_sha384 {
            return Err(PqFinalityError::PreviousCheckpointMismatch {
                epoch: checkpoint.epoch,
                expected: prev.checkpoint_sha384.clone(),
                actual: actual_prev,
            });
        }
    }

    let verdict = verify_pq_finality_checkpoint(checkpoint, policy)
        .map_err(|err| PqFinalityError::Crypto(err.to_string()))?;

    let verified_witnesses: Vec<String> = verdict.verified_witnesses.into_iter().collect();
    let verified_families: Vec<PqWitnessFamily> = verdict.verified_families.into_iter().collect();

    if !verdict.finalized {
        return Err(PqFinalityError::QuorumNotMet {
            epoch: checkpoint.epoch,
            verified_witnesses: verified_witnesses.len(),
            required_threshold: policy.quorum_threshold,
            verified_families,
            require_dual_family: policy.require_dual_family,
        });
    }

    Ok(VerifiedPqFinalityCheckpoint {
        tenant_id: checkpoint.tenant_id.clone(),
        store_id: checkpoint.store_id.clone(),
        epoch: checkpoint.epoch,
        start_sequence: checkpoint.start_sequence,
        end_sequence: checkpoint.end_sequence,
        merkle_root_sha384: hex::encode(&checkpoint.merkle_root_sha384),
        previous_checkpoint_sha384: checkpoint
            .previous_checkpoint_sha384
            .as_deref()
            .map(hex::encode),
        checkpoint_sha384: hex::encode(verdict.checkpoint_sha384),
        verified_witnesses,
        verified_families,
        verified_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use stateset_crypto::lms::{LmsAlgorithm, generate_lms_keypair};
    use stateset_crypto::pqc::{SignatureAlgorithm, generate_agile_signing_keypair};
    use stateset_crypto::sign::generate_keypair;

    use super::*;
    use crate::{
        CommitmentManifest, SyncConfig, SyncEngine, sign_commitment_manifest,
        sign_commitment_manifest_hybrid_sha384, sign_commitment_manifest_mldsa87_sha384,
    };

    #[test]
    fn sync_engine_enforces_cnsa2_strict_commitments_and_rejects_classical_ed25519() {
        let (ed_priv, ed_pub) = generate_keypair();
        let pq_seed = [0x55_u8; 32];

        let pq_manifest = sign_commitment_manifest_mldsa87_sha384(
            CommitmentManifest::new("BATCH-CNSA2-1", "aa".repeat(48), 10, "seq-cnsa2"),
            &pq_seed,
        )
        .unwrap();
        let hyb_manifest = sign_commitment_manifest_hybrid_sha384(
            CommitmentManifest::new("BATCH-HYB-1", "bb".repeat(48), 11, "seq-hybrid"),
            &ed_priv,
            &ed_pub,
            &pq_seed,
        )
        .unwrap();
        let ed_manifest = sign_commitment_manifest(
            CommitmentManifest::new("BATCH-ED-1", "cc".repeat(32), 12, "seq-ed"),
            &ed_priv,
            &ed_pub,
        )
        .unwrap();

        let config = SyncConfig::new("agent-cnsa2", "tenant-1", "store-1")
            .with_cnsa2_strict_commitments()
            .with_trusted_commitment_signer_public_key(
                pq_manifest.signer_public_key.clone().unwrap(),
            )
            .with_trusted_commitment_signer_public_key(
                hyb_manifest.signer_public_key.clone().unwrap(),
            )
            .with_trusted_commitment_signer_public_key(hex::encode(ed_pub));

        let mut engine = SyncEngine::new(config).unwrap();

        // Classical Ed25519 manifest is rejected even though its key is pinned!
        let err = engine.verify_commitment_manifest(ed_manifest).unwrap_err();
        assert!(matches!(err, crate::ManifestVerificationError::TrustPolicyViolation { .. }));

        // Full 48-byte SHA-384 pure ML-DSA-87 and hybrid manifests both pass!
        let v_pq = engine.verify_commitment_manifest(pq_manifest).unwrap();
        assert_eq!(v_pq.signature_scheme, crate::MLDSA87_SHA384_SIGNATURE_SCHEME);
        let v_hyb = engine.verify_commitment_manifest(hyb_manifest).unwrap();
        assert_eq!(v_hyb.signature_scheme, crate::HYBRID_SHA384_SIGNATURE_SCHEME);
    }

    #[test]
    fn sync_engine_anchors_chained_dual_family_pq_finality_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let state_path = dir.path().join("sync-state.json");

        let lattice_w1 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let lattice_w2 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let mut lms_kp = generate_lms_keypair(LmsAlgorithm::LmsSha256M32H5);

        let mut witnesses = BTreeMap::new();
        witnesses.insert(
            "witness:lattice-a".to_owned(),
            PqWitnessPublicKey::MlDsa87 { public_key: lattice_w1.public.pq_public_key.clone() },
        );
        witnesses.insert(
            "witness:lattice-b".to_owned(),
            PqWitnessPublicKey::MlDsa87 { public_key: lattice_w2.public.pq_public_key.clone() },
        );
        witnesses.insert(
            "witness:hash-lms".to_owned(),
            PqWitnessPublicKey::LmsSha256(lms_kp.public.clone()),
        );

        let policy = PqFinalityPolicy { quorum_threshold: 2, require_dual_family: true, witnesses };

        // Engine without PQ finality policy fails closed
        let mut unconfigured =
            SyncEngine::new(SyncConfig::new("a1", "tenant-1", "store-1")).unwrap();
        let epoch1_base = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 1,
            start_sequence: 1,
            end_sequence: 50,
            merkle_root_sha384: vec![0x11_u8; 48],
            previous_checkpoint_sha384: None,
            attestations: vec![],
        };
        assert!(matches!(
            unconfigured.verify_pq_finality_checkpoint(epoch1_base.clone()),
            Err(PqFinalityError::PolicyNotConfigured)
        ));

        let make_config = || {
            SyncConfig::new("a1", "tenant-1", "store-1")
                .with_state_path(state_path.to_string_lossy().to_string())
                .with_pq_finality_policy(policy.clone())
        };
        let mut engine = SyncEngine::new(make_config()).unwrap();

        // Lattice-only 2-of-3 quorum must fail dual-family diversity
        let mut lattice_only = epoch1_base.clone();
        lattice_only.attestations = vec![
            attest_pq_finality_agile(&lattice_only, "witness:lattice-a", &lattice_w1.private)
                .unwrap(),
            attest_pq_finality_agile(&lattice_only, "witness:lattice-b", &lattice_w2.private)
                .unwrap(),
        ];
        assert!(matches!(
            engine.verify_pq_finality_checkpoint(lattice_only),
            Err(PqFinalityError::QuorumNotMet { .. })
        ));
        assert!(!engine.is_sequence_pq_finalized(50));

        // Dual-family (ML-DSA-87 + LMS-SHA256) epoch 1 passes and persists!
        let mut epoch1 = epoch1_base;
        epoch1.attestations = vec![
            attest_pq_finality_agile(&epoch1, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&epoch1, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        let v1 = engine.verify_pq_finality_checkpoint(epoch1).unwrap();
        assert_eq!(v1.epoch, 1);
        assert_eq!(v1.end_sequence, 50);
        assert_eq!(engine.status().finalized_epoch, Some(1));
        assert_eq!(engine.status().finalized_sequence, 50);
        assert!(engine.is_sequence_pq_finalized(50));
        assert!(!engine.is_sequence_pq_finalized(51));

        // Simulate restart: reload SyncEngine from durable state snapshot
        let mut restored = SyncEngine::new(make_config()).unwrap();
        assert_eq!(restored.status().finalized_epoch, Some(1));
        assert_eq!(restored.status().finalized_sequence, 50);
        assert_eq!(
            restored.latest_pq_finality_checkpoint().unwrap().checkpoint_sha384,
            v1.checkpoint_sha384
        );

        // Epoch 2 with wrong previous_checkpoint_sha384 must fail closed
        let mut bad_chain = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 2,
            start_sequence: 51,
            end_sequence: 100,
            merkle_root_sha384: vec![0x22_u8; 48],
            previous_checkpoint_sha384: Some(vec![0x99_u8; 48]),
            attestations: vec![],
        };
        bad_chain.attestations = vec![
            attest_pq_finality_agile(&bad_chain, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&bad_chain, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        assert!(matches!(
            restored.verify_pq_finality_checkpoint(bad_chain),
            Err(PqFinalityError::PreviousCheckpointMismatch { epoch: 2, .. })
        ));

        // Properly hash-chained epoch 2 advances hard finality to sequence 100
        let mut epoch2 = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 2,
            start_sequence: 51,
            end_sequence: 100,
            merkle_root_sha384: vec![0x22_u8; 48],
            previous_checkpoint_sha384: Some(hex::decode(&v1.checkpoint_sha384).unwrap()),
            attestations: vec![],
        };
        epoch2.attestations = vec![
            attest_pq_finality_agile(&epoch2, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&epoch2, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        let v2 = restored.verify_pq_finality_checkpoint(epoch2).unwrap();
        assert_eq!(v2.epoch, 2);
        assert_eq!(restored.pq_finality_checkpoints().len(), 2);
        assert!(restored.is_sequence_pq_finalized(100));
    }

    #[test]
    fn golden_dual_family_pq_finality_vector_verifies_in_sync_engine() {
        #[derive(Deserialize)]
        struct GoldenVector {
            expected_checkpoint_sha384: String,
            policy: PqFinalityPolicy,
            checkpoint: PqFinalityCheckpoint,
        }

        let raw = include_str!("../../../bindings/test-vectors/pq-finality-dual-family-v1.json");
        let vector: GoldenVector = serde_json::from_str(raw).unwrap();

        let config = SyncConfig::new(
            "agent:conformance",
            &vector.checkpoint.tenant_id,
            &vector.checkpoint.store_id,
        )
        .with_pq_finality_policy(vector.policy);
        let mut engine = SyncEngine::new(config).unwrap();
        let verified = engine.verify_pq_finality_checkpoint(vector.checkpoint).unwrap();
        assert_eq!(verified.checkpoint_sha384, vector.expected_checkpoint_sha384);
        assert_eq!(verified.verified_witnesses.len(), 2);
        assert!(verified.verified_families.contains(&PqWitnessFamily::ModuleLattice));
        assert!(verified.verified_families.contains(&PqWitnessFamily::HashBased));
        assert!(engine.is_sequence_pq_finalized(100));
    }

    #[tokio::test]
    async fn refresh_remote_head_and_pull_auto_ingest_pq_finality_and_rollback_on_tamper() {
        use std::sync::Mutex;

        use crate::transport::{PullResult, PushResult, RemoteHead, Transport};
        use crate::{SyncError, SyncEvent};

        #[derive(Debug)]
        struct FinalityMockTransport {
            head: Mutex<RemoteHead>,
            pulled_events: Mutex<Vec<SyncEvent>>,
            checkpoints: Mutex<Vec<PqFinalityCheckpoint>>,
        }

        #[async_trait::async_trait]
        impl Transport for FinalityMockTransport {
            async fn push_events(&self, events: &[SyncEvent]) -> Result<PushResult, SyncError> {
                Ok(PushResult::accepted_only(events.len(), 0))
            }

            async fn pull_events(
                &self,
                since: u64,
                _limit: usize,
            ) -> Result<PullResult, SyncError> {
                let events: Vec<SyncEvent> = self
                    .pulled_events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|e| e.sequence > since)
                    .cloned()
                    .collect();
                let remote_head = events.iter().map(|e| e.sequence).max().unwrap_or(since);
                Ok(PullResult { events, remote_head, has_more: false })
            }

            async fn fetch_head(&self) -> Result<RemoteHead, SyncError> {
                Ok(self.head.lock().unwrap().clone())
            }

            async fn fetch_pq_finality_checkpoints(
                &self,
                after_epoch: u64,
                limit: usize,
            ) -> Result<Vec<PqFinalityCheckpoint>, SyncError> {
                Ok(self
                    .checkpoints
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|cp| cp.epoch > after_epoch)
                    .take(limit)
                    .cloned()
                    .collect())
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let state_path = dir.path().join("autopull-state.json");

        let lattice_w1 = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87).unwrap();
        let mut lms_kp = generate_lms_keypair(LmsAlgorithm::LmsSha256M32H5);

        let mut witnesses = BTreeMap::new();
        witnesses.insert(
            "witness:lattice-a".to_owned(),
            PqWitnessPublicKey::MlDsa87 { public_key: lattice_w1.public.pq_public_key.clone() },
        );
        witnesses.insert(
            "witness:hash-lms".to_owned(),
            PqWitnessPublicKey::LmsSha256(lms_kp.public.clone()),
        );
        let policy = PqFinalityPolicy { quorum_threshold: 2, require_dual_family: true, witnesses };

        let mut epoch1 = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 1,
            start_sequence: 1,
            end_sequence: 50,
            merkle_root_sha384: vec![0x31_u8; 48],
            previous_checkpoint_sha384: None,
            attestations: vec![],
        };
        epoch1.attestations = vec![
            attest_pq_finality_agile(&epoch1, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&epoch1, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        let epoch1_digest = compute_pq_finality_digest_sha384(&epoch1).unwrap();

        let mut epoch2 = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 2,
            start_sequence: 51,
            end_sequence: 100,
            merkle_root_sha384: vec![0x32_u8; 48],
            previous_checkpoint_sha384: Some(epoch1_digest.to_vec()),
            attestations: vec![],
        };
        epoch2.attestations = vec![
            attest_pq_finality_agile(&epoch2, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&epoch2, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];

        let transport = FinalityMockTransport {
            head: Mutex::new(RemoteHead::new(50).with_pq_finality_checkpoint(epoch1.clone())),
            pulled_events: Mutex::new(vec![
                SyncEvent::new(
                    "order.created",
                    "order",
                    "ord-100",
                    serde_json::json!({ "total": "42.00" }),
                )
                .with_remote_sequence(100),
            ]),
            checkpoints: Mutex::new(vec![epoch1.clone(), epoch2.clone()]),
        };

        let make_config = || {
            SyncConfig::new("agent-autopull", "tenant-1", "store-1")
                .with_state_path(state_path.to_string_lossy().to_string())
                .with_pq_finality_policy(policy.clone())
        };
        let mut engine = SyncEngine::new(make_config()).unwrap();

        // 1. refresh_remote_head auto-anchors epoch 1
        engine.refresh_remote_head(&transport).await.unwrap();
        assert_eq!(engine.status().finalized_epoch, Some(1));
        assert_eq!(engine.status().finalized_sequence, 50);

        // 2. Repeating refresh_remote_head with the identical checkpoint is idempotent
        engine.refresh_remote_head(&transport).await.unwrap();
        assert_eq!(engine.pq_finality_checkpoints().len(), 1);

        // 3. Equivocating epoch 1 with a different merkle root fails closed
        let mut equiv = epoch1.clone();
        equiv.merkle_root_sha384 = vec![0x99_u8; 48];
        equiv.attestations = vec![
            attest_pq_finality_agile(&equiv, "witness:lattice-a", &lattice_w1.private).unwrap(),
            attest_pq_finality_lms(&equiv, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        *transport.head.lock().unwrap() = RemoteHead::new(50).with_pq_finality_checkpoint(equiv);
        let err = engine.refresh_remote_head(&transport).await.unwrap_err();
        assert!(matches!(err, SyncError::Trust(_)), "expected Trust error, got {err:?}");
        assert_eq!(engine.pq_finality_checkpoints().len(), 1);

        // 4. pull() auto-fetches & anchors epoch 2 atomically with pulled events
        let pulled = engine.pull(&transport).await.unwrap();
        assert_eq!(pulled.events.len(), 1);
        assert_eq!(engine.status().finalized_epoch, Some(2));
        assert_eq!(engine.status().finalized_sequence, 100);
        assert!(engine.is_sequence_pq_finalized(100));

        // 5. Tampered epoch 3 during pull rolls back BOTH buffer and finality state
        let mut bad_epoch3 = PqFinalityCheckpoint {
            tenant_id: "tenant-1".to_owned(),
            store_id: "store-1".to_owned(),
            epoch: 3,
            start_sequence: 101,
            end_sequence: 120,
            merkle_root_sha384: vec![0x33_u8; 48],
            previous_checkpoint_sha384: Some(vec![0xaa_u8; 48]), // broken chain
            attestations: vec![],
        };
        bad_epoch3.attestations = vec![
            attest_pq_finality_agile(&bad_epoch3, "witness:lattice-a", &lattice_w1.private)
                .unwrap(),
            attest_pq_finality_lms(&bad_epoch3, "witness:hash-lms", &mut lms_kp.private).unwrap(),
        ];
        transport.pulled_events.lock().unwrap().push(
            SyncEvent::new(
                "order.created",
                "order",
                "ord-120",
                serde_json::json!({ "total": "99.00" }),
            )
            .with_remote_sequence(120),
        );
        transport.checkpoints.lock().unwrap().push(bad_epoch3);

        let pull_err = engine.pull(&transport).await.unwrap_err();
        assert!(matches!(pull_err, SyncError::Trust(_)), "expected Trust error, got {pull_err:?}");
        assert_eq!(engine.status().finalized_epoch, Some(2));
        assert_eq!(engine.status().finalized_sequence, 100);
        assert_eq!(engine.buffered_events().len(), 1, "buffer must roll back on finality error");

        // 6. Restart verifies epoch 2 persisted cleanly
        let restored = SyncEngine::new(make_config()).unwrap();
        assert_eq!(restored.status().finalized_epoch, Some(2));
        assert_eq!(restored.status().finalized_sequence, 100);
        assert_eq!(restored.pq_finality_checkpoints().len(), 2);
    }
}
