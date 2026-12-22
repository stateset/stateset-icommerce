use super::Commerce;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use stateset_core::{
    CanonicalTransactionApi, CommandEnvelope, CommerceError, CommitCheckout, CreatePayment,
    CreateRefund, CreateReturn, EconomicAgent, EconomicAuthority, EconomicBudget,
    EconomicBudgetCommitment, EconomicBudgetFilter, EconomicBudgetStatus, EconomicIntent,
    EconomicVerb, ExecutionMode, KernelPolicy,
};
use stateset_db::kernel::KernelAuditChain;
use stateset_db::kernel_outbox::{
    AnchoredPqFinalityCheckpoint, KernelAuditBundle, KernelAuditCheckpoint,
    KernelAuditVerification, PqFinalityAnchorResult, PqcCheckpointKey, SignedKernelAuditCheckpoint,
    sign_checkpoint, sign_checkpoint_hybrid_sha384, sign_checkpoint_mldsa87_sha384,
    verify_audit_bundle, verify_signed_checkpoint_pqc,
};
use stateset_db::sqlite::SqliteKernelExecutor;

/// An economic agent bound to its compiled authority and embedded executor.
#[derive(Debug, Clone)]
pub struct EconomicAgentRuntime {
    agent: EconomicAgent,
    transactions: CanonicalTransactionApi,
    executor: SqliteKernelExecutor,
}

impl EconomicAgentRuntime {
    #[must_use]
    pub const fn identity(&self) -> &EconomicAgent {
        &self.agent
    }

    #[must_use]
    pub const fn transactions(&self) -> &CanonicalTransactionApi {
        &self.transactions
    }

    #[must_use]
    pub const fn executor(&self) -> &SqliteKernelExecutor {
        &self.executor
    }

    /// Construct a scoped preview command from this runtime's trusted identity.
    #[must_use]
    pub fn command<T>(
        &self,
        command_type: impl Into<String>,
        idempotency_key: impl Into<String>,
        payload: T,
    ) -> CommandEnvelope<T> {
        self.agent.command(command_type, idempotency_key, payload)
    }

    /// Preview one canonical economic intent through the governed kernel.
    ///
    /// Only verbs with one unambiguous governed command execute today:
    /// `buy` maps to checkout commitment, `pay` to payment creation,
    /// `return` to return creation, and `refund` to refund creation. The
    /// remaining verbs fail closed instead of being approximated by an
    /// unrelated domain operation.
    pub fn preview_intent(&self, intent: &EconomicIntent) -> Result<Value, CommerceError> {
        self.execute_intent(intent, ExecutionMode::Preview)
    }

    /// Apply one canonical economic intent through the governed kernel.
    ///
    /// Applying the same intent after preview uses the kernel's durable
    /// preview-promotion and idempotency rules; it does not create a new
    /// semantic request.
    pub fn apply_intent(&self, intent: &EconomicIntent) -> Result<Value, CommerceError> {
        self.execute_intent(intent, ExecutionMode::Apply)
    }

    fn intent_command<T: DeserializeOwned>(
        &self,
        intent: &EconomicIntent,
        command_type: &'static str,
        mode: ExecutionMode,
    ) -> Result<CommandEnvelope<T>, CommerceError> {
        if intent.agent_id != self.agent.id
            || intent.principal_id != self.agent.principal_id
            || intent.tenant_id != self.agent.tenant_id
            || intent.store_id != self.agent.store_id
        {
            return Err(CommerceError::ValidationError(
                "economic intent identity does not match this agent runtime".into(),
            ));
        }
        if matches!(intent.verb, EconomicVerb::Buy | EconomicVerb::Pay | EconomicVerb::Refund)
            && !intent.commitment.as_ref().is_some_and(|commitment| {
                commitment.amount.is_some() || commitment.asset_amount.is_some()
            })
        {
            return Err(CommerceError::ValidationError(format!(
                "economic {} intent requires an exact money or asset commitment",
                intent.verb.as_str()
            )));
        }
        let payload = serde_json::from_value(intent.payload.clone()).map_err(|error| {
            CommerceError::ValidationError(format!(
                "invalid {} intent payload for {command_type}: {error}",
                intent.verb.as_str()
            ))
        })?;
        let mut command = self.agent.command(command_type, intent.idempotency_key.clone(), payload);
        command.commitment = intent.commitment.clone();
        if mode == ExecutionMode::Apply {
            command = command.into_apply();
        }
        Ok(command)
    }

    fn execute_intent(
        &self,
        intent: &EconomicIntent,
        mode: ExecutionMode,
    ) -> Result<Value, CommerceError> {
        macro_rules! execute {
            ($payload:ty, $command_type:literal, $method:ident) => {{
                let envelope = self.intent_command::<$payload>(intent, $command_type, mode)?;
                encode_receipt(self.executor.$method(&envelope)?)
            }};
        }

        match intent.verb {
            EconomicVerb::Buy => {
                execute!(CommitCheckout, "checkout.commit", execute_commit_checkout)
            }
            EconomicVerb::Pay => execute!(CreatePayment, "payments.create", execute_create_payment),
            EconomicVerb::Return => {
                execute!(CreateReturn, "returns.create", execute_create_return)
            }
            EconomicVerb::Refund => {
                execute!(CreateRefund, "payments.create_refund", execute_create_refund)
            }
            EconomicVerb::Quote
            | EconomicVerb::Sell
            | EconomicVerb::Fulfill
            | EconomicVerb::Subscribe => Err(CommerceError::ValidationError(format!(
                "economic {} intent has no atomic governed execution mapping yet",
                intent.verb.as_str()
            ))),
        }
    }
}

/// Read-only access to the kernel receipt audit chain.
///
/// Every governed command seals its receipt into an append-only hash chain;
/// this accessor recomputes that chain and mints portable checkpoints that
/// can be retained outside the database to make later rewrites detectable.
///
/// Both backends seal the same chain, so this accessor is backend-neutral: it
/// holds whichever [`KernelAuditChain`] the configured database provides.
///
/// Verification is synchronous on both backends. The Postgres implementation
/// bridges to async through the shared runtime, so an async caller must run
/// these methods on a blocking thread (the HTTP handlers use
/// `AppState::run_blocking`).
#[derive(Debug)]
pub struct KernelAudit {
    chain: Box<dyn KernelAuditChain>,
}

impl KernelAudit {
    /// Recompute every receipt link and report the first broken position.
    pub fn verify_chain(&self) -> Result<KernelAuditVerification, CommerceError> {
        self.chain.verify_chain()
    }

    /// Mint a portable checkpoint of the current chain head.
    pub fn checkpoint(&self) -> Result<KernelAuditCheckpoint, CommerceError> {
        self.chain.checkpoint()
    }

    /// Verify an externally retained checkpoint against the local chain.
    pub fn verify_checkpoint(
        &self,
        checkpoint: &KernelAuditCheckpoint,
    ) -> Result<bool, CommerceError> {
        self.chain.verify_checkpoint(checkpoint)
    }

    /// Export the full chain as a portable bundle for offline verification.
    pub fn export_bundle(&self) -> Result<KernelAuditBundle, CommerceError> {
        self.chain.export_bundle()
    }

    /// Durably anchor a pre-verified dual-family PQ hard-finality checkpoint record
    /// into `kernel_pq_finality_checkpoints`, enforcing epoch monotonicity, SHA-384
    /// chain continuity, idempotent replay, and equivocation rejection.
    pub fn anchor_pq_finality_checkpoint_record(
        &self,
        record: &AnchoredPqFinalityCheckpoint,
    ) -> Result<PqFinalityAnchorResult, CommerceError> {
        self.chain.anchor_pq_finality_checkpoint(record)
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by
    /// ascending epoch.
    pub fn list_pq_finality_checkpoints(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<AnchoredPqFinalityCheckpoint>, CommerceError> {
        self.chain.list_pq_finality_checkpoints(limit)
    }

    /// Verify a dual-family PQ hard-finality checkpoint from JSON and durably anchor
    /// it into `kernel_pq_finality_checkpoints`, returning a structured JSON envelope
    /// containing `{ anchored, idempotent_replay, verification, record }`.
    pub fn anchor_pq_finality_checkpoint_json(
        &self,
        checkpoint_json: &str,
        policy_json: &str,
        expected_checkpoint_sha384: Option<&str>,
        strict_cnsa2: bool,
    ) -> Result<Value, CommerceError> {
        use std::fmt::Write as _;

        let checkpoint_raw: Value = serde_json::from_str(checkpoint_json).map_err(|err| {
            CommerceError::ValidationError(format!("invalid PQ finality checkpoint JSON: {err}"))
        })?;
        let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
            serde_json::from_value(checkpoint_raw.clone()).map_err(|err| {
                CommerceError::ValidationError(format!(
                    "invalid PQ finality checkpoint JSON: {err}"
                ))
            })?;
        let policy: stateset_crypto::pq_finality::PqFinalityPolicy =
            serde_json::from_str(policy_json).map_err(|err| {
                CommerceError::ValidationError(format!("invalid PQ finality policy JSON: {err}"))
            })?;

        let mut verification =
            Self::verify_pq_finality_checkpoint_json(checkpoint_json, policy_json)?;
        let mut finalized = verification["finalized"].as_bool().unwrap_or(false);
        let checkpoint_sha384 =
            verification["checkpoint_sha384"].as_str().unwrap_or_default().to_owned();

        if strict_cnsa2 && !policy.require_dual_family {
            finalized = false;
            if let Some(errs) = verification["errors"].as_array_mut() {
                errs.push(Value::String(
                    "CNSA 2.0 strict mode requires policy.require_dual_family = true".to_string(),
                ));
            }
        }
        if let Some(expected) = expected_checkpoint_sha384.filter(|s| !s.trim().is_empty())
            && !expected.trim().eq_ignore_ascii_case(&checkpoint_sha384)
        {
            finalized = false;
            if let Some(errs) = verification["errors"].as_array_mut() {
                errs.push(Value::String(format!(
                    "expected_checkpoint_sha384 mismatch: expected {}, got {}",
                    expected.trim(),
                    checkpoint_sha384
                )));
            }
        }
        verification["finalized"] = Value::Bool(finalized);

        if !finalized {
            return Ok(serde_json::json!({
                "anchored": false,
                "idempotent_replay": false,
                "verification": verification,
                "record": Value::Null,
            }));
        }

        let mut merkle_root_sha384 = String::with_capacity(checkpoint.merkle_root_sha384.len() * 2);
        for byte in &checkpoint.merkle_root_sha384 {
            let _ = write!(&mut merkle_root_sha384, "{byte:02x}");
        }
        let previous_checkpoint_sha384 =
            checkpoint.previous_checkpoint_sha384.as_deref().map(|bytes| {
                let mut out = String::with_capacity(bytes.len() * 2);
                for byte in bytes {
                    let _ = write!(&mut out, "{byte:02x}");
                }
                out
            });
        let verified_witnesses: Vec<String> = verification["verified_witnesses"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(ToOwned::to_owned)).collect())
            .unwrap_or_default();
        let verified_families: Vec<String> = verification["verified_families"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(ToOwned::to_owned)).collect())
            .unwrap_or_default();
        let quorum_threshold = u32::try_from(policy.quorum_threshold).map_err(|_| {
            CommerceError::ValidationError("quorum_threshold exceeds u32 range".into())
        })?;

        let candidate = AnchoredPqFinalityCheckpoint {
            epoch: checkpoint.epoch,
            tenant_id: checkpoint.tenant_id,
            store_id: checkpoint.store_id,
            start_sequence: checkpoint.start_sequence,
            end_sequence: checkpoint.end_sequence,
            merkle_root_sha384,
            previous_checkpoint_sha384,
            checkpoint_sha384,
            quorum_threshold,
            require_dual_family: policy.require_dual_family,
            verified_witnesses,
            verified_families,
            checkpoint_json: checkpoint_raw,
            anchored_at: chrono::Utc::now(),
        };

        let outcome = self.anchor_pq_finality_checkpoint_record(&candidate)?;
        Ok(serde_json::json!({
            "anchored": true,
            "idempotent_replay": outcome.idempotent_replay,
            "verification": verification,
            "record": outcome.record,
        }))
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints as structured JSON
    /// (`{ finalized_epoch, finalized_sequence, latest_checkpoint_sha384, total, checkpoints }`).
    pub fn list_pq_finality_checkpoints_json(
        &self,
        limit: Option<u32>,
    ) -> Result<Value, CommerceError> {
        let records = self.list_pq_finality_checkpoints(limit)?;
        let latest = records.last();
        let finalized_epoch = latest.map(|r| r.epoch);
        let finalized_sequence = latest.map_or(0, |r| r.end_sequence);
        let latest_checkpoint_sha384 = latest.map(|r| r.checkpoint_sha384.clone());
        let total = records.len();
        Ok(serde_json::json!({
            "finalized_epoch": finalized_epoch,
            "finalized_sequence": finalized_sequence,
            "latest_checkpoint_sha384": latest_checkpoint_sha384,
            "total": total,
            "checkpoints": records,
        }))
    }

    /// Verify an exported bundle without consulting this database again.
    pub fn verify_bundle(
        bundle: &KernelAuditBundle,
    ) -> Result<KernelAuditVerification, CommerceError> {
        verify_audit_bundle(bundle)
    }

    /// Verify a CNSA 2.0 (`SHA-384`) store state proof completely offline.
    #[must_use]
    pub fn verify_state_proof(
        proof: &stateset_db::kernel::VerifiableStateProof,
    ) -> stateset_db::kernel::StateProofVerification {
        stateset_db::kernel::verify_state_proof_offline(proof)
    }

    /// Verify an Ed25519-attested `SignedStateProof` completely offline using a 64-char hex public key.
    pub fn verify_signed_state_proof_hex(
        signed: &stateset_db::kernel::SignedStateProof,
        public_key_hex: &str,
    ) -> Result<stateset_db::kernel::StateProofVerification, CommerceError> {
        let pk_bytes = stateset_db::kernel::parse_ed25519_seed_hex(public_key_hex)?;
        Ok(stateset_db::kernel::verify_signed_state_proof_ed25519_bytes(signed, &pk_bytes))
    }

    /// Verify an M-of-N Ed25519 `QuorumSignedStateProof` completely offline using hex public keys.
    pub fn verify_quorum_state_proof_hex(
        quorum: &stateset_db::kernel::QuorumSignedStateProof,
        trusted_keys_hex: &std::collections::BTreeMap<String, String>,
        required_threshold: usize,
    ) -> Result<stateset_db::kernel::QuorumStateProofVerification, CommerceError> {
        stateset_db::kernel::verify_quorum_signed_state_proof_ed25519_hex(
            quorum,
            trusted_keys_hex,
            required_threshold,
        )
    }

    /// Verify a pure CNSA 2.0 Level 5 `ML-DSA-87` `SignedStateProof` completely offline using a hex public key.
    pub fn verify_signed_state_proof_mldsa87_hex(
        signed: &stateset_db::kernel::SignedStateProof,
        mldsa87_public_key_hex: &str,
    ) -> Result<stateset_db::kernel::StateProofVerification, CommerceError> {
        stateset_db::kernel::verify_signed_state_proof_mldsa87_hex(signed, mldsa87_public_key_hex)
    }

    /// Verify a pure `ML-DSA-87` `SignedStateProof` offline under an explicit security policy.
    pub fn verify_signed_state_proof_mldsa87_hex_with_policy(
        signed: &stateset_db::kernel::SignedStateProof,
        mldsa87_public_key_hex: &str,
        policy: stateset_db::kernel::StateProofSecurityPolicy,
    ) -> Result<stateset_db::kernel::StateProofVerification, CommerceError> {
        stateset_db::kernel::verify_signed_state_proof_mldsa87_hex_with_policy(
            signed,
            mldsa87_public_key_hex,
            policy,
        )
    }

    /// Verify a hybrid `ed25519+mldsa87(-sha384)` `SignedStateProof` offline under an explicit policy.
    pub fn verify_signed_state_proof_hybrid_hex_with_policy(
        signed: &stateset_db::kernel::SignedStateProof,
        ed25519_public_key_hex: &str,
        mldsa87_public_key_hex: &str,
        policy: stateset_db::kernel::StateProofSecurityPolicy,
    ) -> Result<stateset_db::kernel::StateProofVerification, CommerceError> {
        stateset_db::kernel::verify_signed_state_proof_hybrid_hex_with_policy(
            signed,
            ed25519_public_key_hex,
            mldsa87_public_key_hex,
            policy,
        )
    }

    /// Verify an algorithm-agile `M-of-N` quorum (`Ed25519`, `ML-DSA-87`, or hybrid) offline
    /// under an explicit [`stateset_db::kernel::StateProofSecurityPolicy`].
    pub fn verify_quorum_state_proof_with_policy(
        quorum: &stateset_db::kernel::QuorumSignedStateProof,
        trusted_keys: &std::collections::BTreeMap<String, stateset_db::kernel::QuorumTrustedKey>,
        required_threshold: usize,
        policy: stateset_db::kernel::StateProofSecurityPolicy,
    ) -> Result<stateset_db::kernel::QuorumStateProofVerification, CommerceError> {
        stateset_db::kernel::verify_quorum_signed_state_proof_with_policy(
            quorum,
            trusted_keys,
            required_threshold,
            policy,
        )
    }

    /// Mint a checkpoint and sign it with an operator-owned Ed25519 seed.
    ///
    /// The signing key is host configuration. It must never be accepted
    /// from model or tool arguments.
    pub fn signed_checkpoint(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        private_key: &[u8; 32],
    ) -> Result<SignedKernelAuditCheckpoint, CommerceError> {
        sign_checkpoint(self.checkpoint()?, signer_id, key_id, private_key)
    }

    /// Mint a checkpoint and sign it with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`
    /// over the full 48-byte `SHA-384` checkpoint digest (`mldsa87-sha384`).
    pub fn signed_checkpoint_mldsa87_sha384(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        mldsa87_seed: &[u8; 32],
    ) -> Result<SignedKernelAuditCheckpoint, CommerceError> {
        sign_checkpoint_mldsa87_sha384(self.checkpoint()?, signer_id, key_id, mldsa87_seed)
    }

    /// Mint a checkpoint and sign it with hybrid `Ed25519 + ML-DSA-87` over the full
    /// 48-byte `SHA-384` checkpoint digest (`ed25519+mldsa87-sha384`).
    pub fn signed_checkpoint_hybrid_sha384(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        ed25519_seed: &[u8; 32],
        mldsa87_seed: &[u8; 32],
    ) -> Result<SignedKernelAuditCheckpoint, CommerceError> {
        sign_checkpoint_hybrid_sha384(
            self.checkpoint()?,
            signer_id,
            key_id,
            ed25519_seed,
            mldsa87_seed,
        )
    }

    /// Mint a checkpoint and sign it with an operator-owned Ed25519 hex seed,
    /// returning `(ed25519_public_key_hex, SignedKernelAuditCheckpoint)`.
    pub fn signed_checkpoint_ed25519_hex(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        ed25519_seed_hex: &str,
    ) -> Result<(String, SignedKernelAuditCheckpoint), CommerceError> {
        let seed = stateset_db::kernel::parse_ed25519_seed_hex(ed25519_seed_hex)?;
        let public_key_hex = stateset_db::kernel::ed25519_public_key_hex_from_seed(&seed);
        let signed = self.signed_checkpoint(signer_id, key_id, &seed)?;
        Ok((public_key_hex, signed))
    }

    /// Mint a checkpoint and sign it with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`
    /// over the full 48-byte `SHA-384` checkpoint digest (`mldsa87-sha384`) from a
    /// 64-char hex seed, returning `(mldsa87_public_key_hex, SignedKernelAuditCheckpoint)`.
    pub fn signed_checkpoint_mldsa87_sha384_hex(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        mldsa87_seed_hex: &str,
    ) -> Result<(String, SignedKernelAuditCheckpoint), CommerceError> {
        let seed = stateset_db::kernel::parse_ed25519_seed_hex(mldsa87_seed_hex)?;
        let public_key_hex = stateset_db::kernel::mldsa87_public_key_hex_from_seed(&seed);
        let signed = self.signed_checkpoint_mldsa87_sha384(signer_id, key_id, &seed)?;
        Ok((public_key_hex, signed))
    }

    /// Mint a checkpoint and sign it with hybrid `Ed25519 + ML-DSA-87` over the full
    /// 48-byte `SHA-384` checkpoint digest (`ed25519+mldsa87-sha384`) from hex seeds,
    /// returning `(ed25519_public_key_hex, mldsa87_public_key_hex, SignedKernelAuditCheckpoint)`.
    pub fn signed_checkpoint_hybrid_sha384_hex(
        &self,
        signer_id: impl Into<String>,
        key_id: impl Into<String>,
        ed25519_seed_hex: &str,
        mldsa87_seed_hex: &str,
    ) -> Result<(String, String, SignedKernelAuditCheckpoint), CommerceError> {
        let ed_seed = stateset_db::kernel::parse_ed25519_seed_hex(ed25519_seed_hex)?;
        let pq_seed = stateset_db::kernel::parse_ed25519_seed_hex(mldsa87_seed_hex)?;
        let ed_pk = stateset_db::kernel::ed25519_public_key_hex_from_seed(&ed_seed);
        let pq_pk = stateset_db::kernel::mldsa87_public_key_hex_from_seed(&pq_seed);
        let signed = self.signed_checkpoint_hybrid_sha384(signer_id, key_id, &ed_seed, &pq_seed)?;
        Ok((ed_pk, pq_pk, signed))
    }

    /// Verify a post-quantum, hybrid, or classical signed checkpoint against an
    /// operator-owned key registry under an explicit security policy.
    #[must_use]
    pub fn verify_signed_checkpoint_pqc(
        signed: &SignedKernelAuditCheckpoint,
        trusted_keys: &std::collections::BTreeMap<String, PqcCheckpointKey>,
        required_signer: &str,
        now: chrono::DateTime<chrono::Utc>,
        policy: stateset_db::kernel::StateProofSecurityPolicy,
    ) -> bool {
        verify_signed_checkpoint_pqc(signed, trusted_keys, required_signer, now, policy)
    }

    /// Parse a JSON `PqcCheckpointKeyRegistry` and verify a signed checkpoint JSON under
    /// an explicit security policy (`legacy_compatible`, `post_quantum_required`, or `cnsa2_strict`).
    pub fn verify_signed_checkpoint_pqc_json(
        signed_checkpoint_json: &str,
        registry_json: &str,
        required_signer: &str,
        policy: stateset_db::kernel::StateProofSecurityPolicy,
        verify_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<bool, CommerceError> {
        let signed: SignedKernelAuditCheckpoint = serde_json::from_str(signed_checkpoint_json)
            .map_err(|err| {
                CommerceError::ValidationError(format!(
                    "invalid signed audit checkpoint JSON: {err}"
                ))
            })?;
        let registry = stateset_db::parse_pqc_checkpoint_key_registry(registry_json)?;
        let trusted_keys = registry.trusted_keys()?;
        let now = verify_at.unwrap_or_else(chrono::Utc::now);
        Ok(verify_signed_checkpoint_pqc(&signed, &trusted_keys, required_signer, now, policy))
    }

    /// Verify a dual-family post-quantum hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`:
    /// `ML-DSA-87` module-lattice + `LMS-SHA256` / `SLH-DSA-SHA2-128s` hash-based quorum)
    /// completely offline from JSON strings.
    ///
    /// Returns a structured JSON verdict containing `finalized`, `checkpoint_sha384`,
    /// `epoch`, `start_sequence`, `end_sequence`, `quorum_threshold`, `require_dual_family`,
    /// `verified_witnesses`, `verified_families`, and `errors`.
    pub fn verify_pq_finality_checkpoint_json(
        checkpoint_json: &str,
        policy_json: &str,
    ) -> Result<Value, CommerceError> {
        use std::fmt::Write as _;

        let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
            serde_json::from_str(checkpoint_json).map_err(|err| {
                CommerceError::ValidationError(format!(
                    "invalid PQ finality checkpoint JSON: {err}"
                ))
            })?;
        let policy: stateset_crypto::pq_finality::PqFinalityPolicy =
            serde_json::from_str(policy_json).map_err(|err| {
                CommerceError::ValidationError(format!("invalid PQ finality policy JSON: {err}"))
            })?;
        let verdict =
            stateset_crypto::pq_finality::verify_pq_finality_checkpoint(&checkpoint, &policy)
                .map_err(|err| CommerceError::ValidationError(err.to_string()))?;

        let mut checkpoint_sha384 = String::with_capacity(96);
        for byte in verdict.checkpoint_sha384 {
            let _ = write!(&mut checkpoint_sha384, "{byte:02x}");
        }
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

        Ok(serde_json::json!({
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
    }

    /// Generate a CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024` recipient keypair as JSON:
    /// `{ kid, algorithm: "mlkem1024", pq_public_key_hex, pq_seed_hex }`.
    pub fn generate_mlkem1024_keypair_json(kid: u32) -> Result<Value, CommerceError> {
        let kp = stateset_crypto::pqc::generate_agile_recipient_keypair(
            kid,
            stateset_crypto::pqc::KemAlgorithm::MlKem1024,
        )
        .map_err(|e| CommerceError::ValidationError(e.to_string()))?;
        Ok(serde_json::json!({
            "kid": kp.public.kid,
            "algorithm": "mlkem1024",
            "pq_public_key_hex": encode_hex_lower(&kp.public.pq_public_key),
            "pq_seed_hex": encode_hex_lower(&kp.private.pq_seed),
        }))
    }

    /// Encrypt a JSON payload for CNSA 2.0 Level 5 (`ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`).
    ///
    /// Rejects non-CNSA 2.0 recipient algorithms (such as `mlkem768` or `x25519+mlkem1024`)
    /// fail-closed. Returns `{ algorithm, profile, payload_encrypted, payload_plain_hash_hex,
    /// payload_cipher_hash_hex, payload_aad_hex }`.
    pub fn encrypt_payload_cnsa2_json(
        payload_json: &str,
        aad_params_json: &str,
        recipients_json: &str,
    ) -> Result<Value, CommerceError> {
        #[derive(serde::Deserialize)]
        struct AadInput {
            ves_version: u32,
            tenant_id: String,
            store_id: String,
            event_id: String,
            source_agent_id: String,
            agent_key_id: u32,
            entity_type: String,
            entity_id: String,
            event_type: String,
            created_at: String,
        }
        #[derive(serde::Deserialize)]
        struct RecipientInput {
            kid: u32,
            algorithm: String,
            pq_public_key_hex: String,
            #[serde(default)]
            x25519_public_key_hex: Option<String>,
        }

        let payload: Value = serde_json::from_str(payload_json)
            .map_err(|e| CommerceError::ValidationError(format!("invalid payload JSON: {e}")))?;
        let aad_in: AadInput = serde_json::from_str(aad_params_json)
            .map_err(|e| CommerceError::ValidationError(format!("invalid aad_params JSON: {e}")))?;
        let recipients_in: Vec<RecipientInput> = serde_json::from_str(recipients_json)
            .map_err(|e| CommerceError::ValidationError(format!("invalid recipients JSON: {e}")))?;

        let mut recipients = Vec::with_capacity(recipients_in.len());
        for r in recipients_in {
            let algorithm: stateset_crypto::pqc::KemAlgorithm =
                r.algorithm.parse().map_err(|e| {
                    CommerceError::ValidationError(format!("invalid KEM algorithm: {e}"))
                })?;
            let pq_public_key = decode_hex_bytes(&r.pq_public_key_hex, "pq_public_key_hex")?;
            let x25519_public_key = match r.x25519_public_key_hex {
                Some(ref h) if !h.trim().is_empty() => {
                    let bytes = decode_hex_bytes(h, "x25519_public_key_hex")?;
                    let arr: [u8; 32] = bytes.try_into().map_err(|_| {
                        CommerceError::ValidationError(
                            "x25519_public_key_hex must be 32 bytes".into(),
                        )
                    })?;
                    Some(arr)
                }
                _ => None,
            };
            recipients.push(stateset_crypto::pqc::AgileRecipientPublicKey {
                kid: r.kid,
                algorithm,
                x25519_public_key,
                pq_public_key,
            });
        }

        let zero_hash = [0u8; 32];
        let aad_params = stateset_crypto::hash::PayloadAadParams {
            ves_version: aad_in.ves_version,
            tenant_id: &aad_in.tenant_id,
            store_id: &aad_in.store_id,
            event_id: &aad_in.event_id,
            source_agent_id: &aad_in.source_agent_id,
            agent_key_id: aad_in.agent_key_id,
            entity_type: &aad_in.entity_type,
            entity_id: &aad_in.entity_id,
            event_type: &aad_in.event_type,
            created_at: &aad_in.created_at,
            payload_plain_hash: &zero_hash,
        };
        let encrypted =
            stateset_crypto::pqc::encrypt_payload_cnsa2(&payload, &aad_params, &recipients)
                .map_err(|e| CommerceError::ValidationError(e.to_string()))?;

        let actual_aad =
            stateset_crypto::hash::compute_payload_aad(&stateset_crypto::hash::PayloadAadParams {
                payload_plain_hash: &encrypted.payload_plain_hash,
                ..aad_params
            })
            .map_err(|e| CommerceError::ValidationError(e.to_string()))?;

        Ok(serde_json::json!({
            "algorithm": encrypted.algorithm.as_str(),
            "profile": "cnsa-2.0",
            "payload_encrypted": encrypted.payload_encrypted,
            "payload_plain_hash_hex": encode_hex_lower(&encrypted.payload_plain_hash),
            "payload_cipher_hash_hex": encode_hex_lower(&encrypted.payload_cipher_hash),
            "payload_aad_hex": encode_hex_lower(&actual_aad),
        }))
    }

    /// Decrypt a CNSA 2.0 (`ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`) encrypted payload JSON.
    ///
    /// Refuses envelopes below CNSA 2.0 (`HKDF-SHA256`, hybrid classical share, or Level 3 KEM)
    /// fail-closed. Returns the decrypted JSON payload value.
    pub fn decrypt_payload_cnsa2_json(
        payload_encrypted_json: &str,
        aad_hex: &str,
        recipient_kid: u32,
        pq_seed_hex: &str,
        expected_plain_hash_hex: &str,
    ) -> Result<Value, CommerceError> {
        let payload_encrypted: Value =
            serde_json::from_str(payload_encrypted_json).map_err(|e| {
                CommerceError::ValidationError(format!("invalid payload_encrypted JSON: {e}"))
            })?;
        let aad_bytes = decode_hex_bytes(aad_hex, "aad_hex")?;
        let aad: [u8; 32] = aad_bytes
            .try_into()
            .map_err(|_| CommerceError::ValidationError("aad_hex must be 32 bytes".into()))?;
        let plain_hash_bytes =
            decode_hex_bytes(expected_plain_hash_hex, "expected_plain_hash_hex")?;
        let plain_hash: [u8; 32] = plain_hash_bytes.try_into().map_err(|_| {
            CommerceError::ValidationError("expected_plain_hash_hex must be 32 bytes".into())
        })?;
        let pq_seed = decode_hex_bytes(pq_seed_hex, "pq_seed_hex")?;
        if pq_seed.len() != 64 {
            return Err(CommerceError::ValidationError(
                "ML-KEM-1024 pq_seed_hex must be 64 bytes (128 hex chars)".into(),
            ));
        }

        let private_key = stateset_crypto::pqc::AgileRecipientPrivateKey {
            algorithm: stateset_crypto::pqc::KemAlgorithm::MlKem1024,
            x25519_private_key: None,
            pq_seed,
        };
        stateset_crypto::pqc::decrypt_payload_cnsa2(
            &payload_encrypted,
            &aad,
            recipient_kid,
            &private_key,
            &plain_hash,
        )
        .map_err(|e| CommerceError::ValidationError(e.to_string()))
    }
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn decode_hex_bytes(raw: &str, field: &str) -> Result<Vec<u8>, CommerceError> {
    let s = raw.trim().strip_prefix("0x").unwrap_or_else(|| raw.trim());
    if !s.is_ascii() {
        return Err(CommerceError::ValidationError(format!("{field} contains invalid hex")));
    }
    if !s.len().is_multiple_of(2) {
        return Err(CommerceError::ValidationError(format!("{field} must have even hex length")));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        let byte = u8::from_str_radix(&s[i..i + 2], 16)
            .map_err(|_| CommerceError::ValidationError(format!("{field} contains invalid hex")))?;
        out.push(byte);
    }
    Ok(out)
}

fn encode_receipt<T: Serialize>(receipt: T) -> Result<Value, CommerceError> {
    serde_json::to_value(receipt).map_err(|error| {
        CommerceError::Internal(format!("failed to serialize kernel execution receipt: {error}"))
    })
}

impl Commerce {
    /// Bind a trusted agent identity to ergonomic authority tiers and compile
    /// them into the canonical deny-by-default kernel executor.
    pub fn agent(
        &self,
        agent: EconomicAgent,
        authority: &EconomicAuthority,
    ) -> Result<EconomicAgentRuntime, CommerceError> {
        let policy = authority
            .compile(&agent)
            .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        let executor = self.kernel_executor(policy)?;
        Ok(EconomicAgentRuntime {
            transactions: CanonicalTransactionApi::new(agent.clone()),
            agent,
            executor,
        })
    }

    /// Bind the small `quote/buy/sell/pay/fulfill/return/refund/subscribe`
    /// intent API to one trusted economic agent identity.
    #[must_use]
    pub const fn transactions(&self, agent: EconomicAgent) -> CanonicalTransactionApi {
        CanonicalTransactionApi::new(agent)
    }

    /// Provision an immutable durable budget for governed payment/refund commands.
    ///
    /// This operator API is deliberately separate from model-facing command
    /// dispatch. Re-provisioning the identical definition is idempotent;
    /// changing a definition under an existing ID is rejected.
    pub fn provision_economic_budget(
        &self,
        budget: &EconomicBudget,
    ) -> Result<EconomicBudgetStatus, CommerceError> {
        self.kernel_executor(KernelPolicy::new("operator:budget-provisioning"))?
            .provision_economic_budget(budget)
    }

    /// Read committed and available money for an economic budget.
    pub fn economic_budget_status(
        &self,
        budget_id: &str,
    ) -> Result<Option<EconomicBudgetStatus>, CommerceError> {
        self.kernel_executor(KernelPolicy::new("operator:budget-status"))?
            .economic_budget_status(budget_id)
    }

    /// List operator-provisioned economic budgets matching an optional filter.
    pub fn list_economic_budgets(
        &self,
        filter: &EconomicBudgetFilter,
    ) -> Result<Vec<EconomicBudgetStatus>, CommerceError> {
        self.kernel_executor(KernelPolicy::new("operator:budget-list"))?
            .list_economic_budgets(filter)
    }

    /// List immutable debit commitments recorded against one economic budget.
    pub fn list_economic_budget_commitments(
        &self,
        budget_id: &str,
        limit: Option<u32>,
    ) -> Result<Vec<EconomicBudgetCommitment>, CommerceError> {
        self.kernel_executor(KernelPolicy::new("operator:budget-commitments"))?
            .list_economic_budget_commitments(budget_id, limit)
    }

    /// Create a governed executor over this instance's SQLite database.
    ///
    /// The policy is host configuration, not agent input. Applications should
    /// construct it outside the model/tool argument surface and reuse it for
    /// every command issued under the same policy revision.
    pub fn kernel_executor(
        &self,
        policy: KernelPolicy,
    ) -> Result<SqliteKernelExecutor, CommerceError> {
        self.sqlite_db.as_ref().map(|database| database.kernel_executor(policy)).ok_or_else(|| {
            CommerceError::Internal(
                "the synchronous kernel executor requires a SQLite commerce instance".into(),
            )
        })
    }

    /// Read-only access to the kernel receipt audit chain.
    ///
    /// Works on every backend that seals receipts — SQLite and Postgres both
    /// do — so a Postgres-backed instance verifies and checkpoints the same
    /// chain the SQLite one does.
    pub fn kernel_audit(&self) -> Result<KernelAudit, CommerceError> {
        self.db.kernel_audit_chain().map(|chain| KernelAudit { chain }).ok_or_else(|| {
            CommerceError::Internal(format!(
                "the {} backend does not seal a kernel receipt audit chain",
                self.db.backend_name()
            ))
        })
    }

    /// Export an offline-verifiable CNSA 2.0 (`SHA-384`) Merkle state proof
    /// bundle over this store's kernel audit chain, orders ledger, inventory
    /// on-hand snapshot, and General Ledger trial balance.
    pub fn export_verifiable_state_proof(
        &self,
        store_id: Option<&str>,
    ) -> Result<stateset_db::kernel::VerifiableStateProof, CommerceError> {
        self.sqlite_db
            .as_ref()
            .ok_or_else(|| {
                CommerceError::Internal(
                    "synchronous export_verifiable_state_proof requires a SQLite commerce instance"
                        .into(),
                )
            })?
            .export_verifiable_state_proof(store_id)
    }

    /// Export and Ed25519-sign an offline-verifiable CNSA 2.0 (`SHA-384`) Merkle
    /// state proof bundle using a 32-byte Ed25519 signing seed.
    pub fn export_signed_state_proof_ed25519(
        &self,
        store_id: Option<&str>,
        signer_id: impl Into<String>,
        signing_key_seed: &[u8; 32],
    ) -> Result<stateset_db::kernel::SignedStateProof, CommerceError> {
        let proof = self.export_verifiable_state_proof(store_id)?;
        stateset_db::kernel::sign_state_proof_ed25519_from_seed(proof, signer_id, signing_key_seed)
    }

    /// Export and Ed25519-sign a state proof from a 64-character hex signing seed,
    /// returning `(public_key_hex, SignedStateProof)`.
    pub fn export_signed_state_proof_ed25519_hex(
        &self,
        store_id: Option<&str>,
        signer_id: impl Into<String>,
        signing_key_seed_hex: &str,
    ) -> Result<(String, stateset_db::kernel::SignedStateProof), CommerceError> {
        let seed = stateset_db::kernel::parse_ed25519_seed_hex(signing_key_seed_hex)?;
        let public_key_hex = stateset_db::kernel::ed25519_public_key_hex_from_seed(&seed);
        let signed = self.export_signed_state_proof_ed25519(store_id, signer_id, &seed)?;
        Ok((public_key_hex, signed))
    }

    /// Export and sign a CNSA 2.0 (`SHA-384`) store state proof with legacy `ML-DSA-87`
    /// (`mldsa87`, 32-byte truncated SHA-384). Prefer [`Self::export_signed_state_proof_mldsa87_sha384_hex`]
    /// for strict CNSA 2.0 Level 5 deployments.
    pub fn export_signed_state_proof_mldsa87_hex(
        &self,
        store_id: Option<&str>,
        signer_id: impl Into<String>,
        mldsa87_seed_hex: &str,
    ) -> Result<(String, stateset_db::kernel::SignedStateProof), CommerceError> {
        let seed = stateset_db::kernel::parse_ed25519_seed_hex(mldsa87_seed_hex)?;
        let public_key_hex = stateset_db::kernel::mldsa87_public_key_hex_from_seed(&seed);
        let proof = self.export_verifiable_state_proof(store_id)?;
        let signed = stateset_db::kernel::sign_state_proof_mldsa87(proof, signer_id, &seed)?;
        Ok((public_key_hex, signed))
    }

    /// Export and sign a CNSA 2.0 (`SHA-384`) store state proof with pure FIPS 204 Level 5
    /// `ML-DSA-87` over the **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation),
    /// returning `(mldsa87_public_key_hex, SignedStateProof)`.
    pub fn export_signed_state_proof_mldsa87_sha384_hex(
        &self,
        store_id: Option<&str>,
        signer_id: impl Into<String>,
        mldsa87_seed_hex: &str,
    ) -> Result<(String, stateset_db::kernel::SignedStateProof), CommerceError> {
        let seed = stateset_db::kernel::parse_ed25519_seed_hex(mldsa87_seed_hex)?;
        let public_key_hex = stateset_db::kernel::mldsa87_public_key_hex_from_seed(&seed);
        let proof = self.export_verifiable_state_proof(store_id)?;
        let signed = stateset_db::kernel::sign_state_proof_mldsa87_sha384(proof, signer_id, &seed)?;
        Ok((public_key_hex, signed))
    }

    /// Export and sign a CNSA 2.0 (`SHA-384`) store state proof with hybrid `Ed25519 + ML-DSA-87`
    /// over the **full 48-byte `SHA-384` digest** (`ed25519+mldsa87-sha384`, zero truncation),
    /// returning `(ed25519_public_key_hex, mldsa87_public_key_hex, SignedStateProof)`.
    pub fn export_signed_state_proof_hybrid_sha384_hex(
        &self,
        store_id: Option<&str>,
        signer_id: impl Into<String>,
        ed25519_seed_hex: &str,
        mldsa87_seed_hex: &str,
    ) -> Result<(String, String, stateset_db::kernel::SignedStateProof), CommerceError> {
        let ed_seed = stateset_db::kernel::parse_ed25519_seed_hex(ed25519_seed_hex)?;
        let pq_seed = stateset_db::kernel::parse_ed25519_seed_hex(mldsa87_seed_hex)?;
        let ed_pk = stateset_db::kernel::ed25519_public_key_hex_from_seed(&ed_seed);
        let pq_pk = stateset_db::kernel::mldsa87_public_key_hex_from_seed(&pq_seed);
        let proof = self.export_verifiable_state_proof(store_id)?;
        let signed = stateset_db::kernel::sign_state_proof_hybrid_ed25519_mldsa87_sha384(
            proof, signer_id, &ed_seed, &pq_seed,
        )?;
        Ok((ed_pk, pq_pk, signed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use rust_decimal::Decimal;
    use stateset_core::{
        AddCartItem, BillingInterval, CartAddress, ChargeSubscription, CommitCheckout,
        CreateA2AEscrow, CreateCart, CreateCustomer, CreateSubscription, CreateSubscriptionPlan,
        CurrencyCode, EconomicCommitment, ExecutionStatus, FundA2AEscrow, KernelCommandPolicy,
        KernelPrincipal, Money, PaymentMethodType, PrincipalKind,
    };
    use std::str::FromStr;

    fn payment_command() -> CommandEnvelope<CreatePayment> {
        let mut command = CommandEnvelope::preview(
            "payments.create",
            "binding-preview-1",
            KernelPrincipal {
                id: "agent:test".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:test".into()),
                delegated_by: Some("user:test".into()),
                capabilities: vec!["payments.create".into()],
            },
            CreatePayment {
                amount: Decimal::from_str("12.34").expect("valid test decimal"),
                payment_method: PaymentMethodType::CreditCard,
                ..Default::default()
            },
        );
        command.store_id = Some("store:test".into());
        command.issued_at = Utc::now();
        command
    }

    #[test]
    fn json_dispatch_preserves_preview_safety_and_receipt_contract() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let policy = KernelPolicy::new("test-policy")
            .allow("payments.create", KernelCommandPolicy::requiring(["payments.create"]));
        let command = payment_command();
        let receipt = commerce
            .execute_kernel_command(
                serde_json::to_value(&command).expect("serialize command"),
                policy,
            )
            .expect("execute preview");
        let receipt: stateset_core::ExecutionReceipt<stateset_core::Payment> =
            serde_json::from_value(receipt).expect("typed receipt");

        assert_eq!(receipt.status, ExecutionStatus::Previewed);
        assert_eq!(commerce.payments().count(Default::default()).expect("count payments"), 0);
    }

    #[test]
    fn kernel_audit_accessor_verifies_and_checkpoints_the_receipt_chain() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let policy = KernelPolicy::new("test-policy")
            .allow("payments.create", KernelCommandPolicy::requiring(["payments.create"]));
        let empty = commerce.kernel_audit().expect("audit").verify_chain().expect("verify");
        assert!(empty.valid);
        assert_eq!(empty.entries, 0);

        let command = payment_command();
        commerce
            .execute_kernel_command(
                serde_json::to_value(&command).expect("serialize command"),
                policy,
            )
            .expect("execute preview");
        let audit = commerce.kernel_audit().expect("audit");
        let verification = audit.verify_chain().expect("verify");
        assert!(verification.valid);
        assert_eq!(verification.entries, 1);
        let checkpoint = audit.checkpoint().expect("checkpoint");
        assert_eq!(checkpoint.entries, 1);
        assert_eq!(checkpoint.head_hash, verification.head_hash);
        assert!(audit.verify_checkpoint(&checkpoint).expect("verify checkpoint"));

        let bundle = audit.export_bundle().expect("export bundle");
        assert_eq!(bundle.entries.len(), 1);
        assert_eq!(bundle.checkpoint.head_hash, verification.head_hash);
        assert!(KernelAudit::verify_bundle(&bundle).expect("verify bundle").valid);

        let (private_key, public_key) = stateset_crypto::sign::generate_keypair();
        let signed = audit
            .signed_checkpoint("operator:test", "operator-key-1", &private_key)
            .expect("signed checkpoint");
        let registry = stateset_db::CheckpointKeyRegistry {
            version: "1.0".into(),
            keys: std::collections::BTreeMap::from([(
                "operator-key-1".into(),
                stateset_db::CheckpointKeyRecord {
                    signer_id: "operator:test".into(),
                    public_key_hex: public_key.iter().map(|byte| format!("{byte:02x}")).collect(),
                    valid_from: Utc::now() - chrono::Duration::hours(1),
                    valid_until: Utc::now() + chrono::Duration::hours(1),
                    revoked: false,
                },
            )]),
        };
        assert!(registry.verify(&signed, "operator:test", Utc::now()));
    }

    #[test]
    fn json_dispatch_is_closed_over_the_governed_catalog() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let mut command = serde_json::to_value(payment_command()).expect("serialize command");
        command["command_type"] = serde_json::json!("customers.delete_all");

        let error = commerce
            .execute_kernel_command(command, KernelPolicy::new("test-policy"))
            .expect_err("unsupported command must fail");
        assert!(error.to_string().contains("unsupported governed kernel command type"));
    }

    #[test]
    fn governed_payment_binds_policy_commitment_to_domain_amount() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let policy = KernelPolicy::new("economic-policy").allow(
            "payments.create",
            KernelCommandPolicy::requiring(["payments.create"]).with_max_amount(Money::new(
                Decimal::from_str("100.00").expect("decimal"),
                CurrencyCode::USD,
            )),
        );
        let mut command = payment_command();
        command.commitment = Some(EconomicCommitment {
            budget_id: Some("budget:cx".into()),
            amount: Some(
                Money::new(Decimal::from_str("10.00").expect("decimal"), CurrencyCode::USD)
                    .to_wire(),
            ),
            asset_amount: None,
            counterparty_id: Some("customer:test".into()),
            quantity: None,
            evidence: vec!["ticket:123".into()],
        });

        let receipt = commerce
            .execute_kernel_command(
                serde_json::to_value(&command).expect("serialize command"),
                policy,
            )
            .expect("execute governed preview");
        let receipt: stateset_core::ExecutionReceipt<stateset_core::Payment> =
            serde_json::from_value(receipt).expect("typed receipt");

        assert_eq!(receipt.status, ExecutionStatus::Rejected);
        assert_eq!(receipt.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
        let context = receipt.economic_context.expect("economic receipt context");
        assert_eq!(
            context.commitment.and_then(|commitment| commitment.budget_id),
            Some("budget:cx".into())
        );
        assert_eq!(commerce.payments().count(Default::default()).expect("count payments"), 0);
    }

    #[test]
    fn governed_payment_binds_declared_counterparty_to_customer_identity() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let customer = commerce
            .customers()
            .create(CreateCustomer {
                email: "counterparty@example.com".into(),
                first_name: "Grace".into(),
                last_name: "Buyer".into(),
                ..Default::default()
            })
            .expect("create customer");
        let declared = format!("customer:{}", uuid::Uuid::new_v4());
        let policy = KernelPolicy::new("counterparty-policy").allow(
            "payments.create",
            KernelCommandPolicy::requiring(["payments.create"])
                .for_counterparties([declared.clone()]),
        );
        let mut command = payment_command();
        command.payload.customer_id = Some(customer.id);
        command.commitment = Some(
            EconomicCommitment::for_money(
                "budget:not-required",
                Money::new(Decimal::from_str("12.34").expect("decimal"), CurrencyCode::USD),
            )
            .with_counterparty(declared),
        );

        let receipt = commerce
            .kernel_executor(policy)
            .expect("kernel executor")
            .execute_create_payment(&command)
            .expect("execute preview");

        assert_eq!(receipt.status, ExecutionStatus::Rejected);
        assert_eq!(receipt.error_code.as_deref(), Some("kernel.commitment_counterparty_mismatch"));
    }

    #[test]
    fn governed_escrow_binds_exact_asset_before_custody_changes() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let rule = KernelCommandPolicy::requiring([] as [&str; 0])
            .with_max_asset_amount(Decimal::from_str("100.00").expect("decimal"), "USDC");
        let policy = KernelPolicy::new("asset-policy")
            .allow("a2a.escrow.create", rule.clone())
            .allow("a2a.escrow.fund", rule);
        let executor = commerce.kernel_executor(policy).expect("kernel executor");
        let principal = KernelPrincipal {
            id: "agent:test".into(),
            kind: PrincipalKind::Agent,
            tenant_id: Some("tenant:test".into()),
            delegated_by: Some("user:test".into()),
            capabilities: vec![],
        };
        let mut create = CommandEnvelope::preview(
            "a2a.escrow.create",
            "asset-create-1",
            principal.clone(),
            CreateA2AEscrow {
                quote_id: None,
                payment_id: None,
                buyer_address: "did:key:buyer".into(),
                seller_address: "did:key:seller".into(),
                amount: Decimal::from_str("25.125").expect("decimal"),
                asset: "usdc".into(),
                network: "eip155:8453".into(),
                release_conditions: vec![],
                expires_at: Utc::now() + chrono::Duration::hours(1),
                auto_release_after: None,
                metadata: None,
            },
        )
        .into_apply();
        create.store_id = Some("store:test".into());
        create.commitment = Some(EconomicCommitment::for_asset(
            Decimal::from_str("25.125").expect("decimal"),
            "USDC",
        ));
        let created = executor.execute_create_a2a_escrow(&create).expect("create escrow");
        assert_eq!(created.status, ExecutionStatus::Succeeded);
        let escrow = created.result.expect("created escrow");
        assert_eq!(escrow.asset, "USDC");

        let mut wrong_fund = CommandEnvelope::preview(
            "a2a.escrow.fund",
            "asset-fund-wrong",
            principal.clone(),
            FundA2AEscrow { escrow_id: escrow.id.clone() },
        )
        .into_apply();
        wrong_fund.store_id = Some("store:test".into());
        wrong_fund.commitment = Some(EconomicCommitment::for_asset(
            Decimal::from_str("25.124").expect("decimal"),
            "USDC",
        ));
        let rejected = executor.execute_fund_a2a_escrow(&wrong_fund).expect("reject mismatch");
        assert_eq!(rejected.status, ExecutionStatus::Rejected);
        assert_eq!(rejected.error_code.as_deref(), Some("kernel.commitment_asset_mismatch"));

        let mut fund = CommandEnvelope::preview(
            "a2a.escrow.fund",
            "asset-fund-correct",
            principal,
            FundA2AEscrow { escrow_id: escrow.id },
        )
        .into_apply();
        fund.store_id = Some("store:test".into());
        fund.commitment = Some(EconomicCommitment::for_asset(
            Decimal::from_str("25.125").expect("decimal"),
            "USDC",
        ));
        let funded = executor.execute_fund_a2a_escrow(&fund).expect("fund escrow");
        assert_eq!(funded.status, ExecutionStatus::Succeeded);
        assert_eq!(
            funded.result.expect("funded escrow").status,
            stateset_core::A2AEscrowStatus::Active
        );
    }

    #[test]
    fn economic_agent_runtime_compiles_authority_into_execution() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let agent =
            EconomicAgent::new("agent:test", "user:test", "payments", "tenant:test", "store:test")
                .with_capabilities(["payments.create"]);
        let authority = EconomicAuthority::new("agent-authority-v1").allow(
            "payments.create",
            stateset_core::EconomicAuthorityRule::money(
                "payments.create",
                Money::new(Decimal::from_str("20.00").expect("decimal"), CurrencyCode::USD),
                Money::new(Decimal::from_str("100.00").expect("decimal"), CurrencyCode::USD),
            ),
        );
        let runtime = commerce.agent(agent, &authority).expect("agent runtime");
        let mut command = runtime.command(
            "payments.create",
            "agent-runtime-payment",
            CreatePayment {
                amount: Decimal::from_str("25.00").expect("decimal"),
                payment_method: PaymentMethodType::CreditCard,
                ..Default::default()
            },
        );
        command.commitment = Some(EconomicCommitment::for_money(
            "budget:not-required",
            Money::new(Decimal::from_str("25.00").expect("decimal"), CurrencyCode::USD),
        ));

        let receipt = runtime.executor().execute_create_payment(&command).expect("execute");
        assert_eq!(receipt.status, ExecutionStatus::Rejected);
        assert!(
            receipt
                .policy
                .expect("policy")
                .reason_codes
                .contains(&"policy.approval_required".to_string())
        );
    }

    #[test]
    fn canonical_pay_intent_previews_promotes_and_fails_closed() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let agent =
            EconomicAgent::new("agent:test", "user:test", "payments", "tenant:test", "store:test")
                .with_capabilities(["payments.create"]);
        let authority = EconomicAuthority::new("canonical-intent-policy").allow(
            "payments.create",
            stateset_core::EconomicAuthorityRule::money(
                "payments.create",
                Money::new(Decimal::from_str("20.00").expect("decimal"), CurrencyCode::USD),
                Money::new(Decimal::from_str("100.00").expect("decimal"), CurrencyCode::USD),
            ),
        );
        let runtime = commerce.agent(agent, &authority).expect("agent runtime");
        let amount = Money::new(Decimal::from_str("12.34").expect("decimal"), CurrencyCode::USD);
        let intent = runtime.transactions().pay(
            "canonical-pay-1",
            EconomicCommitment {
                budget_id: None,
                amount: Some(amount.to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: Vec::new(),
            },
            serde_json::to_value(CreatePayment {
                amount: Decimal::from_str("12.34").expect("decimal"),
                payment_method: PaymentMethodType::CreditCard,
                ..Default::default()
            })
            .expect("payment payload"),
        );

        let preview: stateset_core::ExecutionReceipt<stateset_core::Payment> =
            serde_json::from_value(runtime.preview_intent(&intent).expect("preview intent"))
                .expect("preview receipt");
        assert_eq!(preview.status, ExecutionStatus::Previewed, "preview receipt: {preview:?}");
        assert_eq!(commerce.payments().count(Default::default()).expect("count payments"), 0);

        let applied: stateset_core::ExecutionReceipt<stateset_core::Payment> =
            serde_json::from_value(runtime.apply_intent(&intent).expect("apply intent"))
                .expect("applied receipt");
        assert_eq!(applied.status, ExecutionStatus::Succeeded);
        assert!(applied.result.is_some());
        assert_eq!(commerce.payments().count(Default::default()).expect("count payments"), 1);

        let replay: stateset_core::ExecutionReceipt<stateset_core::Payment> =
            serde_json::from_value(runtime.apply_intent(&intent).expect("replay intent"))
                .expect("replay receipt");
        assert_eq!(replay.receipt_id, applied.receipt_id);
        assert_eq!(commerce.payments().count(Default::default()).expect("count payments"), 1);

        let mut mismatched = intent.clone();
        mismatched.agent_id = "agent:other".into();
        let error = runtime.preview_intent(&mismatched).expect_err("identity mismatch must fail");
        assert!(error.to_string().contains("identity does not match"));

        let mut missing_commitment = intent;
        missing_commitment.commitment = None;
        missing_commitment.idempotency_key = "canonical-pay-missing-commitment".into();
        let error =
            runtime.preview_intent(&missing_commitment).expect_err("missing commitment must fail");
        assert!(error.to_string().contains("requires an exact money or asset commitment"));

        let unsupported = runtime.transactions().quote("canonical-quote-1", serde_json::json!({}));
        let error = runtime.preview_intent(&unsupported).expect_err("unsupported verb must fail");
        assert!(error.to_string().contains("no atomic governed execution mapping"));
    }

    #[test]
    fn durable_budget_is_consumed_atomically_and_retries_do_not_double_debit() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let policy = KernelPolicy::new("budget-policy").allow(
            "payments.create",
            KernelCommandPolicy::requiring(["payments.create"]).with_budget().with_max_amount(
                Money::new(Decimal::from_str("100.00").expect("decimal"), CurrencyCode::USD),
            ),
        );
        let executor = commerce.kernel_executor(policy).expect("kernel executor");
        let now = Utc::now();
        let budget = stateset_core::EconomicBudget::new(
            "budget:daily",
            "agent:test",
            Money::new(Decimal::from_str("20.00").expect("decimal"), CurrencyCode::USD),
            now - chrono::Duration::minutes(1),
            now + chrono::Duration::days(1),
        )
        .for_scope("tenant:test", "store:test");
        executor.provision_economic_budget(&budget).expect("provision budget");
        let identical = executor
            .provision_economic_budget(&budget)
            .expect("identical provisioning is idempotent");
        assert_eq!(identical.available.amount, "20.00");
        let mut conflicting = budget;
        conflicting.limit =
            Money::new(Decimal::from_str("21.00").expect("decimal"), CurrencyCode::USD).to_wire();
        let conflict = executor
            .provision_economic_budget(&conflicting)
            .expect_err("budget definitions are immutable");
        assert!(matches!(conflict, CommerceError::Conflict(_)));

        let mut command = payment_command();
        command.commitment = Some(EconomicCommitment::for_money(
            "budget:daily",
            Money::new(Decimal::from_str("12.34").expect("decimal"), CurrencyCode::USD),
        ));
        let preview = executor.execute_create_payment(&command).expect("preview payment");
        assert_eq!(preview.status, ExecutionStatus::Previewed);
        let before_apply = executor
            .economic_budget_status("budget:daily")
            .expect("budget status")
            .expect("budget exists");
        assert_eq!(before_apply.committed.amount, "0");

        let command = command.into_apply();
        let receipt = executor.execute_create_payment(&command).expect("apply payment");
        assert_eq!(receipt.status, ExecutionStatus::Succeeded);

        let replay = executor.execute_create_payment(&command).expect("idempotent replay");
        assert_eq!(replay.receipt_id, receipt.receipt_id);
        let mut overrun = payment_command().into_apply();
        overrun.idempotency_key = "budget-overrun".into();
        overrun.payload.amount = Decimal::from_str("8.00").expect("decimal");
        overrun.commitment = Some(EconomicCommitment::for_money(
            "budget:daily",
            Money::new(Decimal::from_str("8.00").expect("decimal"), CurrencyCode::USD),
        ));
        let rejected = executor.execute_create_payment(&overrun).expect("budget rejection");
        assert_eq!(rejected.status, ExecutionStatus::Rejected);
        assert_eq!(rejected.error_code.as_deref(), Some("kernel.budget_exceeded"));
        let status = executor
            .economic_budget_status("budget:daily")
            .expect("budget status")
            .expect("budget exists");
        assert_eq!(status.committed.amount, "12.34");
        assert_eq!(status.available.amount, "7.66");
    }

    #[test]
    fn concurrent_commands_cannot_overspend_one_budget() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let policy = KernelPolicy::new("concurrent-budget-policy").allow(
            "payments.create",
            KernelCommandPolicy::requiring(["payments.create"]).with_budget(),
        );
        let executor = commerce.kernel_executor(policy).expect("kernel executor");
        let now = Utc::now();
        let budget = stateset_core::EconomicBudget::new(
            "budget:concurrent",
            "agent:test",
            Money::new(Decimal::from_str("20.00").expect("decimal"), CurrencyCode::USD),
            now - chrono::Duration::minutes(1),
            now + chrono::Duration::days(1),
        )
        .for_scope("tenant:test", "store:test");
        executor.provision_economic_budget(&budget).expect("provision budget");

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let handles: Vec<_> = ["concurrent-a", "concurrent-b"]
            .into_iter()
            .map(|key| {
                let executor = executor.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut command = payment_command().into_apply();
                    command.idempotency_key = key.into();
                    command.payload.amount = Decimal::from_str("12.00").expect("decimal");
                    command.commitment = Some(EconomicCommitment::for_money(
                        "budget:concurrent",
                        Money::new(Decimal::from_str("12.00").expect("decimal"), CurrencyCode::USD),
                    ));
                    barrier.wait();
                    executor.execute_create_payment(&command).expect("concurrent command")
                })
            })
            .collect();
        barrier.wait();
        let receipts: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().expect("worker did not panic"))
            .collect();
        assert_eq!(
            receipts.iter().filter(|receipt| receipt.status == ExecutionStatus::Succeeded).count(),
            1
        );
        assert_eq!(
            receipts
                .iter()
                .filter(|receipt| receipt.error_code.as_deref() == Some("kernel.budget_exceeded"))
                .count(),
            1
        );
        let status = executor
            .economic_budget_status("budget:concurrent")
            .expect("budget status")
            .expect("budget exists");
        assert_eq!(status.committed.amount, "12.00");
        assert_eq!(status.available.amount, "8.00");
    }

    #[test]
    fn subscription_charge_binds_cycle_amount_customer_and_budget_atomically() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let customer = commerce
            .customers()
            .create(CreateCustomer {
                email: "subscriber@example.com".into(),
                first_name: "Ada".into(),
                last_name: "Buyer".into(),
                ..Default::default()
            })
            .expect("create customer");
        let plan = commerce
            .subscriptions()
            .create_plan(CreateSubscriptionPlan {
                name: "Kernel plan".into(),
                billing_interval: BillingInterval::Monthly,
                price: Decimal::from_str("12.34").expect("decimal"),
                currency: Some(CurrencyCode::USD),
                ..Default::default()
            })
            .expect("create plan");
        commerce.subscriptions().activate_plan(plan.id).expect("activate plan");
        let subscription = commerce
            .subscriptions()
            .subscribe(CreateSubscription {
                customer_id: customer.id,
                plan_id: plan.id,
                skip_trial: Some(true),
                ..Default::default()
            })
            .expect("create subscription");
        let now = Utc::now();
        let cycle = commerce
            .subscriptions()
            .create_billing_cycle(subscription.id, 2, now, now + chrono::Duration::days(30))
            .expect("create billing cycle");
        assert_eq!(cycle.total, Decimal::from_str("12.34").expect("decimal"));

        let counterparty = format!("customer:{}", customer.id);
        let wrong_counterparty = format!("customer:{}", uuid::Uuid::new_v4());
        let policy = KernelPolicy::new("subscription-budget-policy").allow(
            "subscriptions.charge",
            KernelCommandPolicy::requiring(["subscriptions.charge"])
                .with_budget()
                .with_max_amount(Money::new(
                    Decimal::from_str("20.00").expect("decimal"),
                    CurrencyCode::USD,
                ))
                .for_counterparties([counterparty.clone(), wrong_counterparty.clone()]),
        );
        let executor = commerce.kernel_executor(policy).expect("kernel executor");
        let budget = stateset_core::EconomicBudget::new(
            "budget:subscriptions",
            "agent:test",
            Money::new(Decimal::from_str("20.00").expect("decimal"), CurrencyCode::USD),
            now - chrono::Duration::minutes(1),
            now + chrono::Duration::days(1),
        )
        .for_scope("tenant:test", "store:test");
        executor.provision_economic_budget(&budget).expect("provision budget");

        let mut command = CommandEnvelope::preview(
            "subscriptions.charge",
            "subscription-charge-1",
            KernelPrincipal {
                id: "agent:test".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:test".into()),
                delegated_by: Some("user:test".into()),
                capabilities: vec!["subscriptions.charge".into()],
            },
            ChargeSubscription {
                billing_cycle_id: cycle.id,
                payment_method: PaymentMethodType::CreditCard,
                processor: Some("test".into()),
            },
        );
        command.store_id = Some("store:test".into());
        command.commitment = Some(
            EconomicCommitment::for_money(
                "budget:subscriptions",
                Money::new(Decimal::from_str("12.34").expect("decimal"), CurrencyCode::USD),
            )
            .with_counterparty(counterparty),
        );

        let mut wrong_target = command.clone().into_apply();
        wrong_target.command_id = uuid::Uuid::new_v4();
        wrong_target.idempotency_key = "subscription-charge-wrong-customer".into();
        wrong_target.commitment.as_mut().expect("commitment").counterparty_id =
            Some(wrong_counterparty);
        let rejected =
            executor.execute_charge_subscription(&wrong_target).expect("reject wrong counterparty");
        assert_eq!(rejected.status, ExecutionStatus::Rejected);
        assert_eq!(rejected.error_code.as_deref(), Some("kernel.commitment_counterparty_mismatch"));

        let preview = executor.execute_charge_subscription(&command).expect("preview charge");
        assert_eq!(preview.status, ExecutionStatus::Previewed);
        let status = executor
            .economic_budget_status("budget:subscriptions")
            .expect("budget status")
            .expect("budget exists");
        assert_eq!(status.committed.amount, "0");

        let receipt =
            executor.execute_charge_subscription(&command.into_apply()).expect("apply charge");
        assert_eq!(receipt.status, ExecutionStatus::Succeeded);
        let status = executor
            .economic_budget_status("budget:subscriptions")
            .expect("budget status")
            .expect("budget exists");
        assert_eq!(status.committed.amount, "12.34");
        assert_eq!(status.available.amount, "7.66");
    }

    #[test]
    fn checkout_binds_repriced_total_and_rolls_back_order_on_commitment_mismatch() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let cart = commerce
            .carts()
            .create(CreateCart {
                customer_email: Some("checkout@example.com".into()),
                customer_name: Some("Kernel Buyer".into()),
                items: Some(vec![AddCartItem {
                    sku: "KERNEL-CHECKOUT".into(),
                    name: "Governed item".into(),
                    quantity: 2,
                    unit_price: Decimal::from_str("12.50").expect("decimal"),
                    ..Default::default()
                }]),
                shipping_address: Some(CartAddress {
                    first_name: "Kernel".into(),
                    last_name: "Buyer".into(),
                    line1: "1 Economic Way".into(),
                    city: "Vancouver".into(),
                    postal_code: "V5K 0A1".into(),
                    country: "CA".into(),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("create checkoutable cart");
        assert_eq!(cart.grand_total, Decimal::from_str("25.00").expect("decimal"));

        let policy = KernelPolicy::new("checkout-budget-policy").allow(
            "checkout.commit",
            KernelCommandPolicy::requiring(["checkout.commit"]).with_budget().with_max_amount(
                Money::new(Decimal::from_str("30.00").expect("decimal"), CurrencyCode::USD),
            ),
        );
        let executor = commerce.kernel_executor(policy).expect("kernel executor");
        let now = Utc::now();
        executor
            .provision_economic_budget(
                &stateset_core::EconomicBudget::new(
                    "budget:checkout",
                    "agent:test",
                    Money::new(Decimal::from_str("30.00").expect("decimal"), CurrencyCode::USD),
                    now - chrono::Duration::minutes(1),
                    now + chrono::Duration::days(1),
                )
                .for_scope("tenant:test", "store:test"),
            )
            .expect("provision budget");
        let mut command = CommandEnvelope::preview(
            "checkout.commit",
            "checkout-commit-1",
            KernelPrincipal {
                id: "agent:test".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:test".into()),
                delegated_by: Some("user:test".into()),
                capabilities: vec!["checkout.commit".into()],
            },
            CommitCheckout::new(cart.id),
        );
        command.store_id = Some("store:test".into());
        command.commitment = Some(EconomicCommitment::for_money(
            "budget:checkout",
            Money::new(Decimal::from_str("25.00").expect("decimal"), CurrencyCode::USD),
        ));

        let preview = executor.execute_commit_checkout(&command).expect("preview checkout");
        assert_eq!(preview.status, ExecutionStatus::Previewed);
        assert_eq!(
            executor
                .economic_budget_status("budget:checkout")
                .expect("budget status")
                .expect("budget exists")
                .committed
                .amount,
            "0"
        );

        let mut mismatch = command.clone().into_apply();
        mismatch.command_id = uuid::Uuid::new_v4();
        mismatch.idempotency_key = "checkout-commit-mismatch".into();
        mismatch.commitment = Some(EconomicCommitment::for_money(
            "budget:checkout",
            Money::new(Decimal::from_str("24.00").expect("decimal"), CurrencyCode::USD),
        ));
        let rejected = executor.execute_commit_checkout(&mismatch).expect("reject mismatch");
        assert_eq!(rejected.status, ExecutionStatus::Rejected);
        assert_eq!(rejected.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
        assert!(
            commerce.carts().get(cart.id).expect("cart lookup").expect("cart").order_id.is_none()
        );

        let applied = executor
            .execute_commit_checkout(&command.clone().into_apply())
            .expect("apply checkout");
        assert_eq!(applied.status, ExecutionStatus::Succeeded);
        assert_eq!(
            executor
                .economic_budget_status("budget:checkout")
                .expect("budget status")
                .expect("budget exists")
                .committed
                .amount,
            "25.00"
        );

        let mut second_command = command.into_apply();
        second_command.command_id = uuid::Uuid::new_v4();
        second_command.idempotency_key = "checkout-commit-second-command".into();
        let second = executor
            .execute_commit_checkout(&second_command)
            .expect("reject second economic command");
        assert_eq!(second.status, ExecutionStatus::Rejected);
        assert_eq!(second.error_code.as_deref(), Some("commerce.checkout.conflict"));
        assert_eq!(
            executor
                .economic_budget_status("budget:checkout")
                .expect("budget status")
                .expect("budget exists")
                .committed
                .amount,
            "25.00"
        );

        let listed = commerce
            .list_economic_budgets(&EconomicBudgetFilter {
                principal_id: Some("agent:test".into()),
                tenant_id: Some("tenant:test".into()),
                store_id: Some("store:test".into()),
                currency: Some("usd".into()),
                limit: Some(10),
            })
            .expect("list economic budgets");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].budget.budget_id, "budget:checkout");
        assert_eq!(listed[0].committed.amount, "25.00");
        assert_eq!(listed[0].available.amount, "5.00");

        let commitments = commerce
            .list_economic_budget_commitments("budget:checkout", Some(10))
            .expect("list budget commitments");
        assert_eq!(commitments.len(), 1);
        assert_eq!(commitments[0].budget_id, "budget:checkout");
        assert_eq!(commitments[0].idempotency_key, "checkout-commit-1");
        assert_eq!(commitments[0].amount.amount, "25.00");
        assert_eq!(commitments[0].amount.currency, stateset_core::CurrencyCode::USD);
    }

    #[test]
    fn commerce_exports_signed_ed25519_state_proof_verifiable_offline() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let seed = [0x42u8; 32];
        let signed = commerce
            .export_signed_state_proof_ed25519(
                Some("store:embedded-signed"),
                "operator:embedded-1",
                &seed,
            )
            .expect("export signed state proof");
        assert_eq!(signed.signature_algorithm, "ed25519");
        assert_eq!(signed.signer_id, "operator:embedded-1");
        assert_eq!(signed.proof.merkle_root_sha384.len(), 96);

        // Known Ed25519 public key for seed [0x42; 32]
        let expected_pk: [u8; 32] = [
            0x21, 0x52, 0xf8, 0xd1, 0x9b, 0x79, 0x1d, 0x24, 0x45, 0x32, 0x42, 0xe1, 0x5f, 0x2e,
            0xab, 0x6c, 0xb7, 0xcf, 0xfa, 0x7b, 0x6a, 0x5e, 0xd3, 0x00, 0x97, 0x96, 0x0e, 0x06,
            0x98, 0x81, 0xdb, 0x12,
        ];
        let check =
            stateset_db::kernel::verify_signed_state_proof_ed25519_bytes(&signed, &expected_pk);
        assert!(check.valid, "expected valid signed state proof, errors={:?}", check.errors);
    }

    #[test]
    fn commerce_exports_cnsa2_full_sha384_state_proofs_and_pqc_checkpoints() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let pq_seed_hex = "55".repeat(32);
        let ed_seed_hex = "77".repeat(32);

        // 1. Full 48-byte SHA-384 ML-DSA-87 state proof passes Cnsa2Strict
        let (pq_pk, pqc_signed) = commerce
            .export_signed_state_proof_mldsa87_sha384_hex(
                Some("store:cnsa2-embedded"),
                "operator:cnsa2-node",
                &pq_seed_hex,
            )
            .expect("export full sha384 mldsa87");
        assert_eq!(pqc_signed.signature_algorithm, "mldsa87-sha384");
        let check = KernelAudit::verify_signed_state_proof_mldsa87_hex_with_policy(
            &pqc_signed,
            &pq_pk,
            stateset_db::kernel::StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify strict");
        assert!(check.valid, "errors: {:?}", check.errors);

        // 2. Full 48-byte SHA-384 Hybrid state proof passes Cnsa2Strict
        let (ed_pk, hyb_pq_pk, hyb_signed) = commerce
            .export_signed_state_proof_hybrid_sha384_hex(
                Some("store:cnsa2-embedded"),
                "operator:hybrid-node",
                &ed_seed_hex,
                &pq_seed_hex,
            )
            .expect("export hybrid sha384");
        assert_eq!(hyb_signed.signature_algorithm, "ed25519+mldsa87-sha384");
        let hyb_check = KernelAudit::verify_signed_state_proof_hybrid_hex_with_policy(
            &hyb_signed,
            &ed_pk,
            &hyb_pq_pk,
            stateset_db::kernel::StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("verify hybrid strict");
        assert!(hyb_check.valid, "errors: {:?}", hyb_check.errors);

        // 3. ML-DSA-87 & Hybrid kernel audit checkpoints verify under Cnsa2Strict
        let audit = commerce.kernel_audit().expect("audit");
        let pq_seed = [0x55u8; 32];
        let ed_seed = [0x77u8; 32];
        let pq_cp = audit
            .signed_checkpoint_mldsa87_sha384("operator:cnsa2-node", "pq-k1", &pq_seed)
            .expect("sign pq checkpoint");
        let hyb_cp = audit
            .signed_checkpoint_hybrid_sha384("operator:cnsa2-node", "hyb-k1", &ed_seed, &pq_seed)
            .expect("sign hyb checkpoint");
        let now = Utc::now();
        let trusted = std::collections::BTreeMap::from([
            (
                "pq-k1".to_string(),
                stateset_db::PqcCheckpointKey {
                    signer_id: "operator:cnsa2-node".into(),
                    key: stateset_db::CheckpointVerificationKey::MlDsa87(
                        hex::decode(&pq_pk).expect("pq pk"),
                    ),
                    valid_from: now - chrono::Duration::hours(1),
                    valid_until: now + chrono::Duration::hours(1),
                    revoked: false,
                },
            ),
            (
                "hyb-k1".to_string(),
                stateset_db::PqcCheckpointKey {
                    signer_id: "operator:cnsa2-node".into(),
                    key: stateset_db::CheckpointVerificationKey::Ed25519MlDsa87 {
                        ed25519: hex::decode(&ed_pk).expect("ed pk").try_into().expect("32 bytes"),
                        mldsa87: hex::decode(&hyb_pq_pk).expect("pq pk"),
                    },
                    valid_from: now - chrono::Duration::hours(1),
                    valid_until: now + chrono::Duration::hours(1),
                    revoked: false,
                },
            ),
        ]);
        assert!(KernelAudit::verify_signed_checkpoint_pqc(
            &pq_cp,
            &trusted,
            "operator:cnsa2-node",
            now,
            stateset_db::kernel::StateProofSecurityPolicy::Cnsa2Strict,
        ));
        assert!(KernelAudit::verify_signed_checkpoint_pqc(
            &hyb_cp,
            &trusted,
            "operator:cnsa2-node",
            now,
            stateset_db::kernel::StateProofSecurityPolicy::Cnsa2Strict,
        ));
    }
}
