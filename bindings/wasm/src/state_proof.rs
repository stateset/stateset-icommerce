//! Offline CNSA 2.0 (`SHA-384` + `RFC 8785 JCS`) store state proof
//! verification and signing for WebAssembly (browsers, Cloudflare Workers,
//! Deno, Bun, and Node.js).
//!
//! Delegates directly to [`stateset_crypto::state_proof`] so proofs verified
//! or signed in WebAssembly are 100% wire-compatible with `stateset-embedded`,
//! `stateset-http` (`GET /api/v1/kernel/state-proof`), and all 10 language SDKs.
//!
//! Supports:
//! - Unsigned CNSA 2.0 `SHA-384` Merkle root + domain leaf + GL balance verification
//! - Full 48-byte `SHA-384` CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` (`mldsa87-sha384`)
//! - Full 48-byte `SHA-384` hybrid `Ed25519 + ML-DSA-87` (`ed25519+mldsa87-sha384`)
//! - Backward-compatible verification of classical `ed25519` and legacy `mldsa87` / `ed25519+mldsa87`
//! - Algorithm-agile `M-of-N` classical, pure PQ (`ML-DSA-87`), and hybrid quorums
//! - Policy-enforced verification via [`StateProofSecurityPolicy`] (`cnsa2_strict`, `post_quantum_required`, `legacy_compatible`)

use std::collections::BTreeMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};
pub use stateset_crypto::state_proof::{
    QuorumSignedStateProof, QuorumSignerSeed, QuorumStateProofSignature,
    QuorumStateProofVerification, QuorumTrustedKey, STATE_PROOF_ALG_ED25519,
    STATE_PROOF_ALG_HYBRID_LEGACY, STATE_PROOF_ALG_HYBRID_SHA384, STATE_PROOF_ALG_MLDSA87_LEGACY,
    STATE_PROOF_ALG_MLDSA87_SHA384, STATE_PROOF_HASH_ALGORITHM, STATE_PROOF_SCHEMA_VERSION,
    SignedStateProof, StateProofSecurityPolicy, StateProofVerification, StoreStateLeaf,
    VerifiableStateProof, build_state_leaf, compute_leaf_checksum_sha384,
    compute_sha384_merkle_root, verify_quorum_signed_state_proof_ed25519_hex,
    verify_quorum_state_proof_with_policy, verify_signed_state_proof_ed25519_hex,
    verify_signed_state_proof_ed25519_hex_with_policy,
    verify_signed_state_proof_hybrid_ed25519_mldsa87_hex,
    verify_signed_state_proof_hybrid_hex_with_policy, verify_signed_state_proof_mldsa87_hex,
    verify_signed_state_proof_mldsa87_hex_with_policy, verify_state_proof_offline,
};
use wasm_bindgen::prelude::*;

/// Input leaf descriptor used when constructing a fresh proof from JS/WASM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreStateLeafInput {
    pub domain: String,
    pub record_count: u64,
    pub summary: serde_json::Value,
}

/// Legacy Ed25519 signer entry for WASM quorum signing (`{ signer_id, seed_hex }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuorumSignerSeedInput {
    pub signer_id: String,
    pub seed_hex: String,
}

fn now_rfc3339_utc() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

fn to_js_json_value<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    value.serialize(&serializer).map_err(|e| JsError::new(&format!("JS serialization failed: {e}")))
}

/// Assemble a [`VerifiableStateProof`] from domain leaves and audit chain metadata using the current UTC clock.
pub fn assemble_state_proof(
    store_id: Option<String>,
    audit_chain_head: Option<String>,
    audit_chain_entries: u64,
    audit_chain_valid: bool,
    leaves: Vec<StoreStateLeaf>,
) -> Result<VerifiableStateProof, String> {
    stateset_crypto::state_proof::assemble_state_proof(
        store_id,
        now_rfc3339_utc(),
        audit_chain_head,
        audit_chain_entries,
        audit_chain_valid,
        leaves,
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with Ed25519 using a 64-char hex 32-byte seed.
pub fn sign_state_proof_ed25519_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    seed_hex: &str,
) -> Result<(String, SignedStateProof), String> {
    stateset_crypto::state_proof::sign_state_proof_ed25519_hex(
        proof,
        signer_id,
        seed_hex,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with legacy FIPS 204 `ML-DSA-87` (`mldsa87`, 32-byte truncated SHA-384).
pub fn sign_state_proof_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed_hex: &str,
) -> Result<(String, SignedStateProof), String> {
    stateset_crypto::state_proof::sign_state_proof_mldsa87_hex(
        proof,
        signer_id,
        mldsa87_seed_hex,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`
/// over the **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
pub fn sign_state_proof_mldsa87_sha384_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    mldsa87_seed_hex: &str,
) -> Result<(String, SignedStateProof), String> {
    stateset_crypto::state_proof::sign_state_proof_mldsa87_sha384_hex(
        proof,
        signer_id,
        mldsa87_seed_hex,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with legacy hybrid classical Ed25519 + ML-DSA-87 (`ed25519+mldsa87`).
pub fn sign_state_proof_hybrid_ed25519_mldsa87_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<(String, String, SignedStateProof), String> {
    stateset_crypto::state_proof::sign_state_proof_hybrid_ed25519_mldsa87_hex(
        proof,
        signer_id,
        ed25519_seed_hex,
        mldsa87_seed_hex,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with full 48-byte `SHA-384` hybrid `Ed25519 + ML-DSA-87`
/// (`ed25519+mldsa87-sha384`, zero truncation).
pub fn sign_state_proof_hybrid_sha384_hex(
    proof: VerifiableStateProof,
    signer_id: impl Into<String>,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<(String, String, SignedStateProof), String> {
    stateset_crypto::state_proof::sign_state_proof_hybrid_sha384_hex(
        proof,
        signer_id,
        ed25519_seed_hex,
        mldsa87_seed_hex,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with multiple Ed25519 signers for M-of-N quorum attestation.
pub fn sign_state_proof_quorum_ed25519_hex(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[QuorumSignerSeedInput],
) -> Result<QuorumSignedStateProof, String> {
    let typed: Vec<QuorumSignerSeed> = signers
        .iter()
        .map(|s| QuorumSignerSeed::Ed25519 {
            signer_id: s.signer_id.clone(),
            seed_hex: s.seed_hex.clone(),
        })
        .collect();
    stateset_crypto::state_proof::sign_state_proof_quorum_with_seeds_hex(
        proof,
        threshold,
        &typed,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Sign a [`VerifiableStateProof`] with algorithm-agile signers (Ed25519, `mldsa87-sha384`,
/// and/or `ed25519+mldsa87-sha384`) for M-of-N quorum attestation.
pub fn sign_state_proof_quorum_with_seeds_hex(
    proof: VerifiableStateProof,
    threshold: usize,
    signers: &[QuorumSignerSeed],
) -> Result<QuorumSignedStateProof, String> {
    stateset_crypto::state_proof::sign_state_proof_quorum_with_seeds_hex(
        proof,
        threshold,
        signers,
        now_rfc3339_utc(),
    )
    .map_err(|e| e.to_string())
}

/// Verify a single [`SignedStateProof`] against a tagged [`QuorumTrustedKey`] under an explicit
/// [`StateProofSecurityPolicy`].
pub fn verify_signed_state_proof_with_policy(
    signed: &SignedStateProof,
    trusted_key: &QuorumTrustedKey,
    policy: StateProofSecurityPolicy,
) -> Result<StateProofVerification, String> {
    match trusted_key {
        QuorumTrustedKey::Ed25519 { public_key_hex } => {
            verify_signed_state_proof_ed25519_hex_with_policy(signed, public_key_hex, policy)
                .map_err(|e| e.to_string())
        }
        QuorumTrustedKey::MlDsa87 { public_key_hex } => {
            verify_signed_state_proof_mldsa87_hex_with_policy(signed, public_key_hex, policy)
                .map_err(|e| e.to_string())
        }
        QuorumTrustedKey::Ed25519MlDsa87 { ed25519_public_key_hex, mldsa87_public_key_hex } => {
            verify_signed_state_proof_hybrid_hex_with_policy(
                signed,
                ed25519_public_key_hex,
                mldsa87_public_key_hex,
                policy,
            )
            .map_err(|e| e.to_string())
        }
    }
}

// ============================================================================
// WASM / JS Exports
// ============================================================================

/// Verify an unsigned CNSA 2.0 (`SHA-384`) store state proof JSON completely offline.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifyStateProof)]
pub fn verify_state_proof_js(proof_json: &str) -> Result<JsValue, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let report = verify_state_proof_offline(&proof);
    to_js_json_value(&report)
}

/// Verify an Ed25519-signed store state proof JSON completely offline using a 64-char hex public key.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProof)]
pub fn verify_signed_state_proof_js(
    signed_proof_json: &str,
    public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_ed25519_hex(&signed, public_key_hex)
        .map_err(|e| JsError::new(&e.to_string()))?;
    to_js_json_value(&report)
}

/// Verify a pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` signed state proof JSON completely offline
/// (supports both full 48-byte `mldsa87-sha384` and legacy `mldsa87`).
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProofMlDsa87)]
pub fn verify_signed_state_proof_mldsa87_js(
    signed_proof_json: &str,
    mldsa87_public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_mldsa87_hex(&signed, mldsa87_public_key_hex)
        .map_err(|e| JsError::new(&e.to_string()))?;
    to_js_json_value(&report)
}

/// Verify a hybrid `ed25519+mldsa87` or `ed25519+mldsa87-sha384` signed state proof JSON offline.
/// Both the classical Ed25519 signature and the FIPS 204 ML-DSA-87 signature must verify.
/// Returns `{ valid, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifySignedStateProofHybrid)]
pub fn verify_signed_state_proof_hybrid_js(
    signed_proof_json: &str,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let report = verify_signed_state_proof_hybrid_ed25519_mldsa87_hex(
        &signed,
        ed25519_public_key_hex,
        mldsa87_public_key_hex,
    )
    .map_err(|e| JsError::new(&e.to_string()))?;
    to_js_json_value(&report)
}

/// Verify a signed state proof JSON against a tagged `QuorumTrustedKey` JSON object
/// (`{ algorithm: "mldsa87" | "ed25519+mldsa87" | "ed25519", ... }`) under an explicit
/// security policy (`"legacy_compatible"`, `"post_quantum_required"`, or `"cnsa2_strict"`).
#[wasm_bindgen(js_name = verifySignedStateProofWithPolicy)]
pub fn verify_signed_state_proof_with_policy_js(
    signed_proof_json: &str,
    trusted_key_json: &str,
    policy: &str,
) -> Result<JsValue, JsError> {
    let signed: SignedStateProof = serde_json::from_str(signed_proof_json)
        .map_err(|e| JsError::new(&format!("invalid signed state proof JSON: {e}")))?;
    let trusted_key: QuorumTrustedKey = serde_json::from_str(trusted_key_json)
        .map_err(|e| JsError::new(&format!("invalid trusted key JSON: {e}")))?;
    let parsed_policy: StateProofSecurityPolicy =
        policy.parse().map_err(|e: stateset_crypto::CryptoError| JsError::new(&e.to_string()))?;
    let report = verify_signed_state_proof_with_policy(&signed, &trusted_key, parsed_policy)
        .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Verify an M-of-N Ed25519 quorum state proof JSON completely offline against a JSON map of
/// `{ [signer_id]: "<64-char hex Ed25519 public key>" }`.
/// Returns `{ valid, threshold, valid_signers, expected_root, actual_root, errors }`.
#[wasm_bindgen(js_name = verifyQuorumStateProof)]
pub fn verify_quorum_state_proof_js(
    quorum_proof_json: &str,
    trusted_keys_json: &str,
    required_threshold: usize,
) -> Result<JsValue, JsError> {
    let quorum: QuorumSignedStateProof = serde_json::from_str(quorum_proof_json)
        .map_err(|e| JsError::new(&format!("invalid quorum state proof JSON: {e}")))?;
    let trusted_keys: BTreeMap<String, String> = serde_json::from_str(trusted_keys_json)
        .map_err(|e| JsError::new(&format!("invalid trusted keys JSON: {e}")))?;
    let report =
        verify_quorum_signed_state_proof_ed25519_hex(&quorum, &trusted_keys, required_threshold)
            .map_err(|e| JsError::new(&e.to_string()))?;
    to_js_json_value(&report)
}

/// Verify an algorithm-agile M-of-N quorum state proof JSON (Ed25519, ML-DSA-87, or Hybrid)
/// completely offline under an explicit security policy
/// (`"legacy_compatible"`, `"post_quantum_required"`, or `"cnsa2_strict"`).
/// `trusted_pqc_keys_json` maps `signer_id` to `{ algorithm: "mldsa87" | "ed25519+mldsa87" | "ed25519", ... }`.
#[wasm_bindgen(js_name = verifyQuorumStateProofWithPolicy)]
pub fn verify_quorum_state_proof_with_policy_js(
    quorum_proof_json: &str,
    trusted_pqc_keys_json: &str,
    required_threshold: usize,
    policy: &str,
) -> Result<JsValue, JsError> {
    let quorum: QuorumSignedStateProof = serde_json::from_str(quorum_proof_json)
        .map_err(|e| JsError::new(&format!("invalid quorum state proof JSON: {e}")))?;
    let trusted_keys: BTreeMap<String, QuorumTrustedKey> =
        serde_json::from_str(trusted_pqc_keys_json)
            .map_err(|e| JsError::new(&format!("invalid trusted_pqc_keys JSON: {e}")))?;
    let parsed_policy: StateProofSecurityPolicy =
        policy.parse().map_err(|e: stateset_crypto::CryptoError| JsError::new(&e.to_string()))?;
    let report = verify_quorum_state_proof_with_policy(
        &quorum,
        &trusted_keys,
        required_threshold,
        parsed_policy,
    )
    .map_err(|e| JsError::new(&e.to_string()))?;
    to_js_json_value(&report)
}

/// Build a canonical CNSA 2.0 (`SHA-384`) `VerifiableStateProof` JSON string from domain leaves.
/// `leaves_json` must be a JSON array of `{ domain, record_count, summary }`.
/// `audit_chain_entries` must be a non-negative safe JS integer (`0..=2^53-1`).
#[wasm_bindgen(js_name = buildStateProof)]
pub fn build_state_proof_js(
    store_id: Option<String>,
    audit_chain_head: Option<String>,
    audit_chain_entries: f64,
    audit_chain_valid: bool,
    leaves_json: &str,
) -> Result<String, JsError> {
    const MAX_SAFE_JS_INTEGER: f64 = 9_007_199_254_740_991.0;
    if !audit_chain_entries.is_finite()
        || audit_chain_entries < 0.0
        || audit_chain_entries.fract() != 0.0
        || audit_chain_entries > MAX_SAFE_JS_INTEGER
    {
        return Err(JsError::new("audit_chain_entries must be a non-negative safe integer"));
    }
    let entries_u64 = audit_chain_entries as u64;
    let inputs: Vec<StoreStateLeafInput> = serde_json::from_str(leaves_json)
        .map_err(|e| JsError::new(&format!("invalid leaves JSON: {e}")))?;
    let mut leaves = Vec::with_capacity(inputs.len());
    for item in inputs {
        let leaf = build_state_leaf(item.domain, item.record_count, item.summary)
            .map_err(|e| JsError::new(&e.to_string()))?;
        leaves.push(leaf);
    }
    let proof = assemble_state_proof(
        store_id.filter(|s| !s.trim().is_empty()),
        audit_chain_head.filter(|s| !s.trim().is_empty()),
        entries_u64,
        audit_chain_valid,
        leaves,
    )
    .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&proof).map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with Ed25519 (64-char hex seed).
/// Returns JSON `{ public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofEd25519)]
pub fn sign_state_proof_ed25519_js(
    proof_json: &str,
    signer_id: &str,
    signing_key_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (public_key_hex, signed_state_proof) =
        sign_state_proof_ed25519_hex(proof, signer_id, signing_key_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with legacy FIPS 204 `ML-DSA-87` (`mldsa87`).
/// Prefer `signStateProofMlDsa87Sha384` for strict CNSA 2.0 Level 5 deployments.
/// Returns JSON `{ public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofMlDsa87)]
pub fn sign_state_proof_mldsa87_js(
    proof_json: &str,
    signer_id: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (public_key_hex, signed_state_proof) =
        sign_state_proof_mldsa87_hex(proof, signer_id, mldsa87_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with pure CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87`
/// over the **full 48-byte `SHA-384` digest** (`mldsa87-sha384`, zero truncation).
/// Returns JSON `{ public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofMlDsa87Sha384)]
pub fn sign_state_proof_mldsa87_sha384_js(
    proof_json: &str,
    signer_id: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (public_key_hex, signed_state_proof) =
        sign_state_proof_mldsa87_sha384_hex(proof, signer_id, mldsa87_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with legacy hybrid `ed25519+mldsa87`.
/// Prefer `signStateProofHybridSha384` for strict CNSA 2.0 Level 5 deployments.
/// Returns JSON `{ ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofHybrid)]
pub fn sign_state_proof_hybrid_js(
    proof_json: &str,
    signer_id: &str,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
        sign_state_proof_hybrid_ed25519_mldsa87_hex(
            proof,
            signer_id,
            ed25519_seed_hex,
            mldsa87_seed_hex,
        )
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "ed25519_public_key_hex": ed25519_public_key_hex,
        "mldsa87_public_key_hex": mldsa87_public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with full 48-byte `SHA-384` hybrid `Ed25519 + ML-DSA-87`
/// (`ed25519+mldsa87-sha384`, zero truncation).
/// Returns JSON `{ ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof }`.
#[wasm_bindgen(js_name = signStateProofHybridSha384)]
pub fn sign_state_proof_hybrid_sha384_js(
    proof_json: &str,
    signer_id: &str,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
        sign_state_proof_hybrid_sha384_hex(proof, signer_id, ed25519_seed_hex, mldsa87_seed_hex)
            .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&serde_json::json!({
        "ed25519_public_key_hex": ed25519_public_key_hex,
        "mldsa87_public_key_hex": mldsa87_public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with an M-of-N Ed25519 quorum.
/// `signers_json` must be a JSON array of `{ signer_id, seed_hex }`.
/// Returns `QuorumSignedStateProof` JSON string.
#[wasm_bindgen(js_name = signStateProofQuorumEd25519)]
pub fn sign_state_proof_quorum_ed25519_js(
    proof_json: &str,
    threshold: usize,
    signers_json: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let signers: Vec<QuorumSignerSeedInput> = serde_json::from_str(signers_json)
        .map_err(|e| JsError::new(&format!("invalid signers JSON: {e}")))?;
    let quorum = sign_state_proof_quorum_ed25519_hex(proof, threshold, &signers)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&quorum).map_err(|e| JsError::new(&e.to_string()))
}

/// Sign a `VerifiableStateProof` JSON with an algorithm-agile M-of-N quorum
/// (`mldsa87-sha384`, `ed25519+mldsa87-sha384`, and/or `ed25519`).
/// `signers_json` must be a JSON array of tagged `QuorumSignerSeed` entries.
/// Returns `QuorumSignedStateProof` JSON string.
#[wasm_bindgen(js_name = signStateProofQuorumWithSeeds)]
pub fn sign_state_proof_quorum_with_seeds_js(
    proof_json: &str,
    threshold: usize,
    signers_json: &str,
) -> Result<String, JsError> {
    let proof: VerifiableStateProof = serde_json::from_str(proof_json)
        .map_err(|e| JsError::new(&format!("invalid state proof JSON: {e}")))?;
    let signers: Vec<QuorumSignerSeed> = serde_json::from_str(signers_json)
        .map_err(|e| JsError::new(&format!("invalid signers JSON: {e}")))?;
    let quorum = sign_state_proof_quorum_with_seeds_hex(proof, threshold, &signers)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&quorum).map_err(|e| JsError::new(&e.to_string()))
}

/// Serializable dual-family PQ hard-finality verification report (`VES_PQ_FINALITY_SHA384_V1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PqFinalityVerificationReport {
    pub finalized: bool,
    pub checkpoint_sha384: String,
    pub epoch: u64,
    pub start_sequence: u64,
    pub end_sequence: u64,
    pub quorum_threshold: usize,
    pub require_dual_family: bool,
    pub verified_witnesses: Vec<String>,
    pub verified_families: Vec<String>,
    pub errors: Vec<String>,
}

/// Verify a dual-family PQ hard-finality checkpoint JSON against a `PqFinalityPolicy` JSON
/// (supports FIPS 204 `ML-DSA-87`, FIPS 205 `SLH-DSA-SHA2-128s`, and RFC 8554 `LMS-SHA256`).
pub fn verify_pq_finality_checkpoint_json(
    checkpoint_json: &str,
    policy_json: &str,
) -> Result<PqFinalityVerificationReport, String> {
    let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
        serde_json::from_str(checkpoint_json)
            .map_err(|e| format!("invalid PQ finality checkpoint JSON: {e}"))?;
    let policy: stateset_crypto::pq_finality::PqFinalityPolicy = serde_json::from_str(policy_json)
        .map_err(|e| format!("invalid PQ finality policy JSON: {e}"))?;
    let verdict = stateset_crypto::pq_finality::verify_pq_finality_checkpoint(&checkpoint, &policy)
        .map_err(|e| e.to_string())?;

    let checkpoint_sha384 = hex::encode(verdict.checkpoint_sha384);
    let verified_witnesses: Vec<String> = verdict.verified_witnesses.into_iter().collect();
    let mut verified_families: Vec<String> = verdict
        .verified_families
        .iter()
        .map(|f| match f {
            stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice => {
                "module-lattice".to_string()
            }
            stateset_crypto::pq_finality::PqWitnessFamily::HashBased => "hash-based".to_string(),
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

    Ok(PqFinalityVerificationReport {
        finalized: verdict.finalized,
        checkpoint_sha384,
        epoch: checkpoint.epoch,
        start_sequence: checkpoint.start_sequence,
        end_sequence: checkpoint.end_sequence,
        quorum_threshold: policy.quorum_threshold,
        require_dual_family: policy.require_dual_family,
        verified_witnesses,
        verified_families,
        errors,
    })
}

/// Verify a dual-family PQ hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`)
/// completely offline in WebAssembly — supports `ML-DSA-87`, `SLH-DSA-SHA2-128s`, and `LMS-SHA256`.
/// Returns `{ finalized, checkpoint_sha384, epoch, start_sequence, end_sequence, quorum_threshold,
/// require_dual_family, verified_witnesses, verified_families, errors }`.
#[wasm_bindgen(js_name = verifyPqFinalityCheckpoint)]
pub fn verify_pq_finality_checkpoint_js(
    checkpoint_json: &str,
    policy_json: &str,
) -> Result<JsValue, JsError> {
    let report = verify_pq_finality_checkpoint_json(checkpoint_json, policy_json)
        .map_err(|e| JsError::new(&e))?;
    to_js_json_value(&report)
}

/// Generate a CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024` recipient keypair.
pub fn generate_mlkem1024_keypair_json(kid: u32) -> Result<serde_json::Value, String> {
    let kp = stateset_crypto::pqc::generate_agile_recipient_keypair(
        kid,
        stateset_crypto::pqc::KemAlgorithm::MlKem1024,
    )
    .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "kid": kp.public.kid,
        "algorithm": "mlkem1024",
        "pq_public_key_hex": hex::encode(&kp.public.pq_public_key),
        "pq_seed_hex": hex::encode(&kp.private.pq_seed),
    }))
}

/// Encrypt a JSON payload for CNSA 2.0 Level 5 (`ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`).
pub fn encrypt_payload_cnsa2_json(
    payload_json: &str,
    aad_params_json: &str,
    recipients_json: &str,
) -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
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
    #[derive(Deserialize)]
    struct RecipientInput {
        kid: u32,
        algorithm: String,
        pq_public_key_hex: String,
        #[serde(default)]
        x25519_public_key_hex: Option<String>,
    }

    let payload: serde_json::Value =
        serde_json::from_str(payload_json).map_err(|e| format!("invalid payload JSON: {e}"))?;
    let aad_in: AadInput = serde_json::from_str(aad_params_json)
        .map_err(|e| format!("invalid aad_params JSON: {e}"))?;
    let recipients_in: Vec<RecipientInput> = serde_json::from_str(recipients_json)
        .map_err(|e| format!("invalid recipients JSON: {e}"))?;

    let mut recipients = Vec::with_capacity(recipients_in.len());
    for r in recipients_in {
        let algorithm: stateset_crypto::pqc::KemAlgorithm =
            r.algorithm.parse().map_err(|e| format!("invalid KEM algorithm: {e}"))?;
        let pq_public_key = hex::decode(
            r.pq_public_key_hex.trim().strip_prefix("0x").unwrap_or(r.pq_public_key_hex.trim()),
        )
        .map_err(|e| format!("invalid pq_public_key_hex: {e}"))?;
        let x25519_public_key = match r.x25519_public_key_hex {
            Some(ref h) if !h.trim().is_empty() => {
                let bytes = hex::decode(h.trim().strip_prefix("0x").unwrap_or(h.trim()))
                    .map_err(|e| format!("invalid x25519_public_key_hex: {e}"))?;
                let arr: [u8; 32] = bytes
                    .try_into()
                    .map_err(|_| "x25519_public_key_hex must be 32 bytes".to_string())?;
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
    let encrypted = stateset_crypto::pqc::encrypt_payload_cnsa2(&payload, &aad_params, &recipients)
        .map_err(|e| e.to_string())?;
    let actual_aad =
        stateset_crypto::hash::compute_payload_aad(&stateset_crypto::hash::PayloadAadParams {
            payload_plain_hash: &encrypted.payload_plain_hash,
            ..aad_params
        })
        .map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "algorithm": encrypted.algorithm.as_str(),
        "profile": "cnsa-2.0",
        "payload_encrypted": encrypted.payload_encrypted,
        "payload_plain_hash_hex": hex::encode(encrypted.payload_plain_hash),
        "payload_cipher_hash_hex": hex::encode(encrypted.payload_cipher_hash),
        "payload_aad_hex": hex::encode(actual_aad),
    }))
}

/// Decrypt a CNSA 2.0 (`ML-KEM-1024` + `HKDF-SHA384` + `AES-256-GCM`) encrypted payload JSON.
pub fn decrypt_payload_cnsa2_json(
    payload_encrypted_json: &str,
    aad_hex: &str,
    recipient_kid: u32,
    pq_seed_hex: &str,
    expected_plain_hash_hex: &str,
) -> Result<serde_json::Value, String> {
    let payload_encrypted: serde_json::Value = serde_json::from_str(payload_encrypted_json)
        .map_err(|e| format!("invalid payload_encrypted JSON: {e}"))?;
    let aad: [u8; 32] = hex::decode(aad_hex.trim().strip_prefix("0x").unwrap_or(aad_hex.trim()))
        .map_err(|e| format!("invalid aad_hex: {e}"))?
        .try_into()
        .map_err(|_| "aad_hex must be 32 bytes".to_string())?;
    let plain_hash: [u8; 32] = hex::decode(
        expected_plain_hash_hex.trim().strip_prefix("0x").unwrap_or(expected_plain_hash_hex.trim()),
    )
    .map_err(|e| format!("invalid expected_plain_hash_hex: {e}"))?
    .try_into()
    .map_err(|_| "expected_plain_hash_hex must be 32 bytes".to_string())?;
    let pq_seed = hex::decode(pq_seed_hex.trim().strip_prefix("0x").unwrap_or(pq_seed_hex.trim()))
        .map_err(|e| format!("invalid pq_seed_hex: {e}"))?;
    if pq_seed.len() != 64 {
        return Err("ML-KEM-1024 pq_seed_hex must be 64 bytes".to_string());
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
    .map_err(|e| e.to_string())
}

/// Generate a CNSA 2.0 Level 5 `ML-KEM-1024` recipient keypair in WebAssembly.
#[wasm_bindgen(js_name = generateMlKem1024Keypair)]
pub fn generate_mlkem1024_keypair_js(kid: u32) -> Result<String, JsError> {
    let val = generate_mlkem1024_keypair_json(kid).map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&val).map_err(|e| JsError::new(&e.to_string()))
}

/// Encrypt a JSON payload with CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` in WebAssembly.
#[wasm_bindgen(js_name = encryptPayloadCnsa2)]
pub fn encrypt_payload_cnsa2_js(
    payload_json: &str,
    aad_params_json: &str,
    recipients_json: &str,
) -> Result<String, JsError> {
    let val = encrypt_payload_cnsa2_json(payload_json, aad_params_json, recipients_json)
        .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&val).map_err(|e| JsError::new(&e.to_string()))
}

/// Decrypt a CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` payload in WebAssembly.
#[wasm_bindgen(js_name = decryptPayloadCnsa2)]
pub fn decrypt_payload_cnsa2_js(
    payload_encrypted_json: &str,
    aad_hex: &str,
    recipient_kid: u32,
    pq_seed_hex: &str,
    expected_plain_hash_hex: &str,
) -> Result<String, JsError> {
    let val = decrypt_payload_cnsa2_json(
        payload_encrypted_json,
        aad_hex,
        recipient_kid,
        pq_seed_hex,
        expected_plain_hash_hex,
    )
    .map_err(|e| JsError::new(&e))?;
    serde_json::to_string(&val).map_err(|e| JsError::new(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use stateset_crypto::pqc::test_vector_ml_dsa_87_public_key;

    const GOLDEN_STATE_PROOF: &str = include_str!("../../test-vectors/state-proof-cnsa2-v1.json");
    const GOLDEN_SIGNED_ED25519: &str =
        include_str!("../../test-vectors/signed-state-proof-ed25519-v1.json");
    const GOLDEN_QUORUM_ED25519: &str =
        include_str!("../../test-vectors/quorum-state-proof-ed25519-v1.json");
    const GOLDEN_QUORUM_MLDSA87: &str =
        include_str!("../../test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json");
    const GOLDEN_PQ_FINALITY: &str =
        include_str!("../../test-vectors/pq-finality-dual-family-v1.json");
    const GOLDEN_MLKEM1024_PAYLOAD: &str =
        include_str!("../../test-vectors/cnsa2-mlkem1024-payload-v1.json");

    #[test]
    fn golden_cnsa2_state_proof_vector_verifies_and_catches_tamper() {
        let proof: VerifiableStateProof =
            serde_json::from_str(GOLDEN_STATE_PROOF).expect("parse golden proof");
        let report = verify_state_proof_offline(&proof);
        assert!(report.valid, "errors: {:?}", report.errors);
        assert_eq!(report.expected_root, report.actual_root);
        assert_eq!(report.actual_root.len(), 96);

        let mut tampered = proof.clone();
        tampered.leaves[3].summary =
            serde_json::json!({ "totals_by_currency": { "EUR": "49.95", "USD": "999.00" } });
        let tampered_report = verify_state_proof_offline(&tampered);
        assert!(!tampered_report.valid);
        assert!(tampered_report.errors.iter().any(|e| e.contains("checksum mismatch")));

        let mut unbalanced = proof;
        unbalanced.leaves[0] = build_state_leaf(
            "gl_trial_balance",
            2,
            serde_json::json!({ "total_debits": "199.95", "total_credits": "100.00" }),
        )
        .expect("unbalanced leaf");
        unbalanced.merkle_root_sha384 =
            compute_sha384_merkle_root(&unbalanced.leaves).expect("recompute root");
        let unbalanced_report = verify_state_proof_offline(&unbalanced);
        assert!(!unbalanced_report.valid);
        assert!(unbalanced_report.errors.iter().any(|e| e.contains("out of balance")));
    }

    #[test]
    fn golden_ed25519_signed_vector_verifies_and_rejects_wrong_key() {
        #[derive(Deserialize)]
        struct SignedVector {
            public_key_hex: String,
            signed_state_proof: SignedStateProof,
        }
        let vec: SignedVector =
            serde_json::from_str(GOLDEN_SIGNED_ED25519).expect("parse signed vector");

        let ok =
            verify_signed_state_proof_ed25519_hex(&vec.signed_state_proof, &vec.public_key_hex)
                .expect("verify");
        assert!(ok.valid, "errors: {:?}", ok.errors);

        let wrong_pk =
            hex::encode(SigningKey::from_bytes(&[0x99u8; 32]).verifying_key().to_bytes());
        let bad = verify_signed_state_proof_ed25519_hex(&vec.signed_state_proof, &wrong_pk)
            .expect("verify wrong key");
        assert!(!bad.valid);

        let mut tampered = vec.signed_state_proof;
        tampered.proof.store_id = Some("store:tampered".into());
        let tampered_res =
            verify_signed_state_proof_ed25519_hex(&tampered, &vec.public_key_hex).expect("verify");
        assert!(!tampered_res.valid);
    }

    #[test]
    fn golden_quorum_2_of_3_vector_enforces_threshold_and_anti_duplication() {
        #[derive(Deserialize)]
        struct QuorumVector {
            required_threshold: usize,
            trusted_keys: BTreeMap<String, String>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let vec: QuorumVector =
            serde_json::from_str(GOLDEN_QUORUM_ED25519).expect("parse quorum vector");

        let ok = verify_quorum_signed_state_proof_ed25519_hex(
            &vec.quorum_state_proof,
            &vec.trusted_keys,
            vec.required_threshold,
        )
        .expect("verify 2-of-3");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);

        let short = verify_quorum_signed_state_proof_ed25519_hex(
            &vec.quorum_state_proof,
            &vec.trusted_keys,
            3,
        )
        .expect("verify 3-of-3");
        assert!(!short.valid);
        assert!(short.errors.iter().any(|e| e.contains("quorum not met")));

        let mut dup = vec.quorum_state_proof;
        dup.signatures[1] = dup.signatures[0].clone();
        let dup_res = verify_quorum_signed_state_proof_ed25519_hex(&dup, &vec.trusted_keys, 2)
            .expect("verify dup");
        assert!(!dup_res.valid);
        assert!(dup_res.errors.iter().any(|e| e.contains("duplicate signer")));
    }

    #[test]
    fn mldsa87_full_sha384_hybrid_and_policy_enforcement_work_offline() {
        let leaf = build_state_leaf(
            "gl_trial_balance",
            4,
            serde_json::json!({ "total_debits": "500.00", "total_credits": "500.00" }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:wasm-cnsa2".into()),
            Some("c".repeat(96)),
            10,
            true,
            vec![leaf],
        )
        .expect("proof");

        let pq_seed = "55".repeat(32);
        let wrong_pq_pk = hex::encode(test_vector_ml_dsa_87_public_key(&[0x66u8; 32]));
        let (pq_pk, full_pqc) =
            sign_state_proof_mldsa87_sha384_hex(proof.clone(), "edge:worker-cnsa2", &pq_seed)
                .expect("sign mldsa87-sha384");
        assert_eq!(full_pqc.signature_algorithm, STATE_PROOF_ALG_MLDSA87_SHA384);
        assert!(
            verify_signed_state_proof_with_policy(
                &full_pqc,
                &QuorumTrustedKey::MlDsa87 { public_key_hex: pq_pk.clone() },
                StateProofSecurityPolicy::Cnsa2Strict,
            )
            .expect("strict ok")
            .valid
        );
        assert!(
            !verify_signed_state_proof_mldsa87_hex(&full_pqc, &wrong_pq_pk)
                .expect("verify wrong key")
                .valid
        );

        // Legacy truncated mldsa87 fails Cnsa2Strict
        let (_, legacy_pqc) =
            sign_state_proof_mldsa87_hex(proof.clone(), "edge:worker-legacy", &pq_seed)
                .expect("sign legacy");
        assert!(verify_signed_state_proof_mldsa87_hex(&legacy_pqc, &pq_pk).expect("legacy").valid);
        assert!(
            !verify_signed_state_proof_with_policy(
                &legacy_pqc,
                &QuorumTrustedKey::MlDsa87 { public_key_hex: pq_pk },
                StateProofSecurityPolicy::Cnsa2Strict,
            )
            .expect("strict rejects legacy")
            .valid
        );

        // Full 48-byte SHA-384 Hybrid Ed25519 + ML-DSA-87
        let ed_seed = "77".repeat(32);
        let (ed_pk, hyb_pq_pk, hybrid_signed) =
            sign_state_proof_hybrid_sha384_hex(proof, "edge:worker-hybrid", &ed_seed, &pq_seed)
                .expect("sign hybrid-sha384");
        assert_eq!(hybrid_signed.signature_algorithm, STATE_PROOF_ALG_HYBRID_SHA384);
        assert!(
            verify_signed_state_proof_with_policy(
                &hybrid_signed,
                &QuorumTrustedKey::Ed25519MlDsa87 {
                    ed25519_public_key_hex: ed_pk,
                    mldsa87_public_key_hex: hyb_pq_pk,
                },
                StateProofSecurityPolicy::Cnsa2Strict,
            )
            .expect("verify hybrid strict")
            .valid
        );
    }

    #[test]
    fn pq_quorum_signing_and_rogue_signer_rejection() {
        let leaf = build_state_leaf(
            "orders_ledger",
            3,
            serde_json::json!({ "totals_by_currency": { "USD": "300.00" } }),
        )
        .expect("leaf");
        let proof = assemble_state_proof(
            Some("store:wasm-quorum".into()),
            Some("d".repeat(96)),
            3,
            true,
            vec![leaf],
        )
        .expect("proof");

        let seed_a = "11".repeat(32);
        let seed_b = "22".repeat(32);
        let seed_rogue = "99".repeat(32);

        let mut trusted = BTreeMap::new();
        trusted.insert(
            "cfo@edge".to_string(),
            QuorumTrustedKey::MlDsa87 {
                public_key_hex: hex::encode(test_vector_ml_dsa_87_public_key(&[0x11u8; 32])),
            },
        );
        trusted.insert(
            "auditor@edge".to_string(),
            QuorumTrustedKey::MlDsa87 {
                public_key_hex: hex::encode(test_vector_ml_dsa_87_public_key(&[0x22u8; 32])),
            },
        );

        let quorum = sign_state_proof_quorum_with_seeds_hex(
            proof.clone(),
            2,
            &[
                QuorumSignerSeed::MlDsa87Sha384 {
                    signer_id: "cfo@edge".into(),
                    seed_hex: seed_a.clone(),
                },
                QuorumSignerSeed::MlDsa87Sha384 {
                    signer_id: "auditor@edge".into(),
                    seed_hex: seed_b,
                },
            ],
        )
        .expect("pq quorum sign");
        let ok = verify_quorum_state_proof_with_policy(
            &quorum,
            &trusted,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("ok");
        assert!(ok.valid, "errors: {:?}", ok.errors);

        let rogue_quorum = sign_state_proof_quorum_with_seeds_hex(
            proof,
            2,
            &[
                QuorumSignerSeed::MlDsa87Sha384 { signer_id: "cfo@edge".into(), seed_hex: seed_a },
                QuorumSignerSeed::MlDsa87Sha384 {
                    signer_id: "rogue@evil".into(),
                    seed_hex: seed_rogue,
                },
            ],
        )
        .expect("rogue quorum");
        let rogue_res = verify_quorum_state_proof_with_policy(
            &rogue_quorum,
            &trusted,
            2,
            StateProofSecurityPolicy::Cnsa2Strict,
        )
        .expect("rogue verify");
        assert!(!rogue_res.valid);
        assert_eq!(rogue_res.valid_signers, vec!["cfo@edge"]);
    }

    #[test]
    fn golden_quorum_mldsa87_cnsa2_vector_verifies_in_wasm_module() {
        #[derive(Deserialize)]
        struct PqQuorumVector {
            security_policy: String,
            required_threshold: usize,
            trusted_pqc_keys: BTreeMap<String, QuorumTrustedKey>,
            quorum_state_proof: QuorumSignedStateProof,
        }
        let vec: PqQuorumVector =
            serde_json::from_str(GOLDEN_QUORUM_MLDSA87).expect("parse golden pq quorum");
        let policy: StateProofSecurityPolicy = vec.security_policy.parse().expect("parse policy");
        let ok = verify_quorum_state_proof_with_policy(
            &vec.quorum_state_proof,
            &vec.trusted_pqc_keys,
            vec.required_threshold,
            policy,
        )
        .expect("verify golden pq quorum");
        assert!(ok.valid, "errors: {:?}", ok.errors);
        assert_eq!(ok.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);
    }

    #[test]
    fn golden_dual_family_pq_finality_vector_verifies_in_wasm_module() {
        let vec: serde_json::Value =
            serde_json::from_str(GOLDEN_PQ_FINALITY).expect("parse golden pq finality");
        let cp_json = vec["checkpoint"].to_string();
        let pol_json = vec["policy"].to_string();

        let ok = verify_pq_finality_checkpoint_json(&cp_json, &pol_json).expect("verify ok");
        assert!(ok.finalized, "errors: {:?}", ok.errors);
        assert_eq!(ok.checkpoint_sha384, vec["expected_checkpoint_sha384"].as_str().unwrap());
        assert_eq!(ok.verified_families, vec!["hash-based", "module-lattice"]);
        assert_eq!(ok.verified_witnesses, vec!["witness:hash-slh-dsa", "witness:lattice-primary"]);

        // Dropping hash-based witness fails dual-family quorum
        let mut lattice_only = vec["checkpoint"].clone();
        lattice_only["attestations"] = serde_json::json!([vec["checkpoint"]["attestations"][0]]);
        let bad = verify_pq_finality_checkpoint_json(&lattice_only.to_string(), &pol_json)
            .expect("verify lattice only");
        assert!(!bad.finalized);
        assert_eq!(bad.verified_families, vec!["module-lattice"]);
        assert!(bad.errors.iter().any(|e| e.contains("dual-family")));
    }

    #[test]
    fn golden_cnsa2_mlkem1024_payload_vector_and_roundtrip_work_in_wasm_module() {
        let vec: serde_json::Value =
            serde_json::from_str(GOLDEN_MLKEM1024_PAYLOAD).expect("parse mlkem1024 vector");

        let decrypted = decrypt_payload_cnsa2_json(
            &vec["payload_encrypted"].to_string(),
            vec["expected_payload_aad_hex"].as_str().unwrap(),
            u32::try_from(vec["recipient"]["kid"].as_u64().unwrap()).unwrap(),
            vec["recipient"]["pq_seed_hex"].as_str().unwrap(),
            vec["expected_payload_plain_hash_hex"].as_str().unwrap(),
        )
        .expect("decrypt golden mlkem1024 payload");
        assert_eq!(decrypted, vec["plaintext_payload"]);

        // Fresh keypair + CNSA 2.0 encrypt/decrypt roundtrip
        let kp = generate_mlkem1024_keypair_json(19).expect("keygen mlkem1024");
        assert_eq!(kp["algorithm"], "mlkem1024");
        let recipients = serde_json::json!([{
            "kid": 19,
            "algorithm": "mlkem1024",
            "pq_public_key_hex": kp["pq_public_key_hex"],
        }]);
        let enc = encrypt_payload_cnsa2_json(
            &serde_json::json!({"order_id": "ORD-WASM-1024", "total": "99.00"}).to_string(),
            &vec["aad_params"].to_string(),
            &recipients.to_string(),
        )
        .expect("encrypt cnsa2");
        assert_eq!(enc["profile"], "cnsa-2.0");
        assert_eq!(enc["payload_encrypted"]["hpke"]["kem"], "mlkem1024");
        assert_eq!(enc["payload_encrypted"]["hpke"]["kdf"], "HKDF-SHA384");

        let dec = decrypt_payload_cnsa2_json(
            &enc["payload_encrypted"].to_string(),
            enc["payload_aad_hex"].as_str().unwrap(),
            19,
            kp["pq_seed_hex"].as_str().unwrap(),
            enc["payload_plain_hash_hex"].as_str().unwrap(),
        )
        .expect("decrypt cnsa2 roundtrip");
        assert_eq!(dec["order_id"], "ORD-WASM-1024");
    }
}
